//! RTS combat layer — third increment.
//!
//! Adds:
//!   - `BaseBuilding{faction}` marker component on each faction's TownCenter.
//!   - `rts_combat_system`      — soldiers deal damage every cooldown tick.
//!   - `cleanup_dead_units_system` — despawn Soldier entities whose Health is dead.
//!   - `rival_ai_system`        — stance-based AI per rival faction
//!                                 (Defend / Massing / Attacking).
//!   - `kingdom_win_lose_system` — no player base → Defeat; no rival base → Victory.

use std::collections::HashMap;

use forge_ecs::{Component, Entity, QueryState, World};
use forge_gameplay::{
    Attack, CommandQueue, DamageEvent, Faction, FactionTable, Health, Order, Stance,
};
use forge_math::Transform;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use super::super::{MatchStatus, VoxelKnightState};
use super::PLAYER_FACTION;
use super::military::Soldier;

// ── Constants ─────────────────────────────────────────────────────────────────

/// Radius (m) around a rival base within which a hostile unit triggers Defend stance.
pub const DEFEND_RADIUS: f32 = 12.0;

/// Minimum idle soldiers a rival faction must mass before launching an attack wave.
/// Set to 2 so a wave launches within the first ~10 simulation seconds.
pub const ATTACK_WAVE_SIZE: usize = 2;

// ── Component ─────────────────────────────────────────────────────────────────

/// Marks a faction's main base building (spawned from `TownCenter`).
/// `kingdom_win_lose_system` checks presence of this component; once the
/// entity is despawned by `damage_application_system`, the component is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BaseBuilding {
    pub faction: u16,
}

impl Component for BaseBuilding {}

// ── Kingdom AI resource ───────────────────────────────────────────────────────

/// Combat stance for a rival kingdom's AI controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KingdomStance {
    /// Idle-guard: send nearby soldiers after any hostile unit within DEFEND_RADIUS.
    Defend,
    /// Building forces: keep soldiers near base until ATTACK_WAVE_SIZE are idle.
    Massing,
    /// Wave dispatched: all wave members march on the target base; revert to Massing after.
    Attacking,
}

impl Default for KingdomStance {
    fn default() -> Self {
        KingdomStance::Massing
    }
}

/// Per-faction AI state for a rival kingdom.
#[derive(Debug, Clone)]
pub struct KingdomAi {
    #[allow(dead_code)]
    pub faction: u16,
    pub stance: KingdomStance,
    /// Entities committed to the current attack wave.
    pub wave_members: Vec<Entity>,
    /// Target base entity for the current attack wave.
    pub wave_target: Option<Entity>,
}

impl KingdomAi {
    pub fn new(faction: u16) -> Self {
        Self {
            faction,
            stance: KingdomStance::Massing,
            wave_members: Vec::new(),
            wave_target: None,
        }
    }
}

/// World resource: one `KingdomAi` entry per rival faction.
#[derive(Debug, Clone, Default)]
pub struct KingdomAiTable(pub HashMap<u16, KingdomAi>);

// ── Systems ───────────────────────────────────────────────────────────────────

