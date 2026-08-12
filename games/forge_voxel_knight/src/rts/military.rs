//! RTS military layer — second increment.
//!
//! Adds `Soldier` units, recruit (player T-key) and auto-produce (rival) systems,
//! and a per-frame Y-snap system that keeps soldiers on the terrain surface.
//!
//! Fifth increment: buildings (Barracks, House), supply/population cap,
//! barracks auto-produce system, player build-placement system.

use forge_character::build_character;
use forge_ecs::{Component, Entity, QueryState, World};
use forge_gameplay::{
    Attack, CommandQueue, Faction, Health, ResourceKind, ResourceWallet, Selectable,
};
use forge_math::Transform;
use forge_navigation::NavAgent;
use forge_renderer::MeshRenderer;
use forge_scene::EntityName;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use super::{PLAYER_FACTION, RIVAL_FACTION, TownCenter, Worker};

// ── Soldier cost ──────────────────────────────────────────────────────────────
pub const SOLDIER_COST_PRIMARY: u32 = 10;
/// Knight requires Secondary (stone) and Tertiary (iron).
pub const KNIGHT_COST_SECONDARY: u32 = 20;
pub const KNIGHT_COST_TERTIARY: u32 = 10;
/// Archer requires Primary (wood) + Tertiary (iron for arrow tips).
#[allow(dead_code)]
pub const ARCHER_COST_PRIMARY: u32 = 12;
#[allow(dead_code)]
pub const ARCHER_COST_TERTIARY: u32 = 5;
/// Cavalry requires Secondary (stone) and Tertiary (iron).
#[allow(dead_code)]
pub const CAVALRY_COST_SECONDARY: u32 = 15;
#[allow(dead_code)]
pub const CAVALRY_COST_TERTIARY: u32 = 15;

// ── Building costs ────────────────────────────────────────────────────────────
pub const HOUSE_COST_PRIMARY: u32 = 15;
pub const BARRACKS_COST_PRIMARY: u32 = 25;
pub const BARRACKS_COST_SECONDARY: u32 = 10;

// ── Supply / population cap ───────────────────────────────────────────────────
pub const BASE_SUPPLY: u32 = 8;
pub const SUPPLY_PER_HOUSE: u32 = 6;

// ── Rival auto-produce interval (seconds) ────────────────────────────────────
// Reduced to 2s so rivals produce enough soldiers to launch a wave within
// the first 10 simulation seconds (600 frames at 1/60s fixed step).
const RIVAL_PRODUCE_INTERVAL: f32 = 2.0;

// ── Barracks auto-produce interval (seconds) ─────────────────────────────────
const BARRACKS_PRODUCE_INTERVAL: f32 = 10.0;

// ── Components ────────────────────────────────────────────────────────────────

/// Tier of a military unit. Defaults to `Basic` for back-compat with existing
/// `Soldier { faction }` construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum UnitTier {
    #[default]
    Basic,
    Knight,
    /// Long-range unit: light armour, bow + quiver, no shield or crest.
    /// Stats: speed 4, HP 45, Attack range 8.0 (ranged — no projectiles; range
    /// check in rts_combat_system is the "projectile").
    Archer,
    /// Fast heavy cavalry: larger legionary with sideways plume, higher HP.
    /// Stats: speed 6, HP 150, Attack range 1.0, damage 22.
    Cavalry,
}

/// Marker for an RTS military unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Soldier {
    pub faction: u16,
    #[serde(default)]
    pub tier: UnitTier,
}

impl Component for Soldier {}

/// Per-faction rival production timers.
/// Keys are faction IDs (u16); values are accumulated elapsed seconds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RivalProduceTimer {
    pub timers: std::collections::HashMap<u16, f32>,
}

impl Default for RivalProduceTimer {
    fn default() -> Self {
        Self {
            timers: std::collections::HashMap::new(),
        }
    }
}

/// Category of a constructable RTS building.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingKind {
    /// Base town-center (spawned by economy setup, not via player placement).
    TownCenter,
    /// Military production building — auto-produces a Basic soldier every ~10s.
    Barracks,
    /// Housing — raises the faction's supply cap by `SUPPLY_PER_HOUSE`.
    House,
}

/// A constructable RTS building owned by a faction.
///
/// Attached to TownCenter entities (kind = TownCenter) and new player/rival
/// buildings (Barracks, House).  Does NOT replace `TownCenter` or `BaseBuilding`
/// markers — those are kept for win/lose logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Building {
    pub faction: u16,
    pub kind: BuildingKind,
}

impl Component for Building {}

/// Per-barracks auto-produce timer resource.
/// Keys are entity indices; values are accumulated seconds since last produce.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BarracksProduceTimer {
    pub timers: std::collections::HashMap<u32, f32>,
}

/// Active build-mode for the player: `Some(kind)` means the player has armed
/// the B/H build hotkey and is about to place a building with LMB.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BuildMode {
    pub kind: Option<BuildingKind>,
}

/// Tracks which rival factions have already received their free starter buildings.
#[derive(Debug, Clone, Default)]
pub struct RivalBuildOnce(pub std::collections::HashSet<u16>);

/// Purely visual child cube attached to an RTS unit or building.
///
/// IMPORTANT: `UnitPart` entities carry ONLY `EntityName + Transform +
/// MeshRenderer + UnitPart`. They must NOT have `Faction / Health / Soldier /
/// Worker / RtsUnit / Selectable` — those would corrupt selection, combat
/// targeting, and snapshot counts.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct UnitPart {
    /// Owner entity whose `Transform` this part follows.
    pub owner: Entity,
    /// Rest offset relative to the owner's translation (in world Y-up space).
    pub base_offset: Vec3,
    /// Scale for this cube piece.
    pub local_scale: Vec3,
}

impl Component for UnitPart {}

// ── Spawn ─────────────────────────────────────────────────────────────────────

