//! Forge Bladeguard.
//!
//! A real game target built on the Forge engine rather than an example crate:
//! first-person movement, mouse-look, sword combat, shield-brother allies,
//! melee enemies, pickups, combat state, win/lose conditions, snapshots, and
//! headless controls for agents.

use std::collections::BTreeMap;

use forge_app::{App, AppExit, PlayMode, PlayModeState, TimeScale, stage_label};
use forge_audio::{SoundDefinition, SoundEventQueue, SoundLibrary};
use forge_core::{SimulationTick, Time};
use forge_ecs::{Component, Entity, QueryState, World};
use forge_gameplay::{
    DamageEvent, Health,
    controllers::fps::character_controller_system as forge_character_controller_system,
};
use forge_input::{InputMap, InputState, KeyCode, MouseButton, default_player_bindings};
use forge_math::Transform;
use forge_observe::{
    Flags,
    events::{EventBuffer, GameplayEvent},
};
use forge_physics::{
    CameraMode, CharacterController, Collider, ColliderShape, PhysicsActive, PhysicsPlugin,
    PlayerClass, RigidBody, RigidBodyType, SpawnPlayerOpts, Velocity, camera_obs_bridge_system,
    character_obs_bridge_system, ground_detection_system, physics_update_system,
    spawn_player_entity,
};
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, MaterialProperties,
    MaterialRegistry, MeshRenderer, Projection, RenderPlugin, game_camera_system,
    rotation_from_yaw_pitch,
};
use forge_scene::EntityName;
use forge_ui::HudState;
use forge_window::{WindowDescriptor, WindowMode, WindowState};
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};
use tracing::{info, warn};

pub const PLAYER_HEALTH: f32 = 150.0;
pub const SWORD_DAMAGE: f32 = 52.0;
pub const SWORD_RANGE: f32 = 4.4;
pub const SWORD_COOLDOWN_SECONDS: f32 = 0.46;
pub const STAMINA_MAX: u32 = 100;
pub const SWORD_STAMINA_COST: u32 = 22;
pub const STAMINA_REGEN_PER_SECOND: f32 = 34.0;
pub const MAGAZINE_SIZE: u32 = STAMINA_MAX;
pub const RESERVE_STAMINA: u32 = 0;
pub const MATCH_LIMIT_SECONDS: f32 = 240.0;
pub const BLOCK_DAMAGE: f32 = 45.0;
const SWORD_SWING_SECONDS: f32 = 0.22;
const HIT_MARKER_SECONDS: f32 = 0.18;
const DAMAGE_FLASH_SECONDS: f32 = 0.35;
const AI_SLASH_SECONDS: f32 = 0.26;
const SLASH_EFFECT_SECONDS: f32 = 0.22;
const MENU_BUTTON_H: f32 = 44.0;
const MENU_BUTTON_GAP: f32 = 52.0;
const MENU_MIN_PANEL_W: f32 = 560.0;
const MENU_MAX_PANEL_W: f32 = 760.0;
pub const BLADEGUARD_GAME_CONFIG_ASSET: &str = "assets/bladeguard.game.json";
pub const EMBEDDED_BLADEGUARD_GAME_CONFIG_JSON: &str =
    include_str!("../assets/bladeguard.game.json");
