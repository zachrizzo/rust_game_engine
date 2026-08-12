//! RTS layer — economy (first increment) + military/selection/command (second
//! increment) + combat/AI/win-lose/camera-toggle (third increment) +
//! multi-kingdom (fourth increment).
//!
//! First increment: two factions (player=1, rival=2) each with a wallet entity,
//! a town center, one worker, and resource nodes. Workers auto-harvest the nearest
//! node and deposit resources while the match is Running.
//!
//! Second increment: `Soldier` units, recruit/auto-produce systems, engine RTS
//! selection + pathfinding wiring, player right-click command system, and a
//! per-frame unit Y-snap to terrain surface.
//!
//! Third increment: bases with health (`BaseBuilding`), unit combat, rival AI
//! advance, kingdom win/lose, and Tab-key camera toggle.
//!
//! Fourth increment: N config-driven rival kingdoms (player=1, rivals=2..=1+N),
//! all factions mutually hostile, and an `RtsCameraController` entity for
//! WASD/scroll/rotate when the command view is active.
//!
//! Purely additive: does not touch any existing Combatant / Team / PlayerKnight
//! entities or systems.

pub mod camera;
pub mod combat;
pub mod command;
pub mod military;
pub mod npc;
pub mod roman;

use std::f32::consts::PI;

use forge_character::build_character;
use forge_ecs::{Component, Entity, QueryState, World};
use forge_gameplay::{
    Faction, FactionTable, Health, ResourceKind, ResourceNode, ResourceWallet, Selectable, Stance,
    controllers::rts::RtsCameraController,
};
use forge_math::Transform;
use forge_navigation::WalkGrid;
use forge_renderer::MeshRenderer;
use forge_scene::EntityName;
use glam::Vec3;
use serde::{Deserialize, Serialize};

// ── Public faction constants ──────────────────────────────────────────────────

pub const PLAYER_FACTION: u16 = 1;
/// Legacy constant kept for backward-compatible snapshot fields.
pub const RIVAL_FACTION: u16 = 2;

// Grid dimensions for the WalkGrid resource.
// 96×96 cells at 1m/cell, origin at (-32,-32): covers [-32,+64) in XZ.
// This ensures all battlefield positions (bases ≤ ±32m from origin) AND
// test positions (up to x=40) fall within the walkable grid.
pub const GRID_W: u32 = 96;
pub const GRID_H: u32 = 96;

// ── Components ────────────────────────────────────────────────────────────────

/// Marks a town-center building entity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TownCenter {
    pub faction: u16,
}
impl Component for TownCenter {}

/// Auto-harvesting worker. Picks the nearest `ResourceNode` with remaining > 0,
/// walks toward it, and deposits gathered resources into its faction's wallet.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Worker {
    pub faction: u16,
    pub rate_per_second: f32,
    pub gather_radius: f32,
    pub progress: f32,
    /// Current target node, if any.
    pub target: Option<Entity>,
}
impl Component for Worker {}

// ── Setup ─────────────────────────────────────────────────────────────────────