/// Spawn a Basic soldier at `pos` for `faction`.
///
/// Stats: speed 4, health 60, attack range 1.5, damage 10, cooldown 1.0.
pub fn spawn_soldier(world: &mut World, faction: u16, pos: Vec3) -> Entity {
    let y = super::super::ground_y_at(world, pos).unwrap_or(pos.y);
    let spawn_pos = Vec3::new(pos.x, y, pos.z);

    // Visuals come entirely from the forge-character Roman body (below); the
    // owner entity carries no root mesh of its own.
    let entity = world.spawn((
        EntityName(format!(
            "{} Soldier",
            if faction == PLAYER_FACTION {
                "Player"
            } else {
                "Rival"
            }
        )),
        Transform::from_translation(spawn_pos),
        Faction(faction),
        forge_gameplay::controllers::rts::RtsUnit {
            faction: faction as u32,
            move_speed: 4.0,
            selection_radius: 0.6,
        },
        Selectable { radius: 0.6 },
        NavAgent::new(4.0, 0.4),
        CommandQueue::default(),
        Health::new(60.0),
        Attack::new(1.5, 10.0, 1.0),
        Soldier {
            faction,
            tier: UnitTier::Basic,
        },
    ));
    // Spawn Roman legionary character parts via forge-character.
    let def = super::roman::def_for(UnitTier::Basic, faction);
    build_character(world, &def, Transform::from_translation(spawn_pos), entity);
    entity
}

/// Spawn a Knight (tier-2 soldier) at `pos` for `faction`.
///
/// Stats: speed 3.5, health 120, attack range 1.7, damage 20, cooldown 1.0.
/// Uses a metallic "vk_sword" material for player; "vk_iron_ore" for rivals.
pub fn spawn_knight(world: &mut World, faction: u16, pos: Vec3) -> Entity {
    let y = super::super::ground_y_at(world, pos).unwrap_or(pos.y);
    let spawn_pos = Vec3::new(pos.x, y, pos.z);

    let entity = world.spawn((
        EntityName(format!(
            "{} Knight",
            if faction == PLAYER_FACTION {
                "Player"
            } else {
                "Rival"
            }
        )),
        Transform::from_translation(spawn_pos),
        Faction(faction),
        forge_gameplay::controllers::rts::RtsUnit {
            faction: faction as u32,
            move_speed: 3.5,
            selection_radius: 0.7,
        },
        Selectable { radius: 0.7 },
        NavAgent::new(3.5, 0.4),
        CommandQueue::default(),
        Health::new(120.0),
        Attack::new(1.7, 20.0, 1.0),
        Soldier {
            faction,
            tier: UnitTier::Knight,
        },
    ));
    // Spawn Roman knight character parts via forge-character.
    let def = super::roman::def_for(UnitTier::Knight, faction);
    build_character(world, &def, Transform::from_translation(spawn_pos), entity);
    entity
}

/// Spawn an Archer (tier-2 ranged unit) at `pos` for `faction`.
///
/// Stats: speed 4, health 45, attack range 8.0 (ranged — long Attack.range),
/// damage 6, cooldown 1.2.
/// No projectiles — ranged = long Attack.range checked by rts_combat_system.
pub fn spawn_archer(world: &mut World, faction: u16, pos: Vec3) -> Entity {
    let y = super::super::ground_y_at(world, pos).unwrap_or(pos.y);
    let spawn_pos = Vec3::new(pos.x, y, pos.z);

    let entity = world.spawn((
        EntityName(format!(
            "{} Archer",
            if faction == PLAYER_FACTION {
                "Player"
            } else {
                "Rival"
            }
        )),
        Transform::from_translation(spawn_pos),
        Faction(faction),
        forge_gameplay::controllers::rts::RtsUnit {
            faction: faction as u32,
            move_speed: 4.0,
            selection_radius: 0.6,
        },
        Selectable { radius: 0.6 },
        NavAgent::new(4.0, 0.4),
        CommandQueue::default(),
        Health::new(45.0),
        Attack::new(8.0, 6.0, 1.2),
        Soldier {
            faction,
            tier: UnitTier::Archer,
        },
    ));

    let def = super::roman::def_for(UnitTier::Archer, faction);
    build_character(world, &def, Transform::from_translation(spawn_pos), entity);
    entity
}

/// Spawn a Cavalry unit (fast heavy) at `pos` for `faction`.
///
/// Stats: speed 6, health 150, attack range 1.0, damage 22, cooldown 1.0.
pub fn spawn_cavalry(world: &mut World, faction: u16, pos: Vec3) -> Entity {
    let y = super::super::ground_y_at(world, pos).unwrap_or(pos.y);
    let spawn_pos = Vec3::new(pos.x, y, pos.z);

    let entity = world.spawn((
        EntityName(format!(
            "{} Cavalry",
            if faction == PLAYER_FACTION {
                "Player"
            } else {
                "Rival"
            }
        )),
        Transform::from_translation(spawn_pos),
        Faction(faction),
        forge_gameplay::controllers::rts::RtsUnit {
            faction: faction as u32,
            move_speed: 6.0,
            selection_radius: 0.8,
        },
        Selectable { radius: 0.8 },
        NavAgent::new(6.0, 0.4),
        CommandQueue::default(),
        Health::new(150.0),
        Attack::new(1.0, 22.0, 1.0),
        Soldier {
            faction,
            tier: UnitTier::Cavalry,
        },
    ));

    let def = super::roman::def_for(UnitTier::Cavalry, faction);
    build_character(world, &def, Transform::from_translation(spawn_pos), entity);
    entity
}

/// Cost (Primary/wood) to recruit a worker via the buy menu.
pub const WORKER_COST_PRIMARY: u32 = 5;

/// Spawn a Worker unit at `pos` for `faction`.
pub fn spawn_worker(world: &mut World, faction: u16, pos: Vec3) -> Entity {
    let y = super::super::ground_y_at(world, pos).unwrap_or(pos.y);
    let spawn_pos = Vec3::new(pos.x, y, pos.z);
    let entity = world.spawn((
        EntityName(format!(
            "{} Worker",
            if faction == PLAYER_FACTION {
                "Player"
            } else {
                "Rival"
            }
        )),
        Transform::from_translation(spawn_pos),
        Worker {
            faction,
            rate_per_second: 2.0,
            gather_radius: 2.0,
            progress: 0.0,
            target: None,
        },
    ));
    // Detailed forge-character laborer body (replaces the old plain cube).
    let def = super::roman::worker_def(faction);
    build_character(world, &def, Transform::from_translation(spawn_pos), entity);
    entity
}

/// Return the rectangle `(min_x, min_y, max_x, max_y)` for buy-panel button `i`.
///
/// Buttons are stacked in the bottom-left, clear of the map centre and the
/// selection HUD bars that live around y=600-660.
pub fn buy_button_rect(i: usize) -> (f32, f32, f32, f32) {
    let min_x = 24.0_f32;
    let max_x = 240.0_f32;
    let start_y = 470.0_f32;
    let step = 34.0_f32;
    let min_y = start_y + i as f32 * step;
    (min_x, min_y, max_x, min_y + 28.0)
}