/// Per-frame RTS combat: for every entity that has `Attack + Faction + Transform`
/// (i.e. Soldiers), find a valid hostile target and push a `DamageEvent`.
pub fn rts_combat_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    let now = elapsed_seconds(world);
    let dt = super::super::dt(world);

    // Snapshot all attackers: (entity, pos, faction, attack, explicit_target).
    let attackers: Vec<(Entity, Vec3, u16, Attack, Option<Entity>)> = {
        let mut q =
            QueryState::<(Entity, &Transform, &Faction, &Attack, &CommandQueue)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, f, a, cq)| {
                // Check if there's an explicit Attack order.
                let explicit = match cq.current.as_ref() {
                    Some(Order::Attack(target)) => Some(*target),
                    _ => None,
                };
                (e, t.translation, f.0, *a, explicit)
            })
            .collect()
    };

    let mut damage_events: Vec<DamageEvent> = Vec::new();

    for (entity, pos, faction, atk, explicit_target) in attackers {
        if !atk.ready(now) {
            continue;
        }

        // Resolve target: explicit first, then nearest hostile with Health.
        let target = explicit_target
            .and_then(|t_entity| {
                // Validate: must still be alive and hostile.
                let alive = world
                    .get::<Health>(t_entity)
                    .map(|h| !h.is_dead())
                    .unwrap_or(false);
                let t_pos = world.get::<Transform>(t_entity).map(|t| t.translation);
                if alive {
                    t_pos.map(|p| (t_entity, p))
                } else {
                    None
                }
            })
            .or_else(|| find_nearest_hostile(world, faction, pos));

        let Some((target_entity, target_pos)) = target else {
            continue;
        };

        let dist = pos.distance(target_pos);

        if dist <= atk.range {
            damage_events.push(DamageEvent {
                target: target_entity,
                amount: atk.damage,
                source: Some(entity),
            });
            if let Some(a) = world.get_mut::<Attack>(entity) {
                a.last_fired = now;
            }
            // Emit observation event so the observe dump records RTS combat.
            forge_observe::emit(
                world,
                "combat_hit",
                serde_json::json!({
                    "attacker": entity.index(),
                    "target": target_entity.index(),
                    "weapon": "rts_melee",
                    "attacker_pos": [pos.x, pos.y, pos.z],
                    "target_pos": [target_pos.x, target_pos.y, target_pos.z],
                    "distance": dist,
                    "damage": atk.damage,
                    "layer": "rts",
                }),
            );
            // Spawn small debris FX at the target position.
            super::super::spawn_debris_pub(world, target_pos, "vk_enemy", 4);
        } else if explicit_target.is_some() {
            // Move toward explicit target.
            let speed = 4.0_f32;
            let step = (speed * dt).min(dist - atk.range * 0.85);
            let dir = (target_pos - pos).normalize_or_zero();
            // Zero out Y so units stay on terrain plane.
            let dir_flat = Vec3::new(dir.x, 0.0, dir.z).normalize_or_zero();
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.translation += dir_flat * step;
            }
        }
    }

    if !damage_events.is_empty() {
        let mut existing = world
            .remove_resource::<Vec<DamageEvent>>()
            .unwrap_or_default();
        existing.extend(damage_events);
        world.insert_resource(existing);
    }
}

/// Despawn `Soldier` entities whose `Health` has reached zero.
/// Must run *after* `damage_application_system` so that `damage_application_system`
/// can despawn them first; this system acts as a safety net for any that slipped
/// through (e.g. manually applied health changes in tests).
pub fn cleanup_dead_units_system(world: &mut World) {
    let dead: Vec<Entity> = {
        let mut q = QueryState::<(Entity, &Soldier, &Health)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, h)| h.is_dead())
            .map(|(e, _, _)| e)
            .collect()
    };
    for entity in dead {
        world.despawn(entity);
    }
}

