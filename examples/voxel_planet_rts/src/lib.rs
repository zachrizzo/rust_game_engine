//! Tiny Empires RTS.
//!
//! A compact but complete RTS scenario used both as a playable example and as
//! an AI-testable game target. The world is a small block-built island with an
//! Age-of-Empires-inspired village economy, villagers, food/wood/gold, military
//! production, enemy pressure, tactical combat, win/lose state, and
//! deterministic headless setup.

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
use forge_terrain::{MeshingMode, VOXEL_WORLD_ENTITY_NAME, VoxelEditOp, VoxelWorldSettings};
use forge_window::{WindowDescriptor, WindowMode};
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use tracing::info;

pub const PLAYER_FACTION: u16 = 1;
pub const ENEMY_FACTION: u16 = 2;
pub const PLANET_SIZE: u32 = 42;
pub const PLANET_RADIUS: f32 = 19.0;

const PLAYER_TOWN_CENTER_POS: Vec3 = Vec3::new(12.0, 0.75, 21.0);
const ENEMY_KEEP_POS: Vec3 = Vec3::new(30.0, 0.75, 21.0);
const ENEMY_RAID_DELAY_SECONDS: f32 = 18.0;
const TINY_EMPIRES_CAMERA_PITCH: f32 = -1.15;
const RESOURCE_KINDS: [ResourceKind; 3] = [
    ResourceKind::Primary,
    ResourceKind::Secondary,
    ResourceKind::Tertiary,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanetUnitKind {
    Villager,
    Spearman,
    Archer,
    Knight,
    Raider,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanetStructureKind {
    TownCenter,
    Barracks,
    ArcheryRange,
    Stable,
    House,
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchStatus {
    Running,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlanetUnit {
    pub kind: PlanetUnitKind,
    pub aggro_radius: f32,
}

impl Component for PlanetUnit {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlanetStructure {
    pub kind: PlanetStructureKind,
}

impl Component for PlanetStructure {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ObjectiveStructure {
    pub faction: u16,
}

impl Component for ObjectiveStructure {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Harvester {
    pub rate_per_second: f32,
    pub radius: f32,
    pub progress: f32,
    pub preferred_kind: Option<ResourceKind>,
}

impl Component for Harvester {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutoProducer {
    pub faction: u16,
    pub unit_kind: PlanetUnitKind,
    pub interval: f32,
    pub timer: f32,
    pub cost: ResourceWallet,
    pub rally: Vec3,
}

impl Component for AutoProducer {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlanetResourceDeposit {
    pub radius: f32,
}

impl Component for PlanetResourceDeposit {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlanetTile {
    pub rim_factor: f32,
}

impl Component for PlanetTile {}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanetRtsState {
    pub status: MatchStatus,
    pub elapsed_seconds: f32,
    pub resources_gathered: u32,
    pub minerals_harvested: u32,
    pub player_units_produced: u32,
    pub enemy_units_produced: u32,
    pub player_kills: u32,
    pub enemy_kills: u32,
}

impl Default for PlanetRtsState {
    fn default() -> Self {
        Self {
            status: MatchStatus::Running,
            elapsed_seconds: 0.0,
            resources_gathered: 0,
            minerals_harvested: 0,
            player_units_produced: 0,
            enemy_units_produced: 0,
            player_kills: 0,
            enemy_kills: 0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanetRtsSnapshot {
    pub status: MatchStatus,
    pub elapsed_seconds: f32,
    pub simulation_tick: u64,
    pub score: i32,
    pub wallets: Vec<WalletSnapshot>,
    pub units: Vec<UnitSnapshot>,
    pub structures: Vec<StructureSnapshot>,
    pub resources: Vec<ResourceSnapshot>,
    pub selected: Vec<u32>,
    pub resources_gathered: u32,
    pub minerals_harvested: u32,
    pub player_units_produced: u32,
    pub enemy_units_produced: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WalletSnapshot {
    pub faction: u16,
    pub food: u32,
    pub wood: u32,
    pub gold: u32,
    pub primary: u32,
    pub secondary: u32,
    pub tertiary: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitSnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub faction: u16,
    pub kind: PlanetUnitKind,
    pub pos: [f32; 3],
    pub health: Option<[f32; 2]>,
    pub selected: bool,
    pub current_order: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StructureSnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub faction: u16,
    pub kind: PlanetStructureKind,
    pub pos: [f32; 3],
    pub health: Option<[f32; 2]>,
    pub objective: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceSnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub kind: ResourceKind,
    pub resource: String,
    pub remaining: u32,
    pub pos: [f32; 3],
}

pub fn configure_rendered_app(app: &mut App) {
    app.insert_resource(WindowDescriptor {
        title: "Forge Engine - Tiny Empires RTS".to_string(),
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
    app.add_plugin(forge_audio::AudioPlugin);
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
    app.insert_resource(PlanetRtsState::default());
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
            pivot: Vec3::new(21.0, 0.0, 21.0),
            height: 72.0,
            pitch: TINY_EMPIRES_CAMERA_PITCH,
            yaw: 0.0,
            pan_speed: 26.0,
            zoom_min: 16.0,
            zoom_max: 140.0,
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
    app.add_system(auto_production_system);
    app.add_system(enemy_ai_system);
    app.add_system(tactical_combat_system);
    app.add_system(damage_application_system);
    app.add_system(victory_system);
    app.add_system(sync_rts_camera_state);
    app.add_system(exit_on_escape);
    app.add_startup_system(setup_world);
}

pub fn setup_world(world: &mut World) {
    spawn_voxel_world_authoring_marker(world);
    let mut grid = WalkGrid::flat(PLANET_SIZE, PLANET_SIZE, 1.0);
    build_planet_surface(world, &mut grid);
    world.insert_resource(grid);

    spawn_camera_and_lighting(world);
    spawn_faction_wallet(world, PLAYER_FACTION, resource_wallet(260, 210, 140));
    spawn_faction_wallet(world, ENEMY_FACTION, resource_wallet(200, 150, 120));
    spawn_player_base(world);
    spawn_enemy_base(world);
    spawn_resource_fields(world);

    info!("Tiny Empires RTS ready");
}

fn spawn_voxel_world_authoring_marker(world: &mut World) {
    let mut settings = VoxelWorldSettings::default();
    settings.meshing_mode = MeshingMode::Blocky;
    settings.chunk_load_radius = 2;
    settings.voxel_size = 1.0;
    settings.world_gen.seed = 1337;
    settings.world_gen.base_height = 8;
    settings.world_gen.height_amplitude = 4;
    settings.world_gen.terrain_frequency = 0.05;
    settings.edits = vec![
        VoxelEditOp::SculptSphere {
            center: [21.0, 0.0, 21.0],
            radius: PLANET_RADIUS,
            material: "grass".to_string(),
            density: 1.0,
        },
        VoxelEditOp::SculptSphere {
            center: [21.0, -2.0, 21.0],
            radius: PLANET_RADIUS + 3.0,
            material: "stone".to_string(),
            density: 1.0,
        },
    ];

    world.spawn((
        EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()),
        settings,
        Transform::default(),
    ));
}

fn build_planet_surface(world: &mut World, grid: &mut WalkGrid) {
    let center = Vec3::new(PLANET_SIZE as f32 * 0.5, 0.0, PLANET_SIZE as f32 * 0.5);
    for z in 0..PLANET_SIZE {
        for x in 0..PLANET_SIZE {
            let pos = Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5);
            let rim_factor =
                ((pos.x - center.x).powi(2) + (pos.z - center.z).powi(2)).sqrt() / PLANET_RADIUS;
            if rim_factor > 1.04 {
                grid.set_walkable((x, z), false);
                continue;
            }

            let height = if rim_factor < 0.72 {
                0.0
            } else if rim_factor < 0.9 {
                -0.65
            } else {
                -1.3
            };
            let walkable = rim_factor <= 0.92;
            grid.set_walkable((x, z), walkable);
            let material = if !walkable {
                "planet_rim"
            } else if is_village_path(x, z) {
                "dirt_path"
            } else if is_crop_tile(x, z) {
                "crop_field"
            } else {
                "terrain_grass"
            };
            world.spawn((
                EntityName(format!("planet_tile_{x}_{z}")),
                PlanetTile { rim_factor },
                Transform {
                    translation: Vec3::new(pos.x, height - 0.5, pos.z),
                    rotation: Quat::IDENTITY,
                    scale: Vec3::new(1.0, 1.0, 1.0),
                },
                MeshRenderer::new("cube").with_material(material),
            ));
        }
    }

    let forest_cells = [
        (20, 15),
        (21, 15),
        (20, 16),
        (21, 16),
        (17, 27),
        (18, 27),
        (26, 14),
        (27, 14),
        (25, 28),
        (26, 28),
    ];
    for (x, z) in forest_cells {
        grid.set_walkable((x, z), false);
        world.spawn((
            EntityName(format!("oak_tree_{x}_{z}")),
            Transform {
                translation: Vec3::new(x as f32 + 0.5, 0.55, z as f32 + 0.5),
                rotation: Quat::IDENTITY,
                scale: Vec3::new(1.15, 2.25, 1.15),
            },
            MeshRenderer::new("cone").with_material("tree_canopy"),
        ));
    }
}

fn is_village_path(x: u32, z: u32) -> bool {
    let east_west = (19..=23).contains(&z) && (11..=31).contains(&x);
    let north_south_player = (10..=14).contains(&x) && (16..=25).contains(&z);
    let north_south_enemy = (29..=32).contains(&x) && (18..=25).contains(&z);
    let resource_path = (8..=21).contains(&x) && (11..=13).contains(&z)
        || (7..=15).contains(&x) && (28..=30).contains(&z);
    east_west || north_south_player || north_south_enemy || resource_path
}

fn is_crop_tile(x: u32, z: u32) -> bool {
    (8..=10).contains(&x) && (18..=20).contains(&z)
        || (13..=15).contains(&x) && (23..=25).contains(&z)
}

fn spawn_camera_and_lighting(world: &mut World) {
    world.spawn(RtsCameraController {
        pivot: Vec3::new(21.0, 0.0, 21.0),
        altitude: 72.0,
        yaw: 0.0,
        pitch: TINY_EMPIRES_CAMERA_PITCH,
        pan_speed: 26.0,
        zoom_speed: 4.5,
        target_altitude: None,
        zoom_smoothing: 14.0,
        zoom_min: 16.0,
        zoom_max: 140.0,
        rotate_speed: 1.5,
    });

    world.spawn((
        Transform::default(),
        Camera {
            is_active: true,
            projection: Projection::Perspective {
                fov: 60.0_f32.to_radians(),
                near: 0.1,
                far: 500.0,
            },
            clear_color: [0.02, 0.026, 0.04, 1.0],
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
            color: [1.0, 0.94, 0.82],
            intensity: 1.35,
            shadows: true,
        },
    ));

    world.spawn((
        Transform::default(),
        AmbientLight {
            color: [0.18, 0.22, 0.28],
            intensity: 0.10,
        },
    ));
}

fn spawn_faction_wallet(world: &mut World, faction: u16, wallet: ResourceWallet) {
    world.spawn((
        EntityName(format!("Faction {faction} Economy")),
        Faction(faction),
        wallet,
    ));
}

fn spawn_player_base(world: &mut World) {
    spawn_structure(
        world,
        "Blue Town Center",
        PLAYER_FACTION,
        PlanetStructureKind::TownCenter,
        PLAYER_TOWN_CENTER_POS,
        520.0,
        Some(ObjectiveStructure {
            faction: PLAYER_FACTION,
        }),
        Some(AutoProducer {
            faction: PLAYER_FACTION,
            unit_kind: PlanetUnitKind::Villager,
            interval: 15.0,
            timer: 8.0,
            cost: resource_wallet(50, 0, 0),
            rally: Vec3::new(14.5, 0.5, 18.5),
        }),
    );
    spawn_structure(
        world,
        "Blue Barracks",
        PLAYER_FACTION,
        PlanetStructureKind::Barracks,
        Vec3::new(13.5, 0.65, 16.5),
        320.0,
        None,
        Some(AutoProducer {
            faction: PLAYER_FACTION,
            unit_kind: PlanetUnitKind::Spearman,
            interval: 14.0,
            timer: 4.0,
            cost: resource_wallet(60, 0, 20),
            rally: Vec3::new(17.0, 0.5, 18.0),
        }),
    );
    spawn_structure(
        world,
        "Blue Archery Range",
        PLAYER_FACTION,
        PlanetStructureKind::ArcheryRange,
        Vec3::new(9.5, 0.55, 16.5),
        260.0,
        None,
        Some(AutoProducer {
            faction: PLAYER_FACTION,
            unit_kind: PlanetUnitKind::Archer,
            interval: 16.0,
            timer: 6.0,
            cost: resource_wallet(0, 45, 25),
            rally: Vec3::new(15.5, 0.5, 20.5),
        }),
    );
    spawn_structure(
        world,
        "Blue Stable",
        PLAYER_FACTION,
        PlanetStructureKind::Stable,
        Vec3::new(14.0, 0.55, 25.0),
        300.0,
        None,
        Some(AutoProducer {
            faction: PLAYER_FACTION,
            unit_kind: PlanetUnitKind::Knight,
            interval: 24.0,
            timer: 12.0,
            cost: resource_wallet(75, 0, 60),
            rally: Vec3::new(17.5, 0.5, 23.0),
        }),
    );
    spawn_structure(
        world,
        "Blue House",
        PLAYER_FACTION,
        PlanetStructureKind::House,
        Vec3::new(9.5, 0.55, 25.0),
        180.0,
        None,
        None,
    );

    for (i, (pos, preference)) in [
        (Vec3::new(10.0, 0.5, 18.5), ResourceKind::Primary),
        (Vec3::new(11.5, 0.5, 17.5), ResourceKind::Secondary),
        (Vec3::new(10.0, 0.5, 23.0), ResourceKind::Primary),
        (Vec3::new(14.0, 0.5, 24.0), ResourceKind::Tertiary),
        (Vec3::new(12.5, 0.5, 24.5), ResourceKind::Secondary),
    ]
    .into_iter()
    .enumerate()
    {
        let villager = spawn_unit(
            world,
            &format!("Villager {}", i + 1),
            PLAYER_FACTION,
            PlanetUnitKind::Villager,
            pos,
        );
        set_gather_preference(world, villager, preference);
    }
    for (i, pos) in [
        Vec3::new(15.5, 0.5, 20.0),
        Vec3::new(16.5, 0.5, 22.0),
        Vec3::new(15.0, 0.5, 24.0),
    ]
    .into_iter()
    .enumerate()
    {
        spawn_unit(
            world,
            &format!("Archer {}", i + 1),
            PLAYER_FACTION,
            PlanetUnitKind::Archer,
            pos,
        );
    }
    spawn_unit(
        world,
        "Knight 1",
        PLAYER_FACTION,
        PlanetUnitKind::Knight,
        Vec3::new(17.5, 0.5, 24.0),
    );
}

fn spawn_enemy_base(world: &mut World) {
    spawn_structure(
        world,
        "Red Keep",
        ENEMY_FACTION,
        PlanetStructureKind::Keep,
        ENEMY_KEEP_POS,
        500.0,
        Some(ObjectiveStructure {
            faction: ENEMY_FACTION,
        }),
        Some(AutoProducer {
            faction: ENEMY_FACTION,
            unit_kind: PlanetUnitKind::Raider,
            interval: 12.0,
            timer: 2.0,
            cost: resource_wallet(45, 0, 20),
            rally: Vec3::new(25.5, 0.5, 21.0),
        }),
    );
    spawn_structure(
        world,
        "Red Barracks",
        ENEMY_FACTION,
        PlanetStructureKind::Barracks,
        Vec3::new(31.5, 0.55, 17.5),
        280.0,
        None,
        Some(AutoProducer {
            faction: ENEMY_FACTION,
            unit_kind: PlanetUnitKind::Raider,
            interval: 15.0,
            timer: 8.0,
            cost: resource_wallet(30, 35, 10),
            rally: Vec3::new(26.0, 0.5, 21.0),
        }),
    );
    spawn_structure(
        world,
        "Red House",
        ENEMY_FACTION,
        PlanetStructureKind::House,
        Vec3::new(31.5, 0.55, 25.0),
        180.0,
        None,
        None,
    );

    for (i, pos) in [
        Vec3::new(27.5, 0.5, 18.5),
        Vec3::new(28.5, 0.5, 21.5),
        Vec3::new(27.0, 0.5, 24.0),
        Vec3::new(31.0, 0.5, 18.0),
    ]
    .into_iter()
    .enumerate()
    {
        spawn_unit(
            world,
            &format!("Enemy Raider {}", i + 1),
            ENEMY_FACTION,
            PlanetUnitKind::Raider,
            pos,
        );
    }
}

fn spawn_resource_fields(world: &mut World) {
    let deposits = [
        (
            "Berry Bushes",
            ResourceKind::Primary,
            Vec3::new(8.0, 0.6, 12.0),
            520,
            "food_resource",
            "sphere",
            Vec3::new(1.35, 1.0, 1.35),
            2.1,
        ),
        (
            "Deer Herd",
            ResourceKind::Primary,
            Vec3::new(7.0, 0.6, 29.0),
            420,
            "food_resource",
            "capsule",
            Vec3::new(1.3, 0.8, 1.3),
            2.1,
        ),
        (
            "North Woodline",
            ResourceKind::Secondary,
            Vec3::new(20.5, 0.6, 9.5),
            720,
            "wood_resource",
            "cone",
            Vec3::new(1.45, 2.0, 1.45),
            2.35,
        ),
        (
            "South Woodline",
            ResourceKind::Secondary,
            Vec3::new(21.5, 0.6, 32.0),
            720,
            "wood_resource",
            "cone",
            Vec3::new(1.45, 2.0, 1.45),
            2.35,
        ),
        (
            "Gold Mine",
            ResourceKind::Tertiary,
            Vec3::new(34.0, 0.6, 13.0),
            620,
            "gold_resource",
            "cube",
            Vec3::new(1.6, 1.2, 1.6),
            2.3,
        ),
        (
            "South Gold Mine",
            ResourceKind::Tertiary,
            Vec3::new(34.5, 0.6, 29.0),
            620,
            "gold_resource",
            "cube",
            Vec3::new(1.6, 1.2, 1.6),
            2.3,
        ),
        (
            "Neutral Berries",
            ResourceKind::Primary,
            Vec3::new(18.5, 0.6, 30.0),
            480,
            "food_resource",
            "sphere",
            Vec3::new(1.25, 1.0, 1.25),
            2.1,
        ),
        (
            "Hill Gold Mine",
            ResourceKind::Tertiary,
            Vec3::new(24.0, 0.6, 11.0),
            540,
            "gold_resource",
            "cube",
            Vec3::new(1.45, 1.1, 1.45),
            2.25,
        ),
        (
            "Village Woodline",
            ResourceKind::Secondary,
            Vec3::new(15.5, 0.6, 29.5),
            640,
            "wood_resource",
            "cone",
            Vec3::new(1.35, 1.9, 1.35),
            2.3,
        ),
    ];

    for (i, (name, kind, pos, remaining, material, mesh, scale, radius)) in
        deposits.into_iter().enumerate()
    {
        spawn_resource_deposit(
            world,
            &format!("{name} {}", i + 1),
            kind,
            pos,
            remaining,
            material,
            mesh,
            scale,
            radius,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn spawn_resource_deposit(
    world: &mut World,
    name: &str,
    kind: ResourceKind,
    pos: Vec3,
    remaining: u32,
    material: &str,
    mesh: &str,
    scale: Vec3,
    radius: f32,
) -> Entity {
    world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale,
        },
        MeshRenderer::new(mesh).with_material(material),
        ResourceNode { kind, remaining },
        PlanetResourceDeposit { radius },
        Selectable { radius: 1.2 },
    ))
}

#[allow(clippy::too_many_arguments)]
fn spawn_structure(
    world: &mut World,
    name: &str,
    faction: u16,
    kind: PlanetStructureKind,
    pos: Vec3,
    health: f32,
    objective: Option<ObjectiveStructure>,
    producer: Option<AutoProducer>,
) -> Entity {
    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale: match kind {
                PlanetStructureKind::TownCenter => Vec3::new(3.1, 2.0, 3.1),
                PlanetStructureKind::Barracks => Vec3::new(2.5, 1.25, 2.5),
                PlanetStructureKind::ArcheryRange => Vec3::new(2.2, 1.15, 2.2),
                PlanetStructureKind::Stable => Vec3::new(2.6, 1.1, 2.2),
                PlanetStructureKind::House => Vec3::new(1.6, 1.45, 1.6),
                PlanetStructureKind::Keep => Vec3::new(2.9, 2.6, 2.9),
            },
        },
        MeshRenderer::new(match kind {
            PlanetStructureKind::TownCenter => "cube",
            PlanetStructureKind::Barracks => "cylinder",
            PlanetStructureKind::ArcheryRange => "capsule",
            PlanetStructureKind::Stable => "cube",
            PlanetStructureKind::House => "cone",
            PlanetStructureKind::Keep => "cylinder",
        })
        .with_material(structure_material(faction, kind)),
        Faction(faction),
        PlanetStructure { kind },
        Health::new(health),
        Selectable { radius: 1.8 },
        Attack::new(8.5, 10.0, 1.25),
    ));
    if let Some(objective) = objective {
        world.insert(entity, objective);
    }
    if let Some(producer) = producer {
        world.insert(entity, producer);
    }
    entity
}

pub fn spawn_unit(
    world: &mut World,
    name: &str,
    faction: u16,
    kind: PlanetUnitKind,
    pos: Vec3,
) -> Entity {
    let (health, attack, speed, radius, mesh, scale, harvester) = match kind {
        PlanetUnitKind::Villager => (
            72.0,
            Attack::new(3.0, 4.0, 1.2),
            4.2,
            0.45,
            "sphere",
            Vec3::new(0.75, 0.75, 0.75),
            Some(Harvester {
                rate_per_second: 7.0,
                radius: 2.35,
                progress: 0.0,
                preferred_kind: None,
            }),
        ),
        PlanetUnitKind::Spearman => (
            115.0,
            Attack::new(5.0, 7.0, 0.85),
            3.8,
            0.52,
            "cylinder",
            Vec3::new(0.75, 1.2, 0.75),
            None,
        ),
        PlanetUnitKind::Archer => (
            105.0,
            Attack::new(5.8, 11.0, 0.9),
            4.0,
            0.5,
            "capsule",
            Vec3::new(0.8, 1.15, 0.8),
            None,
        ),
        PlanetUnitKind::Knight => (
            170.0,
            Attack::new(8.4, 5.5, 1.0),
            4.7,
            0.64,
            "capsule",
            Vec3::new(1.0, 1.25, 1.0),
            None,
        ),
        PlanetUnitKind::Raider => (
            92.0,
            Attack::new(4.8, 4.5, 0.95),
            3.8,
            0.52,
            "cone",
            Vec3::new(0.85, 1.1, 0.85),
            None,
        ),
    };

    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale,
        },
        MeshRenderer::new(mesh).with_material(unit_material(faction, kind)),
        Faction(faction),
        PlanetUnit {
            kind,
            aggro_radius: if faction == ENEMY_FACTION { 8.0 } else { 7.0 },
        },
        RtsUnit {
            faction: faction as u32,
            move_speed: speed,
            selection_radius: radius,
        },
        Selectable { radius },
        NavAgent::new(speed, radius),
        CommandQueue::default(),
        Health::new(health),
        attack,
    ));
    if let Some(harvester) = harvester {
        world.insert(entity, harvester);
    }
    entity
}

fn structure_material(faction: u16, kind: PlanetStructureKind) -> &'static str {
    match (faction, kind) {
        (PLAYER_FACTION, PlanetStructureKind::TownCenter) => "blue_town_center",
        (PLAYER_FACTION, PlanetStructureKind::Barracks) => "blue_barracks",
        (PLAYER_FACTION, PlanetStructureKind::ArcheryRange) => "blue_archery_range",
        (PLAYER_FACTION, PlanetStructureKind::Stable) => "blue_stable",
        (PLAYER_FACTION, PlanetStructureKind::House) => "blue_house",
        (PLAYER_FACTION, PlanetStructureKind::Keep) => "blue_keep",
        (ENEMY_FACTION, PlanetStructureKind::Keep) => "red_keep",
        (ENEMY_FACTION, PlanetStructureKind::Barracks) => "red_barracks",
        (ENEMY_FACTION, PlanetStructureKind::House) => "red_house",
        (ENEMY_FACTION, _) => "red_structure",
        _ => "neutral",
    }
}

fn unit_material(faction: u16, kind: PlanetUnitKind) -> &'static str {
    match (faction, kind) {
        (PLAYER_FACTION, PlanetUnitKind::Villager) => "blue_villager",
        (PLAYER_FACTION, PlanetUnitKind::Spearman) => "blue_spearman",
        (PLAYER_FACTION, PlanetUnitKind::Archer) => "blue_archer",
        (PLAYER_FACTION, PlanetUnitKind::Knight) => "blue_knight",
        (ENEMY_FACTION, PlanetUnitKind::Raider) => "enemy_raider",
        (ENEMY_FACTION, _) => "red_unit",
        _ => "neutral",
    }
}

fn set_gather_preference(world: &mut World, entity: Entity, kind: ResourceKind) {
    if let Some(harvester) = world.get_mut::<Harvester>(entity) {
        harvester.preferred_kind = Some(kind);
    }
}

#[derive(Debug, Clone, Copy)]
enum PlayerCommandTarget {
    Ground(Vec3),
    Resource(Entity, Vec3),
    Enemy(Entity, Vec3),
}

fn player_command_system(world: &mut World) {
    let (rmb_just_pressed, mouse_pos) = {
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
    if !rmb_just_pressed {
        return;
    }

    let Some((pivot, altitude, yaw, pitch)) = rts_camera_pose(world) else {
        return;
    };
    let ground_target = unproject_to_ground(
        pivot,
        altitude,
        yaw,
        pitch,
        screen_to_ndc(mouse_pos),
        60.0_f32.to_radians(),
        0.0,
    );

    let selected_units = selected_player_units(world);
    if selected_units.is_empty() {
        return;
    }

    match pick_player_command_target(world, ground_target)
        .unwrap_or(PlayerCommandTarget::Ground(ground_target))
    {
        PlayerCommandTarget::Ground(target) => {
            issue_formation_move(world, &selected_units, target);
        }
        PlayerCommandTarget::Resource(deposit, deposit_pos) => {
            let mut gatherers = 0usize;
            for entity in &selected_units {
                if world.has::<Harvester>(*entity) {
                    if let Some(queue) = world.get_mut::<CommandQueue>(*entity) {
                        queue.replace(Order::Gather(deposit));
                        gatherers += 1;
                    }
                }
            }
            if gatherers == 0 {
                issue_formation_move(world, &selected_units, deposit_pos);
            }
        }
        PlayerCommandTarget::Enemy(enemy, enemy_pos) => {
            for entity in &selected_units {
                if world.has::<Attack>(*entity) {
                    if let Some(queue) = world.get_mut::<CommandQueue>(*entity) {
                        queue.replace(Order::Attack(enemy));
                    }
                } else if let Some(queue) = world.get_mut::<CommandQueue>(*entity) {
                    queue.replace(Order::MoveTo(enemy_pos));
                }
            }
        }
    }
}

fn player_training_system(world: &mut World) {
    let train_pressed = world
        .resource::<InputState>()
        .map(|input| input.key_just_pressed(KeyCode::T) && !input.viewport_consumed())
        .unwrap_or(false);
    if !train_pressed || !match_running(world) {
        return;
    }

    let selected = world
        .resource::<SelectionSet>()
        .map(|set| set.entities().to_vec())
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
        let spawn_pos = nearest_spawn_position(world, producer.rally, structure_pos);
        spawn_produced_unit(world, PLAYER_FACTION, producer.unit_kind, spawn_pos);
        return;
    }
}

fn selected_player_units(world: &World) -> Vec<Entity> {
    world
        .resource::<SelectionSet>()
        .map(|set| {
            set.entities()
                .iter()
                .copied()
                .filter(|entity| {
                    world.has::<CommandQueue>(*entity)
                        && world
                            .get::<Faction>(*entity)
                            .map(|faction| faction.0 == PLAYER_FACTION)
                            .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default()
}

fn pick_player_command_target(world: &World, ground_target: Vec3) -> Option<PlayerCommandTarget> {
    let mut q = QueryState::<(
        Entity,
        &Transform,
        &Selectable,
        Option<&ResourceNode>,
        Option<&Faction>,
    )>::new(world);
    let mut best_resource: Option<(Entity, Vec3, f32)> = None;
    let mut best_enemy: Option<(Entity, Vec3, f32)> = None;

    for (entity, transform, selectable, resource, faction) in q.collect(world) {
        let pos = transform.translation;
        let dist = Vec3::new(ground_target.x - pos.x, 0.0, ground_target.z - pos.z).length();
        let pick_radius = selectable.radius.max(1.0) + 1.25;
        if dist > pick_radius {
            continue;
        }

        if resource.is_some() {
            if best_resource
                .map(|(_, _, best_dist)| dist < best_dist)
                .unwrap_or(true)
            {
                best_resource = Some((entity, pos, dist));
            }
        } else if faction
            .map(|target_faction| target_faction.0 == ENEMY_FACTION)
            .unwrap_or(false)
            && best_enemy
                .map(|(_, _, best_dist)| dist < best_dist)
                .unwrap_or(true)
        {
            best_enemy = Some((entity, pos, dist));
        }
    }

    best_resource
        .map(|(entity, pos, _)| PlayerCommandTarget::Resource(entity, pos))
        .or_else(|| best_enemy.map(|(entity, pos, _)| PlayerCommandTarget::Enemy(entity, pos)))
}

fn issue_formation_move(world: &mut World, selected: &[Entity], target: Vec3) {
    let count = selected.len() as i32;
    let cols = (count as f32).sqrt().ceil() as i32;
    let spacing = 1.5_f32;
    for (i, entity) in selected.iter().copied().enumerate() {
        let row = i as i32 / cols;
        let col = i as i32 % cols;
        let offset = Vec3::new(
            (col - cols / 2) as f32 * spacing,
            0.0,
            (row - (count + cols - 1) / cols / 2) as f32 * spacing,
        );
        if let Some(queue) = world.get_mut::<CommandQueue>(entity) {
            queue.replace(Order::MoveTo(target + offset));
        }
    }
}

fn rts_camera_pose(world: &World) -> Option<(Vec3, f32, f32, f32)> {
    let mut q = QueryState::<&RtsCameraController>::new(world);
    let mut result = None;
    q.for_each(world, |ctrl| {
        result = Some((ctrl.pivot, ctrl.altitude, ctrl.yaw, ctrl.pitch));
    });
    result
}

fn screen_to_ndc(screen_pos: Vec2) -> Vec2 {
    Vec2::new(screen_pos.x / 1280.0 - 0.5, 0.5 - screen_pos.y / 720.0)
}

fn sync_rts_camera_state(world: &mut World) {
    let cam_data = {
        let mut q = QueryState::<&RtsCameraController>::new(world);
        let mut result = None;
        q.for_each(world, |ctrl| {
            result = Some((ctrl.pivot, ctrl.altitude, ctrl.yaw, ctrl.pitch));
        });
        result
    };

    if let Some((pivot, altitude, yaw, pitch)) = cam_data {
        if let Some(state) = world.resource_mut::<GameCameraState>() {
            state.active = true;
            state.mode = GameCameraMode::TopDown;
            state.top_down.pivot = pivot;
            state.top_down.height = altitude;
            state.top_down.yaw = yaw;
            state.top_down.pitch = pitch;
        }
    }
}

fn exit_on_escape(world: &mut World) {
    let pressed = world
        .resource::<InputState>()
        .map(|i| i.key_pressed(KeyCode::Escape))
        .unwrap_or(false);
    if pressed {
        world.insert_resource(AppExit);
    }
}

fn auto_harvest_system(world: &mut World) {
    if !match_running(world) {
        return;
    }
    let dt = delta_seconds(world);

    let harvesters = {
        let mut q = QueryState::<(Entity, &Transform, &Faction, &Harvester)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, f, h)| (e, t.translation, f.0, h.radius, h.rate_per_second))
            .collect::<Vec<_>>()
    };

    let mut harvested_total = 0u32;
    for (entity, pos, faction, radius, rate) in harvesters {
        let order = world
            .get_mut::<CommandQueue>(entity)
            .and_then(|queue| queue.advance().cloned());
        let Some(Order::Gather(deposit)) = order else {
            continue;
        };

        let Some((deposit_pos, kind, remaining)) = world
            .get::<Transform>(deposit)
            .zip(world.get::<ResourceNode>(deposit))
            .map(|(transform, node)| (transform.translation, node.kind, node.remaining))
        else {
            finish_current_order(world, entity);
            continue;
        };
        if remaining == 0 {
            finish_current_order(world, entity);
            continue;
        }

        let distance = pos.distance(deposit_pos);
        if distance > radius {
            move_entity_toward(world, entity, pos, deposit_pos, dt, radius * 0.85);
            continue;
        }

        let amount = {
            let Some(harvester) = world.get_mut::<Harvester>(entity) else {
                continue;
            };
            harvester.progress += rate * dt;
            let whole = harvester.progress.floor() as u32;
            if whole > 0 {
                harvester.progress -= whole as f32;
            }
            whole.min(remaining)
        };

        if amount == 0 {
            continue;
        }
        if let Some(node) = world.get_mut::<ResourceNode>(deposit) {
            node.remaining = node.remaining.saturating_sub(amount);
        }
        add_resource(world, faction, kind, amount);
        if faction == PLAYER_FACTION {
            harvested_total = harvested_total.saturating_add(amount);
        }
    }

    if harvested_total > 0 {
        if let Some(state) = world.resource_mut::<PlanetRtsState>() {
            state.resources_gathered = state.resources_gathered.saturating_add(harvested_total);
            state.minerals_harvested = state.minerals_harvested.saturating_add(harvested_total);
        }
    }
}

fn auto_production_system(world: &mut World) {
    if !match_running(world) {
        return;
    }
    let dt = delta_seconds(world);
    let producers = {
        let mut q = QueryState::<(Entity, &Transform, &AutoProducer)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, p)| (e, t.translation, *p))
            .collect::<Vec<_>>()
    };

    let mut spawn_jobs = Vec::new();
    for (entity, structure_pos, producer) in producers {
        if producer.faction == PLAYER_FACTION {
            continue;
        }
        let ready = {
            let Some(current) = world.get_mut::<AutoProducer>(entity) else {
                continue;
            };
            current.timer += dt;
            if current.timer < current.interval {
                false
            } else {
                current.timer = 0.0;
                true
            }
        };
        if !ready {
            continue;
        }

        if spend_wallet(world, producer.faction, producer.cost) {
            let spawn_pos = nearest_spawn_position(world, producer.rally, structure_pos);
            spawn_jobs.push((producer.faction, producer.unit_kind, spawn_pos));
        }
    }

    for (faction, kind, pos) in spawn_jobs {
        spawn_produced_unit(world, faction, kind, pos);
    }
}

fn enemy_ai_system(world: &mut World) {
    if !match_running(world) {
        return;
    }
    if match_elapsed_seconds(world) < ENEMY_RAID_DELAY_SECONDS {
        return;
    }
    let player_targets = collect_hostile_targets(world, ENEMY_FACTION);
    if player_targets.is_empty() {
        return;
    }
    let enemy_units = {
        let mut q =
            QueryState::<(Entity, &Transform, &Faction, &PlanetUnit, &NavAgent)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, faction, _, _)| faction.0 == ENEMY_FACTION)
            .map(|(e, t, _, _, agent)| (e, t.translation, agent.is_idle()))
            .collect::<Vec<_>>()
    };

    for (entity, pos, idle) in enemy_units {
        if !idle {
            continue;
        }
        let Some(target) = nearest_target(pos, &player_targets) else {
            continue;
        };
        if let Some(queue) = world.get_mut::<CommandQueue>(entity) {
            queue.replace(Order::MoveTo(target.pos));
        }
    }
}

fn tactical_combat_system(world: &mut World) {
    if !match_running(world) {
        return;
    }
    let now = match_elapsed_seconds(world);
    let dt = delta_seconds(world);
    let attackers = {
        let mut q =
            QueryState::<(Entity, &Transform, &Faction, &Attack, Option<&CommandQueue>)>::new(
                world,
            );
        q.collect(world)
            .into_iter()
            .map(|(e, t, f, a, q)| (e, t.translation, f.0, *a, q.and_then(order_attack_target)))
            .collect::<Vec<_>>()
    };

    let mut damage = Vec::new();
    for (entity, pos, faction, attack, explicit_target) in attackers {
        if !attack.ready(now) {
            continue;
        }
        let target = explicit_target
            .and_then(|target_entity| attack_target_info(world, faction, target_entity))
            .or_else(|| {
                let targets = collect_hostile_targets(world, faction);
                nearest_target(pos, &targets)
            });
        let Some(target) = target else { continue };
        let distance = pos.distance(target.pos);
        if distance <= attack.range {
            damage.push(DamageEvent {
                target: target.entity,
                amount: attack.damage,
                source: Some(entity),
            });
            if let Some(attack_mut) = world.get_mut::<Attack>(entity) {
                attack_mut.last_fired = now;
            }
        } else if explicit_target.is_some() {
            move_entity_toward(world, entity, pos, target.pos, dt, attack.range * 0.85);
        } else if distance <= unit_aggro_radius(world, entity) {
            if faction != ENEMY_FACTION {
                continue;
            }
            if world.has::<NavAgent>(entity) {
                if let Some(queue) = world.get_mut::<CommandQueue>(entity) {
                    if queue.current.is_none() {
                        queue.replace(Order::MoveTo(target.pos));
                    }
                }
            }
        }
    }

    if damage.is_empty() {
        return;
    }
    let mut existing = world
        .remove_resource::<Vec<DamageEvent>>()
        .unwrap_or_default();
    existing.extend(damage);
    world.insert_resource(existing);
}

fn victory_system(world: &mut World) {
    let dt = delta_seconds(world);
    if let Some(state) = world.resource_mut::<PlanetRtsState>() {
        if state.status != MatchStatus::Running {
            sync_flags(world);
            return;
        }
        state.elapsed_seconds += dt;
    }

    let player_core_alive = objective_alive(world, PLAYER_FACTION);
    let enemy_core_alive = objective_alive(world, ENEMY_FACTION);
    let new_status = match (player_core_alive, enemy_core_alive) {
        (true, true) => MatchStatus::Running,
        (true, false) => MatchStatus::Victory,
        (false, true) | (false, false) => MatchStatus::Defeat,
    };

    if new_status != MatchStatus::Running {
        if let Some(state) = world.resource_mut::<PlanetRtsState>() {
            state.status = new_status;
        }
        let event = match new_status {
            MatchStatus::Victory => GameplayEvent::Win { tick: tick(world) },
            MatchStatus::Defeat => GameplayEvent::Lose { tick: tick(world) },
            MatchStatus::Running => return,
        };
        push_gameplay_event(world, event);
    }
    sync_flags(world);
}

pub fn snapshot(world: &World) -> PlanetRtsSnapshot {
    let state = world
        .resource::<PlanetRtsState>()
        .cloned()
        .unwrap_or_default();
    let selected = world
        .resource::<SelectionSet>()
        .map(|set| set.entities().iter().map(|e| e.index()).collect::<Vec<_>>())
        .unwrap_or_default();

    PlanetRtsSnapshot {
        status: state.status,
        elapsed_seconds: state.elapsed_seconds,
        simulation_tick: world
            .resource::<forge_core::SimulationTick>()
            .map(|tick| tick.0)
            .unwrap_or(0),
        score: score(world),
        wallets: snapshot_wallets(world),
        units: snapshot_units(world),
        structures: snapshot_structures(world),
        resources: snapshot_resources(world),
        selected,
        resources_gathered: state.resources_gathered,
        minerals_harvested: state.minerals_harvested,
        player_units_produced: state.player_units_produced,
        enemy_units_produced: state.enemy_units_produced,
    }
}

fn snapshot_wallets(world: &World) -> Vec<WalletSnapshot> {
    let mut q = QueryState::<(&Faction, &ResourceWallet)>::new(world);
    let mut wallets = q
        .collect(world)
        .into_iter()
        .map(|(faction, wallet)| {
            let food = wallet.get(ResourceKind::Primary);
            let wood = wallet.get(ResourceKind::Secondary);
            let gold = wallet.get(ResourceKind::Tertiary);
            WalletSnapshot {
                faction: faction.0,
                food,
                wood,
                gold,
                primary: food,
                secondary: wood,
                tertiary: gold,
            }
        })
        .collect::<Vec<_>>();
    wallets.sort_by_key(|wallet| wallet.faction);
    wallets
}

fn snapshot_units(world: &World) -> Vec<UnitSnapshot> {
    let selected = world
        .resource::<SelectionSet>()
        .map(|set| set.entities().to_vec())
        .unwrap_or_default();
    let mut q = QueryState::<(Entity, &Transform, &Faction, &PlanetUnit)>::new(world);
    let mut units = q
        .collect(world)
        .into_iter()
        .map(|(entity, transform, faction, unit)| UnitSnapshot {
            id: entity.index(),
            name: world.get::<EntityName>(entity).map(|name| name.0.clone()),
            faction: faction.0,
            kind: unit.kind,
            pos: vec3_to_array(transform.translation),
            health: world.get::<Health>(entity).map(|h| [h.current, h.max]),
            selected: selected.contains(&entity),
            current_order: world.get::<CommandQueue>(entity).and_then(order_name),
        })
        .collect::<Vec<_>>();
    units.sort_by_key(|unit| unit.id);
    units
}

fn snapshot_structures(world: &World) -> Vec<StructureSnapshot> {
    let mut q = QueryState::<(Entity, &Transform, &Faction, &PlanetStructure)>::new(world);
    let mut structures = q
        .collect(world)
        .into_iter()
        .map(
            |(entity, transform, faction, structure)| StructureSnapshot {
                id: entity.index(),
                name: world.get::<EntityName>(entity).map(|name| name.0.clone()),
                faction: faction.0,
                kind: structure.kind,
                pos: vec3_to_array(transform.translation),
                health: world.get::<Health>(entity).map(|h| [h.current, h.max]),
                objective: world.has::<ObjectiveStructure>(entity),
            },
        )
        .collect::<Vec<_>>();
    structures.sort_by_key(|structure| structure.id);
    structures
}

fn snapshot_resources(world: &World) -> Vec<ResourceSnapshot> {
    let mut q = QueryState::<(Entity, &Transform, &ResourceNode)>::new(world);
    let mut resources = q
        .collect(world)
        .into_iter()
        .map(|(entity, transform, node)| ResourceSnapshot {
            id: entity.index(),
            name: world.get::<EntityName>(entity).map(|name| name.0.clone()),
            kind: node.kind,
            resource: resource_label(node.kind).to_string(),
            remaining: node.remaining,
            pos: vec3_to_array(transform.translation),
        })
        .collect::<Vec<_>>();
    resources.sort_by_key(|resource| resource.id);
    resources
}

#[derive(Debug, Clone, Copy)]
struct TargetInfo {
    entity: Entity,
    pos: Vec3,
}

fn collect_hostile_targets(world: &World, faction: u16) -> Vec<TargetInfo> {
    let mut q = QueryState::<(Entity, &Transform, &Faction, &Health)>::new(world);
    q.collect(world)
        .into_iter()
        .filter(|(entity, _, other_faction, health)| {
            *entity != Entity::PLACEHOLDER && other_faction.0 != faction && !health.is_dead()
        })
        .map(|(entity, transform, _, _)| TargetInfo {
            entity,
            pos: transform.translation,
        })
        .collect()
}

fn nearest_target(pos: Vec3, targets: &[TargetInfo]) -> Option<TargetInfo> {
    targets.iter().copied().min_by(|a, b| {
        pos.distance_squared(a.pos)
            .partial_cmp(&pos.distance_squared(b.pos))
            .unwrap_or(std::cmp::Ordering::Equal)
    })
}

fn attack_target_info(world: &World, attacker_faction: u16, target: Entity) -> Option<TargetInfo> {
    let faction = world.get::<Faction>(target)?;
    if faction.0 == attacker_faction {
        return None;
    }
    let health = world.get::<Health>(target)?;
    if health.is_dead() {
        return None;
    }
    let transform = world.get::<Transform>(target)?;
    Some(TargetInfo {
        entity: target,
        pos: transform.translation,
    })
}

fn order_attack_target(queue: &CommandQueue) -> Option<Entity> {
    match queue.current.as_ref() {
        Some(Order::Attack(target)) => Some(*target),
        _ => None,
    }
}

fn finish_current_order(world: &mut World, entity: Entity) {
    if let Some(queue) = world.get_mut::<CommandQueue>(entity) {
        queue.finish_current();
    }
}

fn move_entity_toward(
    world: &mut World,
    entity: Entity,
    pos: Vec3,
    target: Vec3,
    dt: f32,
    stop_distance: f32,
) {
    let flat_delta = Vec3::new(target.x - pos.x, 0.0, target.z - pos.z);
    let distance = flat_delta.length();
    if distance <= stop_distance || distance <= 0.001 {
        return;
    }
    let speed = world
        .get::<NavAgent>(entity)
        .map(|agent| agent.speed)
        .unwrap_or(3.5);
    let step = (speed * dt).min((distance - stop_distance).max(0.0));
    let movement = flat_delta.normalize_or_zero() * step;
    if let Some(transform) = world.get_mut::<Transform>(entity) {
        transform.translation += movement;
    }
}

fn spawn_produced_unit(world: &mut World, faction: u16, kind: PlanetUnitKind, pos: Vec3) -> Entity {
    let prefix = if faction == PLAYER_FACTION {
        "Player"
    } else {
        "Enemy"
    };
    let entity = spawn_unit(world, &format!("{prefix} {kind:?}"), faction, kind, pos);
    push_gameplay_event(
        world,
        GameplayEvent::Spawn {
            tick: tick(world),
            entity: entity.index(),
            archetype: format!("{kind:?}"),
        },
    );
    if let Some(state) = world.resource_mut::<PlanetRtsState>() {
        if faction == PLAYER_FACTION {
            state.player_units_produced = state.player_units_produced.saturating_add(1);
        } else {
            state.enemy_units_produced = state.enemy_units_produced.saturating_add(1);
        }
    }
    entity
}

fn add_resource(world: &mut World, faction: u16, kind: ResourceKind, amount: u32) {
    let Some(wallet_entity) = wallet_entity(world, faction) else {
        return;
    };
    if let Some(wallet) = world.get_mut::<ResourceWallet>(wallet_entity) {
        wallet.add(kind, amount);
    }
}

fn spend_wallet(world: &mut World, faction: u16, cost: ResourceWallet) -> bool {
    if cost.0 == [0, 0, 0] {
        return true;
    }
    let Some(wallet_entity) = wallet_entity(world, faction) else {
        return false;
    };
    let Some(wallet) = world.get_mut::<ResourceWallet>(wallet_entity) else {
        return false;
    };
    if RESOURCE_KINDS
        .iter()
        .any(|&kind| wallet.get(kind) < cost.get(kind))
    {
        return false;
    }
    for kind in RESOURCE_KINDS {
        let amount = cost.get(kind);
        if amount > 0 {
            let _ = wallet.try_spend(kind, amount);
        }
    }
    true
}

fn wallet_entity(world: &World, faction: u16) -> Option<Entity> {
    let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
    q.collect(world)
        .into_iter()
        .find(|(_, entity_faction, _)| entity_faction.0 == faction)
        .map(|(entity, _, _)| entity)
}

fn nearest_spawn_position(world: &World, rally: Vec3, fallback: Vec3) -> Vec3 {
    let grid = world.resource::<WalkGrid>();
    if let Some(grid) = grid {
        if grid
            .world_to_cell(rally)
            .map(|cell| grid.is_walkable(cell))
            .unwrap_or(false)
        {
            return Vec3::new(rally.x, 0.5, rally.z);
        }
    }
    Vec3::new(fallback.x, 0.5, fallback.z)
}

fn objective_alive(world: &World, faction: u16) -> bool {
    let mut q = QueryState::<(Entity, &ObjectiveStructure)>::new(world);
    q.collect(world).into_iter().any(|(entity, objective)| {
        objective.faction == faction
            && world
                .get::<Health>(entity)
                .map(|health| !health.is_dead())
                .unwrap_or(false)
    })
}

fn unit_aggro_radius(world: &World, entity: Entity) -> f32 {
    world
        .get::<PlanetUnit>(entity)
        .map(|unit| unit.aggro_radius)
        .unwrap_or(0.0)
}

fn match_running(world: &World) -> bool {
    world
        .resource::<PlanetRtsState>()
        .map(|state| state.status == MatchStatus::Running)
        .unwrap_or(true)
}

fn sync_flags(world: &mut World) {
    let status = world
        .resource::<PlanetRtsState>()
        .map(|state| state.status)
        .unwrap_or(MatchStatus::Running);
    let score = score(world);
    if let Some(flags) = world.resource_mut::<Flags>() {
        flags.win = status == MatchStatus::Victory;
        flags.lose = status == MatchStatus::Defeat;
        flags.score = score;
    }
}

fn score(world: &World) -> i32 {
    let Some(state) = world.resource::<PlanetRtsState>() else {
        return 0;
    };
    state.resources_gathered as i32 + state.player_units_produced as i32 * 25
        - state.enemy_units_produced as i32 * 10
}

fn push_gameplay_event(world: &mut World, event: GameplayEvent) {
    let mut events = world.remove_resource::<EventBuffer>().unwrap_or_default();
    events.push(event);
    world.insert_resource(events);
}

fn delta_seconds(world: &World) -> f32 {
    world
        .resource::<forge_core::Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0)
}

fn match_elapsed_seconds(world: &World) -> f32 {
    world
        .resource::<PlanetRtsState>()
        .map(|state| state.elapsed_seconds)
        .unwrap_or(0.0)
}

fn tick(world: &World) -> u64 {
    world
        .resource::<forge_core::SimulationTick>()
        .map(|tick| tick.0)
        .unwrap_or(0)
}

fn vec3_to_array(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn resource_wallet(food: u32, wood: u32, gold: u32) -> ResourceWallet {
    ResourceWallet([food, wood, gold])
}

fn resource_label(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::Primary => "food",
        ResourceKind::Secondary => "wood",
        ResourceKind::Tertiary => "gold",
    }
}

fn order_name(queue: &CommandQueue) -> Option<String> {
    queue.current.as_ref().map(|order| match order {
        Order::MoveTo(_) => "MoveTo".to_string(),
        Order::AttackMove(_) => "AttackMove".to_string(),
        Order::Attack(_) => "Attack".to_string(),
        Order::Gather(_) => "Gather".to_string(),
        Order::Build(_) => "Build".to_string(),
        Order::Hold => "Hold".to_string(),
        Order::Stop => "Stop".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_input::state::RawInputEvent;

    #[test]
    fn headless_setup_spawns_core_rts_entities() {
        let mut app = App::new();
        configure_headless_app(&mut app);
        app.step(1);
        let snapshot = snapshot(app.world());
        assert_eq!(snapshot.status, MatchStatus::Running);
        assert!(snapshot
            .units
            .iter()
            .any(|unit| unit.faction == PLAYER_FACTION && unit.kind == PlanetUnitKind::Villager));
        assert!(
            snapshot
                .units
                .iter()
                .any(|unit| unit.faction == PLAYER_FACTION && unit.kind == PlanetUnitKind::Archer)
        );
        assert!(
            snapshot
                .units
                .iter()
                .any(|unit| unit.faction == ENEMY_FACTION && unit.kind == PlanetUnitKind::Raider)
        );
        assert!(
            snapshot
                .structures
                .iter()
                .any(|structure| structure.kind == PlanetStructureKind::TownCenter)
        );
        assert!(
            snapshot
                .structures
                .iter()
                .any(|structure| structure.kind == PlanetStructureKind::Keep)
        );
        assert_eq!(snapshot.resources.len(), 9);
        assert!(
            snapshot
                .resources
                .iter()
                .any(|resource| resource.resource == "food")
        );
        assert!(
            snapshot
                .resources
                .iter()
                .any(|resource| resource.resource == "wood")
        );
        assert!(
            snapshot
                .resources
                .iter()
                .any(|resource| resource.resource == "gold")
        );
        assert!(
            snapshot
                .units
                .iter()
                .filter(|unit| unit.faction == PLAYER_FACTION)
                .all(|unit| unit.current_order.is_none())
        );
    }

    #[test]
    fn villagers_gather_only_after_player_order() {
        let mut app = App::new();
        configure_headless_app(&mut app);
        app.step(1);

        let idle_snapshot = snapshot(app.world());
        assert_eq!(idle_snapshot.resources_gathered, 0);
        assert!(
            idle_snapshot
                .units
                .iter()
                .filter(|unit| unit.faction == PLAYER_FACTION)
                .all(|unit| unit.current_order.is_none())
        );

        let villager = first_player_unit(app.world(), PlanetUnitKind::Villager);
        let food = first_resource(app.world(), ResourceKind::Primary);
        app.world_mut()
            .get_mut::<CommandQueue>(villager)
            .expect("villager has command queue")
            .replace(Order::Gather(food));

        app.step(240);
        let snapshot = snapshot(app.world());
        assert!(snapshot.resources_gathered > 0);
        assert!(snapshot.minerals_harvested > 0);
        let player_wallet = snapshot
            .wallets
            .iter()
            .find(|wallet| wallet.faction == PLAYER_FACTION)
            .expect("player wallet exists");
        assert_eq!(player_wallet.food, player_wallet.primary);
        assert_eq!(player_wallet.wood, player_wallet.secondary);
        assert_eq!(player_wallet.gold, player_wallet.tertiary);
        assert!(player_wallet.food > 260 || player_wallet.wood > 210 || player_wallet.gold > 140);
    }

    #[test]
    fn selected_player_building_trains_on_command() {
        let mut app = App::new();
        configure_headless_app(&mut app);
        app.step(1);
        let starting = snapshot(app.world());
        let town_center = first_player_structure(app.world(), PlanetStructureKind::TownCenter);
        app.world_mut()
            .resource_mut::<SelectionSet>()
            .expect("selection set exists")
            .replace([town_center]);
        app.world_mut()
            .resource_mut::<InputState>()
            .expect("input state exists")
            .process_event(&RawInputEvent::KeyPressed(KeyCode::T));
        app.step(1);
        let ending = snapshot(app.world());

        assert!(ending.player_units_produced > starting.player_units_produced);
        assert!(ending.units.len() > starting.units.len());
        let player_wallet = ending
            .wallets
            .iter()
            .find(|wallet| wallet.faction == PLAYER_FACTION)
            .expect("player wallet exists");
        assert!(player_wallet.food < 260);
    }

    #[test]
    fn enemy_production_remains_automated_pressure() {
        let mut app = App::new();
        configure_headless_app(&mut app);
        app.step(1);
        let starting = snapshot(app.world());
        app.step(960);
        let ending = snapshot(app.world());

        assert!(ending.enemy_units_produced > starting.enemy_units_produced);
        assert_eq!(ending.player_units_produced, starting.player_units_produced);
    }

    fn first_player_unit(world: &World, kind: PlanetUnitKind) -> Entity {
        let mut q = QueryState::<(Entity, &Faction, &PlanetUnit)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(_, faction, unit)| faction.0 == PLAYER_FACTION && unit.kind == kind)
            .map(|(entity, _, _)| entity)
            .expect("player unit exists")
    }

    fn first_player_structure(world: &World, kind: PlanetStructureKind) -> Entity {
        let mut q = QueryState::<(Entity, &Faction, &PlanetStructure)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(_, faction, structure)| faction.0 == PLAYER_FACTION && structure.kind == kind)
            .map(|(entity, _, _)| entity)
            .expect("player structure exists")
    }

    fn first_resource(world: &World, kind: ResourceKind) -> Entity {
        let mut q = QueryState::<(Entity, &ResourceNode)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(_, resource)| resource.kind == kind)
            .map(|(entity, _)| entity)
            .expect("resource exists")
    }
}