/// Spawn all RTS economy entities into the world.
/// Called from `setup_world` in lib.rs after the existing spawns.
/// `rival_kingdoms` = number of rival factions to create (player is always 1).
pub fn setup_rts_economy(world: &mut World, rival_kingdoms: u32) {
    let rival_count = rival_kingdoms.max(1) as u16;

    // ── Wallet entities — one per faction ─────────────────────────────────────
    // Player starts with a stockpile so troops can be bought immediately
    // (wood=Primary, stone=Secondary, iron=Tertiary).
    let mut player_wallet = ResourceWallet::default();
    player_wallet.add(ResourceKind::Primary, 80);
    player_wallet.add(ResourceKind::Secondary, 60);
    player_wallet.add(ResourceKind::Tertiary, 40);
    world.spawn((
        EntityName("Player Wallet".to_string()),
        Faction(PLAYER_FACTION),
        player_wallet,
    ));
    for i in 0..rival_count {
        let faction = RIVAL_FACTION + i;
        // Rivals start with a small resource buffer so they can produce their
        // first soldier quickly and build up a wave within the match arc.
        let mut starting_wallet = ResourceWallet::default();
        starting_wallet.add(ResourceKind::Primary, 30);
        world.spawn((
            EntityName(format!("Rival {} Wallet", faction)),
            Faction(faction),
            starting_wallet,
        ));
    }

    // ── Place bases on a circle around the map center ─────────────────────────
    // Total positions = 1 player + rival_count.
    // Center = world origin so all bases land inside the loaded chunk radius.
    // Radius = 12m so all bases are within the ±32m streamed terrain region,
    // and rival soldiers can cross the ~21m base-to-base distance in ~5-6s
    // (speed=4m/s) within the 10s headless-observe window.
    let total = 1 + rival_count as usize;
    let center = Vec3::new(0.0, 0.0, 0.0);
    let radius = 12.0_f32;

    let base_position = |index: usize| -> Vec3 {
        let angle = 2.0 * PI * index as f32 / total as f32;
        Vec3::new(
            center.x + radius * angle.cos(),
            0.0,
            center.z + radius * angle.sin(),
        )
    };

    // Rival materials cycle through a small palette.
    let rival_materials = ["vk_enemy", "vk_stone", "vk_ally"];
    let rival_material = |i: u16| rival_materials[(i as usize) % rival_materials.len()];

    // ── Player town center (index 0) ───────────────────────────────────────────
    {
        let flat_pos = base_position(0);
        let y = super::ground_y_at(world, flat_pos).unwrap_or(0.5);
        let tc_pos = Vec3::new(flat_pos.x, y, flat_pos.z);

        let tc_entity = world.spawn((
            EntityName("Player Town Center".to_string()),
            Transform::from_translation(tc_pos),
            TownCenter {
                faction: PLAYER_FACTION,
            },
            combat::BaseBuilding {
                faction: PLAYER_FACTION,
            },
            military::Building {
                faction: PLAYER_FACTION,
                kind: military::BuildingKind::TownCenter,
            },
            Faction(PLAYER_FACTION),
            Health::new(280.0),
            MeshRenderer::new("cube").with_material("vk_player"),
            Selectable { radius: 1.5 },
        ));
        {
            let tc_def =
                roman::def_for_building(military::BuildingKind::TownCenter, PLAYER_FACTION);
            build_character(
                world,
                &tc_def,
                Transform::from_translation(tc_pos),
                tc_entity,
            );
        }

        let pw_flat = Vec3::new(flat_pos.x + 2.0, 0.0, flat_pos.z);
        let pw_y = super::ground_y_at(world, pw_flat).unwrap_or(0.5);
        world.spawn((
            EntityName("Player Worker".to_string()),
            Transform::from_translation(Vec3::new(pw_flat.x, pw_y, pw_flat.z)),
            Worker {
                faction: PLAYER_FACTION,
                rate_per_second: 2.0,
                gather_radius: 2.0,
                progress: 0.0,
                target: None,
            },
            MeshRenderer::new("cube").with_material("vk_ally"),
        ));
    }

    // ── Rival town centers (indices 1..=rival_count) ───────────────────────────
    for i in 0..rival_count {
        let faction = RIVAL_FACTION + i;
        let flat_pos = base_position(1 + i as usize);
        let y = super::ground_y_at(world, flat_pos).unwrap_or(0.5);
        let tc_pos = Vec3::new(flat_pos.x, y, flat_pos.z);
        let mat = rival_material(i);

        let tc_entity = world.spawn((
            EntityName(format!("Rival {} Town Center", faction)),
            Transform::from_translation(tc_pos),
            TownCenter { faction },
            combat::BaseBuilding { faction },
            military::Building {
                faction,
                kind: military::BuildingKind::TownCenter,
            },
            Faction(faction),
            Health::new(280.0),
            MeshRenderer::new("cube").with_material(mat),
            Selectable { radius: 1.5 },
        ));
        {
            let tc_def = roman::def_for_building(military::BuildingKind::TownCenter, faction);
            build_character(
                world,
                &tc_def,
                Transform::from_translation(tc_pos),
                tc_entity,
            );
        }

        let rw_flat = Vec3::new(flat_pos.x - 2.0, 0.0, flat_pos.z);
        let rw_y = super::ground_y_at(world, rw_flat).unwrap_or(0.5);
        world.spawn((
            EntityName(format!("Rival {} Worker", faction)),
            Transform::from_translation(Vec3::new(rw_flat.x, rw_y, rw_flat.z)),
            Worker {
                faction,
                rate_per_second: 2.0,
                gather_radius: 2.0,
                progress: 0.0,
                target: None,
            },
            MeshRenderer::new("cube").with_material(mat),
        ));
    }

    // ── Resource nodes — scattered around the map ─────────────────────────────
    // Three resource kinds: Primary=wood ("vk_wood"), Secondary=stone ("vk_stone"),
    // Tertiary=iron ("vk_iron_ore"). Enough nodes so all three wallet slots fill.
    // All node positions are within ±10m of origin to ensure they lie inside
    // the loaded terrain (world_radius=2 → ±32m streamed region) and near
    // the re-centred battlefield (radius=12m).
    let node_positions: &[(Vec3, ResourceKind, &str)] = &[
        // Primary (wood) nodes
        (Vec3::new(8.0, 0.0, 3.0), ResourceKind::Primary, "vk_wood"),
        (Vec3::new(-5.0, 0.0, 7.0), ResourceKind::Primary, "vk_wood"),
        (Vec3::new(2.0, 0.0, -8.0), ResourceKind::Primary, "vk_wood"),
        // Secondary (stone) nodes
        (
            Vec3::new(-9.0, 0.0, -2.0),
            ResourceKind::Secondary,
            "vk_stone",
        ),
        (
            Vec3::new(9.0, 0.0, -6.0),
            ResourceKind::Secondary,
            "vk_stone",
        ),
        (
            Vec3::new(-3.0, 0.0, 9.0),
            ResourceKind::Secondary,
            "vk_stone",
        ),
        // Tertiary (iron) nodes
        (
            Vec3::new(5.0, 0.0, -9.0),
            ResourceKind::Tertiary,
            "vk_iron_ore",
        ),
        (
            Vec3::new(-8.0, 0.0, 5.0),
            ResourceKind::Tertiary,
            "vk_iron_ore",
        ),
        (
            Vec3::new(0.0, 0.0, 6.0),
            ResourceKind::Tertiary,
            "vk_iron_ore",
        ),
    ];
    for (pos, kind, material) in node_positions {
        let y = super::ground_y_at(world, *pos).unwrap_or(0.5);
        world.spawn((
            EntityName(format!("{kind:?} Node")),
            Transform::from_translation(Vec3::new(pos.x, y, pos.z)),
            ResourceNode {
                kind: *kind,
                remaining: 250,
            },
            MeshRenderer::new("cube").with_material(*material),
        ));
    }

    // ── RTS camera controller entity ──────────────────────────────────────────
    world.spawn((
        EntityName("RTS Camera Controller".to_string()),
        RtsCameraController {
            pivot: Vec3::new(0.0, 0.0, 0.0),
            altitude: 80.0,
            zoom_min: 20.0,
            zoom_max: 140.0,
            ..RtsCameraController::default()
        },
    ));
}