/// Returns `true` if the logical mouse position (`mx`, `my`) is inside `rect`,
/// trying ×1, ×2, and ×0.5 scales (Retina / HiDPI logic, same as `menu_hovered`).
pub fn point_in_rect_dpi(mx: f32, my: f32, rect: (f32, f32, f32, f32)) -> bool {
    point_in_rect_at_scale(mx, my, rect)
        || point_in_rect_at_scale(mx * 2.0, my * 2.0, rect)
        || point_in_rect_at_scale(mx * 0.5, my * 0.5, rect)
}

fn point_in_rect_at_scale(x: f32, y: f32, rect: (f32, f32, f32, f32)) -> bool {
    x >= rect.0 && x <= rect.2 && y >= rect.1 && y <= rect.3
}

/// A description of one buy-panel slot: the tier (or Worker) + display label + cost.
#[derive(Debug, Clone, Copy)]
pub struct BuySlot {
    /// `None` = Worker; `Some(tier)` = military unit.
    pub tier: Option<UnitTier>,
    pub label: &'static str,
    pub cost_primary: u32,
    pub cost_secondary: u32,
    pub cost_tertiary: u32,
}

/// Return the ordered list of `BuySlot`s for a given building kind.
pub fn buy_slots_for(kind: BuildingKind) -> &'static [BuySlot] {
    match kind {
        BuildingKind::TownCenter => &[
            BuySlot {
                tier: None,
                label: "Worker",
                cost_primary: WORKER_COST_PRIMARY,
                cost_secondary: 0,
                cost_tertiary: 0,
            },
            BuySlot {
                tier: Some(UnitTier::Basic),
                label: "Legionary",
                cost_primary: SOLDIER_COST_PRIMARY,
                cost_secondary: 0,
                cost_tertiary: 0,
            },
        ],
        BuildingKind::Barracks => &[
            BuySlot {
                tier: Some(UnitTier::Basic),
                label: "Legionary",
                cost_primary: SOLDIER_COST_PRIMARY,
                cost_secondary: 0,
                cost_tertiary: 0,
            },
            BuySlot {
                tier: Some(UnitTier::Archer),
                label: "Archer",
                cost_primary: ARCHER_COST_PRIMARY,
                cost_secondary: 0,
                cost_tertiary: ARCHER_COST_TERTIARY,
            },
            BuySlot {
                tier: Some(UnitTier::Cavalry),
                label: "Cavalry",
                cost_primary: 0,
                cost_secondary: CAVALRY_COST_SECONDARY,
                cost_tertiary: CAVALRY_COST_TERTIARY,
            },
        ],
        BuildingKind::House => &[],
    }
}

/// Attempt to recruit one unit of `tier` (or `None` for Worker) for `faction` near `at_pos`.
///
/// Returns `true` if the recruit succeeded (supply not full + wallet spent).
/// Returns `false` otherwise (nothing is spent or spawned).
pub fn try_recruit(world: &mut World, faction: u16, tier: Option<UnitTier>, at_pos: Vec3) -> bool {
    // Supply cap check.
    if population_of(world, faction) >= supply_cap_of(world, faction) {
        return false;
    }

    // Build cost wallet.
    let cost_wallet = {
        let mut w = ResourceWallet::default();
        match tier {
            None => {
                // Worker
                w.add(ResourceKind::Primary, WORKER_COST_PRIMARY);
            }
            Some(UnitTier::Basic) => {
                w.add(ResourceKind::Primary, SOLDIER_COST_PRIMARY);
            }
            Some(UnitTier::Knight) => {
                w.add(ResourceKind::Secondary, KNIGHT_COST_SECONDARY);
                w.add(ResourceKind::Tertiary, KNIGHT_COST_TERTIARY);
            }
            Some(UnitTier::Archer) => {
                w.add(ResourceKind::Primary, ARCHER_COST_PRIMARY);
                w.add(ResourceKind::Tertiary, ARCHER_COST_TERTIARY);
            }
            Some(UnitTier::Cavalry) => {
                w.add(ResourceKind::Secondary, CAVALRY_COST_SECONDARY);
                w.add(ResourceKind::Tertiary, CAVALRY_COST_TERTIARY);
            }
        }
        w
    };

    if !spend_wallet(world, faction, cost_wallet) {
        return false;
    }

    // Spawn the unit.
    let spawn_pos = Vec3::new(at_pos.x + 2.0, at_pos.y, at_pos.z + 1.0);
    match tier {
        None => {
            spawn_worker(world, faction, spawn_pos);
        }
        Some(UnitTier::Basic) => {
            spawn_soldier(world, faction, spawn_pos);
        }
        Some(UnitTier::Knight) => {
            spawn_knight(world, faction, spawn_pos);
        }
        Some(UnitTier::Archer) => {
            spawn_archer(world, faction, spawn_pos);
        }
        Some(UnitTier::Cavalry) => {
            spawn_cavalry(world, faction, spawn_pos);
        }
    }

    // Bump the training counter for the player.
    if faction == PLAYER_FACTION {
        if let Some(state) = world.resource_mut::<super::super::VoxelKnightState>() {
            state.units_trained += 1;
        }
    }

    // Emit observe event.
    let kind_label = match tier {
        None => "worker",
        Some(UnitTier::Basic) => "soldier",
        Some(UnitTier::Knight) => "knight",
        Some(UnitTier::Archer) => "archer",
        Some(UnitTier::Cavalry) => "cavalry",
    };
    forge_observe::emit(
        world,
        "recruit",
        serde_json::json!({
            "kind": kind_label,
            "faction": faction,
        }),
    );

    true
}

/// Check whether `faction` can afford the cost of `slot`.
fn can_afford_slot(world: &World, faction: u16, slot: &BuySlot) -> bool {
    // Find the wallet entity.
    let mut q = QueryState::<(&Faction, &ResourceWallet)>::new(world);
    let wallet = q
        .collect(world)
        .into_iter()
        .find(|(f, _)| f.0 == faction)
        .map(|(_, w)| *w);
    let Some(wallet) = wallet else { return false };
    wallet.get(ResourceKind::Primary) >= slot.cost_primary
        && wallet.get(ResourceKind::Secondary) >= slot.cost_secondary
        && wallet.get(ResourceKind::Tertiary) >= slot.cost_tertiary
}