/// Stance-based AI controller for each rival kingdom.
///
/// Stances:
/// - **Defend**: a hostile unit is within `DEFEND_RADIUS` of the rival base →
///   nearby idle soldiers attack the intruder.
/// - **Massing**: fewer than `ATTACK_WAVE_SIZE` idle soldiers → hold near base,
///   let economy build.
/// - **Attacking**: committed wave marching on the target base; reverts to
///   Massing once the wave members are exhausted or the target is gone.
///
/// Replaces the old `rival_advance_system`.
pub fn rival_ai_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    // Ensure KingdomAiTable resource exists.
    if world.resource::<KingdomAiTable>().is_none() {
        world.insert_resource(KingdomAiTable::default());
    }

    // Collect all rival faction IDs (factions that own a TownCenter and are not PLAYER_FACTION).
    let rival_factions: Vec<u16> = {
        let mut q = QueryState::<&super::TownCenter>::new(world);
        q.collect(world)
            .into_iter()
            .map(|tc| tc.faction)
            .filter(|&f| f != PLAYER_FACTION)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect()
    };

    // Snapshot all rival soldiers (faction, entity, position, idle flag).
    let rival_soldiers: Vec<(u16, Entity, Vec3, bool)> = {
        let mut q = QueryState::<(Entity, &Transform, &Soldier, &CommandQueue)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, s, _)| s.faction != PLAYER_FACTION)
            .map(|(e, t, s, cq)| (s.faction, e, t.translation, cq.current.is_none()))
            .collect()
    };

    // Snapshot base building positions per faction.
    let base_positions: HashMap<u16, (Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &BaseBuilding, &Transform, Option<&Health>)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, _, h)| h.map(|hp| !hp.is_dead()).unwrap_or(true))
            .map(|(e, bb, t, _)| (bb.faction, (e, t.translation)))
            .collect()
    };

    for faction in rival_factions {
        // Get or create the AI state for this faction.
        let ai_state = {
            let table = world.resource_mut::<KingdomAiTable>().unwrap();
            table
                .0
                .entry(faction)
                .or_insert_with(|| KingdomAi::new(faction))
                .clone()
        };

        let my_base = base_positions.get(&faction).copied();
        let Some((_, my_base_pos)) = my_base else {
            // Our base is gone — nothing to do (win/lose system handles this).
            continue;
        };

        let my_soldiers: Vec<(Entity, Vec3, bool)> = rival_soldiers
            .iter()
            .filter(|(f, _, _, _)| *f == faction)
            .map(|(_, e, p, idle)| (*e, *p, *idle))
            .collect();

        // Check for defend trigger: any hostile unit within DEFEND_RADIUS of our base.
        let intruder = find_hostile_near(world, faction, my_base_pos, DEFEND_RADIUS);

        let new_stance = match ai_state.stance {
            KingdomStance::Defend => {
                if intruder.is_some() {
                    // Stay in defend while intruder persists.
                    KingdomStance::Defend
                } else {
                    // Intruder gone — revert to Massing.
                    KingdomStance::Massing
                }
            }
            KingdomStance::Massing => {
                if intruder.is_some() {
                    KingdomStance::Defend
                } else {
                    let idle_count = my_soldiers.iter().filter(|(_, _, idle)| *idle).count();
                    if idle_count >= ATTACK_WAVE_SIZE {
                        KingdomStance::Attacking
                    } else {
                        KingdomStance::Massing
                    }
                }
            }
            KingdomStance::Attacking => {
                if intruder.is_some() {
                    // Enemy breached — switch to defend, cancel wave.
                    KingdomStance::Defend
                } else {
                    // Check if wave is still viable.
                    let target_alive = ai_state
                        .wave_target
                        .map(|t| {
                            world.is_alive(t)
                                && world
                                    .get::<Health>(t)
                                    .map(|h| !h.is_dead())
                                    .unwrap_or(false)
                        })
                        .unwrap_or(false);

                    let wave_alive = ai_state.wave_members.iter().any(|&e| world.is_alive(e));

                    if !target_alive || !wave_alive {
                        KingdomStance::Massing
                    } else {
                        KingdomStance::Attacking
                    }
                }
            }
        };

        // Apply stance-specific behavior.
        match new_stance {
            KingdomStance::Defend => {
                if let Some((intruder_entity, _)) = intruder {
                    // Order all idle nearby soldiers to attack the intruder.
                    for (entity, pos, idle) in &my_soldiers {
                        if *idle || pos.distance(my_base_pos) < DEFEND_RADIUS * 1.5 {
                            if let Some(q) = world.get_mut::<CommandQueue>(*entity) {
                                q.replace(Order::Attack(intruder_entity));
                            }
                        }
                    }
                }
                // Update state: clear wave, set Defend.
                if let Some(table) = world.resource_mut::<KingdomAiTable>() {
                    if let Some(ai) = table.0.get_mut(&faction) {
                        ai.stance = KingdomStance::Defend;
                        ai.wave_members.clear();
                        ai.wave_target = None;
                    }
                }
            }
            KingdomStance::Massing => {
                // Keep idle soldiers near home base: issue MoveTo if they've drifted far.
                for (entity, pos, idle) in &my_soldiers {
                    if *idle && pos.distance(my_base_pos) > DEFEND_RADIUS * 0.8 {
                        let rally = Vec3::new(my_base_pos.x, my_base_pos.y, my_base_pos.z + 3.0);
                        if let Some(q) = world.get_mut::<CommandQueue>(*entity) {
                            q.replace(Order::MoveTo(rally));
                        }
                    }
                }
                if let Some(table) = world.resource_mut::<KingdomAiTable>() {
                    if let Some(ai) = table.0.get_mut(&faction) {
                        ai.stance = KingdomStance::Massing;
                        ai.wave_members.clear();
                        ai.wave_target = None;
                    }
                }
            }
            KingdomStance::Attacking => {
                // If this is a fresh transition (was Massing before), build the wave.
                let needs_new_wave =
                    ai_state.stance != KingdomStance::Attacking || ai_state.wave_target.is_none();

                if needs_new_wave {
                    // Choose target: prefer player base, else nearest other base.
                    let target = pick_attack_target(world, faction, &base_positions);
                    let Some((target_entity, target_pos)) = target else {
                        // No valid target — stay Massing.
                        if let Some(table) = world.resource_mut::<KingdomAiTable>() {
                            if let Some(ai) = table.0.get_mut(&faction) {
                                ai.stance = KingdomStance::Massing;
                            }
                        }
                        continue;
                    };

                    // Pick the idle soldiers as wave members.
                    let wave: Vec<Entity> = my_soldiers
                        .iter()
                        .filter(|(_, _, idle)| *idle)
                        .map(|(e, _, _)| *e)
                        .collect();

                    // Issue MoveTo (then Attack once in range — rts_combat_system handles that).
                    for &entity in &wave {
                        if let Some(q) = world.get_mut::<CommandQueue>(entity) {
                            q.replace(Order::MoveTo(target_pos));
                        }
                    }

                    if let Some(table) = world.resource_mut::<KingdomAiTable>() {
                        if let Some(ai) = table.0.get_mut(&faction) {
                            ai.stance = KingdomStance::Attacking;
                            ai.wave_members = wave;
                            ai.wave_target = Some(target_entity);
                        }
                    }
                } else {
                    // Wave is in progress — re-issue orders to any wave member that went idle.
                    let target_pos = ai_state
                        .wave_target
                        .and_then(|t| world.get::<Transform>(t).map(|tf| tf.translation));
                    if let Some(tpos) = target_pos {
                        for &entity in &ai_state.wave_members {
                            if !world.is_alive(entity) {
                                continue;
                            }
                            let idle = world
                                .get::<CommandQueue>(entity)
                                .map(|cq| cq.current.is_none())
                                .unwrap_or(false);
                            if idle {
                                if let Some(q) = world.get_mut::<CommandQueue>(entity) {
                                    q.replace(Order::MoveTo(tpos));
                                }
                            }
                        }
                    }
                    // Keep existing wave state.
                    if let Some(table) = world.resource_mut::<KingdomAiTable>() {
                        if let Some(ai) = table.0.get_mut(&faction) {
                            ai.stance = KingdomStance::Attacking;
                        }
                    }
                }
            }
        }
    }
}