const SOUND_SWORD_SWING: &str = "sword_swing";
const SOUND_SWORD_HIT: &str = "sword_hit";
const SOUND_ENEMY_SWING: &str = "enemy_swing";
const SOUND_ALLY_SWING: &str = "ally_swing";
const SOUND_PLAYER_HURT: &str = "player_hurt";
const SOUND_PICKUP_HEALTH: &str = "pickup_health";
const SOUND_PICKUP_STAMINA: &str = "pickup_stamina";
const SOUND_BLOCK_BREAK: &str = "block_break";
const SOUND_ENEMY_DOWN: &str = "enemy_down";
const SOUND_ALLY_DOWN: &str = "ally_down";
const SOUND_HEAL: &str = "heal";
const SOUND_VICTORY: &str = "victory";
const SOUND_DEFEAT: &str = "defeat";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpsMatchStatus {
    MainMenu,
    Running,
    Paused,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FpsMenuMode {
    Main,
    Briefing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EnemyKind {
    Footman,
    Duelist,
    Champion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FriendlyKind {
    Vanguard,
    Cleric,
    Guardian,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatRigTeam {
    Ally,
    Enemy,
    Player,
}

impl CombatRigTeam {
    fn slash_material(self) -> &'static str {
        match self {
            Self::Ally => "fps_ally_slash",
            Self::Enemy => "fps_enemy_slash",
            Self::Player => "fps_player_slash",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatRigPartKind {
    LeftArm,
    RightArm,
    SwordHilt,
    SwordBlade,
    SlashArc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickupKind {
    Health,
    Stamina,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockKind {
    Dirt,
    Grass,
    Stone,
    Ore,
    Crate,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardGameConfig {
    pub title: String,
    pub subtitle: String,
    pub objective: BladeguardObjectiveConfig,
    #[serde(default)]
    pub materials: BTreeMap<String, MaterialProperties>,
    #[serde(default)]
    pub sounds: BTreeMap<String, SoundDefinition>,
    pub player: BladeguardPlayerConfig,
    pub map: BladeguardMapConfig,
    pub allies: Vec<BladeguardAllyConfig>,
    pub waves: Vec<BladeguardWaveConfig>,
    pub pickups: Vec<BladeguardPickupConfig>,
}

impl BladeguardGameConfig {
    pub fn from_json_str(source: &str) -> serde_json::Result<Self> {
        serde_json::from_str(source)
    }

    pub fn embedded_default() -> Self {
        Self::from_json_str(EMBEDDED_BLADEGUARD_GAME_CONFIG_JSON)
            .expect("embedded Bladeguard game config should be valid JSON")
    }

    pub fn load_from_assets_or_default() -> Self {
        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(BLADEGUARD_GAME_CONFIG_ASSET);
        if !path.is_file() {
            return Self::embedded_default();
        }
        match std::fs::read_to_string(&path) {
            Ok(source) => match Self::from_json_str(&source) {
                Ok(config) => config,
                Err(error) => {
                    warn!(
                        path = %path.display(),
                        error = %error,
                        "Failed to parse Bladeguard game config; using embedded defaults"
                    );
                    Self::embedded_default()
                }
            },
            Err(error) => {
                warn!(
                    path = %path.display(),
                    error = %error,
                    "Failed to read Bladeguard game config; using embedded defaults"
                );
                Self::embedded_default()
            }
        }
    }

    pub fn enemy_count(&self) -> usize {
        self.waves.iter().map(|wave| wave.enemies.len()).sum()
    }

    pub fn material_registry(&self) -> MaterialRegistry {
        let mut registry = MaterialRegistry::new();
        for (name, material) in &self.materials {
            registry.insert(name, *material);
        }
        registry
    }

    pub fn sound_library(&self) -> SoundLibrary {
        let mut library = SoundLibrary::new();
        for (name, sound) in &self.sounds {
            library.insert(name.clone(), sound.clone());
        }
        library
    }
}

impl Default for BladeguardGameConfig {
    fn default() -> Self {
        Self::embedded_default()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardObjectiveConfig {
    pub hud: String,
    pub briefing: String,
    pub running_status: String,
    pub victory_status: String,
    pub defeat_status: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardPlayerConfig {
    pub name: String,
    pub position: [f32; 3],
    pub yaw: f32,
    pub health: f32,
    pub move_speed: f32,
    pub jump_force: f32,
    pub sprint_multiplier: f32,
    pub eye_height: f32,
    pub mouse_sensitivity: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardMapConfig {
    pub name: String,
    pub floor: BladeguardBoxConfig,
    pub static_boxes: Vec<BladeguardBoxConfig>,
    pub extraction_beacon: BladeguardMapMarkerConfig,
    pub destructible_blocks: Vec<BladeguardBlockConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardBoxConfig {
    pub name: String,
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub material: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardMapMarkerConfig {
    pub name: String,
    pub position: [f32; 3],
    pub scale: [f32; 3],
    pub mesh: String,
    pub material: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardBlockConfig {
    pub name: String,
    pub kind: BlockKind,
    pub position: [f32; 3],
    pub health: f32,
    pub drop: Option<PickupDrop>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardAllyConfig {
    pub name: String,
    pub kind: FriendlyKind,
    pub position: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardWaveConfig {
    pub name: String,
    pub index: u32,
    pub enemies: Vec<BladeguardEnemyConfig>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardEnemyConfig {
    pub name: String,
    pub kind: EnemyKind,
    pub position: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BladeguardPickupConfig {
    pub name: String,
    pub kind: PickupKind,
    pub position: [f32; 3],
    pub amount: u32,
    pub material: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewModelPartKind {
    LeftArm,
    RightArm,
    SwordHilt,
    SwordBlade,
    Crossguard,
    SlashArc,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FpsGameState {
    pub status: FpsMatchStatus,
    pub elapsed_seconds: f32,
    pub score: i32,
    pub swings: u32,
    pub swings_hit: u32,
    pub enemies_spawned: u32,
    pub pickups_taken: u32,
    pub blocks_spawned: u32,
    pub blocks_destroyed: u32,
    pub damage_taken: f32,
    pub allies_spawned: u32,
    pub allies_lost: u32,
    pub enemy_swings: u32,
    pub ally_swings: u32,
    pub wave: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FpsMenuState {
    pub selected: usize,
    pub mode: FpsMenuMode,
}

impl Default for FpsMenuState {
    fn default() -> Self {
        Self {
            selected: 0,
            mode: FpsMenuMode::Briefing,
        }
    }
}

impl Default for FpsGameState {
    fn default() -> Self {
        Self {
            status: FpsMatchStatus::Running,
            elapsed_seconds: 0.0,
            score: 0,
            swings: 0,
            swings_hit: 0,
            enemies_spawned: 0,
            pickups_taken: 0,
            blocks_spawned: 0,
            blocks_destroyed: 0,
            damage_taken: 0.0,
            allies_spawned: 0,
            allies_lost: 0,
            enemy_swings: 0,
            ally_swings: 0,
            wave: 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FpsPlayer {
    pub magazine: u32,
    pub reserve_stamina: u32,
    pub magazine_size: u32,
    pub stamina_regen_bank: f32,
    pub reload_timer: f32,
    pub reload_amount: u32,
    pub fire_timer: f32,
    pub recoil_timer: f32,
    pub hit_marker_timer: f32,
    pub damage_flash_timer: f32,
    pub kills: u32,
}

impl Component for FpsPlayer {}

impl Default for FpsPlayer {
    fn default() -> Self {
        Self {
            magazine: MAGAZINE_SIZE,
            reserve_stamina: RESERVE_STAMINA,
            magazine_size: MAGAZINE_SIZE,
            stamina_regen_bank: 0.0,
            reload_timer: 0.0,
            reload_amount: 0,
            fire_timer: 0.0,
            recoil_timer: 0.0,
            hit_marker_timer: 0.0,
            damage_flash_timer: 0.0,
            kills: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EnemySoldier {
    pub kind: EnemyKind,
    pub speed: f32,
    pub attack_range: f32,
    pub ideal_range: f32,
    pub attack_damage: f32,
    pub attack_cooldown: f32,
    pub attack_timer: f32,
    pub detection_range: f32,
    pub hit_radius: f32,
    pub strafe_phase: f32,
    pub accuracy: f32,
}

impl Component for EnemySoldier {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FriendlySoldier {
    pub kind: FriendlyKind,
    pub speed: f32,
    pub fire_range: f32,
    pub ideal_range: f32,
    pub fire_damage: f32,
    pub fire_cooldown: f32,
    pub fire_timer: f32,
    pub hit_radius: f32,
    pub strafe_phase: f32,
    pub heal_timer: f32,
}

impl Component for FriendlySoldier {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pickup {
    pub kind: PickupKind,
    pub amount: u32,
    pub radius: f32,
}

impl Component for Pickup {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PickupDrop {
    pub kind: PickupKind,
    pub amount: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DestructibleBlock {
    pub kind: BlockKind,
    pub score_value: i32,
    pub drop: Option<PickupDrop>,
}

impl Component for DestructibleBlock {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FirstPersonViewModel {
    pub kind: ViewModelPartKind,
    pub offset: Vec3,
    pub rotation: Vec3,
    pub base_scale: Vec3,
}

impl Component for FirstPersonViewModel {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CombatRigPart {
    pub parent: Entity,
    pub team: CombatRigTeam,
    pub kind: CombatRigPartKind,
    pub offset: Vec3,
    pub rotation: Vec3,
    pub base_scale: Vec3,
}

impl Component for CombatRigPart {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Lifetime {
    pub seconds: f32,
}

impl Component for Lifetime {}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VisibleSlash {
    pub spin: f32,
}

impl Component for VisibleSlash {}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FpsSnapshot {
    pub status: FpsMatchStatus,
    pub elapsed_seconds: f32,
    pub simulation_tick: u64,
    pub score: i32,
    pub swings: u32,
    pub swings_hit: u32,
    pub blocks_destroyed: u32,
    pub enemy_swings: u32,
    pub ally_swings: u32,
    pub player: Option<PlayerSnapshot>,
    pub allies: Vec<AllySnapshot>,
    pub enemies: Vec<EnemySnapshot>,
    pub pickups: Vec<PickupSnapshot>,
    pub blocks: Vec<BlockSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub id: u32,
    pub pos: [f32; 3],
    pub health: [f32; 2],
    pub stamina: [u32; 2],
    pub recovering: bool,
    pub kills: u32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnemySnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub kind: EnemyKind,
    pub pos: [f32; 3],
    pub health: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AllySnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub kind: FriendlyKind,
    pub pos: [f32; 3],
    pub health: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickupSnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub kind: PickupKind,
    pub pos: [f32; 3],
    pub amount: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockSnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub kind: BlockKind,
    pub pos: [f32; 3],
    pub health: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FireReport {
    pub fired: bool,
    pub hit: bool,
    pub target: Option<u32>,
    pub damage: f32,
    pub magazine: u32,
    pub reserve_stamina: u32,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AimReport {
    pub aimed: bool,
    pub target: Option<u32>,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RayTargetKind {
    Enemy,
    Block,
}

#[derive(Debug, Clone, Copy)]
struct RayHit {
    entity: Entity,
    distance: f32,
    damage: f32,
    kind: RayTargetKind,
}

pub fn configure_rendered_app(app: &mut App) {
    configure_rendered_app_with_config(app, BladeguardGameConfig::load_from_assets_or_default());
}

pub fn configure_rendered_app_with_config(app: &mut App, config: BladeguardGameConfig) {
    let material_registry = config.material_registry();
    let sound_library = config.sound_library();
    app.insert_resource(WindowDescriptor {
        title: config.title.clone(),
        width: 1280,
        height: 720,
        resizable: true,
        decorations: true,
        cursor_visible: true,
        mode: WindowMode::Windowed,
        present_mode: forge_window::PresentMode::Fifo,
    });
    configure_common_app(app, false, FpsMatchStatus::MainMenu, config);
    app.add_plugin(RenderPlugin);
    app.insert_resource(material_registry);
    app.insert_resource(sound_library);
    app.add_plugin(forge_audio::AudioPlugin);
    app.add_system(game_camera_system);
}

pub fn configure_headless_app(app: &mut App) {
    configure_headless_app_with_config(app, BladeguardGameConfig::load_from_assets_or_default());
}

pub fn configure_headless_app_with_config(app: &mut App, config: BladeguardGameConfig) {
    app.insert_resource(forge_app::FixedDt(Some(1.0 / 60.0)));
    app.insert_resource(forge_input::replay::InputReplayQueue::default());
    configure_common_app(app, true, FpsMatchStatus::Running, config);
}

fn configure_common_app(
    app: &mut App,
    headless: bool,
    initial_status: FpsMatchStatus,
    config: BladeguardGameConfig,
) {
    app.insert_resource(InputState::new());
    app.insert_resource(default_player_bindings());
    app.insert_resource(config);
    app.insert_resource(FpsGameState {
        status: initial_status,
        ..FpsGameState::default()
    });
    app.insert_resource(FpsMenuState::default());
    app.insert_resource(HudState::default());
    app.insert_resource(Vec::<DamageEvent>::new());
    app.insert_resource(EventBuffer::new());
    app.insert_resource(Flags::default());
    app.insert_resource(TimeScale(1.0));
    app.insert_resource(PlayModeState {
        mode: PlayMode::Playing,
        snapshot: None,
    });
    app.insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::FirstPerson,
        ..GameCameraState::default()
    });

    PhysicsPlugin.build(app.world_mut());
    app.insert_resource(PhysicsActive);

    if headless {
        app.add_system_to_stage(stage_label::PRE_UPDATE, headless_input_update_system);
    } else {
        app.add_system_to_stage(stage_label::PRE_UPDATE, input_update_system);
    }
    app.add_system_to_stage(stage_label::PRE_UPDATE, menu_input_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, sync_cursor_visibility_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, fps_character_controller_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, ground_detection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, physics_update_system);

    app.add_system(sync_game_camera_state);
    app.add_system(weapon_timer_system);
    app.add_system(weapon_input_system);
    app.add_system(enemy_ai_system);
    app.add_system(friendly_ai_system);
    app.add_system(pickup_system);
    app.add_system(fps_damage_application_system);
    app.add_system(visible_slash_system);
    app.add_system(lifetime_system);
    app.add_system(match_state_system);
    app.add_system(hud_system);
    app.add_system_to_stage(stage_label::POST_UPDATE, sync_view_model_system);
    app.add_system_to_stage(stage_label::POST_UPDATE, sync_combat_rig_system);
    app.add_system(character_obs_bridge_system);
    app.add_system(camera_obs_bridge_system);
    app.add_startup_system(setup_world);
}

fn input_update_system(world: &mut World) {
    let Some(mut map) = world.remove_resource::<InputMap>() else {
        return;
    };
    if let Some(input) = world.resource::<InputState>() {
        map.update(input);
    }
    world.insert_resource(map);
}

fn headless_input_update_system(world: &mut World) {
    let mut queue = world
        .resource::<forge_input::replay::InputReplayQueue>()
        .cloned()
        .unwrap_or_default();
    if let Some(input) = world.resource_mut::<InputState>() {
        input.begin_frame();
        forge_input::replay::apply_input_replay_system(&mut queue, input);
    }
    world.insert_resource(queue);
    input_update_system(world);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    Start,
    Resume,
    Restart,
    MainMenu,
    Briefing,
    Exit,
}

#[derive(Debug, Clone, Copy)]
struct MenuEntry {
    label: &'static str,
    detail: &'static str,
    action: MenuAction,
}

#[derive(Debug, Clone, Copy)]
struct MenuLayout {
    panel_x: f32,
    panel_y: f32,
    panel_w: f32,
    panel_h: f32,
    button_x: f32,
    button_y: f32,
    button_w: f32,
    briefing_y: f32,
}

fn menu_entries(status: FpsMatchStatus) -> Vec<MenuEntry> {
    match status {
        FpsMatchStatus::MainMenu => vec![
            MenuEntry {
                label: "START GAME",
                detail: "Draw steel and enter the keep with your shield-brothers.",
                action: MenuAction::Start,
            },
            MenuEntry {
                label: "BRIEFING / CONTROLS",
                detail: "Toggle mission and control notes.",
                action: MenuAction::Briefing,
            },
            MenuEntry {
                label: "EXIT GAME",
                detail: "Close Forge Bladeguard.",
                action: MenuAction::Exit,
            },
        ],
        FpsMatchStatus::Paused => vec![
            MenuEntry {
                label: "RESUME",
                detail: "Return to the fight.",
                action: MenuAction::Resume,
            },
            MenuEntry {
                label: "RESTART MISSION",
                detail: "Reset the keep, company, enemies, and relics.",
                action: MenuAction::Restart,
            },
            MenuEntry {
                label: "BRIEFING / CONTROLS",
                detail: "Toggle mission and control notes.",
                action: MenuAction::Briefing,
            },
            MenuEntry {
                label: "EXIT GAME",
                detail: "Close Forge Bladeguard.",
                action: MenuAction::Exit,
            },
        ],
        FpsMatchStatus::Victory | FpsMatchStatus::Defeat => vec![
            MenuEntry {
                label: "PLAY AGAIN",
                detail: "Start a fresh arena run.",
                action: MenuAction::Restart,
            },
            MenuEntry {
                label: "MAIN MENU",
                detail: "Return to the title menu.",
                action: MenuAction::MainMenu,
            },
            MenuEntry {
                label: "EXIT GAME",
                detail: "Close Forge Bladeguard.",
                action: MenuAction::Exit,
            },
        ],
        FpsMatchStatus::Running => Vec::new(),
    }
}

fn menu_viewport_size(world: &World) -> (f32, f32) {
    if let Some(state) = world.resource::<WindowState>() {
        return (
            state.physical_width().max(1) as f32,
            state.physical_height().max(1) as f32,
        );
    }
    if let Some(desc) = world.resource::<WindowDescriptor>() {
        return (desc.width.max(1) as f32, desc.height.max(1) as f32);
    }
    (1280.0, 720.0)
}

fn menu_layout_for_size(
    viewport_w: f32,
    viewport_h: f32,
    entry_count: usize,
    show_briefing: bool,
) -> MenuLayout {
    let panel_w = (viewport_w * 0.44).clamp(MENU_MIN_PANEL_W, MENU_MAX_PANEL_W);
    let button_w = panel_w - 120.0;
    let content_h =
        154.0 + entry_count as f32 * MENU_BUTTON_GAP + if show_briefing { 104.0 } else { 28.0 };
    let panel_h = content_h.clamp(310.0, (viewport_h - 72.0).max(310.0));
    let panel_x = ((viewport_w - panel_w) * 0.5).max(28.0);
    let panel_y = ((viewport_h - panel_h) * 0.32).max(58.0);
    let button_x = panel_x + 60.0;
    let button_y = panel_y + 156.0;
    let briefing_y = button_y + entry_count as f32 * MENU_BUTTON_GAP + 26.0;
    MenuLayout {
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        button_x,
        button_y,
        button_w,
        briefing_y,
    }
}

fn menu_layout(world: &World, entry_count: usize, show_briefing: bool) -> MenuLayout {
    let (viewport_w, viewport_h) = menu_viewport_size(world);
    menu_layout_for_size(viewport_w, viewport_h, entry_count, show_briefing)
}

fn menu_button_rect(layout: MenuLayout, index: usize) -> (f32, f32, f32, f32) {
    (
        layout.button_x,
        layout.button_y + index as f32 * MENU_BUTTON_GAP,
        layout.button_w,
        MENU_BUTTON_H,
    )
}

fn menu_hover_index(
    layout: MenuLayout,
    mouse_pos: (f32, f32),
    entry_count: usize,
) -> Option<usize> {
    let (mouse_x, mouse_y) = mouse_pos;
    (0..entry_count).find(|index| {
        let (x, y, w, h) = menu_button_rect(layout, *index);
        mouse_x >= x && mouse_x <= x + w && mouse_y >= y && mouse_y <= y + h
    })
}

fn menu_input_system(world: &mut World) {
    let status = world
        .resource::<FpsGameState>()
        .map(|state| state.status)
        .unwrap_or(FpsMatchStatus::Defeat);

    let (move_up, move_down, keyboard_activate, mouse_activate, escape, quit_shortcut, mouse_pos) =
        world
            .resource::<InputState>()
            .map(|input| {
                let (mouse_x, mouse_y) = input.mouse_position();
                (
                    input.key_just_pressed(KeyCode::Up) || input.key_just_pressed(KeyCode::W),
                    input.key_just_pressed(KeyCode::Down) || input.key_just_pressed(KeyCode::S),
                    input.key_just_pressed(KeyCode::Enter)
                        || input.key_just_pressed(KeyCode::Space),
                    input.mouse_just_pressed(MouseButton::Left),
                    input.key_just_pressed(KeyCode::Escape),
                    input.key_just_pressed(KeyCode::Q),
                    (mouse_x as f32, mouse_y as f32),
                )
            })
            .unwrap_or((false, false, false, false, false, false, (0.0, 0.0)));

    if status == FpsMatchStatus::Running {
        if escape {
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.status = FpsMatchStatus::Paused;
            }
            if let Some(menu) = world.resource_mut::<FpsMenuState>() {
                menu.selected = 0;
                menu.mode = FpsMenuMode::Main;
            }
            stop_player_motion(world);
        }
        return;
    }

    let entries = menu_entries(status);
    if entries.is_empty() {
        return;
    }

    let show_briefing = world
        .resource::<FpsMenuState>()
        .map(|menu| menu.mode == FpsMenuMode::Briefing)
        .unwrap_or(false);
    let layout = menu_layout(world, entries.len(), show_briefing);
    let hovered = menu_hover_index(layout, mouse_pos, entries.len());
    let mut selected = world
        .resource::<FpsMenuState>()
        .map(|menu| menu.selected.min(entries.len().saturating_sub(1)))
        .unwrap_or(0);

    if let Some(hovered) = hovered {
        selected = hovered;
        if let Some(input) = world.resource_mut::<InputState>() {
            input.consume_viewport();
        }
    }
    if move_up {
        selected = if selected == 0 {
            entries.len() - 1
        } else {
            selected - 1
        };
    }
    if move_down {
        selected = (selected + 1) % entries.len();
    }

    if let Some(menu) = world.resource_mut::<FpsMenuState>() {
        menu.selected = selected;
    } else {
        world.insert_resource(FpsMenuState {
            selected,
            ..FpsMenuState::default()
        });
    }

    let command = if quit_shortcut {
        Some(MenuAction::Exit)
    } else if escape {
        Some(match status {
            FpsMatchStatus::MainMenu => MenuAction::Exit,
            FpsMatchStatus::Paused => MenuAction::Resume,
            FpsMatchStatus::Victory | FpsMatchStatus::Defeat => MenuAction::MainMenu,
            FpsMatchStatus::Running => return,
        })
    } else if mouse_activate {
        hovered.and_then(|index| entries.get(index).map(|entry| entry.action))
    } else if keyboard_activate {
        entries.get(selected).map(|entry| entry.action)
    } else {
        None
    };

    if let Some(command) = command {
        apply_menu_action(world, command);
    }
}

fn sync_cursor_visibility_system(world: &mut World) {
    let cursor_visible = world
        .resource::<FpsGameState>()
        .map(|state| state.status != FpsMatchStatus::Running)
        .unwrap_or(true);
    if let Some(desc) = world.resource_mut::<WindowDescriptor>() {
        desc.cursor_visible = cursor_visible;
    }
}

fn apply_menu_action(world: &mut World, action: MenuAction) {
    match action {
        MenuAction::Start | MenuAction::Resume => {
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.status = FpsMatchStatus::Running;
                if action == MenuAction::Start {
                    state.elapsed_seconds = 0.0;
                }
            }
            if let Some(menu) = world.resource_mut::<FpsMenuState>() {
                menu.selected = 0;
                menu.mode = FpsMenuMode::Main;
            }
        }
        MenuAction::Restart => reset_match(world, FpsMatchStatus::Running),
        MenuAction::MainMenu => reset_match(world, FpsMatchStatus::MainMenu),
        MenuAction::Briefing => {
            if let Some(menu) = world.resource_mut::<FpsMenuState>() {
                menu.mode = match menu.mode {
                    FpsMenuMode::Main => FpsMenuMode::Briefing,
                    FpsMenuMode::Briefing => FpsMenuMode::Main,
                };
            }
        }
        MenuAction::Exit => {
            world.insert_resource(AppExit);
        }
    }
}

fn reset_match(world: &mut World, status: FpsMatchStatus) {
    let entities = {
        let mut q = QueryState::<(Entity, &Transform)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
    };
    for entity in entities {
        world.despawn(entity);
    }

    world.insert_resource(FpsGameState {
        status,
        ..FpsGameState::default()
    });
    world.insert_resource(FpsMenuState::default());
    world.insert_resource(HudState::default());
    world.insert_resource(Vec::<DamageEvent>::new());
    world.insert_resource(EventBuffer::new());
    world.insert_resource(Flags::default());
    setup_world(world);
    sync_flags(world);
}

fn fps_character_controller_system(world: &mut World) {
    let running = world
        .resource::<FpsGameState>()
        .map(|state| state.status == FpsMatchStatus::Running)
        .unwrap_or(false);
    if running {
        forge_character_controller_system(world);
    } else {
        stop_player_motion(world);
    }
}

fn stop_player_motion(world: &mut World) {
    let players = {
        let mut q = QueryState::<(Entity, &FpsPlayer)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
    };
    for entity in players {
        if let Some(velocity) = world.get_mut::<Velocity>(entity) {
            velocity.linear = Vec3::ZERO;
            velocity.angular = Vec3::ZERO;
        }
    }
}

fn queue_sound_event(world: &mut World, name: &str) {
    if !world.has_resource::<SoundEventQueue>() {
        return;
    }

    let sound_is_registered = world
        .resource::<SoundLibrary>()
        .map(|library| library.contains(name))
        .unwrap_or(true);
    if !sound_is_registered {
        return;
    }

    if let Some(queue) = world.resource_mut::<SoundEventQueue>() {
        queue.one_shot(name);
    }
}

fn sync_game_camera_state(world: &mut World) {
    let state = {
        let mut q = QueryState::<(&FpsPlayer, &CharacterController, &Transform)>::new(world);
        let mut result = None;
        q.for_each(world, |(_, cc, transform)| {
            result = Some(GameCameraState {
                active: true,
                mode: cc.camera_mode.into(),
                player_position: transform.translation,
                yaw: cc.yaw,
                pitch: cc.pitch,
                eye_height: cc.eye_height,
                distance: cc.camera_distance,
                height_offset: cc.camera_height_offset,
                ..GameCameraState::default()
            });
        });
        result
    };

    if let Some(state) = state {
        world.insert_resource(state);
    }
}

fn sync_view_model_system(world: &mut World) {
    let Some(player_entity) = player_entity(world) else {
        return;
    };
    let Some(transform) = world.get::<Transform>(player_entity).cloned() else {
        return;
    };
    let Some(controller) = world.get::<CharacterController>(player_entity).cloned() else {
        return;
    };
    let player = world
        .get::<FpsPlayer>(player_entity)
        .copied()
        .unwrap_or_default();
    let eye = transform.translation + Vec3::Y * controller.eye_height;
    let view_rotation = rotation_from_yaw_pitch(controller.yaw, controller.pitch);
    let forward = view_rotation * Vec3::NEG_Z;
    let right = view_rotation * Vec3::X;
    let up = view_rotation * Vec3::Y;
    let walk_bob = (transform.translation.x * 3.7 + transform.translation.z * 3.1).sin() * 0.018;
    let recoil = (player.recoil_timer / SWORD_SWING_SECONDS).clamp(0.0, 1.0);
    let crouch_drop = if controller.is_crouching { -0.08 } else { 0.0 };

    let entities = {
        let mut q = QueryState::<(Entity, &FirstPersonViewModel)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, view)| (entity, *view))
            .collect::<Vec<_>>()
    };

    for (entity, view) in entities {
        let mut offset = view.offset;
        offset.y += walk_bob + crouch_drop;
        offset.z -= recoil * 0.10;
        offset.x += recoil * 0.06;
        if matches!(view.kind, ViewModelPartKind::SlashArc) {
            offset.z += recoil * 0.18;
            offset.x += recoil * 0.28;
        }

        let world_offset = right * offset.x + up * offset.y + forward * offset.z;
        if let Some(part_transform) = world.get_mut::<Transform>(entity) {
            part_transform.translation = eye + world_offset;
            part_transform.rotation = view_rotation
                * Quat::from_euler(
                    glam::EulerRot::XYZ,
                    view.rotation.x,
                    view.rotation.y,
                    view.rotation.z,
                );
            part_transform.scale = if matches!(view.kind, ViewModelPartKind::SlashArc) {
                let flash = recoil.max(0.02);
                view.base_scale * flash
            } else {
                view.base_scale
            };
        }
    }
}

fn sync_combat_rig_system(world: &mut World) {
    let parts = {
        let mut q = QueryState::<(Entity, &CombatRigPart)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, part)| (entity, *part))
            .collect::<Vec<_>>()
    };

    for (part_entity, part) in parts {
        if !world.is_alive(part.parent) {
            world.despawn(part_entity);
            continue;
        }
        let Some(parent_transform) = world.get::<Transform>(part.parent).copied() else {
            world.despawn(part_entity);
            continue;
        };
        let forward = parent_transform.forward().normalize_or_zero();
        let right = parent_transform.right().normalize_or_zero();
        let up = parent_transform.up().normalize_or_zero();
        let world_offset = right * part.offset.x + up * part.offset.y + forward * part.offset.z;

        let firing = combatant_recently_fired(world, part.parent, part.team);
        if let Some(transform) = world.get_mut::<Transform>(part_entity) {
            transform.translation = parent_transform.translation + world_offset;
            transform.rotation = parent_transform.rotation
                * Quat::from_euler(
                    glam::EulerRot::XYZ,
                    part.rotation.x,
                    part.rotation.y,
                    part.rotation.z,
                );
            transform.scale = if part.kind == CombatRigPartKind::SlashArc {
                if firing {
                    part.base_scale
                } else {
                    Vec3::splat(0.001)
                }
            } else {
                part.base_scale
            };
        }
    }
}

fn combatant_recently_fired(world: &World, entity: Entity, team: CombatRigTeam) -> bool {
    match team {
        CombatRigTeam::Enemy => world
            .get::<EnemySoldier>(entity)
            .map(|enemy| enemy.attack_timer > enemy.attack_cooldown - AI_SLASH_SECONDS)
            .unwrap_or(false),
        CombatRigTeam::Ally => world
            .get::<FriendlySoldier>(entity)
            .map(|ally| ally.fire_timer > ally.fire_cooldown - AI_SLASH_SECONDS)
            .unwrap_or(false),
        CombatRigTeam::Player => false,
    }
}

fn weapon_timer_system(world: &mut World) {
    let dt = world
        .resource::<Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    let mut q = QueryState::<(Entity, &FpsPlayer)>::new(world);
    let players = q
        .collect(world)
        .into_iter()
        .map(|(entity, _)| entity)
        .collect::<Vec<_>>();

    for entity in players {
        let Some(player) = world.get_mut::<FpsPlayer>(entity) else {
            continue;
        };
        player.fire_timer = (player.fire_timer - dt).max(0.0);
        player.recoil_timer = (player.recoil_timer - dt).max(0.0);
        player.hit_marker_timer = (player.hit_marker_timer - dt).max(0.0);
        player.damage_flash_timer = (player.damage_flash_timer - dt).max(0.0);
        if player.magazine < player.magazine_size {
            player.stamina_regen_bank += STAMINA_REGEN_PER_SECOND * dt;
            let recovered = player.stamina_regen_bank.floor() as u32;
            if recovered > 0 {
                player.magazine = (player.magazine + recovered).min(player.magazine_size);
                player.stamina_regen_bank -= recovered as f32;
            }
        } else {
            player.stamina_regen_bank = 0.0;
        }
    }
}

fn weapon_input_system(world: &mut World) {
    if world
        .resource::<FpsGameState>()
        .map(|state| state.status != FpsMatchStatus::Running)
        .unwrap_or(true)
    {
        return;
    }
    let swing = world
        .resource::<InputState>()
        .map(|input| input.mouse_just_pressed(MouseButton::Left))
        .unwrap_or(false);
    if swing {
        let _ = swing_sword(world);
    }
}

pub fn start_reload(_world: &mut World) -> bool {
    false
}

pub fn aim_at_enemy(world: &mut World, target_id: Option<u32>) -> AimReport {
    let Some(player_entity) = player_entity(world) else {
        return AimReport {
            aimed: false,
            target: None,
            yaw: 0.0,
            pitch: 0.0,
        };
    };

    let Some((eye, target_entity, target_pos)) = aim_target(world, player_entity, target_id) else {
        return AimReport {
            aimed: false,
            target: None,
            yaw: 0.0,
            pitch: 0.0,
        };
    };

    let dir = (target_pos - eye).normalize_or_zero();
    if dir == Vec3::ZERO {
        return AimReport {
            aimed: false,
            target: Some(target_entity.index()),
            yaw: 0.0,
            pitch: 0.0,
        };
    }

    let yaw = dir.z.atan2(dir.x);
    let pitch = dir.y.clamp(-1.0, 1.0).asin();
    if let Some(controller) = world.get_mut::<CharacterController>(player_entity) {
        controller.yaw = yaw;
        controller.pitch = pitch.clamp(controller.pitch_min, controller.pitch_max);
    }

    AimReport {
        aimed: true,
        target: Some(target_entity.index()),
        yaw,
        pitch,
    }
}

pub fn aim_at_block(world: &mut World, target_id: Option<u32>) -> AimReport {
    let Some(player_entity) = player_entity(world) else {
        return AimReport {
            aimed: false,
            target: None,
            yaw: 0.0,
            pitch: 0.0,
        };
    };

    let Some((eye, target_entity, target_pos)) = aim_block_target(world, player_entity, target_id)
    else {
        return AimReport {
            aimed: false,
            target: None,
            yaw: 0.0,
            pitch: 0.0,
        };
    };

    let dir = (target_pos - eye).normalize_or_zero();
    if dir == Vec3::ZERO {
        return AimReport {
            aimed: false,
            target: Some(target_entity.index()),
            yaw: 0.0,
            pitch: 0.0,
        };
    }

    let yaw = dir.z.atan2(dir.x);
    let pitch = dir.y.clamp(-1.0, 1.0).asin();
    if let Some(controller) = world.get_mut::<CharacterController>(player_entity) {
        controller.yaw = yaw;
        controller.pitch = pitch.clamp(controller.pitch_min, controller.pitch_max);
    }

    AimReport {
        aimed: true,
        target: Some(target_entity.index()),
        yaw,
        pitch,
    }
}

pub fn fire_weapon(world: &mut World) -> FireReport {
    swing_sword(world)
}

pub fn swing_sword(world: &mut World) -> FireReport {
    if world
        .resource::<FpsGameState>()
        .map(|state| state.status != FpsMatchStatus::Running)
        .unwrap_or(true)
    {
        return FireReport {
            fired: false,
            hit: false,
            target: None,
            damage: 0.0,
            magazine: 0,
            reserve_stamina: 0,
            reason: Some("match_finished".to_string()),
        };
    }

    let Some(player_entity) = player_entity(world) else {
        return FireReport {
            fired: false,
            hit: false,
            target: None,
            damage: 0.0,
            magazine: 0,
            reserve_stamina: 0,
            reason: Some("missing_player".to_string()),
        };
    };

    let (eye, forward) = match player_camera_ray(world, player_entity) {
        Some(ray) => ray,
        None => {
            return FireReport {
                fired: false,
                hit: false,
                target: None,
                damage: 0.0,
                magazine: 0,
                reserve_stamina: 0,
                reason: Some("missing_camera".to_string()),
            };
        }
    };

    let (magazine, reserve_stamina) = {
        let Some(player) = world.get_mut::<FpsPlayer>(player_entity) else {
            return FireReport {
                fired: false,
                hit: false,
                target: None,
                damage: 0.0,
                magazine: 0,
                reserve_stamina: 0,
                reason: Some("missing_weapon".to_string()),
            };
        };
        if player.fire_timer > 0.0 {
            return FireReport {
                fired: false,
                hit: false,
                target: None,
                damage: 0.0,
                magazine: player.magazine,
                reserve_stamina: player.reserve_stamina,
                reason: Some("cooldown".to_string()),
            };
        }
        if player.magazine < SWORD_STAMINA_COST {
            return FireReport {
                fired: false,
                hit: false,
                target: None,
                damage: 0.0,
                magazine: player.magazine,
                reserve_stamina: player.reserve_stamina,
                reason: Some("exhausted".to_string()),
            };
        }
        player.magazine = player.magazine.saturating_sub(SWORD_STAMINA_COST);
        player.fire_timer = SWORD_COOLDOWN_SECONDS;
        player.recoil_timer = SWORD_SWING_SECONDS;
        (player.magazine, player.reserve_stamina)
    };

    if let Some(state) = world.resource_mut::<FpsGameState>() {
        state.swings += 1;
    }
    queue_sound_event(world, SOUND_SWORD_SWING);

    let hit = raycast_combat_target(world, eye, forward);
    spawn_slash_arc(world, eye + forward * 1.2, forward, CombatRigTeam::Player);
    if let Some(hit) = hit {
        if let Some(queue) = world.resource_mut::<Vec<DamageEvent>>() {
            queue.push(DamageEvent {
                target: hit.entity,
                amount: hit.damage,
                source: Some(player_entity),
            });
        }
        if let Some(state) = world.resource_mut::<FpsGameState>() {
            state.swings_hit += 1;
        }
        if let Some(player) = world.get_mut::<FpsPlayer>(player_entity) {
            player.hit_marker_timer = HIT_MARKER_SECONDS;
        }
        spawn_hit_marker(world, hit.entity);
        queue_sound_event(world, SOUND_SWORD_HIT);
        FireReport {
            fired: true,
            hit: true,
            target: Some(hit.entity.index()),
            damage: hit.damage,
            magazine,
            reserve_stamina,
            reason: (hit.kind == RayTargetKind::Block).then(|| "block".to_string()),
        }
    } else {
        FireReport {
            fired: true,
            hit: false,
            target: None,
            damage: 0.0,
            magazine,
            reserve_stamina,
            reason: None,
        }
    }
}

fn player_camera_ray(world: &World, player_entity: Entity) -> Option<(Vec3, Vec3)> {
    let transform = world.get::<Transform>(player_entity)?;
    let controller = world.get::<CharacterController>(player_entity)?;
    let eye = transform.translation + Vec3::Y * controller.eye_height;
    let forward = Vec3::new(
        controller.pitch.cos() * controller.yaw.cos(),
        controller.pitch.sin(),
        controller.pitch.cos() * controller.yaw.sin(),
    )
    .normalize_or_zero();
    Some((eye, forward))
}

fn raycast_combat_target(world: &World, eye: Vec3, forward: Vec3) -> Option<RayHit> {
    let enemy = raycast_enemy(world, eye, forward).map(|(entity, distance)| RayHit {
        entity,
        distance,
        damage: SWORD_DAMAGE,
        kind: RayTargetKind::Enemy,
    });
    let block = raycast_destructible_block(world, eye, forward).map(|(entity, distance)| RayHit {
        entity,
        distance,
        damage: BLOCK_DAMAGE,
        kind: RayTargetKind::Block,
    });
    match (enemy, block) {
        (Some(enemy), Some(block)) => Some(if enemy.distance <= block.distance {
            enemy
        } else {
            block
        }),
        (Some(enemy), None) => Some(enemy),
        (None, Some(block)) => Some(block),
        (None, None) => None,
    }
}

fn raycast_enemy(world: &World, eye: Vec3, forward: Vec3) -> Option<(Entity, f32)> {
    let mut q = QueryState::<(Entity, &Transform, &EnemySoldier)>::new(world);
    let mut best: Option<(Entity, f32)> = None;
    q.for_each(world, |(entity, transform, enemy)| {
        let center = transform.translation + Vec3::Y * 0.7;
        let to_target = center - eye;
        let distance_along_ray = to_target.dot(forward);
        if !(0.0..=SWORD_RANGE).contains(&distance_along_ray) {
            return;
        }
        let closest_point = eye + forward * distance_along_ray;
        if (closest_point - center).length() <= enemy.hit_radius
            && best
                .map(|(_, best_distance)| distance_along_ray < best_distance)
                .unwrap_or(true)
        {
            best = Some((entity, distance_along_ray));
        }
    });
    best
}

fn raycast_destructible_block(world: &World, eye: Vec3, forward: Vec3) -> Option<(Entity, f32)> {
    let mut q = QueryState::<(Entity, &Transform, &DestructibleBlock)>::new(world);
    let mut best: Option<(Entity, f32)> = None;
    q.for_each(world, |(entity, transform, _block)| {
        let half_extents = transform.scale * 0.5;
        let min = transform.translation - half_extents;
        let max = transform.translation + half_extents;
        let Some(distance) = ray_aabb(eye, forward, min, max) else {
            return;
        };
        if (0.0..=SWORD_RANGE).contains(&distance)
            && best
                .map(|(_, best_distance)| distance < best_distance)
                .unwrap_or(true)
        {
            best = Some((entity, distance));
        }
    });
    best
}

fn ray_aabb(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut t_min: f32 = 0.0;
    let mut t_max = f32::INFINITY;
    for axis in 0..3 {
        let origin_axis = origin[axis];
        let dir_axis = dir[axis];
        if dir_axis.abs() < 1e-6 {
            if origin_axis < min[axis] || origin_axis > max[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / dir_axis;
        let mut t1 = (min[axis] - origin_axis) * inv;
        let mut t2 = (max[axis] - origin_axis) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        t_min = t_min.max(t1);
        t_max = t_max.min(t2);
        if t_min > t_max {
            return None;
        }
    }
    Some(t_min.max(0.0))
}

fn aim_target(
    world: &World,
    player_entity: Entity,
    target_id: Option<u32>,
) -> Option<(Vec3, Entity, Vec3)> {
    let (eye, _) = player_camera_ray(world, player_entity)?;
    let mut q = QueryState::<(Entity, &Transform, &EnemySoldier)>::new(world);
    let mut candidates = q
        .collect(world)
        .into_iter()
        .filter(|(entity, _, _)| target_id.map(|id| entity.index() == id).unwrap_or(true))
        .map(|(entity, transform, _)| {
            let target = transform.translation + Vec3::Y * 0.7;
            let distance = target.distance_squared(eye);
            (entity, target, distance)
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.2.total_cmp(&b.2));
    candidates
        .first()
        .map(|(entity, target, _)| (eye, *entity, *target))
}

fn aim_block_target(
    world: &World,
    player_entity: Entity,
    target_id: Option<u32>,
) -> Option<(Vec3, Entity, Vec3)> {
    let (eye, _) = player_camera_ray(world, player_entity)?;
    let mut q = QueryState::<(Entity, &Transform, &DestructibleBlock)>::new(world);
    let mut candidates = q
        .collect(world)
        .into_iter()
        .filter(|(entity, _, _)| target_id.map(|id| entity.index() == id).unwrap_or(true))
        .map(|(entity, transform, _)| {
            let target = transform.translation;
            let distance = target.distance_squared(eye);
            (entity, target, distance)
        })
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.2.total_cmp(&b.2));
    candidates
        .first()
        .map(|(entity, target, _)| (eye, *entity, *target))
}

fn enemy_ai_system(world: &mut World) {
    if world
        .resource::<FpsGameState>()
        .map(|state| state.status != FpsMatchStatus::Running)
        .unwrap_or(true)
    {
        return;
    }

    let dt = world
        .resource::<Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    let targets = enemy_targets(world);
    if targets.is_empty() {
        return;
    }

    let enemies = {
        let mut q = QueryState::<(Entity, &EnemySoldier)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
    };

    for enemy_entity in enemies {
        let Some(enemy_snapshot) = world.get::<EnemySoldier>(enemy_entity).copied() else {
            continue;
        };
        if let Some(enemy) = world.get_mut::<EnemySoldier>(enemy_entity) {
            enemy.attack_timer = (enemy.attack_timer - dt).max(0.0);
        }

        let Some(enemy_pos) = world
            .get::<Transform>(enemy_entity)
            .map(|transform| transform.translation)
        else {
            continue;
        };

        let Some(target) = nearest_target(enemy_pos, &targets) else {
            continue;
        };
        let to_target = target.pos - enemy_pos;
        let flat = Vec3::new(to_target.x, 0.0, to_target.z);
        let distance = flat.length();
        if distance > enemy_snapshot.detection_range {
            continue;
        }

        let dir = flat.normalize_or_zero();
        let can_see = dir != Vec3::ZERO
            && has_clear_line(
                world,
                enemy_entity,
                target.entity,
                enemy_pos + Vec3::Y * 1.0,
                target.pos,
            );
        let wants_range = if can_see {
            enemy_snapshot.ideal_range
        } else {
            (enemy_snapshot.ideal_range * 0.55).max(3.0)
        };
        let move_dir = enemy_move_dir(enemy_snapshot, dir, distance, wants_range);

        if move_dir != Vec3::ZERO
            && (distance > wants_range * 0.82
                || !can_see
                || enemy_snapshot.kind != EnemyKind::Champion)
        {
            if let Some(transform) = world.get_mut::<Transform>(enemy_entity) {
                transform.translation += move_dir * enemy_snapshot.speed * dt;
            }
        }
        if dir != Vec3::ZERO {
            if let Some(transform) = world.get_mut::<Transform>(enemy_entity) {
                transform.rotation = rotation_from_yaw_pitch(dir.z.atan2(dir.x), 0.0);
            }
        }

        let ready = world
            .get::<EnemySoldier>(enemy_entity)
            .map(|enemy| enemy.attack_timer <= 0.0)
            .unwrap_or(false);
        if ready && can_see && distance <= enemy_snapshot.attack_range {
            if let Some(enemy) = world.get_mut::<EnemySoldier>(enemy_entity) {
                enemy.attack_timer = enemy.attack_cooldown;
            }
            ai_sword_attack(
                world,
                enemy_entity,
                target.entity,
                target.pos,
                enemy_snapshot.attack_damage,
                enemy_snapshot.accuracy,
                CombatRigTeam::Enemy,
            );
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.enemy_swings += 1;
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct AiTarget {
    entity: Entity,
    pos: Vec3,
}

fn enemy_targets(world: &World) -> Vec<AiTarget> {
    let mut targets = Vec::new();
    if let Some(player) = player_entity(world)
        && let Some(pos) = world
            .get::<Transform>(player)
            .map(|transform| transform.translation + Vec3::Y * 1.1)
    {
        targets.push(AiTarget {
            entity: player,
            pos,
        });
    }
    let mut allies = QueryState::<(Entity, &FriendlySoldier, &Transform, &Health)>::new(world);
    for (entity, _ally, transform, health) in allies.collect(world) {
        if !health.is_dead() {
            targets.push(AiTarget {
                entity,
                pos: transform.translation + Vec3::Y * 0.9,
            });
        }
    }
    targets
}

fn nearest_target(origin: Vec3, targets: &[AiTarget]) -> Option<AiTarget> {
    targets.iter().copied().min_by(|a, b| {
        origin
            .distance_squared(a.pos)
            .total_cmp(&origin.distance_squared(b.pos))
    })
}

fn enemy_move_dir(enemy: EnemySoldier, dir: Vec3, distance: f32, desired_range: f32) -> Vec3 {
    if dir == Vec3::ZERO {
        return Vec3::ZERO;
    }
    if distance > desired_range * 1.15 {
        return dir;
    }
    if distance < desired_range * 0.55 {
        return -dir;
    }
    let side = Vec3::new(-dir.z, 0.0, dir.x).normalize_or_zero();
    let sign = if enemy.strafe_phase.sin() >= 0.0 {
        1.0
    } else {
        -1.0
    };
    side * sign
}

fn friendly_ai_system(world: &mut World) {
    if world
        .resource::<FpsGameState>()
        .map(|state| state.status != FpsMatchStatus::Running)
        .unwrap_or(true)
    {
        return;
    }

    let dt = world
        .resource::<Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    let friendlies = {
        let mut q = QueryState::<(Entity, &FriendlySoldier)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
    };

    for friendly_entity in friendlies {
        let Some(friendly_snapshot) = world.get::<FriendlySoldier>(friendly_entity).copied() else {
            continue;
        };
        if let Some(friendly) = world.get_mut::<FriendlySoldier>(friendly_entity) {
            friendly.fire_timer = (friendly.fire_timer - dt).max(0.0);
            friendly.heal_timer = (friendly.heal_timer - dt).max(0.0);
        }
        run_medic_heal(world, friendly_entity, friendly_snapshot);

        let Some(friendly_pos) = world
            .get::<Transform>(friendly_entity)
            .map(|transform| transform.translation)
        else {
            continue;
        };
        let Some(target) = nearest_enemy_target(world, friendly_pos) else {
            continue;
        };
        let flat = Vec3::new(
            target.pos.x - friendly_pos.x,
            0.0,
            target.pos.z - friendly_pos.z,
        );
        let distance = flat.length();
        let dir = flat.normalize_or_zero();
        let can_see = dir != Vec3::ZERO
            && has_clear_line(
                world,
                friendly_entity,
                target.entity,
                friendly_pos + Vec3::Y * 0.95,
                target.pos,
            );
        let move_dir = friendly_move_dir(friendly_snapshot, dir, distance, can_see);
        if move_dir != Vec3::ZERO {
            if let Some(transform) = world.get_mut::<Transform>(friendly_entity) {
                transform.translation += move_dir * friendly_snapshot.speed * dt;
            }
        }
        if dir != Vec3::ZERO {
            if let Some(transform) = world.get_mut::<Transform>(friendly_entity) {
                transform.rotation = rotation_from_yaw_pitch(dir.z.atan2(dir.x), 0.0);
            }
        }

        let ready = world
            .get::<FriendlySoldier>(friendly_entity)
            .map(|friendly| friendly.fire_timer <= 0.0)
            .unwrap_or(false);
        if ready && can_see && distance <= friendly_snapshot.fire_range {
            if let Some(friendly) = world.get_mut::<FriendlySoldier>(friendly_entity) {
                friendly.fire_timer = friendly.fire_cooldown;
            }
            ai_sword_attack(
                world,
                friendly_entity,
                target.entity,
                target.pos,
                friendly_snapshot.fire_damage,
                0.9,
                CombatRigTeam::Ally,
            );
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.ally_swings += 1;
            }
        }
    }
}

fn nearest_enemy_target(world: &World, origin: Vec3) -> Option<AiTarget> {
    let mut q = QueryState::<(Entity, &EnemySoldier, &Transform, &Health)>::new(world);
    q.collect(world)
        .into_iter()
        .filter(|(_, _, _, health)| !health.is_dead())
        .map(|(entity, _enemy, transform, _health)| AiTarget {
            entity,
            pos: transform.translation + Vec3::Y * 0.9,
        })
        .min_by(|a, b| {
            origin
                .distance_squared(a.pos)
                .total_cmp(&origin.distance_squared(b.pos))
        })
}

fn friendly_move_dir(friendly: FriendlySoldier, dir: Vec3, distance: f32, can_see: bool) -> Vec3 {
    if dir == Vec3::ZERO {
        return Vec3::ZERO;
    }
    if !can_see || distance > friendly.ideal_range * 1.2 {
        return dir;
    }
    if distance < friendly.ideal_range * 0.6 {
        return -dir;
    }
    let side = Vec3::new(-dir.z, 0.0, dir.x).normalize_or_zero();
    let sign = if friendly.strafe_phase.cos() >= 0.0 {
        1.0
    } else {
        -1.0
    };
    side * sign
}

fn run_medic_heal(world: &mut World, healer_entity: Entity, friendly: FriendlySoldier) {
    if friendly.kind != FriendlyKind::Cleric {
        return;
    }
    let ready = world
        .get::<FriendlySoldier>(healer_entity)
        .map(|healer| healer.heal_timer <= 0.0)
        .unwrap_or(false);
    if !ready {
        return;
    }
    let Some(healer_pos) = world
        .get::<Transform>(healer_entity)
        .map(|transform| transform.translation)
    else {
        return;
    };
    let mut candidates = Vec::new();
    if let Some(player) = player_entity(world)
        && let (Some(transform), Some(health)) =
            (world.get::<Transform>(player), world.get::<Health>(player))
        && health.current < health.max
    {
        candidates.push((player, transform.translation, health.max - health.current));
    }
    let mut allies = QueryState::<(Entity, &FriendlySoldier, &Transform, &Health)>::new(world);
    for (entity, _ally, transform, health) in allies.collect(world) {
        if entity != healer_entity && health.current < health.max {
            candidates.push((entity, transform.translation, health.max - health.current));
        }
    }
    let Some((target, _pos, _need)) = candidates
        .into_iter()
        .filter(|(_, pos, _)| healer_pos.distance(*pos) <= 7.0)
        .max_by(|a, b| a.2.total_cmp(&b.2))
    else {
        return;
    };
    if let Some(health) = world.get_mut::<Health>(target) {
        health.apply(-18.0);
    }
    if let Some(healer) = world.get_mut::<FriendlySoldier>(healer_entity) {
        healer.heal_timer = 1.35;
    }
    world.spawn((
        Transform {
            translation: healer_pos + Vec3::Y * 1.5,
            rotation: Quat::IDENTITY,
            scale: Vec3::splat(0.22),
        },
        MeshRenderer::new("sphere").with_material("fps_ally_heal"),
        Lifetime { seconds: 0.35 },
    ));
    queue_sound_event(world, SOUND_HEAL);
}

fn has_clear_line(
    world: &World,
    source: Entity,
    target: Entity,
    origin: Vec3,
    target_pos: Vec3,
) -> bool {
    let to_target = target_pos - origin;
    let distance = to_target.length();
    let dir = to_target.normalize_or_zero();
    if dir == Vec3::ZERO {
        return false;
    }
    let mut q =
        QueryState::<(Entity, &Transform, &Collider, Option<&DestructibleBlock>)>::new(world);
    for (entity, transform, collider, _block) in q.collect(world) {
        if entity == source || entity == target {
            continue;
        }
        let ColliderShape::Box { half_extents } = &collider.shape else {
            continue;
        };
        let min = transform.translation - *half_extents;
        let max = transform.translation + *half_extents;
        if let Some(hit_distance) = ray_aabb(origin, dir, min, max)
            && hit_distance > 0.15
            && hit_distance < distance - 0.35
        {
            return false;
        }
    }
    true
}

fn ai_sword_attack(
    world: &mut World,
    shooter: Entity,
    target: Entity,
    target_pos: Vec3,
    damage: f32,
    _accuracy: f32,
    team: CombatRigTeam,
) {
    let Some(transform) = world.get::<Transform>(shooter).copied() else {
        return;
    };
    let origin = combatant_sword_tip_position(&transform);
    let aim_point = target_pos;
    let dir = (aim_point - origin).normalize_or_zero();
    if dir != Vec3::ZERO {
        spawn_slash_arc(world, origin, dir, team);
    }
    queue_sound_event(
        world,
        match team {
            CombatRigTeam::Ally => SOUND_ALLY_SWING,
            CombatRigTeam::Enemy => SOUND_ENEMY_SWING,
            CombatRigTeam::Player => SOUND_SWORD_SWING,
        },
    );
    if let Some(queue) = world.resource_mut::<Vec<DamageEvent>>() {
        queue.push(DamageEvent {
            target,
            amount: damage,
            source: Some(shooter),
        });
    }
}

fn combatant_sword_tip_position(transform: &Transform) -> Vec3 {
    transform.translation
        + transform.up() * (transform.scale.y * 0.26)
        + transform.right() * (transform.scale.x * 0.30)
        + transform.forward() * (transform.scale.z * 0.82 + 0.72)
}

fn spawn_slash_arc(world: &mut World, origin: Vec3, forward: Vec3, team: CombatRigTeam) {
    let forward = forward.normalize_or_zero();
    if forward == Vec3::ZERO {
        return;
    }
    let right = Vec3::new(-forward.z, 0.0, forward.x).normalize_or_zero();
    world.spawn((
        Transform {
            translation: origin + right * 0.18,
            rotation: Quat::from_rotation_arc(Vec3::Z, forward)
                * Quat::from_euler(glam::EulerRot::XYZ, 0.0, 0.0, 0.72),
            scale: Vec3::new(1.15, 0.08, 0.16),
        },
        MeshRenderer::new("cube").with_material(team.slash_material()),
        VisibleSlash { spin: 8.0 },
        Lifetime {
            seconds: SLASH_EFFECT_SECONDS,
        },
    ));
}

fn pickup_system(world: &mut World) {
    if world
        .resource::<FpsGameState>()
        .map(|state| state.status != FpsMatchStatus::Running)
        .unwrap_or(true)
    {
        return;
    }
    let Some(player_entity) = player_entity(world) else {
        return;
    };
    let Some(player_pos) = world
        .get::<Transform>(player_entity)
        .map(|transform| transform.translation)
    else {
        return;
    };
    let pickups = {
        let mut q = QueryState::<(Entity, &Transform, &Pickup)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, transform, pickup)| {
                transform.translation.distance(player_pos) <= pickup.radius
            })
            .map(|(entity, _, pickup)| (entity, *pickup))
            .collect::<Vec<_>>()
    };

    for (pickup_entity, pickup) in pickups {
        match pickup.kind {
            PickupKind::Health => {
                if let Some(health) = world.get_mut::<Health>(player_entity) {
                    health.apply(-(pickup.amount as f32));
                }
                queue_sound_event(world, SOUND_PICKUP_HEALTH);
            }
            PickupKind::Stamina => {
                if let Some(player) = world.get_mut::<FpsPlayer>(player_entity) {
                    player.magazine = (player.magazine + pickup.amount).min(player.magazine_size);
                }
                queue_sound_event(world, SOUND_PICKUP_STAMINA);
            }
        }
        if let Some(state) = world.resource_mut::<FpsGameState>() {
            state.pickups_taken += 1;
            state.score += 10;
        }
        world.despawn(pickup_entity);
    }
}

fn fps_damage_application_system(world: &mut World) {
    let events = world
        .remove_resource::<Vec<DamageEvent>>()
        .unwrap_or_default();
    world.insert_resource(Vec::<DamageEvent>::new());
    if events.is_empty() {
        return;
    }

    let tick = world
        .resource::<Time>()
        .map(|time| (time.elapsed_seconds() * 60.0) as u64)
        .unwrap_or(0);
    let player = player_entity(world);
    let mut deaths = Vec::new();

    for event in events {
        let dead = if let Some(health) = world.get_mut::<Health>(event.target) {
            health.apply(event.amount);
            health.is_dead()
        } else {
            false
        };

        if Some(event.target) == player && event.amount > 0.0 {
            if let Some(player_entity) = player {
                if let Some(player) = world.get_mut::<FpsPlayer>(player_entity) {
                    player.damage_flash_timer = DAMAGE_FLASH_SECONDS;
                }
            }
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.damage_taken += event.amount;
            }
            queue_sound_event(world, SOUND_PLAYER_HURT);
        }

        let mut buffer = world
            .remove_resource::<EventBuffer>()
            .unwrap_or_else(EventBuffer::new);
        buffer.push(GameplayEvent::Damage {
            tick,
            target: event.target.index(),
            amount: event.amount,
            source: event.source.map(|entity| entity.index()),
        });
        world.insert_resource(buffer);

        if dead {
            deaths.push((event.target, event.source));
        }
    }

    for (entity, source) in deaths {
        let mut buffer = world
            .remove_resource::<EventBuffer>()
            .unwrap_or_else(EventBuffer::new);
        buffer.push(GameplayEvent::Death {
            tick,
            entity: entity.index(),
        });
        world.insert_resource(buffer);

        if Some(entity) == player {
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.status = FpsMatchStatus::Defeat;
            }
            if let Some(flags) = world.resource_mut::<Flags>() {
                flags.lose = true;
            }
            queue_sound_event(world, SOUND_DEFEAT);
            continue;
        }

        if let Some(block) = world.get::<DestructibleBlock>(entity).copied() {
            let pos = world
                .get::<Transform>(entity)
                .map(|transform| transform.translation)
                .unwrap_or(Vec3::ZERO);
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.blocks_destroyed += 1;
                state.score += block.score_value;
            }
            spawn_block_debris(world, pos, block.kind);
            queue_sound_event(world, SOUND_BLOCK_BREAK);
            if let Some(drop) = block.drop {
                spawn_pickup_entity(
                    world,
                    "Block Drop",
                    drop.kind,
                    pos + Vec3::Y * 0.65,
                    drop.amount,
                );
            }
            world.despawn(entity);
            continue;
        }

        if world.has::<EnemySoldier>(entity) {
            if let Some(source) = source {
                if Some(source) == player {
                    if let Some(player_entity) = player {
                        if let Some(player) = world.get_mut::<FpsPlayer>(player_entity) {
                            player.kills += 1;
                        }
                    }
                    if let Some(state) = world.resource_mut::<FpsGameState>() {
                        state.score += 100;
                    }
                } else if world.has::<FriendlySoldier>(source)
                    && let Some(state) = world.resource_mut::<FpsGameState>()
                {
                    state.score += 60;
                }
            }
            queue_sound_event(world, SOUND_ENEMY_DOWN);
            world.despawn(entity);
            continue;
        }

        if world.has::<FriendlySoldier>(entity) {
            if let Some(state) = world.resource_mut::<FpsGameState>() {
                state.allies_lost += 1;
            }
            queue_sound_event(world, SOUND_ALLY_DOWN);
            world.despawn(entity);
        }
    }
}

fn visible_slash_system(world: &mut World) {
    let dt = world
        .resource::<Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    let slashes = {
        let mut q = QueryState::<(Entity, &VisibleSlash)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, slash)| (entity, *slash))
            .collect::<Vec<_>>()
    };

    for (entity, slash) in slashes {
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            transform.rotation *= Quat::from_rotation_z(slash.spin * dt);
        }
    }
}

fn lifetime_system(world: &mut World) {
    let dt = world
        .resource::<Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    let entities = {
        let mut q = QueryState::<(Entity, &Lifetime)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>()
    };
    for entity in entities {
        let expired = if let Some(lifetime) = world.get_mut::<Lifetime>(entity) {
            lifetime.seconds -= dt;
            lifetime.seconds <= 0.0
        } else {
            false
        };
        if expired {
            world.despawn(entity);
        }
    }
}

fn match_state_system(world: &mut World) {
    let status = world
        .resource::<FpsGameState>()
        .map(|state| state.status)
        .unwrap_or(FpsMatchStatus::Defeat);
    if status == FpsMatchStatus::MainMenu {
        sync_flags(world);
        return;
    }
    if status != FpsMatchStatus::Running {
        sync_flags(world);
        return;
    }

    let dt = world
        .resource::<Time>()
        .map(|time| time.delta_seconds())
        .unwrap_or(1.0 / 60.0);
    if let Some(state) = world.resource_mut::<FpsGameState>() {
        state.elapsed_seconds += dt;
    }

    let enemies_remaining = {
        let mut q = QueryState::<&EnemySoldier>::new(world);
        q.collect(world).len()
    };
    let player_dead = player_entity(world)
        .and_then(|entity| world.get::<Health>(entity))
        .map(|health| health.is_dead())
        .unwrap_or(true);
    let elapsed = world
        .resource::<FpsGameState>()
        .map(|state| state.elapsed_seconds)
        .unwrap_or(0.0);

    if player_dead {
        if let Some(state) = world.resource_mut::<FpsGameState>() {
            state.status = FpsMatchStatus::Defeat;
        }
        queue_sound_event(world, SOUND_DEFEAT);
    } else if enemies_remaining == 0 {
        if let Some(state) = world.resource_mut::<FpsGameState>() {
            state.status = FpsMatchStatus::Victory;
            state.score += ((MATCH_LIMIT_SECONDS - elapsed).max(0.0) * 2.0) as i32;
        }
        queue_sound_event(world, SOUND_VICTORY);
    } else if elapsed >= MATCH_LIMIT_SECONDS {
        if let Some(state) = world.resource_mut::<FpsGameState>() {
            state.status = FpsMatchStatus::Defeat;
        }
        queue_sound_event(world, SOUND_DEFEAT);
    }
    sync_flags(world);
}

fn sync_flags(world: &mut World) {
    let Some(state) = world.resource::<FpsGameState>().cloned() else {
        return;
    };
    if let Some(flags) = world.resource_mut::<Flags>() {
        flags.win = state.status == FpsMatchStatus::Victory;
        flags.lose = state.status == FpsMatchStatus::Defeat;
        flags.score = state.score;
    }
}

fn menu_title(status: FpsMatchStatus) -> &'static str {
    match status {
        FpsMatchStatus::MainMenu => "FORGE BLADEGUARD",
        FpsMatchStatus::Paused => "PAUSED",
        FpsMatchStatus::Victory => "VICTORY",
        FpsMatchStatus::Defeat => "DEFEAT",
        FpsMatchStatus::Running => "FORGE BLADEGUARD",
    }
}

fn menu_subtitle(status: FpsMatchStatus) -> &'static str {
    match status {
        FpsMatchStatus::MainMenu => "FIRST-PERSON KNIGHT SWORD ARENA",
        FpsMatchStatus::Paused => "MISSION HOLD",
        FpsMatchStatus::Victory => "EXTRACTION OPEN",
        FpsMatchStatus::Defeat => "SUIT OFFLINE",
        FpsMatchStatus::Running => "CLEAR THE KEEP",
    }
}

fn build_menu_hud(world: &World, state: &FpsGameState, menu: &FpsMenuState) -> HudState {
    let config = world
        .resource::<BladeguardGameConfig>()
        .cloned()
        .unwrap_or_default();
    let entries = menu_entries(state.status);
    let layout = menu_layout(world, entries.len(), menu.mode == FpsMenuMode::Briefing);
    let mut hud = HudState::default();
    hud.crosshair.enabled = false;
    hud.set_bar(
        "menu_panel",
        1.0,
        1.0,
        layout.panel_x,
        layout.panel_y,
        layout.panel_w,
        layout.panel_h,
        [8, 12, 16, 226],
        [8, 12, 16, 226],
    );
    hud.set_text(
        "title",
        if state.status == FpsMatchStatus::MainMenu {
            config.title.as_str()
        } else {
            menu_title(state.status)
        },
        layout.panel_x + 60.0,
        layout.panel_y + 42.0,
        if state.status == FpsMatchStatus::MainMenu {
            42.0
        } else {
            38.0
        },
        match state.status {
            FpsMatchStatus::Victory => [92, 240, 162, 255],
            FpsMatchStatus::Defeat => [255, 88, 72, 255],
            _ => [238, 248, 255, 255],
        },
    );
    hud.set_text(
        "subtitle",
        if state.status == FpsMatchStatus::MainMenu {
            config.subtitle.as_str()
        } else {
            menu_subtitle(state.status)
        },
        layout.panel_x + 64.0,
        layout.panel_y + 96.0,
        18.0,
        [118, 220, 244, 240],
    );

    let selected = menu.selected.min(entries.len().saturating_sub(1));
    for (index, entry) in entries.iter().enumerate() {
        let (button_x, button_y, button_w, button_h) = menu_button_rect(layout, index);
        let y = button_y + 6.0;
        let is_selected = index == selected;
        hud.set_bar(
            format!("menu_button_{index}"),
            1.0,
            1.0,
            button_x,
            button_y,
            button_w,
            button_h,
            if is_selected {
                [24, 116, 142, 235]
            } else {
                [20, 25, 30, 214]
            },
            [20, 25, 30, 214],
        );
        hud.set_text(
            format!("menu_label_{index}"),
            format!("{} {}", if is_selected { ">" } else { " " }, entry.label),
            button_x + 22.0,
            y,
            20.0,
            if is_selected {
                [255, 226, 112, 255]
            } else {
                [220, 232, 238, 242]
            },
        );
        hud.set_text(
            format!("menu_detail_{index}"),
            entry.detail,
            button_x + 50.0,
            y + 23.0,
            12.0,
            [166, 184, 194, 225],
        );
    }

    if menu.mode == FpsMenuMode::Briefing {
        hud.set_bar(
            "briefing_panel",
            1.0,
            1.0,
            layout.button_x,
            layout.briefing_y,
            layout.button_w,
            64.0,
            [10, 18, 24, 230],
            [10, 18, 24, 230],
        );
        hud.set_text(
            "briefing",
            config.objective.briefing,
            layout.button_x + 24.0,
            layout.briefing_y + 12.0,
            13.0,
            [206, 218, 224, 238],
        );
        hud.set_text(
            "controls",
            "Mouse hover/click menu  WASD move  Mouse aim  Click slash  Esc pause/back",
            layout.button_x + 24.0,
            layout.briefing_y + 38.0,
            12.0,
            [154, 206, 222, 232],
        );
    }

    if state.status == FpsMatchStatus::Victory || state.status == FpsMatchStatus::Defeat {
        hud.set_text(
            "run_summary",
            format!(
                "SCORE {}  SWINGS {}/{}  BLOCKS {}  ENEMY STRIKES {}",
                state.score,
                state.swings_hit,
                state.swings,
                state.blocks_destroyed,
                state.enemy_swings
            ),
            layout.panel_x + 68.0,
            layout.panel_y + 130.0,
            14.0,
            [218, 228, 230, 236],
        );
    }

    hud
}

fn hud_system(world: &mut World) {
    let state = world
        .resource::<FpsGameState>()
        .cloned()
        .unwrap_or_default();
    let config = world
        .resource::<BladeguardGameConfig>()
        .cloned()
        .unwrap_or_default();
    if state.status != FpsMatchStatus::Running {
        let menu = world
            .resource::<FpsMenuState>()
            .cloned()
            .unwrap_or_default();
        let hud = build_menu_hud(world, &state, &menu);
        world.insert_resource(hud);
        return;
    }

    let player = player_entity(world).and_then(|entity| {
        let health = world.get::<Health>(entity)?;
        let weapon = world.get::<FpsPlayer>(entity)?;
        Some((*health, *weapon))
    });
    let allies_alive = {
        let mut q = QueryState::<(&FriendlySoldier, &Health)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, health)| !health.is_dead())
            .count()
    };
    let enemies_remaining = {
        let mut q = QueryState::<&EnemySoldier>::new(world);
        q.collect(world).len()
    };
    let blocks_remaining = {
        let mut q = QueryState::<&DestructibleBlock>::new(world);
        q.collect(world).len()
    };

    let mut hud = HudState::default();
    hud.crosshair.enabled = true;
    hud.crosshair.size = player
        .map(|(_, weapon)| {
            if weapon.hit_marker_timer > 0.0 {
                14.0
            } else if weapon.fire_timer > 0.0 {
                8.0
            } else {
                10.0
            }
        })
        .unwrap_or(10.0);
    hud.crosshair.color = player
        .map(|(_, weapon)| {
            if weapon.hit_marker_timer > 0.0 {
                [255, 238, 80, 255]
            } else {
                [245, 250, 255, 220]
            }
        })
        .unwrap_or([245, 250, 255, 220]);

    if let Some((health, weapon)) = player {
        hud.set_bar(
            "health",
            health.current,
            health.max,
            24.0,
            642.0,
            260.0,
            18.0,
            if weapon.damage_flash_timer > 0.0 {
                [255, 70, 54, 235]
            } else {
                [72, 220, 120, 230]
            },
            [20, 24, 28, 210],
        );
        hud.set_text(
            "health_text",
            format!("HP {:03.0}/{:03.0}", health.current, health.max),
            24.0,
            614.0,
            18.0,
            [236, 244, 238, 245],
        );
        hud.set_text(
            "stamina",
            format!("{:03} / {:03}", weapon.magazine, weapon.magazine_size),
            1080.0,
            610.0,
            30.0,
            if weapon.fire_timer > 0.0 {
                [255, 202, 90, 245]
            } else {
                [236, 244, 250, 245]
            },
        );
        hud.set_text(
            "weapon",
            if weapon.fire_timer > 0.0 {
                "RECOVERING"
            } else {
                "LONGSWORD"
            },
            1080.0,
            648.0,
            15.0,
            [174, 202, 220, 230],
        );
        if weapon.fire_timer > 0.0 {
            hud.set_bar(
                "recovery",
                SWORD_COOLDOWN_SECONDS - weapon.fire_timer,
                SWORD_COOLDOWN_SECONDS,
                1080.0,
                674.0,
                164.0,
                10.0,
                [255, 200, 86, 230],
                [24, 28, 32, 210],
            );
        }
    }

    hud.set_text(
        "score",
        format!("SCORE {}", state.score),
        24.0,
        24.0,
        24.0,
        [246, 248, 235, 250],
    );
    hud.set_text(
        "objective",
        format!(
            "{}  HOSTILES {}  SQUAD {}  BLOCKS {}  TIME {:03.0}",
            config.objective.hud,
            enemies_remaining,
            allies_alive,
            blocks_remaining,
            (MATCH_LIMIT_SECONDS - state.elapsed_seconds).max(0.0)
        ),
        24.0,
        56.0,
        16.0,
        [178, 208, 220, 235],
    );

    let status = match state.status {
        FpsMatchStatus::MainMenu => "READY",
        FpsMatchStatus::Running => config.objective.running_status.as_str(),
        FpsMatchStatus::Paused => "PAUSED",
        FpsMatchStatus::Victory => config.objective.victory_status.as_str(),
        FpsMatchStatus::Defeat => config.objective.defeat_status.as_str(),
    };
    hud.set_text(
        "status",
        status,
        470.0,
        34.0,
        22.0,
        match state.status {
            FpsMatchStatus::MainMenu => [220, 236, 244, 240],
            FpsMatchStatus::Running => [220, 236, 244, 240],
            FpsMatchStatus::Paused => [255, 226, 112, 245],
            FpsMatchStatus::Victory => [92, 240, 162, 250],
            FpsMatchStatus::Defeat => [255, 88, 72, 250],
        },
    );
    hud.set_text(
        "firefight",
        format!(
            "ENEMY STRIKES {}  ALLY STRIKES {}  ALLIES LOST {}",
            state.enemy_swings, state.ally_swings, state.allies_lost
        ),
        24.0,
        82.0,
        14.0,
        [210, 188, 150, 225],
    );

    world.insert_resource(hud);
}

pub fn snapshot(world: &World) -> FpsSnapshot {
    let state = world
        .resource::<FpsGameState>()
        .cloned()
        .unwrap_or_default();
    let player = player_entity(world).and_then(|entity| {
        let transform = world.get::<Transform>(entity)?;
        let health = world.get::<Health>(entity)?;
        let player = world.get::<FpsPlayer>(entity)?;
        let controller = world.get::<CharacterController>(entity)?;
        Some(PlayerSnapshot {
            id: entity.index(),
            pos: vec3_array(transform.translation),
            health: [health.current, health.max],
            stamina: [player.magazine, player.magazine_size],
            recovering: player.fire_timer > 0.0,
            kills: player.kills,
            yaw: controller.yaw,
            pitch: controller.pitch,
        })
    });

    let enemies = {
        let mut q = QueryState::<(
            Entity,
            &EnemySoldier,
            &Transform,
            &Health,
            Option<&EntityName>,
        )>::new(world);
        let mut enemies = q
            .collect(world)
            .into_iter()
            .map(|(entity, enemy, transform, health, name)| EnemySnapshot {
                id: entity.index(),
                name: name.map(|name| name.0.clone()),
                kind: enemy.kind,
                pos: vec3_array(transform.translation),
                health: [health.current, health.max],
            })
            .collect::<Vec<_>>();
        enemies.sort_by_key(|enemy| enemy.id);
        enemies
    };

    let allies = {
        let mut q = QueryState::<(
            Entity,
            &FriendlySoldier,
            &Transform,
            &Health,
            Option<&EntityName>,
        )>::new(world);
        let mut allies = q
            .collect(world)
            .into_iter()
            .map(|(entity, ally, transform, health, name)| AllySnapshot {
                id: entity.index(),
                name: name.map(|name| name.0.clone()),
                kind: ally.kind,
                pos: vec3_array(transform.translation),
                health: [health.current, health.max],
            })
            .collect::<Vec<_>>();
        allies.sort_by_key(|ally| ally.id);
        allies
    };

    let pickups = {
        let mut q = QueryState::<(Entity, &Pickup, &Transform, Option<&EntityName>)>::new(world);
        let mut pickups = q
            .collect(world)
            .into_iter()
            .map(|(entity, pickup, transform, name)| PickupSnapshot {
                id: entity.index(),
                name: name.map(|name| name.0.clone()),
                kind: pickup.kind,
                pos: vec3_array(transform.translation),
                amount: pickup.amount,
            })
            .collect::<Vec<_>>();
        pickups.sort_by_key(|pickup| pickup.id);
        pickups
    };

    let blocks = {
        let mut q = QueryState::<(
            Entity,
            &DestructibleBlock,
            &Transform,
            &Health,
            Option<&EntityName>,
        )>::new(world);
        let mut blocks = q
            .collect(world)
            .into_iter()
            .map(|(entity, block, transform, health, name)| BlockSnapshot {
                id: entity.index(),
                name: name.map(|name| name.0.clone()),
                kind: block.kind,
                pos: vec3_array(transform.translation),
                health: [health.current, health.max],
            })
            .collect::<Vec<_>>();
        blocks.sort_by_key(|block| block.id);
        blocks
    };

    FpsSnapshot {
        status: state.status,
        elapsed_seconds: state.elapsed_seconds,
        simulation_tick: world
            .resource::<SimulationTick>()
            .map(|tick| tick.0)
            .unwrap_or(0),
        score: state.score,
        swings: state.swings,
        swings_hit: state.swings_hit,
        blocks_destroyed: state.blocks_destroyed,
        enemy_swings: state.enemy_swings,
        ally_swings: state.ally_swings,
        player,
        allies,
        enemies,
        pickups,
        blocks,
    }
}

pub fn player_entity(world: &World) -> Option<Entity> {
    let mut q = QueryState::<(Entity, &FpsPlayer)>::new(world);
    q.collect(world)
        .into_iter()
        .map(|(entity, _)| entity)
        .min_by_key(|entity| entity.index())
}

fn vec3_array(v: Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn vec3_from_array(v: [f32; 3]) -> Vec3 {
    Vec3::new(v[0], v[1], v[2])
}

fn spawn_hit_marker(world: &mut World, target: Entity) {
    let Some(target_pos) = world
        .get::<Transform>(target)
        .map(|transform| transform.translation)
    else {
        return;
    };
    world.spawn((
        Transform {
            translation: target_pos + Vec3::Y * 1.45,
            rotation: Quat::IDENTITY,
            scale: Vec3::splat(0.28),
        },
        MeshRenderer::new("sphere").with_material("fps_hit_marker"),
        Lifetime { seconds: 0.18 },
    ));
}

fn spawn_block_debris(world: &mut World, pos: Vec3, kind: BlockKind) {
    let material = block_material(kind);
    let offsets = [
        Vec3::new(-0.22, 0.18, -0.18),
        Vec3::new(0.20, 0.28, -0.14),
        Vec3::new(-0.10, 0.36, 0.24),
        Vec3::new(0.24, 0.16, 0.22),
    ];
    for (i, offset) in offsets.into_iter().enumerate() {
        world.spawn((
            EntityName(format!("Block Debris {}", i + 1)),
            Transform {
                translation: pos + offset,
                rotation: Quat::from_euler(
                    glam::EulerRot::XYZ,
                    0.35 * i as f32,
                    0.6 * i as f32,
                    0.25,
                ),
                scale: Vec3::splat(0.18),
            },
            MeshRenderer::new("cube").with_material(material),
            Lifetime { seconds: 0.6 },
        ));
    }
}

pub fn setup_world(world: &mut World) {
    let config = world
        .resource::<BladeguardGameConfig>()
        .cloned()
        .unwrap_or_default();
    spawn_arena(world, &config.map);
    spawn_lighting(world);
    spawn_player(world, &config.player);
    spawn_first_person_view_model(world);
    spawn_allies(world, &config.allies);
    spawn_enemies(world, &config.waves);
    spawn_pickups(world, &config.pickups);
    info!(objective = %config.objective.hud, "Forge Bladeguard ready");
}

fn spawn_arena(world: &mut World, map: &BladeguardMapConfig) {
    spawn_static_box_from_config(world, &map.floor);
    spawn_voxel_floor_detail(world);

    for static_box in &map.static_boxes {
        spawn_static_box_from_config(world, static_box);
    }

    spawn_voxel_towers(world);
    spawn_destructible_blocks(world, &map.destructible_blocks);

    world.spawn((
        EntityName(map.extraction_beacon.name.clone()),
        Transform {
            translation: vec3_from_array(map.extraction_beacon.position),
            rotation: Quat::IDENTITY,
            scale: vec3_from_array(map.extraction_beacon.scale),
        },
        MeshRenderer::new(&map.extraction_beacon.mesh)
            .with_material(&map.extraction_beacon.material),
    ));
}

fn spawn_static_box(world: &mut World, name: &str, center: Vec3, size: Vec3, material: &str) {
    world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: center,
            rotation: Quat::IDENTITY,
            scale: size,
        },
        MeshRenderer::new("cube").with_material(material),
        RigidBody {
            body_type: RigidBodyType::Fixed,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Box {
                half_extents: size * 0.5,
            },
            ..Default::default()
        },
    ));
}

fn spawn_static_box_from_config(world: &mut World, config: &BladeguardBoxConfig) {
    spawn_static_box(
        world,
        &config.name,
        vec3_from_array(config.center),
        vec3_from_array(config.size),
        &config.material,
    );
}

fn spawn_voxel_floor_detail(world: &mut World) {
    for x in -10..=10 {
        for z in -10..=10 {
            if (x + z) % 4 == 0 {
                world.spawn((
                    EntityName(format!("Voxel Floor Tile {x}:{z}")),
                    Transform {
                        translation: Vec3::new(x as f32 * 3.8, 0.02, z as f32 * 3.8),
                        rotation: Quat::IDENTITY,
                        scale: Vec3::new(3.0, 0.04, 3.0),
                    },
                    MeshRenderer::new("cube").with_material(if (x + z) % 2 == 0 {
                        "fps_grass_block"
                    } else {
                        "fps_dirt_block"
                    }),
                ));
            }
        }
    }
}

fn spawn_voxel_towers(world: &mut World) {
    let tower_bases = [
        Vec3::new(-17.0, 0.5, -2.0),
        Vec3::new(18.0, 0.5, -13.0),
        Vec3::new(-17.0, 0.5, 17.0),
        Vec3::new(4.0, 0.5, 16.0),
        Vec3::new(30.0, 0.5, -30.0),
        Vec3::new(-31.0, 0.5, -29.0),
        Vec3::new(31.0, 0.5, 29.0),
        Vec3::new(-30.0, 0.5, 31.0),
    ];
    for (tower_index, base) in tower_bases.into_iter().enumerate() {
        for level in 0..3 {
            let size = 1.0 - level as f32 * 0.08;
            spawn_static_box(
                world,
                &format!("Voxel Tower {} Block {}", tower_index + 1, level + 1),
                base + Vec3::Y * level as f32,
                Vec3::new(size, 1.0, size),
                if tower_index % 2 == 0 {
                    "fps_stone_block"
                } else {
                    "fps_dirt_block"
                },
            );
        }
    }

    let steps = [
        (Vec3::new(-10.0, 0.25, -12.0), Vec3::new(2.0, 0.5, 2.0)),
        (Vec3::new(-9.0, 0.75, -12.0), Vec3::new(2.0, 0.5, 2.0)),
        (Vec3::new(-8.0, 1.25, -12.0), Vec3::new(2.0, 0.5, 2.0)),
        (Vec3::new(12.0, 0.25, -14.0), Vec3::new(2.0, 0.5, 2.0)),
        (Vec3::new(12.0, 0.75, -13.0), Vec3::new(2.0, 0.5, 2.0)),
    ];
    for (i, (center, size)) in steps.into_iter().enumerate() {
        spawn_static_box(
            world,
            &format!("Voxel Step {}", i + 1),
            center,
            size,
            "fps_stone_block",
        );
    }
}

fn spawn_destructible_blocks(world: &mut World, blocks: &[BladeguardBlockConfig]) {
    for block in blocks {
        spawn_destructible_block(
            world,
            &block.name,
            block.kind,
            vec3_from_array(block.position),
            block.health,
            block.drop,
        );
    }
}

fn spawn_destructible_block(
    world: &mut World,
    name: &str,
    kind: BlockKind,
    center: Vec3,
    health: f32,
    drop: Option<PickupDrop>,
) {
    world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: center,
            rotation: Quat::IDENTITY,
            scale: Vec3::splat(1.1),
        },
        MeshRenderer::new("cube").with_material(block_material(kind)),
        RigidBody {
            body_type: RigidBodyType::Fixed,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Box {
                half_extents: Vec3::splat(0.55),
            },
            ..Default::default()
        },
        Health::new(health),
        DestructibleBlock {
            kind,
            score_value: match kind {
                BlockKind::Ore => 40,
                BlockKind::Crate => 25,
                _ => 15,
            },
            drop,
        },
    ));
    if let Some(state) = world.resource_mut::<FpsGameState>() {
        state.blocks_spawned += 1;
    }
}

fn block_material(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Dirt => "fps_dirt_block",
        BlockKind::Grass => "fps_grass_block",
        BlockKind::Stone => "fps_stone_block",
        BlockKind::Ore => "fps_ore_block",
        BlockKind::Crate => "fps_crate_block",
    }
}

fn spawn_lighting(world: &mut World) {
    world.spawn((
        Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_euler(glam::EulerRot::XYZ, -0.75, 0.65, 0.0),
            scale: Vec3::ONE,
        },
        DirectionalLight {
            color: [1.0, 0.92, 0.78],
            intensity: 4.0,
            shadows: true,
        },
    ));
    world.spawn((
        Transform::default(),
        AmbientLight {
            color: [0.24, 0.29, 0.34],
            intensity: 0.45,
        },
    ));
}

fn spawn_player(world: &mut World, config: &BladeguardPlayerConfig) {
    let player_class = PlayerClass {
        name: config.name.clone(),
        mesh: "capsule".to_string(),
        move_speed: config.move_speed,
        jump_force: config.jump_force,
        sprint_multiplier: config.sprint_multiplier,
        eye_height: config.eye_height,
        camera_mode: CameraMode::FirstPerson,
        mouse_sensitivity: config.mouse_sensitivity,
        collider_half_height: 0.55,
        collider_radius: 0.32,
        ..PlayerClass::default()
    };
    let player = spawn_player_entity(
        world,
        vec3_from_array(config.position),
        &player_class,
        &SpawnPlayerOpts {
            camera_mode_override: Some(CameraMode::FirstPerson),
            yaw: config.yaw,
        },
    );
    let _ = world.remove::<Camera>(player);
    let _ = world.remove::<MeshRenderer>(player);
    world.insert(player, EntityName(config.name.clone()));
    world.insert(player, FpsPlayer::default());
    world.insert(player, Health::new(config.health));

    world.spawn((
        EntityName("First Person Camera".to_string()),
        Transform::default(),
        Camera {
            is_active: true,
            projection: Projection::Perspective {
                fov: 88.0_f32.to_radians(),
                near: 0.04,
                far: 400.0,
            },
            clear_color: [0.055, 0.075, 0.095, 1.0],
        },
    ));
}

fn spawn_first_person_view_model(world: &mut World) {
    let parts = [
        (
            "Left Gauntlet",
            ViewModelPartKind::LeftArm,
            Vec3::new(-0.25, -0.39, 0.52),
            Vec3::new(0.0, 0.0, -0.18),
            Vec3::new(0.16, 0.18, 0.58),
            "fps_arm_left",
        ),
        (
            "Right Gauntlet",
            ViewModelPartKind::RightArm,
            Vec3::new(0.27, -0.39, 0.58),
            Vec3::new(0.0, 0.0, 0.16),
            Vec3::new(0.16, 0.18, 0.62),
            "fps_arm_right",
        ),
        (
            "Longsword Hilt",
            ViewModelPartKind::SwordHilt,
            Vec3::new(0.18, -0.30, 0.82),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.14, 0.14, 0.38),
            "fps_player_guard",
        ),
        (
            "Longsword Blade",
            ViewModelPartKind::SwordBlade,
            Vec3::new(0.18, -0.20, 1.28),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.07, 0.04, 1.02),
            "fps_player_sword",
        ),
        (
            "Crossguard",
            ViewModelPartKind::Crossguard,
            Vec3::new(0.18, -0.20, 0.96),
            Vec3::new(0.0, 0.0, 1.57),
            Vec3::new(0.05, 0.05, 0.46),
            "fps_player_guard",
        ),
        (
            "Slash Arc",
            ViewModelPartKind::SlashArc,
            Vec3::new(0.46, -0.18, 1.42),
            Vec3::new(0.0, 0.0, 0.68),
            Vec3::new(1.18, 0.045, 0.12),
            "fps_player_slash",
        ),
    ];

    for (name, kind, offset, rotation, base_scale, material) in parts {
        world.spawn((
            EntityName(name.to_string()),
            Transform {
                translation: Vec3::new(0.0, -20.0, 0.0),
                rotation: Quat::IDENTITY,
                scale: if matches!(kind, ViewModelPartKind::SlashArc) {
                    Vec3::splat(0.001)
                } else {
                    base_scale
                },
            },
            MeshRenderer::new("cube").with_material(material),
            FirstPersonViewModel {
                kind,
                offset,
                rotation,
                base_scale,
            },
        ));
    }
}

fn spawn_allies(world: &mut World, allies: &[BladeguardAllyConfig]) {
    for ally in allies {
        spawn_ally(world, &ally.name, ally.kind, vec3_from_array(ally.position));
    }
}

fn spawn_ally(world: &mut World, name: &str, kind: FriendlyKind, pos: Vec3) {
    let (health, scale, speed, damage, cooldown, range, ideal, material) = match kind {
        FriendlyKind::Vanguard => (
            95.0,
            Vec3::new(0.75, 1.45, 0.75),
            3.55,
            32.0,
            0.82,
            3.25,
            2.25,
            "fps_ally_vanguard",
        ),
        FriendlyKind::Cleric => (
            80.0,
            Vec3::new(0.7, 1.35, 0.7),
            3.25,
            22.0,
            0.95,
            3.0,
            2.2,
            "fps_ally_medic",
        ),
        FriendlyKind::Guardian => (
            130.0,
            Vec3::new(1.0, 1.75, 1.0),
            2.75,
            48.0,
            1.15,
            3.45,
            2.45,
            "fps_ally_guardian",
        ),
    };
    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: rotation_from_yaw_pitch(0.45, 0.0),
            scale,
        },
        MeshRenderer::new("cube").with_material(material),
        RigidBody {
            body_type: RigidBodyType::KinematicPositionBased,
            gravity_scale: 0.0,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Capsule {
                half_height: scale.y * 0.35,
                radius: scale.x * 0.35,
            },
            ..Default::default()
        },
        Velocity::default(),
        Health::new(health),
        FriendlySoldier {
            kind,
            speed,
            fire_range: range,
            ideal_range: ideal,
            fire_damage: damage,
            fire_cooldown: cooldown,
            fire_timer: 0.25,
            hit_radius: scale.x.max(0.7),
            strafe_phase: pos.x * 0.41 + pos.z * 0.27,
            heal_timer: 0.8,
        },
    ));
    spawn_combat_rig(world, entity, CombatRigTeam::Ally, scale);
    if let Some(state) = world.resource_mut::<FpsGameState>() {
        state.allies_spawned += 1;
    }
}

fn spawn_combat_rig(world: &mut World, parent: Entity, team: CombatRigTeam, body_scale: Vec3) {
    let (arm_material, weapon_material, flash_material) = match team {
        CombatRigTeam::Ally => ("fps_ally_arm", "fps_ally_sword", "fps_ally_slash"),
        CombatRigTeam::Enemy => ("fps_enemy_arm", "fps_enemy_sword", "fps_enemy_slash"),
        CombatRigTeam::Player => ("fps_arm_right", "fps_player_sword", "fps_player_slash"),
    };
    let chest_y = body_scale.y * 0.16;
    let parts = [
        (
            "Left Arm",
            CombatRigPartKind::LeftArm,
            Vec3::new(-body_scale.x * 0.72, chest_y, body_scale.z * 0.10),
            Vec3::new(0.08, 0.0, -0.14),
            Vec3::new(0.26, 0.28, 0.82),
            arm_material,
        ),
        (
            "Right Arm",
            CombatRigPartKind::RightArm,
            Vec3::new(body_scale.x * 0.72, chest_y, body_scale.z * 0.16),
            Vec3::new(0.08, 0.0, 0.14),
            Vec3::new(0.26, 0.28, 0.82),
            arm_material,
        ),
        (
            "Sword Hilt",
            CombatRigPartKind::SwordHilt,
            Vec3::new(body_scale.x * 0.30, chest_y + 0.03, body_scale.z * 0.78),
            Vec3::ZERO,
            Vec3::new(0.18, 0.16, 0.44),
            weapon_material,
        ),
        (
            "Sword Blade",
            CombatRigPartKind::SwordBlade,
            Vec3::new(body_scale.x * 0.30, chest_y + 0.05, body_scale.z * 1.26),
            Vec3::ZERO,
            Vec3::new(0.10, 0.06, 1.14),
            weapon_material,
        ),
        (
            "Slash Arc",
            CombatRigPartKind::SlashArc,
            Vec3::new(body_scale.x * 0.30, chest_y + 0.05, body_scale.z * 1.74),
            Vec3::new(0.0, 0.0, 0.65),
            Vec3::new(1.1, 0.06, 0.14),
            flash_material,
        ),
    ];

    for (name, kind, offset, rotation, base_scale, material) in parts {
        world.spawn((
            EntityName(format!("{team:?} {name}")),
            Transform {
                translation: Vec3::new(0.0, -30.0, 0.0),
                rotation: Quat::IDENTITY,
                scale: if kind == CombatRigPartKind::SlashArc {
                    Vec3::splat(0.001)
                } else {
                    base_scale
                },
            },
            MeshRenderer::new("cube").with_material(material),
            CombatRigPart {
                parent,
                team,
                kind,
                offset,
                rotation,
                base_scale,
            },
        ));
    }
}

fn spawn_enemies(world: &mut World, waves: &[BladeguardWaveConfig]) {
    for wave in waves {
        if let Some(state) = world.resource_mut::<FpsGameState>() {
            state.wave = wave.index;
        }
        for enemy in &wave.enemies {
            spawn_enemy(
                world,
                &enemy.name,
                enemy.kind,
                vec3_from_array(enemy.position),
            );
        }
    }
}

fn spawn_enemy(world: &mut World, name: &str, kind: EnemyKind, pos: Vec3) {
    let (
        health,
        scale,
        speed,
        attack_damage,
        cooldown,
        attack_range,
        ideal_range,
        accuracy,
        material,
    ) = match kind {
        EnemyKind::Footman => (
            80.0,
            Vec3::new(0.75, 1.45, 0.75),
            3.55,
            14.0,
            0.95,
            3.05,
            2.1,
            1.0,
            "fps_enemy_footman",
        ),
        EnemyKind::Duelist => (
            70.0,
            Vec3::new(0.8, 1.45, 0.8),
            4.05,
            13.0,
            0.64,
            3.20,
            2.35,
            1.0,
            "fps_enemy_duelist",
        ),
        EnemyKind::Champion => (
            110.0,
            Vec3::new(1.15, 2.1, 1.15),
            2.75,
            22.0,
            1.24,
            3.55,
            2.45,
            1.0,
            "fps_enemy_champion",
        ),
    };
    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: rotation_from_yaw_pitch(0.0, 0.0),
            scale,
        },
        MeshRenderer::new("cube").with_material(material),
        RigidBody {
            body_type: RigidBodyType::KinematicPositionBased,
            gravity_scale: 0.0,
            ..Default::default()
        },
        Collider {
            shape: ColliderShape::Capsule {
                half_height: scale.y * 0.35,
                radius: scale.x * 0.35,
            },
            ..Default::default()
        },
        Velocity::default(),
        Health::new(health),
        EnemySoldier {
            kind,
            speed,
            attack_range,
            ideal_range,
            attack_damage,
            attack_cooldown: cooldown,
            attack_timer: 0.4,
            detection_range: 105.0,
            hit_radius: scale.x.max(0.75),
            strafe_phase: pos.x * 0.33 + pos.z * 0.19,
            accuracy,
        },
    ));
    spawn_combat_rig(world, entity, CombatRigTeam::Enemy, scale);
    if let Some(state) = world.resource_mut::<FpsGameState>() {
        state.enemies_spawned += 1;
    }
}

fn spawn_pickups(world: &mut World, pickups: &[BladeguardPickupConfig]) {
    for pickup in pickups {
        let material = pickup
            .material
            .as_deref()
            .unwrap_or_else(|| default_pickup_material(pickup.kind));
        spawn_pickup_entity_with_material(
            world,
            &pickup.name,
            pickup.kind,
            vec3_from_array(pickup.position),
            pickup.amount,
            material,
        );
    }
}

fn spawn_pickup_entity(world: &mut World, name: &str, kind: PickupKind, pos: Vec3, amount: u32) {
    spawn_pickup_entity_with_material(
        world,
        name,
        kind,
        pos,
        amount,
        default_pickup_material(kind),
    );
}

fn default_pickup_material(kind: PickupKind) -> &'static str {
    match kind {
        PickupKind::Health => "fps_pickup_health",
        PickupKind::Stamina => "fps_pickup_stamina",
    }
}

fn spawn_pickup_entity_with_material(
    world: &mut World,
    name: &str,
    kind: PickupKind,
    pos: Vec3,
    amount: u32,
    material: &str,
) {
    world.spawn((
        EntityName(name.to_string()),
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale: Vec3::splat(0.7),
        },
        MeshRenderer::new("cube").with_material(material),
        Pickup {
            kind,
            amount,
            radius: 1.25,
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headless_game() -> App {
        let mut app = App::new();
        configure_headless_app(&mut app);
        app.step(1);
        app
    }

    fn first_enemy_id(world: &World) -> u32 {
        snapshot(world).enemies.first().expect("enemy").id
    }

    fn first_block_id(world: &World) -> u32 {
        snapshot(world).blocks.first().expect("block").id
    }

    fn view_model_part_transform(world: &World, kind: ViewModelPartKind) -> Transform {
        let mut q = QueryState::<(&FirstPersonViewModel, &Transform)>::new(world);
        q.collect(world)
            .into_iter()
            .find_map(|(view, transform)| (view.kind == kind).then_some(*transform))
            .expect("view model part")
    }

    fn combat_rig_part_count(world: &World) -> usize {
        let mut q = QueryState::<&CombatRigPart>::new(world);
        q.collect(world).len()
    }

    fn visible_slash_count(world: &World) -> usize {
        let mut q = QueryState::<&VisibleSlash>::new(world);
        q.collect(world).len()
    }

    fn hud_text(world: &World, id: &str) -> String {
        let hud = world.resource::<HudState>().expect("hud state");
        hud.elements
            .iter()
            .find_map(|element| match element {
                forge_ui::HudElement::Text(text) if text.id == id => Some(text.text.clone()),
                _ => None,
            })
            .expect("hud text")
    }

    fn install_configured_sound_queue(world: &mut World) {
        let library = world
            .resource::<BladeguardGameConfig>()
            .expect("game config")
            .sound_library();
        world.insert_resource(library);
        world.insert_resource(SoundEventQueue::default());
    }

    fn queued_sound_names(world: &World) -> Vec<String> {
        world
            .resource::<SoundEventQueue>()
            .map(|queue| {
                queue
                    .events
                    .iter()
                    .map(|event| event.name.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    fn move_player_near(world: &mut World, target: Vec3) {
        let player = player_entity(world).expect("player");
        if let Some(transform) = world.get_mut::<Transform>(player) {
            transform.translation = target + Vec3::new(-SWORD_RANGE * 0.55, 0.35, 0.0);
        }
    }

    fn enemy_position(world: &World, target: u32) -> Vec3 {
        let mut q = QueryState::<(Entity, &Transform, &EnemySoldier)>::new(world);
        q.collect(world)
            .into_iter()
            .find_map(|(entity, transform, _)| {
                (entity.index() == target).then_some(transform.translation)
            })
            .expect("enemy position")
    }

    fn block_position(world: &World, target: u32) -> Vec3 {
        let mut q = QueryState::<(Entity, &Transform, &DestructibleBlock)>::new(world);
        q.collect(world)
            .into_iter()
            .find_map(|(entity, transform, _)| {
                (entity.index() == target).then_some(transform.translation)
            })
            .expect("block position")
    }

    fn restore_player_health(world: &mut World) {
        let player = player_entity(world).expect("player");
        if let Some(health) = world.get_mut::<Health>(player) {
            health.current = health.max;
        }
    }

    fn empower_player_for_agent_test(world: &mut World) {
        let player = player_entity(world).expect("player");
        if let Some(health) = world.get_mut::<Health>(player) {
            health.max = 5000.0;
            health.current = health.max;
        }
    }

    fn tap_key(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<InputState>()
            .expect("input")
            .process_event(&forge_input::RawInputEvent::KeyPressed(key));
        app.step(1);
        app.world_mut()
            .resource_mut::<InputState>()
            .expect("input")
            .process_event(&forge_input::RawInputEvent::KeyReleased(key));
        app.step(1);
    }

    #[test]
    fn embedded_game_config_is_valid_and_round_trips() {
        let config =
            BladeguardGameConfig::from_json_str(EMBEDDED_BLADEGUARD_GAME_CONFIG_JSON).unwrap();
        assert_eq!(config.allies.len(), 3);
        assert_eq!(config.enemy_count(), 14);
        assert_eq!(config.pickups.len(), 7);
        assert_eq!(config.map.destructible_blocks.len(), 12);
        assert_eq!(config.objective.hud, "CLEAR THE KEEP");
        assert!(config.materials.contains_key("fps_player_sword"));
        assert!(config.sounds.contains_key(SOUND_SWORD_SWING));

        let registry = config.material_registry();
        let player_sword = registry
            .get("fps_player_sword")
            .expect("player sword material");
        assert_eq!(player_sword.color, [0.82, 0.88, 0.90, 1.0]);

        let library = config.sound_library();
        let sword_swing = library.get(SOUND_SWORD_SWING).expect("sword swing sound");
        assert_eq!(sword_swing.clip, "assets/sounds/bladeguard/sword_swing.wav");
        assert!(!sword_swing.looping);
        for sound in config.sounds.values() {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(&sound.clip);
            assert!(
                path.is_file(),
                "configured sound clip should exist: {}",
                path.display()
            );
            assert!(
                std::fs::metadata(&path).unwrap().len() > 44,
                "configured sound clip should not be empty: {}",
                path.display()
            );
        }

        let json = serde_json::to_string(&config).unwrap();
        let reparsed = BladeguardGameConfig::from_json_str(&json).unwrap();
        assert_eq!(reparsed, config);
    }

    #[test]
    fn material_and_sound_config_are_optional_defaults() {
        let mut value: serde_json::Value =
            serde_json::from_str(EMBEDDED_BLADEGUARD_GAME_CONFIG_JSON).unwrap();
        let object = value.as_object_mut().expect("config object");
        object.remove("materials");
        object.remove("sounds");

        let json = serde_json::to_string(&value).unwrap();
        let config = BladeguardGameConfig::from_json_str(&json).unwrap();

        assert!(config.materials.is_empty());
        assert!(config.sounds.is_empty());
        assert!(config.material_registry().get("fps_player_sword").is_none());
        assert!(config.sound_library().is_empty());
    }

    #[test]
    fn rendered_setup_installs_configured_materials_and_sounds() {
        let mut config = BladeguardGameConfig::default();
        config.materials.clear();
        config.sounds.clear();
        config.materials.insert(
            "fps_floor_base".to_string(),
            MaterialProperties::new([0.25, 0.35, 0.45, 1.0]).with_roughness(0.21),
        );
        config.sounds.insert(
            "test_chime".to_string(),
            SoundDefinition::one_shot("assets/sounds/bladeguard/test_chime.wav", 0.33),
        );

        let mut app = App::new();
        configure_rendered_app_with_config(&mut app, config);

        let registry = app
            .world()
            .resource::<MaterialRegistry>()
            .expect("material registry");
        assert_eq!(
            registry.resolve(Some("fps_floor_base")).color,
            [0.25, 0.35, 0.45, 1.0]
        );
        assert_eq!(registry.resolve(Some("fps_floor_base")).roughness, 0.21);

        let library = app
            .world()
            .resource::<SoundLibrary>()
            .expect("sound library");
        let sound = library.get("test_chime").expect("configured sound");
        assert_eq!(sound.clip, "assets/sounds/bladeguard/test_chime.wav");
        assert_eq!(sound.volume, 0.33);
        assert!(app.world().has_resource::<SoundEventQueue>());
    }

    #[test]
    fn injected_game_config_controls_authoring_spawns_and_objective() {
        let mut config = BladeguardGameConfig::default();
        config.objective.hud = "DEFEND THE ANVIL".to_string();
        config.allies = vec![BladeguardAllyConfig {
            name: "Config Ally".to_string(),
            kind: FriendlyKind::Guardian,
            position: [-12.5, 1.0, -12.0],
        }];
        config.waves = vec![BladeguardWaveConfig {
            name: "Config Wave".to_string(),
            index: 7,
            enemies: vec![BladeguardEnemyConfig {
                name: "Config Enemy".to_string(),
                kind: EnemyKind::Champion,
                position: [4.0, 1.05, -13.0],
            }],
        }];
        config.pickups = vec![BladeguardPickupConfig {
            name: "Config Relic".to_string(),
            kind: PickupKind::Stamina,
            position: [1.0, 0.35, -16.0],
            amount: 99,
            material: None,
        }];
        config.map.destructible_blocks = vec![BladeguardBlockConfig {
            name: "Config Crate".to_string(),
            kind: BlockKind::Crate,
            position: [-10.5, 0.55, -4.0],
            health: 65.0,
            drop: Some(PickupDrop {
                kind: PickupKind::Health,
                amount: 11,
            }),
        }];

        let mut app = App::new();
        configure_headless_app_with_config(&mut app, config);
        app.step(1);

        let snapshot = snapshot(app.world());
        assert_eq!(snapshot.allies.len(), 1);
        assert_eq!(snapshot.allies[0].name.as_deref(), Some("Config Ally"));
        assert_eq!(snapshot.enemies.len(), 1);
        assert_eq!(snapshot.enemies[0].name.as_deref(), Some("Config Enemy"));
        assert_eq!(snapshot.pickups.len(), 1);
        assert_eq!(snapshot.pickups[0].name.as_deref(), Some("Config Relic"));
        assert_eq!(snapshot.pickups[0].amount, 99);
        assert_eq!(snapshot.blocks.len(), 1);
        assert_eq!(snapshot.blocks[0].name.as_deref(), Some("Config Crate"));
        assert!(hud_text(app.world(), "objective").contains("DEFEND THE ANVIL"));
    }

    #[test]
    fn headless_setup_spawns_a_real_match() {
        let app = headless_game();
        let snapshot = snapshot(app.world());
        let config = app
            .world()
            .resource::<BladeguardGameConfig>()
            .expect("game config");
        assert!(!app.world().has_resource::<SoundLibrary>());
        assert!(!app.world().has_resource::<SoundEventQueue>());
        assert_eq!(snapshot.status, FpsMatchStatus::Running);
        assert_eq!(snapshot.allies.len(), config.allies.len());
        assert_eq!(snapshot.enemies.len(), config.enemy_count());
        assert_eq!(snapshot.pickups.len(), config.pickups.len());
        assert_eq!(snapshot.blocks.len(), config.map.destructible_blocks.len());
        assert_eq!(
            combat_rig_part_count(app.world()),
            (config.allies.len() + config.enemy_count()) * 5
        );
        let player = snapshot.player.expect("player");
        assert_eq!(player.stamina, [STAMINA_MAX, STAMINA_MAX]);
    }

    #[test]
    fn rendered_game_starts_at_main_menu_and_can_deploy() {
        let mut app = App::new();
        app.insert_resource(WindowDescriptor::default());
        configure_common_app(
            &mut app,
            false,
            FpsMatchStatus::MainMenu,
            BladeguardGameConfig::default(),
        );
        app.step(1);
        assert_eq!(snapshot(app.world()).status, FpsMatchStatus::MainMenu);
        assert!(
            app.world()
                .resource::<WindowDescriptor>()
                .expect("window descriptor")
                .cursor_visible
        );
        let hud = app.world().resource::<HudState>().expect("menu hud");
        assert!(!hud.crosshair.enabled);
        assert!(
            hud.elements
                .iter()
                .any(|element| element.id() == "menu_label_0")
        );
        assert!(
            hud.elements
                .iter()
                .any(|element| element.id() == "menu_label_2")
        );
        tap_key(&mut app, KeyCode::Enter);
        assert_eq!(snapshot(app.world()).status, FpsMatchStatus::Running);
        assert!(
            !app.world()
                .resource::<WindowDescriptor>()
                .expect("window descriptor")
                .cursor_visible
        );
    }

    #[test]
    fn main_menu_can_select_exit() {
        let mut app = App::new();
        configure_common_app(
            &mut app,
            false,
            FpsMatchStatus::MainMenu,
            BladeguardGameConfig::default(),
        );
        app.step(1);

        tap_key(&mut app, KeyCode::Down);
        tap_key(&mut app, KeyCode::Down);
        tap_key(&mut app, KeyCode::Enter);

        assert!(app.should_exit());
    }

    #[test]
    fn main_menu_mouse_hover_and_click_can_exit() {
        let mut app = App::new();
        configure_common_app(
            &mut app,
            false,
            FpsMatchStatus::MainMenu,
            BladeguardGameConfig::default(),
        );
        app.step(1);
        let layout = menu_layout(app.world(), 3, true);
        let (x, y, w, h) = menu_button_rect(layout, 2);

        app.world_mut()
            .resource_mut::<InputState>()
            .expect("input")
            .process_event(&forge_input::RawInputEvent::MouseMoved {
                x: (x + w * 0.5) as f64,
                y: (y + h * 0.5) as f64,
            });
        app.world_mut()
            .resource_mut::<InputState>()
            .expect("input")
            .process_event(&forge_input::RawInputEvent::MousePressed(MouseButton::Left));
        app.step(1);

        assert!(app.should_exit());
    }

    #[test]
    fn escape_opens_pause_menu_and_resume_option_returns_to_game() {
        let mut app = App::new();
        configure_common_app(
            &mut app,
            false,
            FpsMatchStatus::Running,
            BladeguardGameConfig::default(),
        );
        app.step(1);

        tap_key(&mut app, KeyCode::Escape);
        assert_eq!(snapshot(app.world()).status, FpsMatchStatus::Paused);

        tap_key(&mut app, KeyCode::Enter);

        assert_eq!(snapshot(app.world()).status, FpsMatchStatus::Running);
    }

    #[test]
    fn setup_spawns_view_model_and_hud_widgets() {
        let app = headless_game();
        let mut view_parts = QueryState::<&FirstPersonViewModel>::new(app.world());
        assert_eq!(view_parts.collect(app.world()).len(), 6);

        let hud = app.world().resource::<HudState>().expect("hud state");
        assert!(hud.crosshair.enabled);
        assert!(hud.elements.iter().any(|element| element.id() == "health"));
        assert!(hud.elements.iter().any(|element| element.id() == "stamina"));
        assert!(
            hud.elements
                .iter()
                .any(|element| element.id() == "objective")
        );
    }

    #[test]
    fn view_model_tracks_camera_rotation() {
        let mut app = headless_game();
        let before = view_model_part_transform(app.world(), ViewModelPartKind::SwordBlade);
        let target = first_enemy_id(app.world());
        assert!(aim_at_enemy(app.world_mut(), Some(target)).aimed);
        app.step(1);

        let after = view_model_part_transform(app.world(), ViewModelPartKind::SwordBlade);
        assert_ne!(before.translation, after.translation);

        let player = player_entity(app.world()).expect("player");
        let (_, camera_forward) = player_camera_ray(app.world(), player).expect("camera ray");
        assert!(
            after.forward().dot(camera_forward) > 0.95,
            "view model forward should match camera forward"
        );
    }

    #[test]
    fn sword_slash_damages_aimed_enemy() {
        let mut app = headless_game();
        let target = first_enemy_id(app.world());
        let target_pos = enemy_position(app.world(), target);
        move_player_near(app.world_mut(), target_pos);
        let aimed = aim_at_enemy(app.world_mut(), Some(target));
        assert!(aimed.aimed);
        let report = swing_sword(app.world_mut());
        assert!(report.fired);
        assert!(report.hit);
        app.step(1);

        let snapshot = snapshot(app.world());
        let enemy = snapshot
            .enemies
            .iter()
            .find(|enemy| enemy.id == target)
            .expect("target should survive one hit");
        assert!(enemy.health[0] < enemy.health[1]);
        assert_eq!(snapshot.swings, 1);
        assert_eq!(snapshot.swings_hit, 1);
    }

    #[test]
    fn sword_slash_queues_configured_audio_events_without_audio_player() {
        let mut app = headless_game();
        install_configured_sound_queue(app.world_mut());
        assert!(!app.world().has_resource::<forge_audio::AudioPlayer>());

        let target = first_enemy_id(app.world());
        let target_pos = enemy_position(app.world(), target);
        move_player_near(app.world_mut(), target_pos);
        assert!(aim_at_enemy(app.world_mut(), Some(target)).aimed);

        let report = swing_sword(app.world_mut());
        assert!(report.fired);
        assert!(report.hit);

        let queued = queued_sound_names(app.world());
        assert!(queued.contains(&SOUND_SWORD_SWING.to_string()));
        assert!(queued.contains(&SOUND_SWORD_HIT.to_string()));
    }

    #[test]
    fn sword_slash_can_mine_destructible_block() {
        let mut app = headless_game();
        let target = first_block_id(app.world());
        let target_pos = block_position(app.world(), target);
        move_player_near(app.world_mut(), target_pos);
        let aimed = aim_at_block(app.world_mut(), Some(target));
        assert!(aimed.aimed);
        let report = swing_sword(app.world_mut());
        assert!(report.fired);
        assert!(report.hit);
        assert_eq!(report.reason.as_deref(), Some("block"));
        app.step(30);

        let aimed = aim_at_block(app.world_mut(), Some(target));
        assert!(aimed.aimed);
        let _ = swing_sword(app.world_mut());
        app.step(1);

        let snapshot = snapshot(app.world());
        assert!(!snapshot.blocks.iter().any(|block| block.id == target));
        assert_eq!(snapshot.blocks_destroyed, 1);
        assert!(snapshot.score >= 25);
    }

    #[test]
    fn pickup_queues_configured_audio_event_without_audio_player() {
        let mut app = headless_game();
        install_configured_sound_queue(app.world_mut());
        assert!(!app.world().has_resource::<forge_audio::AudioPlayer>());

        let pickup = snapshot(app.world())
            .pickups
            .into_iter()
            .next()
            .expect("pickup");
        let player = player_entity(app.world()).expect("player");
        if let Some(transform) = app.world_mut().get_mut::<Transform>(player) {
            transform.translation = Vec3::new(pickup.pos[0], pickup.pos[1], pickup.pos[2]);
        }

        pickup_system(app.world_mut());

        let queued = queued_sound_names(app.world());
        let expected = match pickup.kind {
            PickupKind::Health => SOUND_PICKUP_HEALTH,
            PickupKind::Stamina => SOUND_PICKUP_STAMINA,
        };
        assert!(queued.contains(&expected.to_string()));
    }

    #[test]
    fn armed_enemies_and_allies_exchange_sword_strikes() {
        let mut app = headless_game();
        for _ in 0..720 {
            app.step(1);
            let snapshot = snapshot(app.world());
            if snapshot.enemy_swings > 0
                && snapshot.ally_swings > 0
                && visible_slash_count(app.world()) > 0
            {
                break;
            }
        }
        let snapshot = snapshot(app.world());
        assert!(
            snapshot.enemy_swings > 0,
            "enemy AI should close distance and swing swords"
        );
        assert!(
            snapshot.ally_swings > 0,
            "friendly squad AI should return sword strikes"
        );
        assert!(
            visible_slash_count(app.world()) > 0,
            "AI sword fights should leave visible slash arcs"
        );
    }

    #[test]
    fn mouse_replay_can_slash_like_user_input() {
        let mut app = headless_game();
        let target = first_enemy_id(app.world());
        let target_pos = enemy_position(app.world(), target);
        move_player_near(app.world_mut(), target_pos);
        let aimed = aim_at_enemy(app.world_mut(), Some(target));
        assert!(aimed.aimed);
        app.insert_resource(forge_input::replay::InputReplayQueue {
            replay: forge_input::replay::InputReplay {
                frames: vec![
                    forge_input::replay::InputFrame {
                        frame: 1,
                        mouse_down: vec!["Left".to_string()],
                        ..Default::default()
                    },
                    forge_input::replay::InputFrame {
                        frame: 2,
                        mouse_up: vec!["Left".to_string()],
                        ..Default::default()
                    },
                ],
            },
            current_frame: 1,
        });
        app.step(2);
        let snapshot = snapshot(app.world());
        assert_eq!(snapshot.swings, 1);
        assert_eq!(snapshot.swings_hit, 1);
    }

    #[test]
    fn agent_can_clear_the_keep_with_aim_and_slash() {
        let mut app = headless_game();
        empower_player_for_agent_test(app.world_mut());
        for _ in 0..220 {
            if snapshot(app.world()).status == FpsMatchStatus::Victory {
                break;
            }
            if let Some(target) = snapshot(app.world()).enemies.first().map(|enemy| enemy.id) {
                let target_pos = enemy_position(app.world(), target);
                move_player_near(app.world_mut(), target_pos);
            }
            let aimed = aim_at_enemy(app.world_mut(), None);
            if !aimed.aimed {
                app.step(1);
                continue;
            }
            let _ = swing_sword(app.world_mut());
            app.step(30);
            restore_player_health(app.world_mut());
        }
        let snapshot = snapshot(app.world());
        assert_eq!(snapshot.status, FpsMatchStatus::Victory);
        assert!(snapshot.enemies.is_empty());
        assert!(snapshot.score >= 800);
    }
}