/// Building buy-menu system — PRE_UPDATE, registered BEFORE `rts_selection_system`.
///
/// Gates: command view active + exactly 1 building selected + player-faction.
/// Hover-consumes viewport; LMB on affordable slot calls `try_recruit`.
pub fn building_buy_menu_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    // Gate 1: command view must be active.
    let cv_active = world
        .resource::<super::camera::CommandViewState>()
        .map(|s| s.active)
        .unwrap_or(false);
    if !cv_active {
        return;
    }

    // Gate 2: exactly 1 entity selected.
    let sel: Vec<forge_ecs::Entity> = world
        .resource::<forge_gameplay::selection::SelectionSet>()
        .map(|s| s.entities().to_vec())
        .unwrap_or_default();
    if sel.len() != 1 {
        return;
    }
    let selected_entity = sel[0];

    // Gate 3: must be a Building owned by the player.
    let building = match world.get::<Building>(selected_entity) {
        Some(b) if b.faction == PLAYER_FACTION => *b,
        _ => return,
    };

    let slots = buy_slots_for(building.kind);
    if slots.is_empty() {
        return;
    }

    // Read building position for unit spawn location.
    let building_pos = world
        .get::<forge_math::Transform>(selected_entity)
        .map(|t| t.translation)
        .unwrap_or(Vec3::ZERO);

    // Read mouse state.
    let (mx, my, lmb, viewport_consumed) = {
        let Some(input) = world.resource::<forge_input::InputState>() else {
            return;
        };
        let (mx_raw, my_raw) = input.mouse_position();
        (
            mx_raw as f32,
            my_raw as f32,
            input.mouse_just_pressed(forge_input::MouseButton::Left) && !input.viewport_consumed(),
            input.viewport_consumed(),
        )
    };

    if viewport_consumed {
        return;
    }

    // Hover-consume: if cursor is inside ANY button, consume viewport.
    let mut hovered_idx: Option<usize> = None;
    for i in 0..slots.len() {
        let rect = buy_button_rect(i);
        if point_in_rect_dpi(mx, my, rect) {
            hovered_idx = Some(i);
            break;
        }
    }

    if hovered_idx.is_some() {
        if let Some(input) = world.resource_mut::<forge_input::InputState>() {
            input.consume_viewport();
        }

        if lmb {
            if let Some(idx) = hovered_idx {
                let slot = slots[idx];
                // Check affordability before purchasing.
                let affordable = can_afford_slot(world, PLAYER_FACTION, &slot);
                if affordable {
                    try_recruit(world, PLAYER_FACTION, slot.tier, building_pos);
                }
            }
        }
    }
}

// ── Visual helpers ────────────────────────────────────────────────────────────

