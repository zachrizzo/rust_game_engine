//! Age of Empires Phase 1 — Forge Engine example.
//!
//! A compact but complete AoE-style economic RTS:
//! - Flat terrain with scattered resource nodes (Food / Wood / Gold)
//! - Player base: Town Center + 3 Villagers
//! - Enemy base: Keep + 4 Raiders (auto-produce after 20 s)
//! - Press T to train a unit from the selected building
//! - Right-click moves selected units; right-click on resource node → gather
//! - Right-click on enemy → attack
//! - Win: destroy enemy Keep. Lose: player Town Center destroyed.

use forge_app::{App, AppExit, PlayMode, PlayModeState, TimeScale, stage_label};
use forge_ecs::{Component, Entity, QueryState, World};
use forge_gameplay::{
    Attack, CommandQueue, DamageEvent, Faction, FactionTable, Health, Order, ResourceKind,
    ResourceNode, ResourceWallet, Selectable, SelectionSet, Stance,
    combat::damage_application_system,
    controllers::rts::{
        RtsCameraController, RtsDragSelect, RtsSelectionGroups, RtsUnit, rts_camera_system,
        rts_pathfind_system, rts_selection_system, unproject_to_ground,
    },
};
use forge_input::{InputState, KeyCode, MouseButton};
use forge_math::Transform;
use forge_navigation::{NavAgent, WalkGrid};
use forge_observe::{EventBuffer, Flags, events::GameplayEvent};
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, MeshRenderer,
    Projection, RenderPlugin, game_camera::TopDownParams, game_camera_system,
};
use forge_scene::EntityName;
use forge_window::{WindowDescriptor, WindowMode};
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use tracing::info;

// ── Constants ─────────────────────────────────────────────────────────────────

pub const PLAYER_FACTION: u16 = 1;
pub const ENEMY_FACTION: u16 = 2;

pub const GRID_W: u32 = 64;
pub const GRID_H: u32 = 64;

const PLAYER_TC_POS: Vec3 = Vec3::new(8.0, 0.5, 32.0);
const ENEMY_KEEP_POS: Vec3 = Vec3::new(56.0, 0.5, 32.0);
const ENEMY_RAID_DELAY: f32 = 20.0;
const CAMERA_PITCH: f32 = -1.45;

const RESOURCE_KINDS: [ResourceKind; 3] = [
    ResourceKind::Primary,
    ResourceKind::Secondary,
    ResourceKind::Tertiary,
];

// ── Domain types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitKind {
    Villager,
    Militia,
    Raider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StructureKind {
    TownCenter,
    Barracks,
    House,
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchStatus {
    Running,
    Victory,
    Defeat,
}

// ── Components ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AoeUnit {
    pub kind: UnitKind,
    pub aggro_radius: f32,
}
impl Component for AoeUnit {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AoeStructure {
    pub kind: StructureKind,
}
impl Component for AoeStructure {}

/// Marks the win/lose objective building of a faction.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveBuilding {
    pub faction: u16,
}
impl Component for ObjectiveBuilding {}

/// Villager-style harvester that drains nearby ResourceNodes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Harvester {
    pub rate_per_second: f32,
    pub gather_radius: f32,
    pub progress: f32,
}
impl Component for Harvester {}

/// Auto-produces units on a timer (used by both player and enemy buildings).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoProducer {
    pub faction: u16,
    pub unit_kind: UnitKind,
    pub interval: f32,
    pub timer: f32,
    pub cost: ResourceWallet,
    pub rally: Vec3,
}
impl Component for AutoProducer {}

// ── Game state resource ───────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AoeGameState {
    pub status: MatchStatus,
    pub elapsed: f32,
    pub food_gathered: u32,
    pub units_trained: u32,
}

impl Default for AoeGameState {
    fn default() -> Self {
        Self {
            status: MatchStatus::Running,
            elapsed: 0.0,
            food_gathered: 0,
            units_trained: 0,
        }
    }
}

// ── Snapshot (for headless testing) ──────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AoeSnapshot {
    pub status: MatchStatus,
    pub elapsed: f32,
    pub tick: u64,
    pub wallets: Vec<WalletSnap>,
    pub units: Vec<UnitSnap>,
    pub structures: Vec<StructureSnap>,
    pub resources: Vec<ResourceSnap>,
    pub selected: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletSnap {
    pub faction: u16,
    pub food: u32,
    pub wood: u32,
    pub gold: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitSnap {
    pub id: u32,
    pub name: Option<String>,
    pub faction: u16,
    pub kind: UnitKind,
    pub pos: [f32; 3],
    pub health: Option<[f32; 2]>,
    pub selected: bool,
    pub order: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructureSnap {
    pub id: u32,
    pub name: Option<String>,
    pub faction: u16,
    pub kind: StructureKind,
    pub pos: [f32; 3],
    pub health: Option<[f32; 2]>,
    pub objective: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceSnap {
    pub id: u32,
    pub kind: ResourceKind,
    pub label: String,
    pub remaining: u32,
    pub pos: [f32; 3],
}

// ── App configuration ─────────────────────────────────────────────────────────

pub fn configure_rendered_app(app: &mut App) {
    app.insert_resource(WindowDescriptor {
        title: "Forge Engine — AoE Phase 1".to_string(),
        width: 1280,
        height: 720,
        resizable: true,
        decorations: true,
        cursor_visible: true,
        mode: WindowMode::Windowed,
        present_mode: forge_window::PresentMode::Fifo,
    });
    configure_common_app(app);
    app.add_plugin(RenderPlugin);
    app.add_system(game_camera_system);
}

pub fn configure_headless_app(app: &mut App) {
    app.insert_resource(forge_app::FixedDt(Some(1.0 / 60.0)));
    configure_common_app(app);
}

fn configure_common_app(app: &mut App) {
    app.insert_resource(InputState::new());
    app.insert_resource(SelectionSet::new());
    app.insert_resource(RtsDragSelect::default());
    app.insert_resource(RtsSelectionGroups::default());
    app.insert_resource(AoeGameState::default());
    app.insert_resource(EventBuffer::new());
    app.insert_resource(Flags::default());
    app.insert_resource(TimeScale(1.0));
    app.insert_resource(PlayModeState {
        mode: PlayMode::Playing,
        snapshot: None,
    });

    let mut factions = FactionTable::new(3);
    factions.local_player = Some(Faction(PLAYER_FACTION));
    factions.set(
        Faction(PLAYER_FACTION),
        Faction(ENEMY_FACTION),
        Stance::Hostile,
    );
    app.insert_resource(factions);

    app.insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::TopDown,
        top_down: TopDownParams {
            pivot: Vec3::new(32.0, 0.0, 32.0),
            height: 80.0,
            pitch: CAMERA_PITCH,
            yaw: 0.0,
            pan_speed: 28.0,
            zoom_min: 16.0,
            zoom_max: 150.0,
            edge_pan: false,
        },
        ..GameCameraState::default()
    });

    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_camera_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_selection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, player_command_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_pathfind_system);
    app.add_system(auto_harvest_system);
    app.add_system(player_training_system);
    app.add_system(enemy_auto_produce_system);
    app.add_system(enemy_ai_system);
    app.add_system(combat_system);
    app.add_system(damage_application_system);
    app.add_system(victory_system);
    app.add_system(sync_camera_state);
    app.add_system(exit_on_escape);
    app.add_startup_system(setup_world);
}