/// Check base buildings; set `MatchStatus::Victory` or `MatchStatus::Defeat`
/// based on kingdom survival:
///
/// - **Defeat**: player's `BaseBuilding` was destroyed.
/// - **Victory**: ALL rival `BaseBuilding` entities are destroyed (no rival base
///   exists for any faction ≠ PLAYER_FACTION).
///
/// Runs after `damage_application_system` every frame. Does not overwrite an
/// already-decided status.
pub fn kingdom_win_lose_system(world: &mut World) {
    // Only act while the match is still running.
    let already_decided = world
        .resource::<VoxelKnightState>()
        .map(|s| s.status != MatchStatus::Running)
        .unwrap_or(true);
    if already_decided {
        return;
    }

    let player_base_alive = base_building_alive(world, PLAYER_FACTION);

    // Defeat: player base destroyed.
    if !player_base_alive {
        let mut play_sound = false;
        if let Some(state) = world.resource_mut::<VoxelKnightState>() {
            if state.status == MatchStatus::Running {
                state.status = MatchStatus::Defeat;
                state.message = "Defeat. Your base has fallen.".to_string();
                play_sound = true;
            }
        }
        if play_sound {
            super::super::queue_sound_pub(world, super::super::SOUND_DEFEAT);
            forge_observe::emit(
                world,
                "match_end",
                serde_json::json!({ "result": "Defeat", "reason": "player_base_destroyed" }),
            );
        }
        return;
    }

    // Victory: no rival base remains alive.
    // Collect all BaseBuilding factions != PLAYER_FACTION.
    let any_rival_base_alive = {
        let mut q = QueryState::<(&BaseBuilding, Option<&Health>)>::new(world);
        q.collect(world).into_iter().any(|(bb, health)| {
            bb.faction != PLAYER_FACTION && health.map(|h| !h.is_dead()).unwrap_or(true)
        })
    };

    if any_rival_base_alive {
        // At least one rival still has a living base — not done yet.
        return;
    }

    // All rival bases destroyed → Victory.
    let mut play_sound = false;
    if let Some(state) = world.resource_mut::<VoxelKnightState>() {
        if state.status == MatchStatus::Running {
            state.status = MatchStatus::Victory;
            state.score += 500;
            state.message = "Victory! All rival kingdoms are defeated.".to_string();
            play_sound = true;
        }
    }
    if play_sound {
        super::super::queue_sound_pub(world, super::super::SOUND_VICTORY);
        forge_observe::emit(
            world,
            "match_end",
            serde_json::json!({ "result": "Victory", "reason": "all_rival_bases_destroyed" }),
        );
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Returns `true` if a `BaseBuilding` entity for `faction` exists and its
/// `Health` has not reached zero. If the entity was already despawned by
/// `damage_application_system`, it will not be found, so this returns `false`.
pub fn base_building_alive(world: &World, faction: u16) -> bool {
    let mut q = QueryState::<(&BaseBuilding, Option<&Health>)>::new(world);
    q.collect(world)
        .into_iter()
        .any(|(bb, health)| bb.faction == faction && health.map(|h| !h.is_dead()).unwrap_or(true))
}

/// Find the nearest hostile entity (with Health) from `faction`'s perspective.
pub fn find_nearest_hostile(world: &World, faction: u16, pos: Vec3) -> Option<(Entity, Vec3)> {
    // Use FactionTable to determine hostility.
    let is_hostile = |other_faction: u16| -> bool {
        world
            .resource::<FactionTable>()
            .map(|ft| ft.stance(Faction(faction), Faction(other_faction)) == Stance::Hostile)
            .unwrap_or(other_faction != faction)
    };

    // Collect all entities with Health + Faction + Transform.
    let mut q = QueryState::<(Entity, &Transform, &Faction, &Health)>::new(world);
    let candidates: Vec<(Entity, Vec3, u16)> = q
        .collect(world)
        .into_iter()
        .filter(|(_, _, f, h)| is_hostile(f.0) && !h.is_dead())
        .map(|(e, t, f, _)| (e, t.translation, f.0))
        .collect();

    candidates
        .into_iter()
        .min_by(|(_, a, _), (_, b, _)| {
            let da = a.distance(pos);
            let db = b.distance(pos);
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(e, p, _)| (e, p))
}

/// Find the nearest hostile entity within `radius` of `pos` for `faction`.
fn find_hostile_near(
    world: &World,
    faction: u16,
    pos: Vec3,
    radius: f32,
) -> Option<(Entity, Vec3)> {
    let is_hostile = |other_faction: u16| -> bool {
        world
            .resource::<FactionTable>()
            .map(|ft| ft.stance(Faction(faction), Faction(other_faction)) == Stance::Hostile)
            .unwrap_or(other_faction != faction)
    };

    let mut q = QueryState::<(Entity, &Transform, &Faction, &Health)>::new(world);
    let candidates: Vec<(Entity, Vec3)> = q
        .collect(world)
        .into_iter()
        .filter(|(_, t, f, h)| {
            is_hostile(f.0) && !h.is_dead() && t.translation.distance(pos) <= radius
        })
        .map(|(e, t, _, _)| (e, t.translation))
        .collect();

    candidates.into_iter().min_by(|(_, a), (_, b)| {
        a.distance(pos)
            .partial_cmp(&b.distance(pos))
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

/// Choose the best attack target for a rival faction.
/// Prefers the player base; falls back to nearest other living rival base.
fn pick_attack_target(
    _world: &World,
    attacking_faction: u16,
    base_positions: &HashMap<u16, (Entity, Vec3)>,
) -> Option<(Entity, Vec3)> {
    // Prefer player base if alive.
    if let Some(&(e, pos)) = base_positions.get(&PLAYER_FACTION) {
        return Some((e, pos));
    }

    // Find nearest other rival base.
    let attacker_base_pos = base_positions
        .get(&attacking_faction)
        .map(|(_, p)| *p)
        .unwrap_or(Vec3::ZERO);

    base_positions
        .iter()
        .filter(|&(&f, _)| f != attacking_faction)
        .min_by(|(_, (_, a)), (_, (_, b))| {
            a.distance(attacker_base_pos)
                .partial_cmp(&b.distance(attacker_base_pos))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(_, &(e, pos))| (e, pos))
}

/// Elapsed engine time in seconds (used for Attack cooldown tracking).
fn elapsed_seconds(world: &World) -> f32 {
    world
        .resource::<forge_core::Time>()
        .map(|t| t.elapsed_seconds() as f32)
        .unwrap_or(0.0)
}