/// Spawn visual `UnitPart` child cubes for an RTS unit (legacy path).
///
/// Units now use `build_character` (forge-character) for Roman visuals.
/// This function is kept for backwards-compatibility and potential future use.
///
/// Layout (in local Y-up space relative to owner translation):
///   - Body cube  (the owner entity itself serves as body; we add only extra parts)
///   - Head cube  at +0.85 Y
///   - Knights:   sword cube at (+0.5, 0.6, 0.0) and shield cube at (-0.4, 0.6, 0.0)
///
/// For town centers (no `Soldier` component, `is_town_center` = true):
///   - No extra cubes spawned here; the TownCenter body cube is scaled up by
///     the caller; we add a flag/banner cube above.
#[allow(dead_code)]
pub fn spawn_unit_visual(world: &mut World, owner: Entity, faction: u16, tier: UnitTier) {
    let head_material = if faction == super::PLAYER_FACTION {
        "vk_skin"
    } else {
        "vk_skin"
    };
    let body_material = if faction == super::PLAYER_FACTION {
        "vk_player"
    } else {
        let rival_materials = ["vk_enemy", "vk_stone", "vk_ally"];
        let idx = (faction as usize).saturating_sub(super::RIVAL_FACTION as usize)
            % rival_materials.len();
        rival_materials[idx]
    };

    // Head cube: sits 0.85 m above owner origin.
    world.spawn((
        EntityName(format!("UnitHead F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material(head_material),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 0.85, 0.0),
            local_scale: Vec3::splat(0.32),
        },
    ));

    match tier {
        UnitTier::Knight => {
            // Sword cube (right side).
            let sword_mat = if faction == super::PLAYER_FACTION {
                "vk_sword"
            } else {
                "vk_iron_ore"
            };
            world.spawn((
                EntityName(format!("UnitSword F{faction}")),
                Transform::default(),
                MeshRenderer::new("cube").with_material(sword_mat),
                UnitPart {
                    owner,
                    base_offset: Vec3::new(0.5, 0.65, 0.0),
                    local_scale: Vec3::new(0.12, 0.55, 0.12),
                },
            ));
            // Shield cube (left side).
            world.spawn((
                EntityName(format!("UnitShield F{faction}")),
                Transform::default(),
                MeshRenderer::new("cube").with_material("vk_shield"),
                UnitPart {
                    owner,
                    base_offset: Vec3::new(-0.45, 0.55, 0.0),
                    local_scale: Vec3::new(0.14, 0.38, 0.10),
                },
            ));
        }
        UnitTier::Archer => {
            // Bow visual (wood stick at l_hand offset)
            world.spawn((
                EntityName(format!("UnitBow F{faction}")),
                Transform::default(),
                MeshRenderer::new("cube").with_material("vk_wood"),
                UnitPart {
                    owner,
                    base_offset: Vec3::new(-0.3, 0.65, 0.1),
                    local_scale: Vec3::new(0.06, 0.65, 0.06),
                },
            ));
        }
        UnitTier::Cavalry => {
            // Lance/sword
            world.spawn((
                EntityName(format!("UnitLance F{faction}")),
                Transform::default(),
                MeshRenderer::new("cube").with_material("vk_gladius"),
                UnitPart {
                    owner,
                    base_offset: Vec3::new(0.5, 0.70, 0.0),
                    local_scale: Vec3::new(0.08, 0.80, 0.08),
                },
            ));
        }
        UnitTier::Basic => {
            // Basic soldiers get a small spear visual.
            world.spawn((
                EntityName(format!("UnitSpear F{faction}")),
                Transform::default(),
                MeshRenderer::new("cube").with_material(body_material),
                UnitPart {
                    owner,
                    base_offset: Vec3::new(0.4, 0.55, 0.0),
                    local_scale: Vec3::new(0.10, 0.50, 0.10),
                },
            ));
        }
    }
}

/// Spawn visual `UnitPart` child cubes for a town center building.
///
/// The owner entity already has a body cube (we keep it at scale 1×1×1 or
/// the caller can increase it). We add:
///   - A roof block     at +1.2 Y  (wider, flat slab)
///   - A faction banner at +1.8 Y  (narrow, tall cube)
#[allow(dead_code)]
pub fn spawn_town_center_visual(world: &mut World, owner: Entity, faction: u16) {
    let banner_mat = if faction == super::PLAYER_FACTION {
        "vk_player"
    } else {
        let rival_materials = ["vk_enemy", "vk_stone", "vk_ally"];
        let idx = (faction as usize).saturating_sub(super::RIVAL_FACTION as usize)
            % rival_materials.len();
        rival_materials[idx]
    };

    // Roof slab.
    world.spawn((
        EntityName(format!("TCRoof F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material("vk_stone"),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 1.2, 0.0),
            local_scale: Vec3::new(1.6, 0.22, 1.6),
        },
    ));

    // Faction-colored banner/flag on top.
    world.spawn((
        EntityName(format!("TCBanner F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material(banner_mat),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 1.85, 0.0),
            local_scale: Vec3::new(0.18, 0.50, 0.18),
        },
    ));
}

/// Spawn visual parts for a Barracks building.
///
/// Appearance: taller body block + a faction-colored pennant, wooden door frame.
#[allow(dead_code)]
pub fn spawn_barracks_visual(world: &mut World, owner: Entity, faction: u16) {
    let banner_mat = if faction == super::PLAYER_FACTION {
        "vk_player"
    } else {
        let rival_materials = ["vk_enemy", "vk_stone", "vk_ally"];
        let idx = (faction as usize).saturating_sub(super::RIVAL_FACTION as usize)
            % rival_materials.len();
        rival_materials[idx]
    };
    // Roof slab.
    world.spawn((
        EntityName(format!("BarracksRoof F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material("vk_stone"),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 1.4, 0.0),
            local_scale: Vec3::new(1.8, 0.20, 1.8),
        },
    ));
    // Door frame.
    world.spawn((
        EntityName(format!("BarracksDoor F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material("vk_wood"),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 0.55, 0.9),
            local_scale: Vec3::new(0.40, 1.10, 0.12),
        },
    ));
    // Faction pennant.
    world.spawn((
        EntityName(format!("BarracksPennant F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material(banner_mat),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 1.90, 0.0),
            local_scale: Vec3::new(0.22, 0.44, 0.22),
        },
    ));
}

/// Spawn visual parts for a House building.
///
/// Appearance: compact body + angled roof, wooden door.
#[allow(dead_code)]
pub fn spawn_house_visual(world: &mut World, owner: Entity, faction: u16) {
    let roof_mat = if faction == super::PLAYER_FACTION {
        "vk_player"
    } else {
        "vk_stone"
    };
    // Roof.
    world.spawn((
        EntityName(format!("HouseRoof F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material(roof_mat),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 0.95, 0.0),
            local_scale: Vec3::new(1.4, 0.18, 1.4),
        },
    ));
    // Door.
    world.spawn((
        EntityName(format!("HouseDoor F{faction}")),
        Transform::default(),
        MeshRenderer::new("cube").with_material("vk_wood"),
        UnitPart {
            owner,
            base_offset: Vec3::new(0.0, 0.38, 0.72),
            local_scale: Vec3::new(0.32, 0.76, 0.12),
        },
    ));
}

// ── Supply / population helpers ────────────────────────────────────────────────

/// Count the current population for `faction`:
/// Workers + Soldiers (both tiers).
pub fn population_of(world: &World, faction: u16) -> u32 {
    let soldier_count = {
        let mut q = QueryState::<&Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| s.faction == faction)
            .count() as u32
    };
    let worker_count = {
        let mut q = QueryState::<&Worker>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|w| w.faction == faction)
            .count() as u32
    };
    soldier_count + worker_count
}

/// The supply cap for `faction`:
/// `BASE_SUPPLY + (number of House buildings owned by faction) * SUPPLY_PER_HOUSE`.
pub fn supply_cap_of(world: &World, faction: u16) -> u32 {
    let house_count = {
        let mut q = QueryState::<&Building>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|b| b.faction == faction && b.kind == BuildingKind::House)
            .count() as u32
    };
    BASE_SUPPLY + house_count * SUPPLY_PER_HOUSE
}

/// Place a building for `faction` at `pos`.
///
/// Spawns the entity with `Building + TownCenter/BaseBuilding if applicable +
/// Faction + Health + MeshRenderer` and matching visuals.
///
/// Does NOT deduct wallet cost — callers that need cost deduction (player
/// build-placement) do that themselves.
pub fn place_building(world: &mut World, faction: u16, kind: BuildingKind, pos: Vec3) -> Entity {
    let y = super::super::ground_y_at(world, pos).unwrap_or(pos.y);
    let spawn_pos = Vec3::new(pos.x, y, pos.z);

    let mat = if faction == PLAYER_FACTION {
        match kind {
            BuildingKind::TownCenter => "vk_player",
            BuildingKind::Barracks => "vk_stone",
            BuildingKind::House => "vk_wood",
        }
    } else {
        let rival_materials = ["vk_enemy", "vk_stone", "vk_ally"];
        let idx = (faction as usize).saturating_sub(RIVAL_FACTION as usize) % rival_materials.len();
        rival_materials[idx]
    };

    let (hp, name_str) = match kind {
        BuildingKind::TownCenter => (280.0, format!("Town Center F{faction}")),
        BuildingKind::Barracks => (200.0, format!("Barracks F{faction}")),
        BuildingKind::House => (100.0, format!("House F{faction}")),
    };

    let entity = world.spawn((
        EntityName(name_str),
        Transform::from_translation(spawn_pos),
        Building { faction, kind },
        Faction(faction),
        Health::new(hp),
        MeshRenderer::new("cube").with_material(mat),
        Selectable { radius: 1.5 },
    ));

    // Spawn Roman building character parts via forge-character.
    let building_def = super::roman::def_for_building(kind, faction);
    build_character(
        world,
        &building_def,
        Transform::from_translation(spawn_pos),
        entity,
    );

    entity
}

// ── Systems ───────────────────────────────────────────────────────────────────

/// Press T to recruit a Basic soldier near the player Town Center.
/// Costs 10 Primary (wood) resources. Blocked if at supply cap.
///
/// Press G to recruit a Knight near the player Town Center.
/// Costs 20 Secondary (stone) + 10 Tertiary (iron) resources. Blocked if at supply cap.
pub fn recruit_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    let (t_pressed, g_pressed) = world
        .resource::<forge_input::InputState>()
        .map(|i| {
            let consumed = i.viewport_consumed();
            (
                i.key_just_pressed(forge_input::KeyCode::T) && !consumed,
                i.key_just_pressed(forge_input::KeyCode::G) && !consumed,
            )
        })
        .unwrap_or((false, false));

    if t_pressed {
        let tc_pos =
            find_town_center_pos(world, PLAYER_FACTION).unwrap_or(Vec3::new(10.0, 0.0, 10.0));
        try_recruit(world, PLAYER_FACTION, Some(UnitTier::Basic), tc_pos);
    }

    if g_pressed {
        let tc_pos =
            find_town_center_pos(world, PLAYER_FACTION).unwrap_or(Vec3::new(10.0, 0.0, 10.0));
        try_recruit(world, PLAYER_FACTION, Some(UnitTier::Knight), tc_pos);
    }
}

/// All rival factions auto-produce a soldier every ~6 seconds if they can afford one.
/// Timers are tracked per-faction in `RivalProduceTimer`.
pub fn enemy_auto_produce_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }
    let dt = super::super::dt(world);

    // Collect all rival faction IDs: any TownCenter with faction != PLAYER_FACTION.
    let rival_factions: Vec<u16> = {
        let mut q = QueryState::<&TownCenter>::new(world);
        q.collect(world)
            .into_iter()
            .map(|tc| tc.faction)
            .filter(|&f| f != PLAYER_FACTION)
            .collect()
    };

    // Ensure the timer resource exists.
    if world.resource::<RivalProduceTimer>().is_none() {
        world.insert_resource(RivalProduceTimer::default());
    }

    // Determine which factions are ready to produce this frame.
    let ready_factions: Vec<u16> = {
        let timer = world.resource_mut::<RivalProduceTimer>().unwrap();
        rival_factions
            .iter()
            .filter_map(|&faction| {
                let elapsed = timer.timers.entry(faction).or_insert(0.0);
                *elapsed += dt;
                if *elapsed >= RIVAL_PRODUCE_INTERVAL {
                    *elapsed = 0.0;
                    Some(faction)
                } else {
                    None
                }
            })
            .collect()
    };

    for faction in ready_factions {
        // Check supply cap before auto-producing.
        if population_of(world, faction) >= supply_cap_of(world, faction) {
            continue;
        }

        let cost_wallet = {
            let mut w = ResourceWallet::default();
            w.add(ResourceKind::Primary, SOLDIER_COST_PRIMARY);
            w
        };

        if !spend_wallet(world, faction, cost_wallet) {
            continue;
        }

        let tc_pos = find_town_center_pos(world, faction);
        let spawn_pos = tc_pos
            .map(|p| Vec3::new(p.x - 2.0, p.y, p.z - 1.0))
            .unwrap_or(Vec3::new(46.0, 0.0, 46.0));

        spawn_soldier(world, faction, spawn_pos);
        forge_observe::emit(
            world,
            "recruit",
            serde_json::json!({
                "kind": "soldier",
                "faction": faction,
                "auto": true,
            }),
        );
    }
}

/// Each Barracks auto-produces a Basic soldier for its owner faction every
/// ~`BARRACKS_PRODUCE_INTERVAL` seconds — provided the faction is below supply cap
/// and has >= `SOLDIER_COST_PRIMARY` Primary resources.
pub fn barracks_auto_produce_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }
    let dt = super::super::dt(world);

    // Collect all barracks: (entity_index, faction, position).
    let barracks: Vec<(u32, u16, Vec3)> = {
        let mut q = QueryState::<(Entity, &Building, &Transform)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, b, _)| b.kind == BuildingKind::Barracks)
            .map(|(e, b, t)| (e.index(), b.faction, t.translation))
            .collect()
    };

    if barracks.is_empty() {
        return;
    }

    // Ensure the timer resource exists.
    if world.resource::<BarracksProduceTimer>().is_none() {
        world.insert_resource(BarracksProduceTimer::default());
    }

    // Advance timers and collect ready barracks.
    let ready_barracks: Vec<(u16, Vec3)> = {
        let timer = world.resource_mut::<BarracksProduceTimer>().unwrap();
        barracks
            .iter()
            .filter_map(|&(entity_idx, faction, pos)| {
                let elapsed = timer.timers.entry(entity_idx).or_insert(0.0);
                *elapsed += dt;
                if *elapsed >= BARRACKS_PRODUCE_INTERVAL {
                    *elapsed = 0.0;
                    Some((faction, pos))
                } else {
                    None
                }
            })
            .collect()
    };

    for (faction, barracks_pos) in ready_barracks {
        // Supply cap check.
        if population_of(world, faction) >= supply_cap_of(world, faction) {
            continue;
        }
        // Resource check (free for rivals but still fair for player).
        let cost_wallet = {
            let mut w = ResourceWallet::default();
            w.add(ResourceKind::Primary, SOLDIER_COST_PRIMARY);
            w
        };
        if !spend_wallet(world, faction, cost_wallet) {
            continue;
        }
        let spawn_pos = Vec3::new(barracks_pos.x + 2.0, barracks_pos.y, barracks_pos.z + 1.0);
        spawn_soldier(world, faction, spawn_pos);
        if faction == PLAYER_FACTION {
            if let Some(state) = world.resource_mut::<super::super::VoxelKnightState>() {
                state.units_trained += 1;
            }
        }
    }
}