// ── World setup ───────────────────────────────────────────────────────────────

pub fn setup_world(world: &mut World) {
    let grid = WalkGrid::flat(GRID_W, GRID_H, 1.0);
    world.insert_resource(grid);

    spawn_ground(world);
    spawn_camera_lighting(world);

    spawn_wallet(world, PLAYER_FACTION, mk_wallet(200, 150, 50));
    spawn_wallet(world, ENEMY_FACTION, mk_wallet(200, 150, 50));

    spawn_player_base(world);
    spawn_enemy_base(world);
    spawn_resource_nodes(world);

    auto_assign_harvest_startup(world);

    info!(
        "AoE Phase 1 ready — WASD pan | scroll zoom | left-click select | right-click order | T to train"
    );
}

/// Assign starter gather orders to player villagers so economy runs from tick 1.
fn auto_assign_harvest_startup(world: &mut World) {
    let nodes: Vec<(Entity, Vec3, ResourceKind)> = {
        let mut q = QueryState::<(Entity, &Transform, &ResourceNode)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, n)| (e, t.translation, n.kind))
            .collect()
    };
    let villagers: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &Transform, &Faction, &Harvester)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, f, _)| f.0 == PLAYER_FACTION)
            .map(|(e, t, _, _)| (e, t.translation))
            .collect()
    };

    let preferred: &[ResourceKind] = &[
        ResourceKind::Primary,   // food-first for villager 0
        ResourceKind::Primary,   // food-first for villager 1
        ResourceKind::Secondary, // wood for villager 2
    ];
    for (i, (villager, vpos)) in villagers.iter().enumerate() {
        let pref = preferred.get(i).copied().unwrap_or(ResourceKind::Primary);
        let target = nodes
            .iter()
            .filter(|(_, _, k)| *k == pref)
            .min_by(|(_, a, _), (_, b, _)| {
                a.distance(*vpos)
                    .partial_cmp(&b.distance(*vpos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .or_else(|| {
                nodes.iter().min_by(|(_, a, _), (_, b, _)| {
                    a.distance(*vpos)
                        .partial_cmp(&b.distance(*vpos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            })
            .map(|(e, _, _)| *e);
        if let Some(node) = target {
            if let Some(q) = world.get_mut::<CommandQueue>(*villager) {
                q.replace(Order::Gather(node));
            }
        }
    }
}

fn spawn_ground(world: &mut World) {
    world.spawn((
        EntityName("Ground".to_string()),
        Transform {
            translation: Vec3::new(32.0, -0.5, 32.0),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(64.0, 1.0, 64.0),
        },
        MeshRenderer::new("cube").with_material("terrain_grass"),
    ));
}

fn spawn_camera_lighting(world: &mut World) {
    world.spawn(RtsCameraController {
        pivot: Vec3::new(16.0, 0.0, 32.0),
        altitude: 80.0,
        yaw: 0.0,
        pitch: CAMERA_PITCH,
        pan_speed: 28.0,
        zoom_speed: 5.0,
        target_altitude: None,
        zoom_smoothing: 12.0,
        zoom_min: 16.0,
        zoom_max: 150.0,
        rotate_speed: 1.5,
    });

    world.spawn((
        Transform::default(),
        Camera {
            is_active: true,
            projection: Projection::Perspective {
                fov: 60.0_f32.to_radians(),
                near: 0.1,
                far: 600.0,
            },
            clear_color: [0.02, 0.03, 0.05, 1.0],
            ..Camera::default()
        },
    ));

    world.spawn((
        Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_euler(
                glam::EulerRot::XYZ,
                -std::f32::consts::FRAC_PI_4,
                std::f32::consts::FRAC_PI_4,
                0.0,
            ),
            scale: Vec3::ONE,
        },
        DirectionalLight {
            color: [1.0, 0.95, 0.85],
            intensity: 1.3,
            shadows: true,
        },
    ));

    world.spawn((
        Transform::default(),
        AmbientLight {
            color: [0.2, 0.22, 0.28],
            intensity: 0.12,
        },
    ));
}

fn spawn_wallet(world: &mut World, faction: u16, wallet: ResourceWallet) {
    world.spawn((
        EntityName(format!("Faction{faction}Economy")),
        Faction(faction),
        wallet,
    ));
}

fn spawn_player_base(world: &mut World) {
    spawn_structure(
        world,
        "Player Town Center",
        PLAYER_FACTION,
        StructureKind::TownCenter,
        PLAYER_TC_POS,
        Vec3::new(3.0, 2.0, 3.0),
        600.0,
        Some(ObjectiveBuilding {
            faction: PLAYER_FACTION,
        }),
        Some(AutoProducer {
            faction: PLAYER_FACTION,
            unit_kind: UnitKind::Villager,
            interval: 25.0,
            timer: 10.0,
            cost: mk_wallet(50, 0, 0),
            rally: Vec3::new(12.0, 0.5, 30.0),
        }),
    );
    spawn_structure(
        world,
        "Player Barracks",
        PLAYER_FACTION,
        StructureKind::Barracks,
        Vec3::new(8.0, 0.5, 26.0),
        Vec3::new(2.5, 1.5, 2.5),
        350.0,
        None,
        Some(AutoProducer {
            faction: PLAYER_FACTION,
            unit_kind: UnitKind::Militia,
            interval: 30.0,
            timer: 5.0,
            cost: mk_wallet(60, 20, 0),
            rally: Vec3::new(12.0, 0.5, 28.0),
        }),
    );
    spawn_structure(
        world,
        "Player House",
        PLAYER_FACTION,
        StructureKind::House,
        Vec3::new(4.0, 0.5, 26.0),
        Vec3::new(1.5, 1.5, 1.5),
        200.0,
        None,
        None,
    );

    for (i, pos) in [
        Vec3::new(11.0, 0.5, 32.0),
        Vec3::new(13.0, 0.5, 30.0),
        Vec3::new(13.0, 0.5, 34.0),
    ]
    .into_iter()
    .enumerate()
    {
        spawn_unit(
            world,
            &format!("Villager {}", i + 1),
            PLAYER_FACTION,
            UnitKind::Villager,
            pos,
        );
    }
}

fn spawn_enemy_base(world: &mut World) {
    spawn_structure(
        world,
        "Enemy Keep",
        ENEMY_FACTION,
        StructureKind::Keep,
        ENEMY_KEEP_POS,
        Vec3::new(3.0, 2.5, 3.0),
        550.0,
        Some(ObjectiveBuilding {
            faction: ENEMY_FACTION,
        }),
        Some(AutoProducer {
            faction: ENEMY_FACTION,
            unit_kind: UnitKind::Raider,
            interval: 18.0,
            timer: 2.0,
            cost: mk_wallet(45, 0, 20),
            rally: Vec3::new(52.0, 0.5, 32.0),
        }),
    );
    spawn_structure(
        world,
        "Enemy Barracks",
        ENEMY_FACTION,
        StructureKind::Barracks,
        Vec3::new(56.0, 0.5, 25.0),
        Vec3::new(2.5, 1.5, 2.5),
        300.0,
        None,
        Some(AutoProducer {
            faction: ENEMY_FACTION,
            unit_kind: UnitKind::Raider,
            interval: 22.0,
            timer: 8.0,
            cost: mk_wallet(35, 30, 10),
            rally: Vec3::new(52.0, 0.5, 28.0),
        }),
    );

    for (i, pos) in [
        Vec3::new(51.0, 0.5, 30.0),
        Vec3::new(51.0, 0.5, 34.0),
        Vec3::new(53.0, 0.5, 28.0),
        Vec3::new(53.0, 0.5, 36.0),
    ]
    .into_iter()
    .enumerate()
    {
        spawn_unit(
            world,
            &format!("Enemy Raider {}", i + 1),
            ENEMY_FACTION,
            UnitKind::Raider,
            pos,
        );
    }
}

fn spawn_resource_nodes(world: &mut World) {
    let nodes = [
        // Food (Primary)
        (
            "Berry Bush",
            ResourceKind::Primary,
            Vec3::new(18.0, 0.6, 20.0),
            500u32,
            "food_resource",
            "sphere",
            Vec3::new(1.2, 1.0, 1.2),
        ),
        (
            "Deer Herd",
            ResourceKind::Primary,
            Vec3::new(20.0, 0.6, 44.0),
            450,
            "food_resource",
            "capsule",
            Vec3::new(1.1, 0.9, 1.1),
        ),
        (
            "Farm Patch",
            ResourceKind::Primary,
            Vec3::new(14.0, 0.6, 38.0),
            600,
            "food_resource",
            "sphere",
            Vec3::new(1.3, 0.8, 1.3),
        ),
        (
            "Wild Boar",
            ResourceKind::Primary,
            Vec3::new(30.0, 0.6, 18.0),
            380,
            "food_resource",
            "capsule",
            Vec3::new(1.0, 0.8, 1.0),
        ),
        // Wood (Secondary)
        (
            "West Forest",
            ResourceKind::Secondary,
            Vec3::new(24.0, 0.8, 14.0),
            800,
            "wood_resource",
            "cone",
            Vec3::new(1.5, 2.2, 1.5),
        ),
        (
            "East Forest",
            ResourceKind::Secondary,
            Vec3::new(40.0, 0.8, 48.0),
            800,
            "wood_resource",
            "cone",
            Vec3::new(1.5, 2.2, 1.5),
        ),
        (
            "Mid Forest",
            ResourceKind::Secondary,
            Vec3::new(32.0, 0.8, 32.0),
            700,
            "wood_resource",
            "cone",
            Vec3::new(1.4, 2.0, 1.4),
        ),
        (
            "North Trees",
            ResourceKind::Secondary,
            Vec3::new(18.0, 0.8, 10.0),
            650,
            "wood_resource",
            "cone",
            Vec3::new(1.4, 2.0, 1.4),
        ),
        // Gold (Tertiary)
        (
            "Gold Mine A",
            ResourceKind::Tertiary,
            Vec3::new(28.0, 0.6, 8.0),
            700,
            "gold_resource",
            "cube",
            Vec3::new(1.5, 1.1, 1.5),
        ),
        (
            "Gold Mine B",
            ResourceKind::Tertiary,
            Vec3::new(36.0, 0.6, 56.0),
            700,
            "gold_resource",
            "cube",
            Vec3::new(1.5, 1.1, 1.5),
        ),
        (
            "Gold Vein",
            ResourceKind::Tertiary,
            Vec3::new(44.0, 0.6, 20.0),
            550,
            "gold_resource",
            "cube",
            Vec3::new(1.3, 1.0, 1.3),
        ),
    ];

    for (name, kind, pos, remaining, material, mesh, scale) in nodes {
        world.spawn((
            EntityName(name.to_string()),
            Transform {
                translation: pos,
                rotation: Quat::IDENTITY,
                scale,
            },
            MeshRenderer::new(mesh).with_material(material),
            ResourceNode { kind, remaining },
            Selectable { radius: 1.2 },
        ));
    }
}

// ── Unit / structure spawners ─────────────────────────────────────────────────

fn spawn_unit(world: &mut World, name: &str, faction: u16, kind: UnitKind, pos: Vec3) -> Entity {
    let (hp, atk, speed, radius, mesh, scale) = match kind {
        UnitKind::Villager => (
            80.0,
            Attack::new(3.0, 5.0, 1.2),
            4.0,
            0.45,
            "sphere",
            Vec3::new(0.75, 0.75, 0.75),
        ),
        UnitKind::Militia => (
            120.0,
            Attack::new(5.5, 8.0, 0.9),
            3.8,
            0.52,
            "cylinder",
            Vec3::new(0.75, 1.2, 0.75),
        ),
        UnitKind::Raider => (
            90.0,
            Attack::new(5.0, 6.0, 1.0),
            4.2,
            0.5,
            "cone",
            Vec3::new(0.85, 1.1, 0.85),
        ),
    };

    let material = match (faction, kind) {
        (f, _) if f == PLAYER_FACTION => match kind {
            UnitKind::Villager => "blue_villager",
            UnitKind::Militia => "blue_spearman",
            _ => "blue_unit",
        },
        _ => "red_unit",
    };

    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale,
        },
        MeshRenderer::new(mesh).with_material(material),
        Faction(faction),
        AoeUnit {
            kind,
            aggro_radius: 7.0,
        },
        RtsUnit {
            faction: faction as u32,
            move_speed: speed,
            selection_radius: radius,
        },
        Selectable { radius },
        NavAgent::new(speed, radius),
        CommandQueue::default(),
        Health::new(hp),
        atk,
    ));

    if kind == UnitKind::Villager {
        world.insert(
            entity,
            Harvester {
                rate_per_second: 8.0,
                gather_radius: 2.5,
                progress: 0.0,
            },
        );
    }
    entity
}

fn spawn_structure(
    world: &mut World,
    name: &str,
    faction: u16,
    kind: StructureKind,
    pos: Vec3,
    scale: Vec3,
    hp: f32,
    objective: Option<ObjectiveBuilding>,
    producer: Option<AutoProducer>,
) -> Entity {
    let (mesh, base_mat) = match kind {
        StructureKind::TownCenter => (
            "cube",
            if faction == PLAYER_FACTION {
                "blue_town_center"
            } else {
                "red_keep"
            },
        ),
        StructureKind::Barracks => (
            "cylinder",
            if faction == PLAYER_FACTION {
                "blue_barracks"
            } else {
                "red_barracks"
            },
        ),
        StructureKind::House => ("cone", "blue_house"),
        StructureKind::Keep => ("cylinder", "red_keep"),
    };
    let _ = base_mat; // material used below

    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale,
        },
        MeshRenderer::new(mesh).with_material(base_mat),
        Faction(faction),
        AoeStructure { kind },
        Health::new(hp),
        Selectable { radius: 2.0 },
        Attack::new(9.0, 12.0, 1.5),
    ));
    if let Some(obj) = objective {
        world.insert(entity, obj);
    }
    if let Some(prod) = producer {
        world.insert(entity, prod);
    }
    entity
}