// ── System ────────────────────────────────────────────────────────────────────

/// Per-frame economy system. Workers auto-pick a nearby resource node, walk
/// toward it, and deposit gathered units into the faction wallet.
pub fn worker_gather_loop_system(world: &mut World) {
    if !super::is_running(world) {
        return;
    }
    let dt = super::dt(world);

    // Snapshot all workers: (entity, pos, faction, gather_radius, rate, current_target)
    let worker_data: Vec<(Entity, Vec3, u16, f32, f32, Option<Entity>)> = {
        let mut q = QueryState::<(Entity, &Transform, &Worker)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, w)| {
                (
                    e,
                    t.translation,
                    w.faction,
                    w.gather_radius,
                    w.rate_per_second,
                    w.target,
                )
            })
            .collect()
    };

    // Snapshot all nodes: (entity, pos, kind, remaining)
    let node_data: Vec<(Entity, Vec3, ResourceKind, u32)> = {
        let mut q = QueryState::<(Entity, &Transform, &ResourceNode)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, n)| (e, t.translation, n.kind, n.remaining))
            .collect()
    };

    for (worker_entity, worker_pos, faction, gather_radius, rate, current_target) in worker_data {
        // Validate or pick a new target node.
        let target_node = current_target
            .and_then(|node_e| {
                node_data
                    .iter()
                    .find(|(e, _, _, rem)| *e == node_e && *rem > 0)
                    .map(|(e, pos, kind, rem)| (*e, *pos, *kind, *rem))
            })
            .or_else(|| {
                // Pick nearest node with remaining > 0.
                node_data
                    .iter()
                    .filter(|(_, _, _, rem)| *rem > 0)
                    .min_by(|(_, a, _, _), (_, b, _, _)| {
                        let da = worker_pos.distance(*a);
                        let db = worker_pos.distance(*b);
                        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                    })
                    .map(|(e, pos, kind, rem)| (*e, *pos, *kind, *rem))
            });

        let Some((node_entity, node_pos, node_kind, node_remaining)) = target_node else {
            // No nodes left — clear target.
            if let Some(worker) = world.get_mut::<Worker>(worker_entity) {
                worker.target = None;
            }
            continue;
        };

        // Update stored target.
        if let Some(worker) = world.get_mut::<Worker>(worker_entity) {
            worker.target = Some(node_entity);
        }

        let dist = worker_pos.distance(node_pos);
        if dist > gather_radius {
            // Move toward the node.
            let speed = 3.5_f32;
            let step = (speed * dt).min(dist - gather_radius * 0.85);
            let dir = (node_pos - worker_pos).normalize_or_zero();
            if let Some(t) = world.get_mut::<Transform>(worker_entity) {
                t.translation += dir * step;
            }
            // Reset progress while travelling.
            if let Some(worker) = world.get_mut::<Worker>(worker_entity) {
                worker.progress = 0.0;
            }
            continue;
        }

        // Within gather radius — accumulate progress.
        let harvested = {
            let Some(worker) = world.get_mut::<Worker>(worker_entity) else {
                continue;
            };
            worker.progress += rate * dt;
            let whole = worker.progress.floor() as u32;
            if whole > 0 {
                worker.progress -= whole as f32;
            }
            whole.min(node_remaining)
        };

        if harvested == 0 {
            continue;
        }

        // Drain the node.
        if let Some(node) = world.get_mut::<ResourceNode>(node_entity) {
            node.remaining = node.remaining.saturating_sub(harvested);
        }

        // Deposit into the faction wallet.
        add_resource(world, faction, node_kind, harvested);
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Find the wallet entity for `faction` and add `amount` of `kind`.
fn add_resource(world: &mut World, faction: u16, kind: ResourceKind, amount: u32) {
    let wallet_entity = {
        let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(_, f, _)| f.0 == faction)
            .map(|(e, _, _)| e)
    };
    let Some(we) = wallet_entity else { return };
    if let Some(wallet) = world.get_mut::<ResourceWallet>(we) {
        wallet.add(kind, amount);
    }
}