/// Player build-placement system.
///
/// - `B` arms Barracks build mode; `H` arms House build mode.
/// - While armed, LMB places the building (deducts cost from wallet, consumes
///   viewport so `player_command_system` is skipped this frame).
/// - `RMB` or any armed key pressed again cancels.
///
/// Registered in PRE_UPDATE BEFORE `player_command_system`.
pub fn build_placement_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    let (b_pressed, h_pressed, lmb, rmb, mouse_pos, viewport_consumed) = {
        let Some(input) = world.resource::<forge_input::InputState>() else {
            return;
        };
        let consumed = input.viewport_consumed();
        let (mx, my) = input.mouse_position();
        (
            input.key_just_pressed(forge_input::KeyCode::B) && !consumed,
            input.key_just_pressed(forge_input::KeyCode::H) && !consumed,
            input.mouse_just_pressed(forge_input::MouseButton::Left) && !consumed,
            input.mouse_just_pressed(forge_input::MouseButton::Right) && !consumed,
            (mx as f32, my as f32),
            consumed,
        )
    };

    // Arm / disarm.
    if b_pressed {
        let current = world.resource::<BuildMode>().and_then(|bm| bm.kind);
        let new_kind = if current == Some(BuildingKind::Barracks) {
            None
        } else {
            Some(BuildingKind::Barracks)
        };
        if let Some(bm) = world.resource_mut::<BuildMode>() {
            bm.kind = new_kind;
        }
        return;
    }
    if h_pressed {
        let current = world.resource::<BuildMode>().and_then(|bm| bm.kind);
        let new_kind = if current == Some(BuildingKind::House) {
            None
        } else {
            Some(BuildingKind::House)
        };
        if let Some(bm) = world.resource_mut::<BuildMode>() {
            bm.kind = new_kind;
        }
        return;
    }

    let Some(kind) = world.resource::<BuildMode>().and_then(|bm| bm.kind) else {
        return;
    };

    if rmb || viewport_consumed {
        // Cancel build mode.
        if let Some(bm) = world.resource_mut::<BuildMode>() {
            bm.kind = None;
        }
        if rmb {
            if let Some(input) = world.resource_mut::<forge_input::InputState>() {
                input.consume_viewport();
            }
        }
        return;
    }

    if !lmb {
        return;
    }

    // Project click to ground.
    use forge_gameplay::controllers::rts::{RtsCameraController, unproject_to_ground};
    use glam::Vec2;

    let (pivot, altitude, yaw, pitch) = {
        let mut q = QueryState::<&RtsCameraController>::new(world);
        q.collect(world)
            .into_iter()
            .next()
            .map(|c| (c.pivot, c.altitude, c.yaw, c.pitch))
            .unwrap_or((Vec3::ZERO, 40.0, 0.0, -std::f32::consts::FRAC_PI_4))
    };

    let ndc = Vec2::new(mouse_pos.0 / 1280.0 - 0.5, 0.5 - mouse_pos.1 / 720.0);
    let ground_pt =
        unproject_to_ground(pivot, altitude, yaw, pitch, ndc, 60.0_f32.to_radians(), 0.0);

    // Deduct resources.
    let (primary_cost, secondary_cost) = match kind {
        BuildingKind::House => (HOUSE_COST_PRIMARY, 0),
        BuildingKind::Barracks => (BARRACKS_COST_PRIMARY, BARRACKS_COST_SECONDARY),
        BuildingKind::TownCenter => (0, 0),
    };
    let mut cost = ResourceWallet::default();
    if primary_cost > 0 {
        cost.add(ResourceKind::Primary, primary_cost);
    }
    if secondary_cost > 0 {
        cost.add(ResourceKind::Secondary, secondary_cost);
    }

    if !spend_wallet(world, PLAYER_FACTION, cost) {
        // Not enough resources — cancel.
        if let Some(bm) = world.resource_mut::<BuildMode>() {
            bm.kind = None;
        }
        if let Some(input) = world.resource_mut::<forge_input::InputState>() {
            input.consume_viewport();
        }
        return;
    }

    place_building(world, PLAYER_FACTION, kind, ground_pt);

    // Disarm after placement.
    if let Some(bm) = world.resource_mut::<BuildMode>() {
        bm.kind = None;
    }
    if let Some(input) = world.resource_mut::<forge_input::InputState>() {
        input.consume_viewport();
    }
}