// ── Systems ───────────────────────────────────────────────────────────────────

/// Player right-click orders: move, gather, or attack depending on target.
fn player_command_system(world: &mut World) {
    let (rmb, mouse_pos) = {
        let Some(input) = world.resource::<InputState>() else {
            return;
        };
        if input.viewport_consumed() {
            return;
        }
        let (mx, my) = input.mouse_position();
        (
            input.mouse_just_pressed(MouseButton::Right),
            Vec2::new(mx as f32, my as f32),
        )
    };
    if !rmb {
        return;
    }

    let Some((pivot, alt, yaw, pitch)) = camera_pose(world) else {
        return;
    };
    let ground_pt = unproject_to_ground(
        pivot,
        alt,
        yaw,
        pitch,
        screen_to_ndc(mouse_pos, 1280.0, 720.0),
        60.0_f32.to_radians(),
        0.0,
    );

    let selected = selected_player_units(world);
    if selected.is_empty() {
        return;
    }

    match pick_target(world, ground_pt) {
        Some(ClickTarget::Resource(dep_entity, dep_pos)) => {
            let mut gatherers = 0usize;
            for &entity in &selected {
                if world.has::<Harvester>(entity)
                    && let Some(q) = world.get_mut::<CommandQueue>(entity)
                {
                    q.replace(Order::Gather(dep_entity));
                    gatherers += 1;
                }
            }
            if gatherers == 0 {
                formation_move(world, &selected, dep_pos);
            }
        }
        Some(ClickTarget::Enemy(enemy_entity, enemy_pos)) => {
            for &entity in &selected {
                if world.has::<Attack>(entity) {
                    if let Some(q) = world.get_mut::<CommandQueue>(entity) {
                        q.replace(Order::Attack(enemy_entity));
                    }
                } else if let Some(q) = world.get_mut::<CommandQueue>(entity) {
                    q.replace(Order::MoveTo(enemy_pos));
                }
            }
        }
        None => {
            formation_move(world, &selected, ground_pt);
        }
    }
}