/// Build the `FactionTable` resource for all kingdoms.
///
/// Factions: 0=neutral, 1=player, 2..=(1+rival_kingdoms)=rivals.
/// Every distinct faction pair is set to `Stance::Hostile` (free-for-all).
pub fn build_faction_table(rival_kingdoms: u32) -> FactionTable {
    let rival_count = rival_kingdoms.max(1) as u16;
    let total_factions = (2 + rival_count) as u16; // 0=neutral, 1=player, 2..=1+N
    let mut table = FactionTable::new(total_factions);
    table.local_player = Some(Faction(PLAYER_FACTION));
    // Set every distinct faction pair to Hostile.
    let factions: Vec<u16> = (1..=(1 + rival_count)).collect();
    for i in 0..factions.len() {
        for j in (i + 1)..factions.len() {
            table.set(Faction(factions[i]), Faction(factions[j]), Stance::Hostile);
        }
    }
    table
}

/// Build the `WalkGrid` resource sized to cover the RTS map.
///
/// The grid is 64×64 cells at 1m/cell, centred on the origin so that
/// negative-X/Z positions (all bases are now within ±32m) are covered.
/// Without a negative origin, `world_to_cell` returns `None` for x<0 or
/// z<0 and A* silently fails → soldiers never move.
pub fn build_walk_grid() -> WalkGrid {
    let mut grid = WalkGrid::flat(GRID_W, GRID_H, 1.0);
    // Shift origin to (-32, -32) so the grid covers [-32, +32) in XZ.
    grid.origin = glam::Vec2::new(-(GRID_W as f32 / 2.0), -(GRID_H as f32 / 2.0));
    grid
}