/// Rival economy system: if a rival faction is at supply cap and can afford a
/// House, build one automatically.  Runs every frame while the match is Running.
/// This ensures rivals are never permanently stalled at their population ceiling.
pub fn rival_econ_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    // Collect rival factions with a TownCenter.
    let rival_factions: Vec<(u16, Vec3)> = {
        let mut q = QueryState::<(&super::TownCenter, &Transform)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(tc, _)| tc.faction != super::PLAYER_FACTION)
            .map(|(tc, t)| (tc.faction, t.translation))
            .collect()
    };

    for (faction, tc_pos) in rival_factions {
        // Only build if supply-capped and can afford a House.
        let pop = population_of(world, faction);
        let cap = supply_cap_of(world, faction);
        if pop < cap {
            continue;
        }

        // Check wallet affordability.
        let cost_wallet = {
            let mut w = forge_gameplay::ResourceWallet::default();
            w.add(forge_gameplay::ResourceKind::Primary, HOUSE_COST_PRIMARY);
            w
        };
        if !spend_wallet(world, faction, cost_wallet) {
            continue;
        }

        // Place a House offset from TC, staggered by how many houses exist.
        let house_count = {
            let mut q = QueryState::<&Building>::new(world);
            q.collect(world)
                .into_iter()
                .filter(|b| b.faction == faction && b.kind == BuildingKind::House)
                .count() as f32
        };
        let offset_x = 4.0 + house_count * 2.0;
        let house_pos = Vec3::new(tc_pos.x + offset_x, tc_pos.y, tc_pos.z);
        place_building(world, faction, BuildingKind::House, house_pos);
    }
}

/// On the first Running frame for each rival faction (that doesn't already
/// have Barracks + House), spawn one House and one Barracks near their TC.
/// Buildings are free (no wallet cost).
pub fn rival_build_once_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    // Collect rival factions with TownCenters.
    let rival_factions: Vec<(u16, Vec3)> = {
        let mut q = QueryState::<(&TownCenter, &Transform)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(tc, _)| tc.faction != PLAYER_FACTION)
            .map(|(tc, t)| (tc.faction, t.translation))
            .collect()
    };

    // Ensure the resource exists.
    if world.resource::<RivalBuildOnce>().is_none() {
        world.insert_resource(RivalBuildOnce::default());
    }

    let already_built: Vec<u16> = world
        .resource::<RivalBuildOnce>()
        .map(|r| r.0.iter().copied().collect())
        .unwrap_or_default();

    let to_build: Vec<(u16, Vec3)> = rival_factions
        .into_iter()
        .filter(|(f, _)| !already_built.contains(f))
        .collect();

    for (faction, tc_pos) in to_build {
        // Spawn a House and a Barracks near the TC (free, no wallet).
        let house_pos = Vec3::new(tc_pos.x + 3.5, tc_pos.y, tc_pos.z);
        let barracks_pos = Vec3::new(tc_pos.x - 3.5, tc_pos.y, tc_pos.z);
        place_building(world, faction, BuildingKind::House, house_pos);
        place_building(world, faction, BuildingKind::Barracks, barracks_pos);

        // Mark faction as built.
        if let Some(r) = world.resource_mut::<RivalBuildOnce>() {
            r.0.insert(faction);
        }
    }
}

/// Zero out the Y coordinate of each soldier's Transform before the
/// pathfind system runs so that the 3D direction vector to flat-grid
/// waypoints (which have Y=0) is purely horizontal. This lets units
/// travel at their full stated speed. `unit_ground_snap_system`
/// (registered in UPDATE after pathfinding) restores terrain Y each
/// frame for visuals / collision.
pub fn unit_y_zero_system(world: &mut World) {
    let entities: Vec<Entity> = {
        let mut q = QueryState::<(Entity, &Soldier)>::new(world);
        q.collect(world).into_iter().map(|(e, _)| e).collect()
    };
    for entity in entities {
        if let Some(t) = world.get_mut::<Transform>(entity) {
            t.translation.y = 0.0;
        }
    }
}