/// Press T to manually trigger one unit from the selected building.
fn player_training_system(world: &mut World) {
    let t_pressed = world
        .resource::<InputState>()
        .map(|i| i.key_just_pressed(KeyCode::T) && !i.viewport_consumed())
        .unwrap_or(false);
    if !t_pressed || !game_running(world) {
        return;
    }

    let selected = world
        .resource::<SelectionSet>()
        .map(|s| s.entities().to_vec())
        .unwrap_or_default();

    for entity in selected {
        let Some(faction) = world.get::<Faction>(entity).copied() else {
            continue;
        };
        if faction.0 != PLAYER_FACTION {
            continue;
        }
        let Some(producer) = world.get::<AutoProducer>(entity).copied() else {
            continue;
        };
        let Some(transform) = world.get::<Transform>(entity) else {
            continue;
        };
        let structure_pos = transform.translation;
        if !spend_wallet(world, PLAYER_FACTION, producer.cost) {
            return;
        }
        let spawn_pos = safe_spawn_pos(world, producer.rally, structure_pos);
        spawn_produced_unit(world, PLAYER_FACTION, producer.unit_kind, spawn_pos);
        return;
    }
}

/// Enemy buildings auto-produce units on a timer.
fn enemy_auto_produce_system(world: &mut World) {
    if !game_running(world) {
        return;
    }
    let dt = dt(world);

    let producers: Vec<(Entity, Vec3, AutoProducer)> = {
        let mut q = QueryState::<(Entity, &Transform, &AutoProducer)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, p)| (e, t.translation, *p))
            .collect()
    };

    let mut jobs = Vec::new();
    for (entity, structure_pos, prod) in producers {
        if prod.faction == PLAYER_FACTION {
            continue;
        }
        let ready = {
            let Some(cur) = world.get_mut::<AutoProducer>(entity) else {
                continue;
            };
            cur.timer += dt;
            if cur.timer >= cur.interval {
                cur.timer = 0.0;
                true
            } else {
                false
            }
        };
        if ready && spend_wallet(world, prod.faction, prod.cost) {
            let pos = safe_spawn_pos(world, prod.rally, structure_pos);
            jobs.push((prod.faction, prod.unit_kind, pos));
        }
    }

    for (faction, kind, pos) in jobs {
        spawn_produced_unit(world, faction, kind, pos);
    }
}

/// Simple enemy AI: after the raid delay, idle enemy units move toward the nearest player target.
fn enemy_ai_system(world: &mut World) {
    if !game_running(world) {
        return;
    }
    if elapsed(world) < ENEMY_RAID_DELAY {
        return;
    }

    let player_targets = hostile_targets(world, ENEMY_FACTION);
    if player_targets.is_empty() {
        return;
    }

    let idle_enemies: Vec<(Entity, Vec3)> = {
        let mut q =
            QueryState::<(Entity, &Transform, &Faction, &NavAgent, &CommandQueue)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, f, agent, queue)| {
                f.0 == ENEMY_FACTION && agent.is_idle() && queue.current.is_none()
            })
            .map(|(e, t, _, _, _)| (e, t.translation))
            .collect()
    };

    for (entity, pos) in idle_enemies {
        if let Some(target) = nearest(&player_targets, pos)
            && let Some(q) = world.get_mut::<CommandQueue>(entity)
        {
            q.replace(Order::MoveTo(target.pos));
        }
    }
}

/// Villager gather-order execution.
fn auto_harvest_system(world: &mut World) {
    if !game_running(world) {
        return;
    }
    let dt = dt(world);

    let harvesters: Vec<(Entity, Vec3, u16, f32, f32)> = {
        let mut q = QueryState::<(Entity, &Transform, &Faction, &Harvester)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, f, h)| (e, t.translation, f.0, h.gather_radius, h.rate_per_second))
            .collect()
    };

    for (entity, pos, faction, radius, rate) in harvesters {
        let order = world
            .get_mut::<CommandQueue>(entity)
            .and_then(|q| q.advance().cloned());
        let Some(Order::Gather(deposit)) = order else {
            continue;
        };

        let deposit_data = world
            .get::<Transform>(deposit)
            .zip(world.get::<ResourceNode>(deposit))
            .map(|(t, n)| (t.translation, n.kind, n.remaining));
        let Some((dep_pos, kind, remaining)) = deposit_data else {
            finish_order(world, entity);
            continue;
        };
        if remaining == 0 {
            finish_order(world, entity);
            continue;
        }

        let dist = pos.distance(dep_pos);
        if dist > radius {
            move_toward(world, entity, pos, dep_pos, dt, radius * 0.85);
            continue;
        }

        let harvested = {
            let Some(h) = world.get_mut::<Harvester>(entity) else {
                continue;
            };
            h.progress += rate * dt;
            let whole = h.progress.floor() as u32;
            if whole > 0 {
                h.progress -= whole as f32;
            }
            whole.min(remaining)
        };
        if harvested == 0 {
            continue;
        }

        if let Some(node) = world.get_mut::<ResourceNode>(deposit) {
            node.remaining = node.remaining.saturating_sub(harvested);
        }
        add_resource(world, faction, kind, harvested);

        if faction == PLAYER_FACTION
            && let Some(state) = world.resource_mut::<AoeGameState>()
        {
            state.food_gathered = state.food_gathered.saturating_add(harvested);
        }
    }
}