/// Snap each soldier and worker to the terrain Y each frame so units sit
/// on the surface after pathfinding.
pub fn unit_ground_snap_system(world: &mut World) {
    // Collect soldier entities + positions.
    let soldier_entities: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &Transform, &Soldier)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, _)| (e, t.translation))
            .collect()
    };

    for (entity, pos) in soldier_entities {
        if let Some(ground_y) = super::super::ground_y_at(world, pos) {
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.translation.y = ground_y;
            }
        }
    }

    // Also snap workers.
    let worker_entities: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &Transform, &Worker)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, _)| (e, t.translation))
            .collect()
    };

    for (entity, pos) in worker_entities {
        if let Some(ground_y) = super::super::ground_y_at(world, pos) {
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.translation.y = ground_y;
            }
        }
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Find the world position of the first TownCenter for `faction`.
fn find_town_center_pos(world: &World, faction: u16) -> Option<Vec3> {
    let mut q = QueryState::<(&TownCenter, &Transform)>::new(world);
    q.collect(world)
        .into_iter()
        .find(|(tc, _)| tc.faction == faction)
        .map(|(_, t)| t.translation)
}

/// Animate `UnitPart` child cubes each frame.
///
/// Positions each part at `owner.translation + base_offset`. When the owner is
/// moving (detected via `NavAgent.is_idle == false` or by a stored-position
/// delta), applies a small sine bob to simulate marching. Knights also get a
/// gentle weapon sway.
///
/// Must run AFTER `unit_ground_snap_system` so parts land at the visually
/// correct snapped-Y each frame.
pub fn unit_visual_anim_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }
    let elapsed = world
        .resource::<forge_core::Time>()
        .map(|t| t.elapsed_seconds() as f32)
        .unwrap_or(0.0);

    // Collect all UnitParts along with their owner's current transform and
    // whether the owner is moving (NavAgent not idle).
    let parts: Vec<(Entity, UnitPart)> = {
        let mut q = QueryState::<(Entity, &UnitPart)>::new(world);
        q.collect(world).into_iter().map(|(e, p)| (e, *p)).collect()
    };

    for (part_entity, part) in parts {
        if !world.is_alive(part.owner) {
            continue; // cleanup_orphan_parts_system will handle these
        }
        let owner_transform = match world.get::<Transform>(part.owner).copied() {
            Some(t) => t,
            None => continue,
        };

        // Detect movement: NavAgent not-idle means the owner is walking.
        let is_moving = world
            .get::<NavAgent>(part.owner)
            .map(|na| !na.is_idle())
            .unwrap_or(false);

        // March bob: small vertical sine, phased per-entity so units don't all
        // bob in sync. Use entity index as phase offset.
        let phase_offset = (part.owner.index() as f32) * 0.42;
        let bob_y = if is_moving {
            (elapsed * 8.0 + phase_offset).sin() * 0.05
        } else {
            0.0
        };

        // Small facing-forward rotation bob for weapons when moving.
        let weapon_sway = if is_moving {
            Quat::from_rotation_z((elapsed * 8.0 + phase_offset).sin() * 0.12)
        } else {
            Quat::IDENTITY
        };

        // Rotate the local offset into world space so parts orbit and face with
        // the owner. Without this, all offsets are world-axis-aligned, meaning
        // weapons and heads don't follow the unit's facing direction.
        let local_offset = Vec3::new(
            part.base_offset.x,
            part.base_offset.y + bob_y,
            part.base_offset.z,
        );
        let world_pos = owner_transform.translation + owner_transform.rotation * local_offset;

        if let Some(t) = world.get_mut::<Transform>(part_entity) {
            t.translation = world_pos;
            t.scale = part.local_scale;
            t.rotation = owner_transform.rotation * weapon_sway;
        }
    }
}

/// Despawn `UnitPart` and `CharacterPart` entities whose owner entity no longer exists.
///
/// Always runs (not gated on `is_running`) so orphans are cleaned up even when
/// paused, after save-load, or after `despawn_rts_entities`.
pub fn cleanup_orphan_parts_system(world: &mut World) {
    // Collect dead UnitPart owners.
    let unit_orphans: Vec<Entity> = {
        let mut q = QueryState::<(Entity, &UnitPart)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, part)| !world.is_alive(part.owner))
            .map(|(e, _)| e)
            .collect()
    };
    for entity in unit_orphans {
        world.despawn(entity);
    }

    // Collect dead CharacterPart owners.
    let char_orphans: Vec<Entity> = {
        let mut q = QueryState::<(Entity, &forge_character::CharacterPart)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, part)| !world.is_alive(part.owner))
            .map(|(e, _)| e)
            .collect()
    };
    for entity in char_orphans {
        world.despawn(entity);
    }
}

/// Spend `cost` from `faction`'s wallet. Returns `false` if insufficient funds.
fn spend_wallet(world: &mut World, faction: u16, cost: ResourceWallet) -> bool {
    if cost.0 == [0, 0, 0] {
        return true;
    }
    // Find the wallet entity.
    let wallet_entity = {
        let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(_, f, _)| f.0 == faction)
            .map(|(e, _, _)| e)
    };
    let Some(we) = wallet_entity else {
        return false;
    };
    let Some(wallet) = world.get_mut::<ResourceWallet>(we) else {
        return false;
    };

    // Check affordability.
    if wallet.get(ResourceKind::Primary) < cost.get(ResourceKind::Primary) {
        return false;
    }
    if wallet.get(ResourceKind::Secondary) < cost.get(ResourceKind::Secondary) {
        return false;
    }
    if wallet.get(ResourceKind::Tertiary) < cost.get(ResourceKind::Tertiary) {
        return false;
    }

    // Deduct.
    let c0 = cost.get(ResourceKind::Primary);
    if c0 > 0 {
        let _ = wallet.try_spend(ResourceKind::Primary, c0);
    }
    let c1 = cost.get(ResourceKind::Secondary);
    if c1 > 0 {
        let _ = wallet.try_spend(ResourceKind::Secondary, c1);
    }
    let c2 = cost.get(ResourceKind::Tertiary);
    if c2 > 0 {
        let _ = wallet.try_spend(ResourceKind::Tertiary, c2);
    }
    true
}