/// Autonomous combat: move-in-range and fire DamageEvents.
fn combat_system(world: &mut World) {
    if !game_running(world) {
        return;
    }
    let now = elapsed(world);
    let dt = dt(world);

    let attackers: Vec<(Entity, Vec3, u16, Attack, Option<Entity>)> = {
        let mut q =
            QueryState::<(Entity, &Transform, &Faction, &Attack, Option<&CommandQueue>)>::new(
                world,
            );
        q.collect(world)
            .into_iter()
            .map(|(e, t, f, a, q)| {
                let explicit = q.and_then(|cq| match cq.current.as_ref() {
                    Some(Order::Attack(target)) => Some(*target),
                    _ => None,
                });
                (e, t.translation, f.0, *a, explicit)
            })
            .collect()
    };

    let mut damage_events: Vec<DamageEvent> = Vec::new();

    for (entity, pos, faction, atk, explicit_target) in attackers {
        if !atk.ready(now) {
            continue;
        }

        let target = explicit_target
            .and_then(|t_entity| {
                let ok_faction = world
                    .get::<Faction>(t_entity)
                    .map(|f| f.0 != faction)
                    .unwrap_or(false);
                let alive = world
                    .get::<Health>(t_entity)
                    .map(|h| !h.is_dead())
                    .unwrap_or(false);
                let t_pos = world.get::<Transform>(t_entity).map(|t| t.translation);
                if ok_faction && alive {
                    t_pos.map(|p| (t_entity, p))
                } else {
                    None
                }
            })
            .or_else(|| {
                let targets = hostile_targets(world, faction);
                nearest(&targets, pos).map(|ti| (ti.entity, ti.pos))
            });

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
        } else if explicit_target.is_some() {
            move_toward(world, entity, pos, target_pos, dt, atk.range * 0.85);
        } else {
            let aggro = world
                .get::<AoeUnit>(entity)
                .map(|u| u.aggro_radius)
                .unwrap_or(0.0);
            if dist <= aggro
                && faction == ENEMY_FACTION
                && let Some(q) = world.get_mut::<CommandQueue>(entity)
                && q.current.is_none()
            {
                q.replace(Order::MoveTo(target_pos));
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

/// Checks objective buildings; sets win/lose flags.
fn victory_system(world: &mut World) {
    let dt = dt(world);
    let running = game_running(world);
    if let Some(state) = world.resource_mut::<AoeGameState>() {
        if state.status != MatchStatus::Running {
            sync_flags(world);
            return;
        }
        if running {
            state.elapsed += dt;
        }
    }

    let player_alive = objective_alive(world, PLAYER_FACTION);
    let enemy_alive = objective_alive(world, ENEMY_FACTION);
    let new_status = match (player_alive, enemy_alive) {
        (true, true) => MatchStatus::Running,
        (true, false) => MatchStatus::Victory,
        (false, _) => MatchStatus::Defeat,
    };

    if new_status != MatchStatus::Running {
        if let Some(state) = world.resource_mut::<AoeGameState>() {
            state.status = new_status;
        }
        let tick = world
            .resource::<forge_core::SimulationTick>()
            .map(|t| t.0)
            .unwrap_or(0);
        let event = match new_status {
            MatchStatus::Victory => GameplayEvent::Win { tick },
            MatchStatus::Defeat => GameplayEvent::Lose { tick },
            MatchStatus::Running => return,
        };
        push_event(world, event);
        info!("{new_status:?}!");
    }
    sync_flags(world);
}

fn sync_camera_state(world: &mut World) {
    let cam = {
        let mut q = QueryState::<&RtsCameraController>::new(world);
        let mut result = None;
        q.for_each(world, |c| {
            result = Some((c.pivot, c.altitude, c.yaw, c.pitch))
        });
        result
    };
    if let Some((pivot, alt, yaw, pitch)) = cam
        && let Some(state) = world.resource_mut::<GameCameraState>()
    {
        state.active = true;
        state.mode = GameCameraMode::TopDown;
        state.top_down.pivot = pivot;
        state.top_down.height = alt;
        state.top_down.yaw = yaw;
        state.top_down.pitch = pitch;
    }
}

fn exit_on_escape(world: &mut World) {
    let esc = world
        .resource::<InputState>()
        .map(|i| i.key_pressed(KeyCode::Escape))
        .unwrap_or(false);
    if esc {
        world.insert_resource(AppExit);
    }
}

// ── Snapshot ──────────────────────────────────────────────────────────────────

pub fn snapshot(world: &World) -> AoeSnapshot {
    let state = world
        .resource::<AoeGameState>()
        .cloned()
        .unwrap_or_default();
    let selected: Vec<u32> = world
        .resource::<SelectionSet>()
        .map(|s| s.entities().iter().map(|e| e.index()).collect::<Vec<u32>>())
        .unwrap_or_default();
    let tick = world
        .resource::<forge_core::SimulationTick>()
        .map(|t| t.0)
        .unwrap_or(0);

    AoeSnapshot {
        status: state.status,
        elapsed: state.elapsed,
        tick,
        wallets: snap_wallets(world),
        units: snap_units(world, &selected),
        structures: snap_structures(world),
        resources: snap_resources(world),
        selected,
    }
}

fn snap_wallets(world: &World) -> Vec<WalletSnap> {
    let mut q = QueryState::<(&Faction, &ResourceWallet)>::new(world);
    let mut v: Vec<WalletSnap> = q
        .collect(world)
        .into_iter()
        .map(|(f, w)| WalletSnap {
            faction: f.0,
            food: w.get(ResourceKind::Primary),
            wood: w.get(ResourceKind::Secondary),
            gold: w.get(ResourceKind::Tertiary),
        })
        .collect();
    v.sort_by_key(|w| w.faction);
    v
}

fn snap_units(world: &World, selected: &[u32]) -> Vec<UnitSnap> {
    let mut q = QueryState::<(Entity, &Transform, &Faction, &AoeUnit)>::new(world);
    let mut v: Vec<UnitSnap> = q
        .collect(world)
        .into_iter()
        .map(|(e, t, f, u)| UnitSnap {
            id: e.index(),
            name: world.get::<EntityName>(e).map(|n| n.0.clone()),
            faction: f.0,
            kind: u.kind,
            pos: [t.translation.x, t.translation.y, t.translation.z],
            health: world.get::<Health>(e).map(|h| [h.current, h.max]),
            selected: selected.contains(&e.index()),
            order: world
                .get::<CommandQueue>(e)
                .and_then(|q| q.current.as_ref().map(|o| format!("{o:?}"))),
        })
        .collect();
    v.sort_by_key(|u| u.id);
    v
}

fn snap_structures(world: &World) -> Vec<StructureSnap> {
    let mut q = QueryState::<(Entity, &Transform, &Faction, &AoeStructure)>::new(world);
    let mut v: Vec<StructureSnap> = q
        .collect(world)
        .into_iter()
        .map(|(e, t, f, s)| StructureSnap {
            id: e.index(),
            name: world.get::<EntityName>(e).map(|n| n.0.clone()),
            faction: f.0,
            kind: s.kind,
            pos: [t.translation.x, t.translation.y, t.translation.z],
            health: world.get::<Health>(e).map(|h| [h.current, h.max]),
            objective: world.has::<ObjectiveBuilding>(e),
        })
        .collect();
    v.sort_by_key(|s| s.id);
    v
}

fn snap_resources(world: &World) -> Vec<ResourceSnap> {
    let mut q = QueryState::<(Entity, &Transform, &ResourceNode)>::new(world);
    let mut v: Vec<ResourceSnap> = q
        .collect(world)
        .into_iter()
        .map(|(e, t, n)| ResourceSnap {
            id: e.index(),
            kind: n.kind,
            label: resource_label(n.kind).to_string(),
            remaining: n.remaining,
            pos: [t.translation.x, t.translation.y, t.translation.z],
        })
        .collect();
    v.sort_by_key(|r| r.id);
    v
}

// ── Utility helpers ───────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy)]
struct TargetInfo {
    entity: Entity,
    pos: Vec3,
}

fn hostile_targets(world: &World, faction: u16) -> Vec<TargetInfo> {
    let mut q = QueryState::<(Entity, &Transform, &Faction, &Health)>::new(world);
    q.collect(world)
        .into_iter()
        .filter(|(_, _, f, h)| f.0 != faction && !h.is_dead())
        .map(|(e, t, _, _)| TargetInfo {
            entity: e,
            pos: t.translation,
        })
        .collect()
}

fn nearest(targets: &[TargetInfo], pos: Vec3) -> Option<TargetInfo> {
    targets.iter().copied().min_by(|a, b| {
        pos.distance_squared(a.pos)
            .partial_cmp(&pos.distance_squared(b.pos))
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

enum ClickTarget {
    Resource(Entity, Vec3),
    Enemy(Entity, Vec3),
}

fn pick_target(world: &World, ground_pt: Vec3) -> Option<ClickTarget> {
    let mut q = QueryState::<(
        Entity,
        &Transform,
        &Selectable,
        Option<&ResourceNode>,
        Option<&Faction>,
    )>::new(world);
    let mut best_res: Option<(Entity, Vec3, f32)> = None;
    let mut best_enemy: Option<(Entity, Vec3, f32)> = None;

    for (entity, t, sel, res, faction) in q.collect(world) {
        let dist = Vec3::new(
            ground_pt.x - t.translation.x,
            0.0,
            ground_pt.z - t.translation.z,
        )
        .length();
        let pick_r = sel.radius.max(1.0) + 1.0;
        if dist > pick_r {
            continue;
        }
        if res.is_some() {
            if best_res.map(|(_, _, d)| dist < d).unwrap_or(true) {
                best_res = Some((entity, t.translation, dist));
            }
        } else if faction.map(|f| f.0 == ENEMY_FACTION).unwrap_or(false)
            && best_enemy.map(|(_, _, d)| dist < d).unwrap_or(true)
        {
            best_enemy = Some((entity, t.translation, dist));
        }
    }

    best_res
        .map(|(e, p, _)| ClickTarget::Resource(e, p))
        .or_else(|| best_enemy.map(|(e, p, _)| ClickTarget::Enemy(e, p)))
}

fn selected_player_units(world: &World) -> Vec<Entity> {
    world
        .resource::<SelectionSet>()
        .map(|s| {
            s.entities()
                .iter()
                .copied()
                .filter(|&e| {
                    world.has::<CommandQueue>(e)
                        && world
                            .get::<Faction>(e)
                            .map(|f| f.0 == PLAYER_FACTION)
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn formation_move(world: &mut World, entities: &[Entity], target: Vec3) {
    let count = entities.len() as i32;
    let cols = (count as f32).sqrt().ceil() as i32;
    let spacing = 1.5;
    for (i, &entity) in entities.iter().enumerate() {
        let row = i as i32 / cols;
        let col = i as i32 % cols;
        let offset = Vec3::new(
            (col - cols / 2) as f32 * spacing,
            0.0,
            (row - (count + cols - 1) / cols / 2) as f32 * spacing,
        );
        if let Some(q) = world.get_mut::<CommandQueue>(entity) {
            q.replace(Order::MoveTo(target + offset));
        }
    }
}

fn camera_pose(world: &World) -> Option<(Vec3, f32, f32, f32)> {
    let mut q = QueryState::<&RtsCameraController>::new(world);
    let mut result = None;
    q.for_each(world, |c| {
        result = Some((c.pivot, c.altitude, c.yaw, c.pitch))
    });
    result
}

fn screen_to_ndc(pos: Vec2, w: f32, h: f32) -> Vec2 {
    Vec2::new(pos.x / w - 0.5, 0.5 - pos.y / h)
}

fn move_toward(
    world: &mut World,
    entity: Entity,
    pos: Vec3,
    target: Vec3,
    dt: f32,
    stop_dist: f32,
) {
    let delta = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let dist = delta.length();
    if dist <= stop_dist || dist <= 0.001 {
        return;
    }
    let speed = world
        .get::<NavAgent>(entity)
        .map(|a| a.speed)
        .unwrap_or(3.5);
    let step = (speed * dt).min((dist - stop_dist).max(0.0));
    let movement = delta.normalize_or_zero() * step;
    if let Some(t) = world.get_mut::<Transform>(entity) {
        t.translation += movement;
    }
}

fn finish_order(world: &mut World, entity: Entity) {
    if let Some(q) = world.get_mut::<CommandQueue>(entity) {
        q.finish_current();
    }
}

fn add_resource(world: &mut World, faction: u16, kind: ResourceKind, amount: u32) {
    let Some(wallet_entity) = wallet_entity(world, faction) else {
        return;
    };
    if let Some(w) = world.get_mut::<ResourceWallet>(wallet_entity) {
        w.add(kind, amount);
    }
}

fn spend_wallet(world: &mut World, faction: u16, cost: ResourceWallet) -> bool {
    if cost.0 == [0, 0, 0] {
        return true;
    }
    let Some(we) = wallet_entity(world, faction) else {
        return false;
    };
    let Some(wallet) = world.get_mut::<ResourceWallet>(we) else {
        return false;
    };
    for &kind in &RESOURCE_KINDS {
        if wallet.get(kind) < cost.get(kind) {
            return false;
        }
    }
    for &kind in &RESOURCE_KINDS {
        let c = cost.get(kind);
        if c > 0 {
            let _ = wallet.try_spend(kind, c);
        }
    }
    true
}

fn wallet_entity(world: &World, faction: u16) -> Option<Entity> {
    let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
    q.collect(world)
        .into_iter()
        .find(|(_, f, _)| f.0 == faction)
        .map(|(e, _, _)| e)
}

fn safe_spawn_pos(world: &World, rally: Vec3, fallback: Vec3) -> Vec3 {
    if let Some(grid) = world.resource::<WalkGrid>()
        && grid
            .world_to_cell(rally)
            .map(|c| grid.is_walkable(c))
            .unwrap_or(false)
    {
        return Vec3::new(rally.x, 0.5, rally.z);
    }
    Vec3::new(fallback.x, 0.5, fallback.z)
}

fn spawn_produced_unit(world: &mut World, faction: u16, kind: UnitKind, pos: Vec3) -> Entity {
    let prefix = if faction == PLAYER_FACTION {
        "Player"
    } else {
        "Enemy"
    };
    let name = format!("{prefix} {kind:?}");
    let entity = spawn_unit(world, &name, faction, kind, pos);
    let tick = world
        .resource::<forge_core::SimulationTick>()
        .map(|t| t.0)
        .unwrap_or(0);
    push_event(
        world,
        GameplayEvent::Spawn {
            tick,
            entity: entity.index(),
            archetype: format!("{kind:?}"),
        },
    );
    if faction == PLAYER_FACTION
        && let Some(state) = world.resource_mut::<AoeGameState>()
    {
        state.units_trained = state.units_trained.saturating_add(1);
    }
    entity
}

fn objective_alive(world: &World, faction: u16) -> bool {
    let mut q = QueryState::<(Entity, &ObjectiveBuilding)>::new(world);
    q.collect(world).into_iter().any(|(e, obj)| {
        obj.faction == faction
            && world
                .get::<Health>(e)
                .map(|h| !h.is_dead())
                .unwrap_or(false)
    })
}

fn game_running(world: &World) -> bool {
    world
        .resource::<AoeGameState>()
        .map(|s| s.status == MatchStatus::Running)
        .unwrap_or(true)
}

fn elapsed(world: &World) -> f32 {
    world
        .resource::<AoeGameState>()
        .map(|s| s.elapsed)
        .unwrap_or(0.0)
}

fn dt(world: &World) -> f32 {
    world
        .resource::<forge_core::Time>()
        .map(|t| t.delta_seconds())
        .unwrap_or(1.0 / 60.0)
}

fn sync_flags(world: &mut World) {
    let (win, lose) = world
        .resource::<AoeGameState>()
        .map(|s| {
            (
                s.status == MatchStatus::Victory,
                s.status == MatchStatus::Defeat,
            )
        })
        .unwrap_or((false, false));
    if let Some(flags) = world.resource_mut::<Flags>() {
        flags.win = win;
        flags.lose = lose;
    }
}

fn push_event(world: &mut World, event: GameplayEvent) {
    let mut buf = world.remove_resource::<EventBuffer>().unwrap_or_default();
    buf.push(event);
    world.insert_resource(buf);
}

fn mk_wallet(food: u32, wood: u32, gold: u32) -> ResourceWallet {
    ResourceWallet([food, wood, gold])
}

fn resource_label(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Primary => "food",
        ResourceKind::Secondary => "wood",
        ResourceKind::Tertiary => "gold",
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn make_headless_app() -> App {
        let mut app = App::new();
        configure_headless_app(&mut app);
        app
    }

    #[test]
    fn headless_setup_spawns_expected_entities() {
        let mut app = make_headless_app();
        app.step(1);
        let snap = snapshot(app.world());
        assert_eq!(snap.status, MatchStatus::Running);
        assert!(
            snap.units
                .iter()
                .any(|u| u.faction == PLAYER_FACTION && u.kind == UnitKind::Villager)
        );
        assert!(
            snap.units
                .iter()
                .any(|u| u.faction == ENEMY_FACTION && u.kind == UnitKind::Raider)
        );
        assert!(
            snap.structures
                .iter()
                .any(|s| s.kind == StructureKind::TownCenter && s.faction == PLAYER_FACTION)
        );
        assert!(
            snap.structures
                .iter()
                .any(|s| s.kind == StructureKind::Keep && s.faction == ENEMY_FACTION)
        );
        assert!(!snap.resources.is_empty());
    }

    #[test]
    fn player_wallet_starts_populated() {
        let mut app = make_headless_app();
        app.step(1);
        let snap = snapshot(app.world());
        let player_wallet = snap
            .wallets
            .iter()
            .find(|w| w.faction == PLAYER_FACTION)
            .unwrap();
        assert!(player_wallet.food > 0 || player_wallet.wood > 0);
    }

    #[test]
    fn objective_buildings_present_for_both_factions() {
        let mut app = make_headless_app();
        app.step(1);
        let snap = snapshot(app.world());
        assert!(
            snap.structures
                .iter()
                .any(|s| s.objective && s.faction == PLAYER_FACTION)
        );
        assert!(
            snap.structures
                .iter()
                .any(|s| s.objective && s.faction == ENEMY_FACTION)
        );
    }

    #[test]
    fn game_does_not_end_immediately() {
        let mut app = make_headless_app();
        app.step(60); // 1 second
        let snap = snapshot(app.world());
        assert_eq!(snap.status, MatchStatus::Running);
    }

    #[test]
    fn wallet_spend_and_add() {
        let mut wallet = ResourceWallet::default();
        wallet.add(ResourceKind::Primary, 100);
        assert_eq!(wallet.get(ResourceKind::Primary), 100);
        assert!(wallet.try_spend(ResourceKind::Primary, 50));
        assert_eq!(wallet.get(ResourceKind::Primary), 50);
        assert!(!wallet.try_spend(ResourceKind::Primary, 200));
    }

    #[test]
    fn villager_count_stable_after_100_frames() {
        let mut app = make_headless_app();
        app.step(100);
        let snap = snapshot(app.world());
        let villagers = snap
            .units
            .iter()
            .filter(|u| u.kind == UnitKind::Villager)
            .count();
        assert!(
            villagers >= 3,
            "Expected at least 3 villagers, got {villagers}"
        );
    }
}
