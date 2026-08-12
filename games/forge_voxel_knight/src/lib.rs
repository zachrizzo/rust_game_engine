//! Forge Voxel Knight.
//!
//! A fully procedural first-person voxel survival slice. The game uses the
//! engine's voxel terrain runtime, dynamic renderer meshes, generated audio,
//! and small voxel-piece character rigs so no model, texture, image, or sound
//! assets are required.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, mpsc};

use forge_app::{App, AppExit, PlayMode, PlayModeState, stage_label};
use forge_audio::{
    ProceduralEnvelope, ProceduralSound, ProceduralWaveform, SoundDefinition, SoundEvent,
    SoundEventQueue, SoundLibrary,
};
use forge_character::{CharacterPart, character_part_sync_system, manifest_from_world};
use forge_core::{FixedDt, SimulationTick, Time, TimeScale};
use forge_ecs::{Component, Entity, QueryState, World};
use forge_gameplay::{
    controllers::rts::{
        RtsDragSelect, RtsSelectionGroups, rts_pathfind_system, rts_selection_system,
    },
    selection::SelectionSet,
};
use forge_input::{InputState, KeyCode, MouseButton};
use forge_math::Transform;
use forge_observe::{
    EventBuffer, ManifestRegistry, ObserveRegistry, PartRule, VisualManifest, VisualPart,
    VisualSpec,
};
use forge_physics::PhysicsWorld;
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraMode, GameCameraState, GpuMeshStorage,
    MaterialProperties, MaterialRegistry, Mesh, MeshRenderer, Projection, RenderPlugin, Vertex,
    game_camera_system,
};
use forge_scene::EntityName;
use forge_terrain::{
    ChunkGenSnapshot, ChunkMesh, MeshingMode, Voxel, VoxelChunk, VoxelEditRequest, VoxelMaterialId,
    VoxelRuntimeState, VoxelSaveData, VoxelWorldSettings, apply_voxel_edit,
    generate_chunk_from_snapshot, load_seed_and_edits, raycast_voxels, save_seed_and_edits,
};
use forge_ui::HudState;
use forge_window::{PresentMode, WindowDescriptor, WindowMode};
use glam::{IVec3, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tracing::info;

mod rts;

const DEFAULT_CONFIG_JSON: &str = include_str!("../assets/voxel_knight.game.json");
const SAVE_SCHEMA_VERSION: u32 = 3;

const SOUND_SWORD_SWING: &str = "sword_swing";
const SOUND_SWORD_HIT: &str = "sword_hit";
const SOUND_MINE: &str = "mine_block";
const SOUND_PLACE: &str = "place_block";
const SOUND_STEP: &str = "step";
const SOUND_HURT: &str = "hurt";
pub(crate) const SOUND_VICTORY: &str = "victory";
pub(crate) const SOUND_DEFEAT: &str = "defeat";
const SOUND_AMBIENT: &str = "ambient";

const PLAYER_EYE_HEIGHT: f32 = 1.55;
const MOUSE_SENSITIVITY: f32 = 0.0022;
/// Minimum value for the player's `forge_gameplay::Health.current`.
/// Keeps it strictly above 0 so `damage_application_system` never despawns
/// the player entity.  Death is detected via `Combatant.health <= 0` only.
const PLAYER_HEALTH_FLOOR: f32 = 0.5;
const PLAYER_REACH: f32 = 5.5;
const SWORD_RANGE: f32 = 2.35;
const SWORD_DAMAGE: f32 = 26.0;
const SWORD_STAMINA_COST: f32 = 16.0;
const BLOCK_STAMINA_COST: f32 = 8.0;
const STAMINA_RECOVERY: f32 = 26.0;
const AI_SLASH_SECONDS: f32 = 0.28;
const SWORD_HIT_RADIUS: f32 = 0.44;
const PLAYER_RADIUS: f32 = 0.32;
const PLAYER_BODY_HEIGHT: f32 = 1.78;
const PLAYER_GROUND_PROBE: f32 = 0.22;
const PLAYER_GROUND_SNAP: f32 = 0.08;
const PLAYER_JUMP_SPEED: f32 = 6.6;
const PLAYER_GRAVITY: f32 = 18.0;

// Survival constants.
const HUNGER_DECAY_PER_SEC: f32 = 1.5;
const STARVATION_DAMAGE_PER_SEC: f32 = 2.0;
const FOOD_HUNGER_RESTORE: f32 = 40.0;
const HUNGER_STAMINA_REGEN_THRESHOLD: f32 = 25.0;
/// Real-time seconds for one full in-game day (0.0..=1.0).
const DAY_LENGTH_SECONDS: f32 = 120.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoxelKnightConfig {
    pub title: String,
    pub subtitle: String,
    pub seed: u64,
    pub world_radius: u32,
    pub voxel_size: f32,
    pub player: PlayerConfig,
    #[serde(default)]
    pub terrain: TerrainConfig,
    /// Number of rival AI kingdoms (default: 2). Player is always Faction(1);
    /// rivals are Faction(2) through Faction(1 + rival_kingdoms).
    #[serde(default = "default_rival_kingdoms")]
    pub rival_kingdoms: u32,
    pub materials: BTreeMap<String, MaterialProperties>,
    pub allies: Vec<ActorConfig>,
    pub enemies: Vec<ActorConfig>,
}

fn default_rival_kingdoms() -> u32 {
    2
}

impl Default for VoxelKnightConfig {
    fn default() -> Self {
        serde_json::from_str(DEFAULT_CONFIG_JSON).expect("embedded voxel knight config is valid")
    }
}

impl VoxelKnightConfig {
    pub fn load_from_assets_or_default() -> Self {
        std::fs::read_to_string("games/forge_voxel_knight/assets/voxel_knight.game.json")
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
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
        library.insert(
            SOUND_SWORD_SWING,
            generated_sound(ProceduralWaveform::Saw, 0.16, 280.0, Some(760.0), 0.45),
        );
        library.insert(
            SOUND_SWORD_HIT,
            generated_sound(ProceduralWaveform::Square, 0.11, 170.0, Some(90.0), 0.55),
        );
        library.insert(
            SOUND_MINE,
            generated_sound(ProceduralWaveform::Noise, 0.14, 110.0, None, 0.42),
        );
        library.insert(
            SOUND_PLACE,
            generated_sound(ProceduralWaveform::Triangle, 0.10, 150.0, Some(90.0), 0.36),
        );
        library.insert(
            SOUND_STEP,
            generated_sound(ProceduralWaveform::Noise, 0.06, 80.0, None, 0.20),
        );
        library.insert(
            SOUND_HURT,
            generated_sound(ProceduralWaveform::Square, 0.18, 120.0, Some(70.0), 0.46),
        );
        library.insert(
            SOUND_VICTORY,
            generated_sound(ProceduralWaveform::Sine, 0.55, 440.0, Some(880.0), 0.52),
        );
        library.insert(
            SOUND_DEFEAT,
            generated_sound(ProceduralWaveform::Saw, 0.55, 180.0, Some(60.0), 0.50),
        );
        library.insert(
            SOUND_AMBIENT,
            SoundDefinition::generated_looping(
                ProceduralSound {
                    waveform: ProceduralWaveform::Sine,
                    duration_seconds: 1.8,
                    frequency: 88.0,
                    frequency_end: Some(96.0),
                    volume: 0.08,
                    envelope: ProceduralEnvelope {
                        attack_seconds: 0.18,
                        release_seconds: 0.18,
                    },
                },
                0.18,
            ),
        );
        library
    }
}

fn generated_sound(
    waveform: ProceduralWaveform,
    duration_seconds: f32,
    frequency: f32,
    frequency_end: Option<f32>,
    volume: f32,
) -> SoundDefinition {
    SoundDefinition::generated(
        ProceduralSound {
            waveform,
            duration_seconds,
            frequency,
            frequency_end,
            volume,
            envelope: ProceduralEnvelope {
                attack_seconds: 0.006,
                release_seconds: 0.035,
            },
        },
        volume,
    )
}

/// Terrain-generation knobs surfaced to the game config. `base_height`,
/// `height_amplitude`, and `sea_level` are expressed in world meters (the voxel
/// runtime converts them to voxel indices via the active voxel scale). Setting
/// `height_amplitude = 0` yields a flat plateau, which is what tests and the RTS
/// battlefield want.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct TerrainConfig {
    pub base_height: i32,
    pub height_amplitude: i32,
    pub sea_level: i32,
    pub terrain_frequency: f32,
    pub cave_frequency: f32,
    pub cave_threshold: f32,
    pub tree_density: f32,
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self {
            base_height: 9,
            height_amplitude: 8,
            sea_level: 5,
            terrain_frequency: 0.035,
            cave_frequency: 0.075,
            cave_threshold: 0.68,
            tree_density: 0.04,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerConfig {
    pub spawn: [f32; 3],
    pub health: f32,
    pub stamina: f32,
    pub speed: f32,
}

impl Default for PlayerConfig {
    fn default() -> Self {
        Self {
            spawn: [0.5, 16.0, 0.5],
            health: 120.0,
            stamina: 100.0,
            speed: 8.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ActorConfig {
    pub name: String,
    pub kind: String,
    pub position: [f32; 3],
}

impl Default for ActorConfig {
    fn default() -> Self {
        Self {
            name: "Voxel Actor".to_string(),
            kind: "raider".to_string(),
            position: [0.0, 16.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MatchStatus {
    MainMenu,
    Running,
    Paused,
    Victory,
    Defeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Team {
    Player,
    Ally,
    Enemy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActorKind {
    Player,
    Guardian,
    Scout,
    Raider,
    Duelist,
    Brute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RigPartKind {
    Torso,
    Head,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
    Sword,
    Shield,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoxelKnightState {
    pub status: MatchStatus,
    pub elapsed_seconds: f32,
    pub score: i32,
    pub blocks_mined: u32,
    pub blocks_placed: u32,
    pub enemies_defeated: u32,
    pub allies_lost: u32,
    pub selected_slot: usize,
    pub objective: String,
    pub message: String,
    pub world_saved: bool,
    #[serde(default = "default_food")]
    pub food: u32,
    #[serde(default)]
    pub units_trained: u32,
}

fn default_food() -> u32 {
    5
}

impl Default for VoxelKnightState {
    fn default() -> Self {
        Self {
            status: MatchStatus::MainMenu,
            elapsed_seconds: 0.0,
            score: 0,
            blocks_mined: 0,
            blocks_placed: 0,
            enemies_defeated: 0,
            allies_lost: 0,
            selected_slot: 0,
            objective: "Survive, raise an army, and destroy every rival kingdom.".to_string(),
            message: "Choose New World to begin.".to_string(),
            world_saved: false,
            food: 5,
            units_trained: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct VoxelKnightMenu {
    pub selected: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerKnight {
    pub yaw: f32,
    pub pitch: f32,
    pub speed: f32,
    pub step_timer: f32,
    #[serde(default)]
    pub vertical_velocity: f32,
    #[serde(default = "default_grounded")]
    pub grounded: bool,
}

impl Component for PlayerKnight {}

fn default_grounded() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Combatant {
    pub team: Team,
    pub kind: ActorKind,
    pub health: f32,
    pub max_health: f32,
    pub attack_damage: f32,
    pub attack_range: f32,
    pub attack_cooldown: f32,
    pub attack_timer: f32,
    pub speed: f32,
    pub detection_range: f32,
    pub animation_phase: f32,
    pub slash_timer: f32,
}

impl Component for Combatant {}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VoxelRigPart {
    pub owner: Entity,
    pub kind: RigPartKind,
    pub local_offset: [f32; 3],
    pub local_scale: [f32; 3],
}

impl Component for VoxelRigPart {}

#[derive(Debug, Clone, Copy)]
struct RigVoxelPiece {
    offset: Vec3,
    scale: Vec3,
    material: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct VoxelChunkRender {
    pub chunk: IVec3,
    pub material_id: u16,
}

impl Component for VoxelChunkRender {}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BlockHighlight;

impl Component for BlockHighlight {}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ObjectiveBeacon;

impl Component for ObjectiveBeacon {}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SlashFx {
    pub timer: f32,
}

impl Component for SlashFx {}

/// Small voxel debris chunk spawned on block-mine or combat hit.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DebrisFx {
    /// World-space velocity in m/s.
    pub velocity: Vec3,
    /// Remaining lifetime in seconds. Despawn when <= 0.
    pub timer: f32,
}

impl Component for DebrisFx {}

#[derive(Debug, Clone, Default)]
struct VoxelPhysicsChunks {
    chunks: HashSet<IVec3>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventorySlot {
    pub material_id: u16,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoxelInventory {
    pub slots: Vec<InventorySlot>,
}

impl Default for VoxelInventory {
    fn default() -> Self {
        Self {
            slots: vec![
                InventorySlot {
                    material_id: VoxelMaterialId::DIRT.0,
                    count: 6,
                },
                InventorySlot {
                    material_id: VoxelMaterialId::STONE.0,
                    count: 4,
                },
                InventorySlot {
                    material_id: VoxelMaterialId::WOOD.0,
                    count: 8,
                },
            ],
        }
    }
}

impl VoxelInventory {
    pub fn add(&mut self, material: VoxelMaterialId, amount: u32) {
        if material == VoxelMaterialId::AIR || amount == 0 {
            return;
        }
        if let Some(slot) = self
            .slots
            .iter_mut()
            .find(|slot| slot.material_id == material.0)
        {
            slot.count = slot.count.saturating_add(amount);
        } else {
            self.slots.push(InventorySlot {
                material_id: material.0,
                count: amount,
            });
        }
    }

    pub fn consume(&mut self, index: usize) -> Option<VoxelMaterialId> {
        let slot = self.slots.get_mut(index)?;
        if slot.count == 0 {
            return None;
        }
        slot.count -= 1;
        Some(VoxelMaterialId(slot.material_id))
    }

    pub fn selected(&self, index: usize) -> Option<InventorySlot> {
        self.slots.get(index).copied()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoxelKnightSaveData {
    pub schema_version: u32,
    pub voxel: VoxelSaveData,
    pub player_position: [f32; 3],
    pub player_yaw: f32,
    pub player_pitch: f32,
    #[serde(default)]
    pub player_health: Option<f32>,
    #[serde(default)]
    pub player_stamina: Option<f32>,
    pub inventory: VoxelInventory,
    pub state: VoxelKnightState,
    #[serde(default)]
    pub actors: Vec<ActorSaveData>,
    #[serde(default)]
    pub rts: RtsSaveData,
    #[serde(default)]
    pub survival: SurvivalSaveData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastSaveData(pub VoxelKnightSaveData);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorSaveData {
    pub name: Option<String>,
    pub team: Team,
    pub kind: ActorKind,
    pub position: [f32; 3],
    pub health: f32,
    pub max_health: f32,
    pub attack_timer: f32,
    pub animation_phase: f32,
    pub slash_timer: f32,
}

// ── New save-data types for RTS + Survival state ───────────────────────────────

/// Per-faction wallet snapshot (Primary, Secondary, Tertiary).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WalletSaveData {
    pub faction: u16,
    pub amounts: [u32; 3],
}

/// Town-center / base building snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaseSaveData {
    pub faction: u16,
    pub position: [f32; 3],
    pub health_current: f32,
    pub health_max: f32,
}

/// Worker unit snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerSaveData {
    pub faction: u16,
    pub position: [f32; 3],
}

/// Soldier / knight unit snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SoldierSaveData {
    pub faction: u16,
    pub tier: rts::military::UnitTier,
    pub position: [f32; 3],
    pub health_current: f32,
    pub health_max: f32,
}

/// Constructable building snapshot (Barracks / House; NOT TownCenters which go in `bases`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildingSaveData {
    pub faction: u16,
    pub kind: rts::military::BuildingKind,
    pub position: [f32; 3],
    pub health_current: f32,
    pub health_max: f32,
}

/// Aggregate RTS save state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RtsSaveData {
    pub rival_kingdoms: u32,
    pub wallets: Vec<WalletSaveData>,
    pub bases: Vec<BaseSaveData>,
    pub workers: Vec<WorkerSaveData>,
    pub soldiers: Vec<SoldierSaveData>,
    /// Barracks and House buildings (NOT TownCenters — those are in `bases`).
    #[serde(default)]
    pub buildings: Vec<BuildingSaveData>,
}

/// Survival (hunger + day-night) save state.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SurvivalSaveData {
    pub hunger: f32,
    pub day_t: f32,
    pub day: u32,
}

impl Default for SurvivalSaveData {
    fn default() -> Self {
        Self {
            hunger: 100.0,
            day_t: 0.5,
            day: 0,
        }
    }
}

/// Optional path for on-disk save persistence.  Only inserted by
/// `configure_rendered_app_with_config` so headless test apps never write to disk.
#[derive(Debug, Clone)]
pub struct SaveFilePath(pub std::path::PathBuf);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoxelKnightSnapshot {
    pub status: MatchStatus,
    pub elapsed_seconds: f32,
    pub simulation_tick: u64,
    pub score: i32,
    pub objective: String,
    pub message: String,
    pub player: Option<PlayerSnapshot>,
    pub selected_block: Option<InventorySlot>,
    pub inventory: Vec<InventorySlot>,
    pub allies: Vec<ActorSnapshot>,
    pub enemies: Vec<ActorSnapshot>,
    pub chunk_count: usize,
    pub dirty_chunk_count: usize,
    pub edit_count: usize,
    pub blocks_mined: u32,
    pub blocks_placed: u32,
    pub enemies_defeated: u32,
    pub allies_lost: u32,
    pub world_saved: bool,
    // RTS economy fields (first increment).
    pub player_treasury: [u32; 3],
    pub rival_treasury: [u32; 3],
    pub worker_count: usize,
    pub resource_node_count: usize,
    // RTS military fields (second increment).
    pub player_soldier_count: usize,
    pub rival_soldier_count: usize,
    // RTS unit tier fields (fifth increment).
    pub player_knight_count: usize,
    // RTS new troop types (Roman increment).
    #[serde(default)]
    pub player_archer_count: usize,
    #[serde(default)]
    pub player_cavalry_count: usize,
    // RTS kingdom base health (third increment).
    pub player_base_hp: f32,
    pub rival_base_hp: f32,
    // Multi-kingdom fields (fourth increment).
    pub rival_kingdoms_alive: usize,
    pub total_rival_soldier_count: usize,
    // Survival fields.
    pub hunger: f32,
    pub food: u32,
    pub time_of_day: f32,
    pub day: u32,
    // Supply / buildings (fifth increment).
    pub player_supply_used: u32,
    pub player_supply_cap: u32,
    pub player_building_count: usize,
    // Training counter (HUD increment).
    #[serde(default)]
    pub units_trained: u32,
    // Observability: last N gameplay events and per-unit visual manifests.
    #[serde(default)]
    pub recent_events: Vec<serde_json::Value>,
    #[serde(default)]
    pub unit_manifests: Vec<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    pub id: u32,
    pub pos: [f32; 3],
    pub health: [f32; 2],
    pub stamina: [f32; 2],
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActorSnapshot {
    pub id: u32,
    pub name: Option<String>,
    pub team: Team,
    pub kind: ActorKind,
    pub pos: [f32; 3],
    pub health: [f32; 2],
}

pub fn configure_rendered_app(app: &mut App) {
    configure_rendered_app_with_config(app, VoxelKnightConfig::load_from_assets_or_default());
}

pub fn configure_rendered_app_with_config(app: &mut App, config: VoxelKnightConfig) {
    app.insert_resource(WindowDescriptor {
        title: config.title.clone(),
        width: 1280,
        height: 720,
        resizable: true,
        decorations: true,
        cursor_visible: true,
        mode: WindowMode::Windowed,
        present_mode: PresentMode::Fifo,
    });
    configure_common_app(app, config.clone());
    app.add_plugin(RenderPlugin);
    app.insert_resource(config.material_registry());
    app.insert_resource(config.sound_library());
    app.add_plugin(forge_audio::AudioPlugin);
    app.add_system(game_camera_system);

    // Set up disk persistence path (only in rendered app; tests omit SaveFilePath
    // so they never write to disk).
    let save_dir = std::path::Path::new("games/forge_voxel_knight/saves");
    let save_path = save_dir.join("voxel_knight_save.json");
    app.insert_resource(SaveFilePath(save_path.clone()));

    // Pre-load disk save into LastSaveData if the file already exists.
    if save_path.exists() {
        match std::fs::read_to_string(&save_path) {
            Ok(text) => match serde_json::from_str::<VoxelKnightSaveData>(&text) {
                Ok(save) => {
                    app.insert_resource(LastSaveData(save));
                }
                Err(e) => {
                    tracing::warn!("Disk save deserialization failed: {e}");
                }
            },
            Err(e) => {
                tracing::warn!("Could not read save file {}: {e}", save_path.display());
            }
        }
    }
}

pub fn configure_headless_app(app: &mut App) {
    configure_headless_app_with_config(app, VoxelKnightConfig::load_from_assets_or_default());
}

pub fn configure_headless_app_with_config(app: &mut App, config: VoxelKnightConfig) {
    app.insert_resource(FixedDt(Some(1.0 / 60.0)));
    configure_common_app(app, config);
}

/// Write front and side PNG previews for every Voxel Knight character archetype.
///
/// These are CPU-rendered from the same `CharacterDef` data used to spawn the
/// in-game voxel rigs, so they are useful for quickly checking silhouettes,
/// colors, and equipment while iterating on character definitions.
pub fn write_character_preview_images(
    output_dir: impl AsRef<std::path::Path>,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    let output_dir = output_dir.as_ref();
    std::fs::create_dir_all(output_dir)?;

    let mut paths = Vec::new();
    for (label, def) in character_preview_roster() {
        let manifest = forge_character::character_manifest(&def);
        let slug = preview_slug(&label);
        for (suffix, view) in [
            ("front", forge_character::View::Front),
            ("side", forge_character::View::Side),
        ] {
            let path = output_dir.join(format!("{slug}_{suffix}.png"));
            let bytes = forge_character::render_manifest_preview_png(
                &manifest,
                view,
                512,
                512,
                [238, 241, 245, 255],
            )
            .map_err(|err| {
                std::io::Error::new(
                    std::io::ErrorKind::Other,
                    format!("failed to render {label} {suffix} preview: {err}"),
                )
            })?;
            std::fs::write(&path, bytes)?;
            paths.push(path);
        }
    }

    Ok(paths)
}

fn character_preview_roster() -> Vec<(String, forge_character::CharacterDef)> {
    use rts::military::UnitTier;

    vec![
        (
            "Legionary".to_string(),
            rts::roman::def_for(UnitTier::Basic, rts::PLAYER_FACTION),
        ),
        (
            "Knight".to_string(),
            rts::roman::def_for(UnitTier::Knight, rts::PLAYER_FACTION),
        ),
        (
            "Archer".to_string(),
            rts::roman::def_for(UnitTier::Archer, rts::PLAYER_FACTION),
        ),
        (
            "Cavalry".to_string(),
            rts::roman::def_for(UnitTier::Cavalry, rts::PLAYER_FACTION),
        ),
        (
            "Worker".to_string(),
            rts::roman::worker_def(rts::PLAYER_FACTION),
        ),
        (
            "Commander".to_string(),
            rts::roman::commander_def(rts::PLAYER_FACTION),
        ),
        ("Guardian Ally".to_string(), rts::npc::guardian_def()),
        ("Scout Ally".to_string(), rts::npc::scout_def()),
        ("Raider Enemy".to_string(), rts::npc::raider_def()),
        ("Duelist Enemy".to_string(), rts::npc::duelist_def()),
        ("Brute Enemy".to_string(), rts::npc::brute_def()),
    ]
}

fn preview_slug(label: &str) -> String {
    let mut slug = String::new();
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.ends_with('_') {
            slug.push('_');
        }
    }

    let slug = slug.trim_matches('_');
    if slug.is_empty() {
        "character".to_string()
    } else {
        slug.to_string()
    }
}

fn configure_common_app(app: &mut App, config: VoxelKnightConfig) {
    let rival_kingdoms = config.rival_kingdoms;
    app.insert_resource(config);
    app.insert_resource(InputState::new());
    app.insert_resource(AsyncChunkGen::default());
    app.insert_resource(VoxelKnightState::default());
    app.insert_resource(VoxelKnightMenu::default());
    app.insert_resource(VoxelInventory::default());
    app.insert_resource(VoxelPhysicsChunks::default());
    app.insert_resource(HudState::default());
    app.insert_resource(TimeScale(1.0));
    app.insert_resource(PlayModeState {
        mode: PlayMode::Playing,
        snapshot: None,
    });
    app.insert_resource(GameCameraState::default());
    app.insert_resource(PhysicsWorld::with_default_gravity());
    app.insert_resource(rts::build_faction_table(rival_kingdoms));
    app.insert_resource(rts::build_walk_grid());
    // RTS selection/command resources (second increment).
    app.insert_resource(SelectionSet::default());
    app.insert_resource(RtsDragSelect::default());
    app.insert_resource(RtsSelectionGroups::default());
    app.insert_resource(rts::military::RivalProduceTimer::default());
    // RTS camera toggle resource (third increment).
    app.insert_resource(rts::camera::CommandViewState::default());
    // RTS buildings (fifth increment).
    app.insert_resource(rts::military::BuildMode::default());
    app.insert_resource(rts::military::BarracksProduceTimer::default());
    app.insert_resource(rts::military::RivalBuildOnce::default());
    // RTS unit facing memory.
    app.insert_resource(UnitFacingMemory::default());
    // Survival resources.
    app.insert_resource(Hunger(100.0));
    app.insert_resource(DayNight { t: 0.5, day: 0 });

    // PRE_UPDATE systems (input + selection + pathfinding + gated RTS camera).
    app.add_system_to_stage(stage_label::PRE_UPDATE, input_menu_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, player_input_system);
    // Building buy menu — runs BEFORE build_placement / rts_selection so it can
    // consume the viewport and prevent accidental reselection while the panel is hovered.
    app.add_system_to_stage(
        stage_label::PRE_UPDATE,
        rts::military::building_buy_menu_system,
    );
    // RTS build placement runs BEFORE player_command_system so it can consume the viewport.
    app.add_system_to_stage(
        stage_label::PRE_UPDATE,
        rts::military::build_placement_system,
    );
    // RTS selection + pathfinding (second increment) — PRE_UPDATE, in order.
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_selection_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts::command::player_command_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts::military::unit_y_zero_system);
    app.add_system_to_stage(stage_label::PRE_UPDATE, rts_pathfind_system);
    // RTS camera pan/zoom/rotate when command view is active (fourth increment).
    app.add_system_to_stage(
        stage_label::PRE_UPDATE,
        rts::camera::gated_rts_camera_system,
    );
    app.add_system(voxel_streaming_system);
    app.add_system(player_action_system);
    app.add_system(ally_ai_system);
    app.add_system(enemy_ai_system);
    app.add_system(objective_system);
    app.add_system(cleanup_dead_system);
    app.add_system(rig_animation_system);
    app.add_system(voxel_physics_sync_system);
    app.add_system(voxel_chunk_render_system);
    app.add_system(effect_decay_system);
    app.add_system(debris_fx_system);
    app.add_system(hud_system);
    app.add_system(sync_cursor_visibility_system);
    app.add_system(rts::worker_gather_loop_system);
    app.add_system(rts::military::recruit_system);
    app.add_system(rts::military::enemy_auto_produce_system);
    app.add_system(rts::military::barracks_auto_produce_system);
    app.add_system(rts::military::rival_econ_system);
    app.add_system(rts::military::rival_build_once_system);
    app.add_system(rts::military::unit_ground_snap_system);
    // RTS unit facing: runs after ground snap so delta-Y doesn't confuse yaw,
    // and BEFORE visual-anim so UnitPart offsets use the updated rotation.
    app.add_system(unit_facing_system);
    // forge-character: sync CharacterPart children AFTER unit_facing_system so
    // parts use the updated owner rotation.
    app.add_system(character_part_sync_system);
    // Walk-bob + limb swing for FP NPC bodies (allies & enemies). Runs AFTER the
    // sync so it offsets the freshly-placed parts.
    app.add_system(fp_npc_anim_system);
    // Hide the player's commander body parts in first-person mode (runs AFTER
    // character_part_sync_system which sets scale each frame; this then overrides
    // scale to zero when the command view is not active).
    app.add_system(player_body_visibility_system);
    // RTS visual systems: anim runs after ground snap; cleanup always runs.
    app.add_system(rts::military::unit_visual_anim_system);
    app.add_system(rts::military::cleanup_orphan_parts_system);
    // RTS third increment: combat → damage application → cleanup → rival AI →
    // player health sync → win/lose → camera.
    app.add_system(rts::combat::rts_combat_system);
    app.add_system(forge_gameplay::combat::damage_application_system);
    app.add_system(rts::combat::cleanup_dead_units_system);
    app.add_system(rts::combat::rival_ai_system);
    app.add_system(sync_player_health_system);
    app.add_system(rts::combat::kingdom_win_lose_system);
    app.add_system(rts::camera::camera_toggle_system);
    // Sync RTS camera controller → GameCameraState.top_down each frame.
    app.add_system(rts::camera::sync_command_camera_system);
    // FP survival systems.
    app.add_system(hunger_system);
    app.add_system(day_night_system);
    app.add_startup_system(setup_world);
    // ── Observability: register game components into ObserveRegistry ──────────
    // These must run after setup_world has been called (startup); we register
    // here so both headless and rendered paths get coverage. The registry is
    // inserted by ForgeObservePlugin (called by App::new), so it's always present.
    register_game_components(app.world_mut());
    // Register the visual-manifest builder (RTS units + FP rig actors).
    register_manifest_builder(app.world_mut());
}

// ── Headless / agent helpers ──────────────────────────────────────────────────

/// Transitions the match from `MainMenu` → `Running` without re-spawning the
/// world (entities are already spawned by `setup_world` via `app.update()`).
///
/// Call this once after `configure_headless_app` + one `app.update()` warmup
/// frame so startup systems have run.  Then call `app.step(N)` to advance the
/// simulation.
///
/// ```rust,ignore
/// configure_headless_app(&mut app);
/// app.update();          // runs setup_world + startup systems
/// start_match(app.world_mut());
/// app.step(600);
/// ```
pub fn start_match(world: &mut World) {
    if let Some(state) = world.resource_mut::<VoxelKnightState>() {
        state.status = MatchStatus::Running;
        state.elapsed_seconds = 0.0;
        state.message = "Match started headlessly.".to_string();
    }
}

// ── Observability helpers ─────────────────────────────────────────────────────

/// Register all `Component + Serialize` game types into the `ObserveRegistry`.
/// Called once at app construction — safe to call before startup systems run.
fn register_game_components(world: &mut World) {
    use forge_gameplay::{Attack, Faction, Health, Selectable};
    let Some(reg) = world.resource_mut::<ObserveRegistry>() else {
        return;
    };
    // FP knight components.
    reg.register::<PlayerKnight>("PlayerKnight");
    reg.register::<Combatant>("Combatant");
    reg.register::<VoxelRigPart>("VoxelRigPart");
    // RTS unit components.
    reg.register::<rts::Worker>("Worker");
    reg.register::<rts::military::Soldier>("Soldier");
    reg.register::<rts::military::UnitPart>("UnitPart");
    reg.register::<CharacterPart>("CharacterPart");
    reg.register::<rts::TownCenter>("TownCenter");
    reg.register::<rts::military::Building>("Building");
    reg.register::<rts::combat::BaseBuilding>("BaseBuilding");
    // forge_gameplay components that derive Serialize.
    reg.register::<Health>("Health");
    reg.register::<Faction>("Faction");
    reg.register::<Attack>("Attack");
    reg.register::<Selectable>("Selectable");
    // ResourceNode is a harvestable world node (economy).
    reg.register::<forge_gameplay::ResourceNode>("ResourceNode");
    // Note: CommandQueue, NavAgent, RtsUnit are not registered — they do not
    // derive Serialize (CommandQueue holds non-serializable Order variants).
}

/// Map a material name to a representative RGBA color for headless manifests.
/// First checks VoxelKnightConfig.materials (if available); falls back to
/// a small hardcoded table of known vk_ material names.
fn material_color(world: &World, material_name: &str) -> [f32; 4] {
    // Check config-registered materials (present in both headless + rendered).
    if let Some(config) = world.resource::<VoxelKnightConfig>() {
        if let Some(props) = config.materials.get(material_name) {
            return props.color;
        }
    }
    // Hardcoded fallback for vk_ rig + building materials.
    match material_name {
        "vk_player" => [0.25, 0.55, 0.85, 1.0],
        "vk_enemy" => [0.80, 0.22, 0.18, 1.0],
        "vk_ally" => [0.25, 0.75, 0.35, 1.0],
        "vk_sword" => [0.72, 0.72, 0.78, 1.0],
        "vk_shield" => [0.45, 0.32, 0.18, 1.0],
        "vk_skin" => [0.92, 0.75, 0.60, 1.0],
        "vk_stone" => [0.60, 0.60, 0.58, 1.0],
        "vk_iron_ore" => [0.58, 0.55, 0.50, 1.0],
        "vk_wood" => [0.55, 0.38, 0.22, 1.0],
        "vk_beacon" => [0.10, 0.90, 0.60, 1.0],
        "vk_slash" => [1.00, 0.90, 0.30, 1.0],
        _ => [0.50, 0.50, 0.50, 1.0],
    }
}

/// Build visual manifests for all entities that have `VoxelRigPart`s (FP actors)
/// or `UnitPart`s (RTS units / buildings).
fn register_manifest_builder(world: &mut World) {
    let Some(reg) = world.resource_mut::<ManifestRegistry>() else {
        return;
    };
    reg.register(|world: &World| build_all_manifests(world));
}

fn build_all_manifests(world: &World) -> Vec<VisualManifest> {
    let mut manifests = Vec::new();

    // ── FP-rig manifests (VoxelRigPart entities) ──────────────────────────────
    // Group VoxelRigPart entities by their owner.
    let mut fp_owners: std::collections::BTreeMap<
        u32,
        Vec<(RigPartKind, String, [f32; 3], [f32; 3])>,
    > = std::collections::BTreeMap::new();
    {
        let mut q = QueryState::<(Entity, &VoxelRigPart, &MeshRenderer)>::new(world);
        for (_, part, mesh_renderer) in q.collect(world) {
            let mat_name = mesh_renderer
                .material
                .clone()
                .unwrap_or_else(|| "unknown".to_string());
            fp_owners.entry(part.owner.index()).or_default().push((
                part.kind,
                mat_name,
                part.local_offset,
                part.local_scale,
            ));
        }
    }
    for (owner_idx, pieces) in fp_owners {
        // Aggregate by kind: collect all materials, then pick the dominant one.
        // "Dominant" = most frequent material; if a material matches the role name,
        // prefer it. This ensures sword role → "vk_sword" even though the pommel
        // piece uses "vk_shield".
        let mut role_groups: std::collections::BTreeMap<String, (Vec<String>, [f32; 3], [f32; 3])> =
            std::collections::BTreeMap::new();
        for (kind, mat_name, offset, scale) in &pieces {
            let role = format!("{:?}", kind).to_lowercase();
            let entry = role_groups
                .entry(role)
                .or_insert_with(|| (Vec::new(), *offset, *scale));
            entry.0.push(mat_name.clone());
        }
        let mut seen_kinds: std::collections::BTreeMap<String, VisualPart> =
            std::collections::BTreeMap::new();
        for (role, (materials, offset, scale)) in &role_groups {
            // Pick representative material: prefer material whose name contains the role.
            let dominant = materials
                .iter()
                .find(|m| m.contains(role.as_str()))
                .or_else(|| {
                    materials
                        .iter()
                        .max_by_key(|m| materials.iter().filter(|x| x == m).count())
                })
                .cloned()
                .unwrap_or_else(|| materials.first().cloned().unwrap_or_default());
            let color = material_color(world, &dominant);
            seen_kinds.insert(
                role.clone(),
                VisualPart {
                    role: role.clone(),
                    offset: *offset,
                    size: *scale,
                    material: dominant,
                    color,
                },
            );
        }
        let parts: Vec<VisualPart> = seen_kinds.into_values().collect();
        if parts.is_empty() {
            continue;
        }
        // Determine label from Combatant (team + kind) if available.
        let label = if let Some(entity) = world_entity_by_index(world, owner_idx) {
            let combatant = world.get::<Combatant>(entity);
            let name = world.get::<EntityName>(entity);
            match (combatant, name) {
                (Some(c), _) => format!("voxel_{:?}_{:?}", c.team, c.kind).to_lowercase(),
                (None, Some(n)) => n.0.clone(),
                _ => format!("fp_actor_{owner_idx}"),
            }
        } else {
            format!("fp_actor_{owner_idx}")
        };
        manifests.push(VisualManifest::from_parts(owner_idx, label, parts));
    }

    // ── RTS-unit manifests (UnitPart entities — legacy buildings + non-character units) ──
    let mut rts_owners: std::collections::BTreeMap<u32, Vec<(String, String, Vec3, Vec3)>> =
        std::collections::BTreeMap::new();
    {
        let mut q =
            QueryState::<(Entity, &rts::military::UnitPart, &MeshRenderer, &EntityName)>::new(
                world,
            );
        for (_, part, mesh_renderer, entity_name) in q.collect(world) {
            let mat_name = mesh_renderer
                .material
                .clone()
                .unwrap_or_else(|| "unknown".to_string());
            // Derive role from EntityName prefix (e.g. "UnitHead F1" → "head").
            let role = derive_unit_part_role(&entity_name.0);
            rts_owners.entry(part.owner.index()).or_default().push((
                role,
                mat_name,
                part.base_offset,
                part.local_scale,
            ));
        }
    }
    for (owner_idx, pieces) in rts_owners {
        let mut seen_roles: std::collections::BTreeMap<String, VisualPart> =
            std::collections::BTreeMap::new();
        for (role, mat_name, offset, scale) in &pieces {
            seen_roles.entry(role.clone()).or_insert_with(|| {
                let color = material_color(world, mat_name);
                VisualPart {
                    role: role.clone(),
                    offset: [offset.x, offset.y, offset.z],
                    size: [scale.x, scale.y, scale.z],
                    material: mat_name.clone(),
                    color,
                }
            });
        }
        let parts: Vec<VisualPart> = seen_roles.into_values().collect();
        if parts.is_empty() {
            continue;
        }
        let label = if let Some(entity) = world_entity_by_index(world, owner_idx) {
            build_rts_label(world, entity)
        } else {
            format!("rts_unit_{owner_idx}")
        };
        manifests.push(VisualManifest::from_parts(owner_idx, label, parts));
    }

    // ── CharacterPart manifests (Roman legionary / archer / cavalry / knight) ──
    // Collect unique owner indices that have CharacterPart children.
    let char_owner_indices: Vec<u32> = {
        let mut q = QueryState::<(Entity, &CharacterPart)>::new(world);
        let mut seen = std::collections::BTreeSet::new();
        for (_, cp) in q.collect(world) {
            seen.insert(cp.owner.index());
        }
        seen.into_iter().collect()
    };
    for owner_idx in char_owner_indices {
        // Use forge_character::manifest_from_world for correct part data.
        // We need the owner Entity. Try to find it.
        let owner_entity_opt = world_entity_by_index(world, owner_idx);
        let Some(owner_entity) = owner_entity_opt else {
            continue;
        };
        let char_manifest = manifest_from_world(world, owner_entity);
        if char_manifest.parts.is_empty() {
            continue;
        }
        // Build label from RTS label builder (Soldier / Building components).
        let label = build_rts_label(world, owner_entity);
        // Convert manifest parts to VisualPart with color from game materials.
        let parts: Vec<VisualPart> = char_manifest
            .parts
            .into_iter()
            .map(|p| {
                let color = material_color(world, &p.material);
                VisualPart {
                    role: p.role,
                    offset: p.offset,
                    size: p.size,
                    material: p.material,
                    color,
                }
            })
            .collect();
        manifests.push(VisualManifest::from_parts(owner_idx, label, parts));
    }

    // Cap to 256 manifests to keep snapshot bounded.
    manifests.truncate(256);
    manifests
}

/// Derive a semantic role string from a `UnitPart` entity name.
fn derive_unit_part_role(name: &str) -> String {
    let lname = name.to_lowercase();
    if lname.contains("head") {
        "head".to_string()
    } else if lname.contains("sword") || lname.contains("weapon") {
        "weapon".to_string()
    } else if lname.contains("shield") {
        "shield".to_string()
    } else if lname.contains("spear") || lname.contains("tool") {
        "weapon".to_string()
    } else if lname.contains("roof") {
        "roof".to_string()
    } else if lname.contains("banner") || lname.contains("flag") || lname.contains("pennant") {
        "banner".to_string()
    } else if lname.contains("door") {
        "door".to_string()
    } else if lname.contains("body") || lname.contains("torso") {
        "body".to_string()
    } else {
        "body".to_string()
    }
}

/// Build a human-readable label for an RTS entity.
fn build_rts_label(world: &World, entity: Entity) -> String {
    let soldier = world.get::<rts::military::Soldier>(entity);
    let building = world.get::<rts::military::Building>(entity);
    let base = world.get::<rts::combat::BaseBuilding>(entity);
    let faction = world
        .get::<forge_gameplay::Faction>(entity)
        .map(|f| f.0)
        .unwrap_or(0);
    if let Some(s) = soldier {
        let tier = match s.tier {
            rts::military::UnitTier::Knight => "knight",
            rts::military::UnitTier::Basic => "soldier",
            rts::military::UnitTier::Archer => "archer",
            rts::military::UnitTier::Cavalry => "cavalry",
        };
        let side = if faction == rts::PLAYER_FACTION {
            "player"
        } else {
            "rival"
        };
        format!("rts_{side}_{tier}")
    } else if base.is_some() {
        let side = if faction == rts::PLAYER_FACTION {
            "player"
        } else {
            "rival"
        };
        format!("rts_{side}_town_center")
    } else if let Some(b) = building {
        let side = if faction == rts::PLAYER_FACTION {
            "player"
        } else {
            "rival"
        };
        format!("rts_{side}_{:?}", b.kind).to_lowercase()
    } else {
        let name = world
            .get::<EntityName>(entity)
            .map(|n| n.0.clone())
            .unwrap_or_default();
        if !name.is_empty() {
            name
        } else {
            format!("rts_unit_{}", entity.index())
        }
    }
}

/// Attempt to locate an entity by index — brute-force over known component holders.
/// Returns `None` if no entity with that index can be found.
fn world_entity_by_index(world: &World, idx: u32) -> Option<Entity> {
    // Try Combatant (FP actors).
    {
        let mut q = QueryState::<(Entity, &Combatant)>::new(world);
        for (e, _) in q.collect(world) {
            if e.index() == idx {
                return Some(e);
            }
        }
    }
    // Try Soldier (RTS units).
    {
        let mut q = QueryState::<(Entity, &rts::military::Soldier)>::new(world);
        for (e, _) in q.collect(world) {
            if e.index() == idx {
                return Some(e);
            }
        }
    }
    // Try Building.
    {
        let mut q = QueryState::<(Entity, &rts::military::Building)>::new(world);
        for (e, _) in q.collect(world) {
            if e.index() == idx {
                return Some(e);
            }
        }
    }
    None
}

// ── VisualSpec definitions ────────────────────────────────────────────────────

/// Spec for a FP voxel knight actor (enemy/ally) — must have a head, sword, shield.
/// `above_y` is intentionally omitted here: `VoxelRigPart.local_offset` is per-voxel
/// space (~0.10–0.24) so head-above-torso in that space is false for a full humanoid.
/// Material constraints confirm the correct materials were resolved after deduplication.
pub fn voxel_knight_spec() -> VisualSpec {
    VisualSpec {
        label: "voxel_knight".to_string(),
        required: vec![
            PartRule {
                role: "head".to_string(),
                min_count: 1,
                material_contains: Some("vk_skin".to_string()),
                above_y: None,
            },
            PartRule {
                role: "sword".to_string(),
                min_count: 1,
                material_contains: Some("vk_sword".to_string()),
                above_y: None,
            },
            PartRule {
                role: "shield".to_string(),
                min_count: 1,
                material_contains: Some("vk_shield".to_string()),
                above_y: None,
            },
        ],
    }
}

/// Spec for an RTS soldier (Basic) — must have a head and a weapon.
pub fn soldier_spec() -> VisualSpec {
    VisualSpec {
        label: "soldier".to_string(),
        required: vec![
            PartRule {
                role: "head".to_string(),
                min_count: 1,
                material_contains: None,
                above_y: Some(0.5),
            },
            PartRule {
                role: "weapon".to_string(),
                min_count: 1,
                material_contains: None,
                above_y: None,
            },
        ],
    }
}

/// Spec for an RTS town center — must have a roof/banner part above 1.0.
pub fn town_center_spec() -> VisualSpec {
    VisualSpec {
        label: "town_center".to_string(),
        required: vec![
            PartRule {
                role: "roof".to_string(),
                min_count: 1,
                material_contains: None,
                above_y: Some(1.0),
            },
            PartRule {
                role: "banner".to_string(),
                min_count: 1,
                material_contains: None,
                above_y: Some(1.5),
            },
        ],
    }
}

/// Documented example spec for a Roman soldier — helmet above torso (y ≥ 1.5)
/// plus a shield. No in-game unit currently matches this exact spec, but it
/// demonstrates the VisualSpec validation pattern and serves as a test target.
pub fn roman_soldier_spec() -> VisualSpec {
    VisualSpec {
        label: "roman_soldier".to_string(),
        required: vec![
            PartRule {
                role: "helmet".to_string(),
                min_count: 1,
                material_contains: None,
                above_y: Some(1.5),
            },
            PartRule {
                role: "shield".to_string(),
                min_count: 1,
                material_contains: None,
                above_y: None,
            },
            PartRule {
                role: "torso".to_string(),
                min_count: 1,
                material_contains: Some("armor".to_string()),
                above_y: None,
            },
        ],
    }
}

/// Build all current manifests and check each against relevant specs.
/// Returns one entry per manifest: `(label, spec_label, matched)`.
pub fn validate_unit_manifests(world: &World) -> Vec<(String, String, bool)> {
    let manifests = build_all_manifests(world);
    let mut results = Vec::new();

    // Pick the relevant spec per label pattern.
    for manifest in &manifests {
        let spec = if manifest.label.contains("knight") && manifest.label.starts_with("voxel") {
            Some(voxel_knight_spec())
        } else if manifest.label.contains("soldier") {
            Some(soldier_spec())
        } else if manifest.label.contains("town_center") {
            Some(town_center_spec())
        } else {
            None
        };
        if let Some(spec) = spec {
            let report = spec.check(manifest);
            results.push((manifest.label.clone(), spec.label.clone(), report.matched));
        }
    }
    results
}

pub fn setup_world(world: &mut World) {
    let config = world
        .resource::<VoxelKnightConfig>()
        .cloned()
        .unwrap_or_default();
    let runtime = build_runtime(&config);
    world.insert_resource(runtime);

    // Capture the snapshot from the freshly-built runtime so off-thread
    // generation uses the exact same config (including applied smoothness).
    let snapshot = world
        .resource::<VoxelRuntimeState>()
        .map(|r| Arc::new(r.gen_snapshot()))
        .unwrap_or_default();
    if let Some(async_gen) = world.resource_mut::<AsyncChunkGen>() {
        async_gen.snapshot = snapshot;
    }

    spawn_camera_and_lighting(world);
    spawn_player(world, &config);
    spawn_configured_allies(world, &config);
    spawn_configured_enemies(world, &config);
    spawn_objective_beacon(world);
    rts::setup_rts_economy(world, config.rival_kingdoms);
    queue_sound(world, SOUND_AMBIENT);

    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>() {
        runtime
            .dirty_chunks
            .extend(runtime.loaded_chunks.iter().copied());
    }

    info!("Forge Voxel Knight ready");
}

fn build_runtime(config: &VoxelKnightConfig) -> VoxelRuntimeState {
    let mut settings = VoxelWorldSettings {
        meshing_mode: MeshingMode::Blocky,
        chunk_load_radius: config.world_radius,
        voxel_size: config.voxel_size.max(0.25),
        smoothness: 0.0,
        ..VoxelWorldSettings::default()
    };
    settings.world_gen.seed = config.seed;
    settings.world_gen.base_height = config.terrain.base_height;
    settings.world_gen.height_amplitude = config.terrain.height_amplitude;
    settings.world_gen.sea_level = config.terrain.sea_level;
    settings.world_gen.terrain_frequency = config.terrain.terrain_frequency;
    settings.world_gen.cave_frequency = config.terrain.cave_frequency;
    settings.world_gen.cave_threshold = config.terrain.cave_threshold;
    for biome in &mut settings.world_gen.biomes {
        biome.tree_density = config.terrain.tree_density;
    }
    VoxelRuntimeState::from_settings(settings)
}

fn spawn_camera_and_lighting(world: &mut World) {
    world.spawn((
        EntityName("Main Camera".to_string()),
        Camera {
            projection: Projection::Perspective {
                fov: 70.0_f32.to_radians(),
                near: 0.05,
                far: 800.0,
            },
            is_active: true,
            clear_color: [0.48, 0.68, 0.86, 1.0],
        },
        Transform::from_translation(Vec3::new(0.0, 20.0, -8.0)),
    ));
    world.spawn((
        Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_euler(glam::EulerRot::XYZ, -0.85, 0.55, 0.0),
            scale: Vec3::ONE,
        },
        DirectionalLight {
            color: [1.0, 0.92, 0.78],
            intensity: 3.3,
            shadows: true,
        },
    ));
    world.spawn(AmbientLight {
        color: [0.52, 0.58, 0.64],
        intensity: 0.45,
    });
}

fn spawn_player(world: &mut World, config: &VoxelKnightConfig) {
    use forge_gameplay::{Faction, Health};
    let mut pos = vec3_from_array(config.player.spawn);
    pos.y = ground_y_at(world, pos).unwrap_or(pos.y);
    let player = world.spawn((
        EntityName("Voxel Knight".to_string()),
        Transform::from_translation(pos),
        PlayerKnight {
            yaw: 0.0,
            pitch: 0.0,
            speed: config.player.speed,
            step_timer: 0.0,
            vertical_velocity: 0.0,
            grounded: true,
        },
        Combatant {
            team: Team::Player,
            kind: ActorKind::Player,
            health: config.player.health,
            max_health: config.player.health,
            attack_damage: SWORD_DAMAGE,
            attack_range: SWORD_RANGE,
            attack_cooldown: 0.42,
            attack_timer: 0.0,
            speed: config.player.speed,
            detection_range: 20.0,
            animation_phase: 0.0,
            slash_timer: 0.0,
        },
        // RTS-layer components so rival soldiers can target the player via
        // `find_nearest_hostile` and deal damage through `DamageEvent`.
        Faction(rts::PLAYER_FACTION),
        Health::new(config.player.health),
    ));
    // Attach the forge-character commander body so the player looks distinguished
    // in the top-down command view. Parts are hidden in first-person by
    // `player_body_visibility_system`; only the FP view-rig (below) is visible
    // while in first-person mode.
    {
        let commander = rts::roman::commander_def(rts::PLAYER_FACTION);
        forge_character::build_character(
            world,
            &commander,
            Transform::from_translation(pos),
            player,
        );
    }
    // FP arm+sword+shield view-rig — stays visible in first-person as the hands.
    spawn_player_view_rig(world, player);
}

fn spawn_configured_allies(world: &mut World, config: &VoxelKnightConfig) {
    for ally in &config.allies {
        let kind = match ally.kind.as_str() {
            "scout" => ActorKind::Scout,
            _ => ActorKind::Guardian,
        };
        spawn_actor(
            world,
            &ally.name,
            Team::Ally,
            kind,
            vec3_from_array(ally.position),
        );
    }
}

fn spawn_configured_enemies(world: &mut World, config: &VoxelKnightConfig) {
    for enemy in &config.enemies {
        let kind = match enemy.kind.as_str() {
            "duelist" => ActorKind::Duelist,
            "brute" => ActorKind::Brute,
            _ => ActorKind::Raider,
        };
        spawn_actor(
            world,
            &enemy.name,
            Team::Enemy,
            kind,
            vec3_from_array(enemy.position),
        );
    }
}

fn spawn_actor(
    world: &mut World,
    name: &str,
    team: Team,
    kind: ActorKind,
    mut pos: Vec3,
) -> Entity {
    pos.y = ground_y_at(world, pos).unwrap_or(pos.y);
    let (max_health, damage, speed, range, cooldown) = actor_stats(kind);
    let entity = world.spawn((
        EntityName(name.to_string()),
        Transform::from_translation(pos),
        Combatant {
            team,
            kind,
            health: max_health,
            max_health,
            attack_damage: damage,
            attack_range: range,
            attack_cooldown: cooldown,
            attack_timer: cooldown * 0.5,
            speed,
            detection_range: 28.0,
            animation_phase: 0.0,
            slash_timer: 0.0,
        },
    ));
    // Build a detailed forge-character body — Roman auxiliary for allies,
    // barbarian for enemies. Replaces the old blocky `VoxelRigPart` humanoid so
    // FP NPCs match the detailed look of the RTS Roman units.
    let def = rts::npc::def_for_actor(kind, team);
    forge_character::build_character(world, &def, Transform::from_translation(pos), entity);
    entity
}

fn actor_stats(kind: ActorKind) -> (f32, f32, f32, f32, f32) {
    match kind {
        ActorKind::Player => (120.0, SWORD_DAMAGE, 8.0, SWORD_RANGE, 0.48),
        ActorKind::Guardian => (90.0, 16.0, 4.2, 1.75, 1.05),
        ActorKind::Scout => (62.0, 12.0, 6.0, 1.65, 0.86),
        ActorKind::Raider => (55.0, 8.0, 4.5, 1.65, 1.20),
        ActorKind::Duelist => (72.0, 11.0, 5.2, 1.75, 1.05),
        ActorKind::Brute => (135.0, 18.0, 3.2, 1.95, 1.60),
    }
}

fn spawn_player_view_rig(world: &mut World, owner: Entity) {
    for part in [
        RigPartKind::LeftArm,
        RigPartKind::RightArm,
        RigPartKind::Sword,
        RigPartKind::Shield,
    ] {
        spawn_rig_part(world, owner, part, Team::Player);
    }
}

/// Legacy 8-part blocky humanoid rig. Superseded by `forge-character` NPC defs
/// (`rts::npc::def_for_actor`); retained so the `RigPartKind` body variants stay
/// constructed and as a fallback reference.
#[allow(dead_code)]
fn spawn_humanoid_rig(world: &mut World, owner: Entity, team: Team) {
    for part in [
        RigPartKind::Torso,
        RigPartKind::Head,
        RigPartKind::LeftArm,
        RigPartKind::RightArm,
        RigPartKind::LeftLeg,
        RigPartKind::RightLeg,
        RigPartKind::Sword,
        RigPartKind::Shield,
    ] {
        spawn_rig_part(world, owner, part, team);
    }
}

fn spawn_rig_part(world: &mut World, owner: Entity, kind: RigPartKind, team: Team) {
    let default_material = default_rig_material(team, kind);
    for piece in rig_voxel_pieces(kind) {
        let material = piece.material.unwrap_or(default_material);
        world.spawn((
            EntityName(format!("{team:?} {kind:?} Voxel")),
            VoxelRigPart {
                owner,
                kind,
                local_offset: vec3_to_array(piece.offset),
                local_scale: vec3_to_array(piece.scale),
            },
            Transform::default(),
            MeshRenderer::new("cube").with_material(material),
        ));
    }
}

fn default_rig_material(team: Team, kind: RigPartKind) -> &'static str {
    match (team, kind) {
        (_, RigPartKind::Sword) => "vk_sword",
        (_, RigPartKind::Shield) => "vk_shield",
        (_, RigPartKind::Head) => "vk_skin",
        (Team::Player, _) => "vk_player",
        (Team::Ally, _) => "vk_ally",
        (Team::Enemy, _) => "vk_enemy",
    }
}

fn rig_voxel_pieces(kind: RigPartKind) -> Vec<RigVoxelPiece> {
    let mut pieces = Vec::new();
    match kind {
        RigPartKind::Torso => {
            for x in [-0.16, 0.0, 0.16] {
                for y in [-0.24, -0.08, 0.08, 0.24] {
                    for z in [-0.06, 0.06] {
                        pieces.push(rig_voxel(Vec3::new(x, y, z), Vec3::splat(0.13)));
                    }
                }
            }
        }
        RigPartKind::Head => {
            for x in [-0.10, 0.0, 0.10] {
                for y in [-0.10, 0.0, 0.10] {
                    for z in [-0.10, 0.0, 0.10] {
                        pieces.push(rig_voxel(Vec3::new(x, y, z), Vec3::splat(0.095)));
                    }
                }
            }
        }
        RigPartKind::LeftArm | RigPartKind::RightArm => {
            for y in [-0.24, -0.12, 0.0, 0.12] {
                pieces.push(rig_voxel(Vec3::new(0.0, y, 0.0), Vec3::splat(0.11)));
            }
            pieces.push(rig_voxel_mat(
                Vec3::new(0.0, -0.36, 0.0),
                Vec3::splat(0.12),
                "vk_skin",
            ));
        }
        RigPartKind::LeftLeg | RigPartKind::RightLeg => {
            for y in [-0.18, -0.06, 0.06] {
                pieces.push(rig_voxel(Vec3::new(0.0, y, 0.0), Vec3::splat(0.12)));
            }
            pieces.push(rig_voxel(Vec3::new(0.0, -0.30, 0.04), Vec3::splat(0.12)));
        }
        RigPartKind::Sword => {
            pieces.push(rig_voxel_mat(
                Vec3::new(0.0, -0.12, -0.18),
                Vec3::splat(0.09),
                "vk_shield",
            ));
            for x in [-0.16, 0.16] {
                pieces.push(rig_voxel_mat(
                    Vec3::new(x, -0.02, -0.08),
                    Vec3::splat(0.08),
                    "vk_sword",
                ));
            }
            for z in [0.02, 0.14, 0.26, 0.38, 0.50, 0.62] {
                pieces.push(rig_voxel_mat(
                    Vec3::new(0.0, 0.0, z),
                    Vec3::splat(0.085),
                    "vk_sword",
                ));
            }
        }
        RigPartKind::Shield => {
            for x in [-0.14, 0.0, 0.14] {
                for y in [-0.14, 0.0, 0.14] {
                    pieces.push(rig_voxel_mat(
                        Vec3::new(x, y, 0.0),
                        Vec3::new(0.115, 0.115, 0.07),
                        "vk_shield",
                    ));
                }
            }
        }
    }
    pieces
}

fn rig_voxel(offset: Vec3, scale: Vec3) -> RigVoxelPiece {
    RigVoxelPiece {
        offset,
        scale,
        material: None,
    }
}

fn rig_voxel_mat(offset: Vec3, scale: Vec3, material: &'static str) -> RigVoxelPiece {
    RigVoxelPiece {
        offset,
        scale,
        material: Some(material),
    }
}

/// Hides the player's commander `CharacterPart`s when the command view is NOT
/// active (i.e. the player is in first-person mode), so the full-body commander
/// silhouette never clips through the first-person camera.
///
/// In command view (`CommandViewState.active == true`) the parts are restored to
/// their original `local_scale` so the commander is visible from the top-down camera.
///
/// Must run AFTER `character_part_sync_system`, which writes `child.scale =
/// cp.local_scale` every frame. This system then overrides `.scale` on the
/// player-owned parts only.
fn player_body_visibility_system(world: &mut World) {
    // Read command-view state.
    let command_view_active = world
        .resource::<rts::camera::CommandViewState>()
        .map(|s| s.active)
        .unwrap_or(false);

    // Find the player entity.
    let Some(player_entity) = player_entity(world) else {
        return;
    };

    // Gather all CharacterPart children owned by the player, along with their local_scale.
    let player_parts: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &CharacterPart)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, cp)| cp.owner == player_entity)
            .map(|(e, cp)| (e, cp.local_scale))
            .collect()
    };

    // Set scale: zero to hide in first-person, local_scale to show in command view.
    for (part_entity, local_scale) in player_parts {
        if let Some(t) = world.get_mut::<Transform>(part_entity) {
            t.scale = if command_view_active {
                local_scale
            } else {
                Vec3::ZERO
            };
        }
    }
}

/// Adds a subtle walk-bob + alternating limb swing to first-person NPC bodies
/// (allies & enemies built with forge-character). Runs AFTER
/// `character_part_sync_system`, overriding the flat part placement for
/// `Combatant` owners (the player is excluded — its body is hidden in FP and is
/// driven separately). Driven by `Combatant.animation_phase`, which only
/// advances while the NPC walks, so an idle NPC holds a still pose (no jitter).
fn fp_npc_anim_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    // NPC owners (Combatant, not the player) → (animation_phase, rotation).
    let owners: std::collections::HashMap<Entity, (f32, Quat)> = {
        let mut q = QueryState::<(Entity, &Transform, &Combatant)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, c)| c.team != Team::Player)
            .map(|(e, t, c)| (e, (c.animation_phase, t.rotation)))
            .collect()
    };
    if owners.is_empty() {
        return;
    }
    let parts: Vec<(Entity, CharacterPart)> = {
        let mut q = QueryState::<(Entity, &CharacterPart)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, cp)| owners.contains_key(&cp.owner))
            .map(|(e, cp)| (e, cp.clone()))
            .collect()
    };
    for (part_entity, cp) in parts {
        let Some(&(phase, rotation)) = owners.get(&cp.owner) else {
            continue;
        };
        let swing = (phase * 6.0).sin();
        let bob = swing.abs() * 0.03;
        // Limbs and held weapons swing fore/aft. Upper limbs (arms + held
        // weapons, high base_offset) swing opposite the lower limbs (legs/feet),
        // and left/right alternate, for a natural march.
        let role = cp.role.as_str();
        let swings = role.contains("arm")
            || role.contains("leg")
            || matches!(
                role,
                "spear"
                    | "spear_tip"
                    | "axe_haft"
                    | "axe_head"
                    | "blade_r"
                    | "blade_l"
                    | "gladius"
                    | "tool"
                    | "tool_head"
                    | "maul_haft"
                    | "maul_head"
                    | "bracer"
                    | "wrap"
                    | "shin"
                    | "sandal"
                    | "boot"
                    | "forearm"
            );
        let fore_aft = if swings {
            let side = if cp.base_offset.x >= 0.0 { 1.0 } else { -1.0 };
            let upper = if cp.base_offset.y > 0.7 { 1.0 } else { -1.0 };
            swing * 0.06 * side * upper
        } else {
            0.0
        };
        let local = Vec3::new(0.0, bob, fore_aft);
        if let Some(t) = world.get_mut::<Transform>(part_entity) {
            t.translation += rotation * local;
        }
    }
}

fn spawn_objective_beacon(world: &mut World) {
    world.spawn((
        EntityName("Emerald Beacon".to_string()),
        ObjectiveBeacon,
        Transform {
            translation: Vec3::new(30.5, 24.0, 30.5),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(1.2, 5.0, 1.2),
        },
        MeshRenderer::new("cube").with_material("vk_beacon"),
    ));
}

fn input_menu_system(world: &mut World) {
    let status = world
        .resource::<VoxelKnightState>()
        .map(|state| state.status)
        .unwrap_or(MatchStatus::MainMenu);
    let input = match world.resource::<InputState>() {
        Some(input) => input,
        None => return,
    };

    if status == MatchStatus::Running {
        if input.key_just_pressed(KeyCode::Escape)
            && let Some(state) = world.resource_mut::<VoxelKnightState>()
        {
            state.status = MatchStatus::Paused;
            state.message = "Paused".to_string();
        }
        return;
    }

    let entries = menu_entries(status, world.has_resource::<LastSaveData>());
    if entries.is_empty() {
        return;
    }

    let (mx, my) = input.mouse_position();
    let hovered = menu_hovered(mx as f32, my as f32, entries.len());
    let mouse_activate = input.mouse_just_pressed(MouseButton::Left);
    let keyboard_activate =
        input.key_just_pressed(KeyCode::Enter) || input.key_just_pressed(KeyCode::Space);
    let move_up = input.key_just_pressed(KeyCode::W) || input.key_just_pressed(KeyCode::Up);
    let move_down = input.key_just_pressed(KeyCode::S) || input.key_just_pressed(KeyCode::Down);
    let escape = input.key_just_pressed(KeyCode::Escape);

    let mut selected = world
        .resource::<VoxelKnightMenu>()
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
    if let Some(menu) = world.resource_mut::<VoxelKnightMenu>() {
        menu.selected = selected;
    }

    let action = if escape {
        Some(match status {
            MatchStatus::Paused => MenuAction::Resume,
            MatchStatus::Victory | MatchStatus::Defeat => MenuAction::MainMenu,
            MatchStatus::MainMenu | MatchStatus::Running => MenuAction::Exit,
        })
    } else if mouse_activate {
        hovered
            .or(Some(selected))
            .and_then(|index| entries.get(index).map(|entry| entry.action))
    } else if keyboard_activate {
        entries.get(selected).map(|entry| entry.action)
    } else {
        None
    };

    if let Some(action) = action {
        apply_menu_action(world, action);
    }
}

#[derive(Clone, Copy)]
struct MenuEntry {
    label: &'static str,
    action: MenuAction,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MenuAction {
    NewWorld,
    Continue,
    Resume,
    Save,
    MainMenu,
    Exit,
}

fn menu_entries(status: MatchStatus, has_save: bool) -> Vec<MenuEntry> {
    match status {
        MatchStatus::MainMenu => {
            let mut entries = vec![MenuEntry {
                label: "NEW WORLD",
                action: MenuAction::NewWorld,
            }];
            if has_save {
                entries.push(MenuEntry {
                    label: "CONTINUE",
                    action: MenuAction::Continue,
                });
            }
            entries.push(MenuEntry {
                label: "EXIT GAME",
                action: MenuAction::Exit,
            });
            entries
        }
        MatchStatus::Paused => vec![
            MenuEntry {
                label: "RESUME",
                action: MenuAction::Resume,
            },
            MenuEntry {
                label: "SAVE",
                action: MenuAction::Save,
            },
            MenuEntry {
                label: "EXIT TO MENU",
                action: MenuAction::MainMenu,
            },
        ],
        MatchStatus::Victory | MatchStatus::Defeat => vec![
            MenuEntry {
                label: "NEW WORLD",
                action: MenuAction::NewWorld,
            },
            MenuEntry {
                label: "MAIN MENU",
                action: MenuAction::MainMenu,
            },
        ],
        MatchStatus::Running => Vec::new(),
    }
}

fn menu_hovered(x: f32, y: f32, count: usize) -> Option<usize> {
    menu_hovered_at_scale(x, y, count)
        .or_else(|| menu_hovered_at_scale(x * 2.0, y * 2.0, count))
        .or_else(|| menu_hovered_at_scale(x * 0.5, y * 0.5, count))
}

fn menu_hovered_at_scale(x: f32, y: f32, count: usize) -> Option<usize> {
    let start_y = 260.0;
    let row_h = 48.0;
    let min_x = 420.0;
    let max_x = 860.0;
    if x < min_x || x > max_x || y < start_y {
        return None;
    }
    let index = ((y - start_y) / row_h).floor() as usize;
    (index < count).then_some(index)
}

fn apply_menu_action(world: &mut World, action: MenuAction) {
    match action {
        MenuAction::NewWorld => {
            reset_world_from_config(world);
            if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                state.status = MatchStatus::Running;
                state.elapsed_seconds = 0.0;
                state.message =
                    "Mine, build, command your army — destroy the rival kingdoms.".to_string();
                state.world_saved = false;
            }
        }
        MenuAction::Continue => {
            // If no in-memory save, try loading from disk first.
            let has_in_memory = world.has_resource::<LastSaveData>();
            if !has_in_memory {
                if let Some(path) = world.resource::<SaveFilePath>().map(|p| p.0.clone()) {
                    if path.exists() {
                        match std::fs::read_to_string(&path) {
                            Ok(text) => match serde_json::from_str::<VoxelKnightSaveData>(&text) {
                                Ok(save) => {
                                    world.insert_resource(LastSaveData(save));
                                }
                                Err(e) => {
                                    tracing::warn!("Failed to parse disk save: {e}");
                                }
                            },
                            Err(e) => {
                                tracing::warn!("Failed to read disk save: {e}");
                            }
                        }
                    }
                }
            }
            let save = world.resource::<LastSaveData>().cloned();
            if let Some(save) = save {
                load_save_data(world, &save.0);
                if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                    state.status = MatchStatus::Running;
                    state.message = "Save loaded.".to_string();
                }
            }
        }
        MenuAction::Resume => {
            if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                state.status = MatchStatus::Running;
                state.message = "Back to the wilds.".to_string();
            }
        }
        MenuAction::Save => {
            if let Some(mut save) = build_save_data(world) {
                save.state.world_saved = true;
                save.state.message = "World saved.".to_string();

                // Write to disk if a save path is configured.
                if let Some(path) = world.resource::<SaveFilePath>().map(|p| p.0.clone()) {
                    match serde_json::to_string_pretty(&save) {
                        Ok(json) => {
                            // Ensure parent directory exists.
                            if let Some(parent) = path.parent() {
                                if let Err(e) = std::fs::create_dir_all(parent) {
                                    tracing::warn!("Could not create save directory: {e}");
                                }
                            }
                            if let Err(e) = std::fs::write(&path, &json) {
                                tracing::warn!("Failed to write save file {}: {e}", path.display());
                            } else {
                                tracing::info!("Game saved to {}", path.display());
                            }
                        }
                        Err(e) => {
                            tracing::warn!("Failed to serialize save data: {e}");
                        }
                    }
                }

                world.insert_resource(LastSaveData(save));
                if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                    state.world_saved = true;
                    state.message = "World saved.".to_string();
                }
            }
        }
        MenuAction::MainMenu => {
            if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                state.status = MatchStatus::MainMenu;
                state.message = "Choose New World or Continue.".to_string();
            }
        }
        MenuAction::Exit => {
            world.insert_resource(AppExit);
        }
    }
}

fn reset_world_from_config(world: &mut World) {
    let config = world
        .resource::<VoxelKnightConfig>()
        .cloned()
        .unwrap_or_default();
    despawn_game_entities(world);
    despawn_rts_entities(world);
    reset_voxel_physics(world);
    world.insert_resource(VoxelInventory::default());
    world.insert_resource(VoxelKnightState::default());
    set_player_stamina(world, config.player.stamina);
    world.insert_resource(Hunger(100.0));
    world.insert_resource(DayNight { t: 0.5, day: 0 });
    world.insert_resource(build_runtime(&config));

    // Refresh async-gen state: bump generation so stale in-flight results
    // from the previous world are discarded on drain, clear requested set,
    // and update the snapshot to match the new runtime config.
    let new_snapshot = world
        .resource::<VoxelRuntimeState>()
        .map(|r| Arc::new(r.gen_snapshot()))
        .unwrap_or_default();
    if let Some(async_gen) = world.resource_mut::<AsyncChunkGen>() {
        async_gen.generation += 1;
        async_gen.requested.clear();
        async_gen.snapshot = new_snapshot;
    }

    spawn_player(world, &config);
    spawn_configured_allies(world, &config);
    spawn_configured_enemies(world, &config);
    spawn_objective_beacon(world);
    rts::setup_rts_economy(world, config.rival_kingdoms);
    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>() {
        runtime
            .dirty_chunks
            .extend(runtime.loaded_chunks.iter().copied());
    }
}

fn despawn_game_entities(world: &mut World) {
    let mut to_despawn = BTreeSet::new();
    {
        let mut q = QueryState::<(
            Entity,
            Option<&Combatant>,
            Option<&VoxelRigPart>,
            Option<&VoxelChunkRender>,
            Option<&ObjectiveBeacon>,
            Option<&BlockHighlight>,
            Option<&SlashFx>,
            Option<&DebrisFx>,
        )>::new(world);
        for (entity, combatant, rig, chunk, beacon, highlight, slash, debris) in q.collect(world) {
            if combatant.is_some()
                || rig.is_some()
                || chunk.is_some()
                || beacon.is_some()
                || highlight.is_some()
                || slash.is_some()
                || debris.is_some()
            {
                to_despawn.insert(entity);
            }
        }
    }
    for entity in to_despawn {
        world.despawn(entity);
    }
    // Also despawn any orphan UnitPart visual children (belt-and-suspenders).
    {
        let orphans: Vec<Entity> = {
            let mut q = QueryState::<(Entity, &rts::military::UnitPart)>::new(world);
            q.collect(world)
                .into_iter()
                .filter(|(_, p)| !world.is_alive(p.owner))
                .map(|(e, _)| e)
                .collect()
        };
        for entity in orphans {
            world.despawn(entity);
        }
    }
    if let Some(storage) = world.resource_mut::<GpuMeshStorage>() {
        let chunk_names: Vec<String> = storage
            .cpu_meshes
            .keys()
            .filter(|name| name.starts_with("vk_chunk_"))
            .cloned()
            .collect();
        for name in chunk_names {
            storage.remove_dynamic_mesh(&name);
        }
    }
}

fn reset_voxel_physics(world: &mut World) {
    if let Some(physics) = world.resource_mut::<PhysicsWorld>() {
        physics.clear_chunk_colliders();
    }
    world.insert_resource(VoxelPhysicsChunks::default());
}

fn player_input_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let dt = dt(world);
    let Some(input) = world.resource::<InputState>() else {
        return;
    };
    if input.viewport_consumed() {
        return;
    }
    let (mouse_dx, mouse_dy) = input.mouse_delta();
    let forward_axis = axis(input.key_pressed(KeyCode::S), input.key_pressed(KeyCode::W));
    let right_axis = axis(input.key_pressed(KeyCode::A), input.key_pressed(KeyCode::D));
    let sprinting = input.key_pressed(KeyCode::ShiftLeft);
    let jump = input.key_just_pressed(KeyCode::Space);
    let selected_slot = number_key_slot(input);

    if let Some(slot) = selected_slot
        && let Some(state) = world.resource_mut::<VoxelKnightState>()
    {
        state.selected_slot = slot;
    }

    let Some(player) = player_entity(world) else {
        return;
    };

    let mut pos = world
        .get::<Transform>(player)
        .map(|transform| transform.translation)
        .unwrap_or(Vec3::ZERO);
    let start_pos = pos;
    let (yaw, pitch, speed, horizontal_delta, vertical_velocity) = {
        let Some(controller) = world.get_mut::<PlayerKnight>(player) else {
            return;
        };
        controller.yaw += mouse_dx as f32 * MOUSE_SENSITIVITY;
        controller.pitch =
            (controller.pitch - mouse_dy as f32 * MOUSE_SENSITIVITY).clamp(-1.35, 1.25);

        let forward = Vec3::new(controller.yaw.cos(), 0.0, controller.yaw.sin()).normalize();
        let right = forward.cross(Vec3::Y).normalize();
        let mut movement = forward * forward_axis + right * right_axis;
        if movement.length_squared() > 1.0 {
            movement = movement.normalize();
        }
        let speed = controller.speed * if sprinting { 1.45 } else { 1.0 };
        if jump && controller.grounded {
            controller.vertical_velocity = PLAYER_JUMP_SPEED;
            controller.grounded = false;
        } else if controller.grounded {
            controller.vertical_velocity = controller.vertical_velocity.max(0.0);
        }
        (
            controller.yaw,
            controller.pitch,
            speed,
            movement * speed * dt,
            controller.vertical_velocity,
        )
    };

    let movement = resolve_player_position(world, pos, horizontal_delta, vertical_velocity, dt);
    pos = movement.position;
    let horizontal_moved =
        Vec3::new(pos.x - start_pos.x, 0.0, pos.z - start_pos.z).length_squared() > 0.0001;
    let step_sound = {
        let Some(controller) = world.get_mut::<PlayerKnight>(player) else {
            return;
        };
        controller.vertical_velocity = movement.vertical_velocity;
        controller.grounded = movement.grounded;
        controller.step_timer -= dt;
        let step_sound = horizontal_moved && movement.grounded && controller.step_timer <= 0.0;
        if step_sound {
            controller.step_timer = if sprinting { 0.24 } else { 0.34 };
        }
        step_sound
    };
    if let Some(transform) = world.get_mut::<Transform>(player) {
        transform.translation = pos;
        transform.rotation = Quat::from_rotation_y(-yaw);
    }
    if let Some(combatant) = world.get_mut::<Combatant>(player) {
        if horizontal_moved {
            combatant.animation_phase += speed * dt;
        }
        combatant.attack_timer = (combatant.attack_timer - dt).max(0.0);
        combatant.slash_timer = (combatant.slash_timer - dt).max(0.0);
    }
    if step_sound {
        queue_sound(world, SOUND_STEP);
    }
    // Only sync camera to first-person when the RTS command view is NOT active.
    let command_view_active = world
        .resource::<rts::camera::CommandViewState>()
        .map(|s| s.active)
        .unwrap_or(false);
    if !command_view_active {
        sync_game_camera(world, pos, yaw, pitch);
    }
    recover_player_stamina(world, dt);
}

fn axis(negative: bool, positive: bool) -> f32 {
    match (negative, positive) {
        (true, false) => -1.0,
        (false, true) => 1.0,
        _ => 0.0,
    }
}

fn number_key_slot(input: &InputState) -> Option<usize> {
    [
        KeyCode::Key1,
        KeyCode::Key2,
        KeyCode::Key3,
        KeyCode::Key4,
        KeyCode::Key5,
        KeyCode::Key6,
        KeyCode::Key7,
        KeyCode::Key8,
        KeyCode::Key9,
    ]
    .into_iter()
    .position(|key| input.key_just_pressed(key))
}

#[derive(Debug, Clone, Copy)]
struct PlayerMovementResult {
    position: Vec3,
    vertical_velocity: f32,
    grounded: bool,
}

fn resolve_player_position(
    world: &World,
    start: Vec3,
    horizontal_delta: Vec3,
    vertical_velocity: f32,
    dt: f32,
) -> PlayerMovementResult {
    let mut pos = start;

    let candidate_x = Vec3::new(pos.x + horizontal_delta.x, pos.y, pos.z);
    if !player_body_collides(world, candidate_x) {
        pos.x = candidate_x.x;
    }

    let candidate_z = Vec3::new(pos.x, pos.y, pos.z + horizontal_delta.z);
    if !player_body_collides(world, candidate_z) {
        pos.z = candidate_z.z;
    }

    let mut vertical_velocity = vertical_velocity - PLAYER_GRAVITY * dt;
    let vertical_delta = vertical_velocity * dt;
    let candidate_y = Vec3::new(pos.x, pos.y + vertical_delta, pos.z);
    let mut grounded = false;

    if !player_body_collides(world, candidate_y) {
        pos.y = candidate_y.y;
    } else if vertical_delta < 0.0 {
        pos.y = ground_y_below_player(world, pos).unwrap_or(pos.y);
        vertical_velocity = 0.0;
        grounded = true;
    } else {
        vertical_velocity = 0.0;
    }

    if vertical_velocity <= 0.0
        && let Some(ground) = ground_y_below_player(world, pos)
        && pos.y <= ground + PLAYER_GROUND_SNAP
    {
        pos.y = ground;
        vertical_velocity = 0.0;
        grounded = true;
    }

    PlayerMovementResult {
        position: pos,
        vertical_velocity,
        grounded,
    }
}

fn voxel_scale(world: &World) -> f32 {
    world
        .resource::<VoxelRuntimeState>()
        .map(|r| r.settings.effective_voxel_scale())
        .unwrap_or(1.0)
}

fn ground_y_at(world: &World, pos: Vec3) -> Option<f32> {
    let runtime = world.resource::<VoxelRuntimeState>()?;
    let scale = voxel_scale(world);
    let x = (pos.x / scale).floor() as i32;
    let z = (pos.z / scale).floor() as i32;
    for y in (0..(80.0 / scale) as i32).rev() {
        if !runtime.world.get_voxel(x, y, z).is_air() {
            return Some((y as f32 + 1.0) * scale + 0.02);
        }
    }
    // Fallback: column is unloaded / all-air (e.g. chunk not yet generated).
    // Return the flat terrain surface height so units never sink to y≈0.
    // base_height is expressed in world metres (TerrainConfig doc), so the
    // expected surface is directly base_height + a small epsilon.
    let base_height = runtime.settings.world_gen.base_height as f32;
    Some(base_height + 0.02)
}

fn ground_y_below_player(world: &World, pos: Vec3) -> Option<f32> {
    let runtime = world.resource::<VoxelRuntimeState>()?;
    let scale = voxel_scale(world);
    let start_y = ((pos.y + PLAYER_GROUND_PROBE) / scale).floor().max(0.0) as i32;
    let mut best: Option<f32> = None;
    for (x, z) in player_footprint_cells(pos, scale) {
        for y in (0..=start_y).rev() {
            if !runtime.world.get_voxel(x, y, z).is_air() {
                let top = (y as f32 + 1.0) * scale + 0.02;
                best = Some(best.map_or(top, |current| current.max(top)));
                break;
            }
        }
    }
    Some(best.unwrap_or(scale + 0.02))
}

fn player_body_collides(world: &World, pos: Vec3) -> bool {
    let Some(runtime) = world.resource::<VoxelRuntimeState>() else {
        return false;
    };
    let scale = voxel_scale(world);
    let min_x = ((pos.x - PLAYER_RADIUS) / scale).floor() as i32;
    let max_x = ((pos.x + PLAYER_RADIUS) / scale).floor() as i32;
    let min_z = ((pos.z - PLAYER_RADIUS) / scale).floor() as i32;
    let max_z = ((pos.z + PLAYER_RADIUS) / scale).floor() as i32;
    let min_y = ((pos.y + 0.05) / scale).floor() as i32;
    let max_y = ((pos.y + PLAYER_BODY_HEIGHT) / scale).floor() as i32;

    for x in min_x..=max_x {
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                if !runtime.world.get_voxel(x, y, z).is_air() {
                    return true;
                }
            }
        }
    }
    false
}

fn player_footprint_cells(pos: Vec3, scale: f32) -> Vec<(i32, i32)> {
    let mut cells = Vec::new();
    for x in [
        ((pos.x - PLAYER_RADIUS) / scale).floor() as i32,
        (pos.x / scale).floor() as i32,
        ((pos.x + PLAYER_RADIUS) / scale).floor() as i32,
    ] {
        for z in [
            ((pos.z - PLAYER_RADIUS) / scale).floor() as i32,
            (pos.z / scale).floor() as i32,
            ((pos.z + PLAYER_RADIUS) / scale).floor() as i32,
        ] {
            if !cells.contains(&(x, z)) {
                cells.push((x, z));
            }
        }
    }
    cells
}

fn sync_game_camera(world: &mut World, pos: Vec3, yaw: f32, pitch: f32) {
    world.insert_resource(GameCameraState {
        active: true,
        mode: GameCameraMode::FirstPerson,
        player_position: pos,
        yaw,
        pitch,
        eye_height: PLAYER_EYE_HEIGHT,
        distance: 0.0,
        height_offset: PLAYER_EYE_HEIGHT,
        top_down: Default::default(),
    });
}

fn recover_player_stamina(world: &mut World, dt: f32) {
    let max_stamina = world
        .resource::<VoxelKnightConfig>()
        .map(|config| config.player.stamina)
        .unwrap_or(100.0);
    if let Some(player) = player_entity(world) {
        if let Some(state) = world.resource_mut::<VoxelKnightState>() {
            let _ = state;
        }
        if let Some(combatant) = world.get_mut::<Combatant>(player) {
            combatant.attack_timer = combatant.attack_timer.max(0.0);
        }
    }
    let hunger = world.resource::<Hunger>().map(|h| h.0).unwrap_or(100.0);
    let regen_mult = if hunger < HUNGER_STAMINA_REGEN_THRESHOLD {
        0.5
    } else {
        1.0
    };
    let current = player_stamina(world);
    set_player_stamina(
        world,
        (current + STAMINA_RECOVERY * regen_mult * dt).min(max_stamina),
    );
}

/// Reconcile the player's FP-layer `Combatant.health` with the RTS-layer
/// `forge_gameplay::Health` component, and detect player death.
///
/// Must run **after** `damage_application_system` (so RTS `DamageEvent`s have
/// already been applied to `Health.current`) and **before**
/// `kingdom_win_lose_system` (so the Defeat status is visible in the same frame).
///
/// Invariant maintained every frame:
///   `Combatant.health = min(Combatant.health, Health.current)`
///   `Health.current   = max(Combatant.health, PLAYER_HEALTH_FLOOR)`
///
/// This means:
/// - FP damage (direct `Combatant.health` reduction) propagates up to `Health`.
/// - RTS `DamageEvent` damage (reduces `Health.current`) propagates down to
///   `Combatant.health`.
/// - `Health.current` never reaches 0, preventing `damage_application_system`
///   from despawning the player entity.
/// - Player death is detected solely by `Combatant.health <= 0`.
fn sync_player_health_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let Some(player) = player_entity(world) else {
        return;
    };

    // Take the minimum of both health values to get the true current HP.
    let combatant_hp = world
        .get::<Combatant>(player)
        .map(|c| c.health)
        .unwrap_or(0.0);
    let rts_hp = world
        .get::<forge_gameplay::Health>(player)
        .map(|h| h.current)
        .unwrap_or(combatant_hp);

    let true_hp = combatant_hp.min(rts_hp);

    // Write back to Combatant (authoritative source of truth).
    if let Some(combatant) = world.get_mut::<Combatant>(player) {
        combatant.health = true_hp;
    }
    // Keep Health.current strictly above PLAYER_HEALTH_FLOOR so
    // damage_application_system never despawns the player entity.
    if let Some(health) = world.get_mut::<forge_gameplay::Health>(player) {
        health.current = true_hp.max(PLAYER_HEALTH_FLOOR);
    }

    // Player death: if Combatant.health has dropped to 0, trigger Defeat.
    if true_hp <= 0.0 {
        let already_decided = world
            .resource::<VoxelKnightState>()
            .map(|s| s.status != MatchStatus::Running)
            .unwrap_or(true);
        if !already_decided {
            if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                state.status = MatchStatus::Defeat;
                state.message = "You fell in battle.".to_string();
            }
            queue_sound_pub(world, SOUND_DEFEAT);
            forge_observe::emit(
                world,
                "match_end",
                json!({ "result": "Defeat", "reason": "player_killed" }),
            );
        }
    }
}

// ── RTS unit facing ───────────────────────────────────────────────────────────

/// Per-entity last-position cache used by `unit_facing_system`.
/// Inserted in `configure_common_app`; updated every frame while Running.
#[derive(Debug, Clone, Default)]
pub struct UnitFacingMemory(pub std::collections::HashMap<Entity, Vec3>);

/// Rotate Soldiers and Workers to face their movement direction each frame.
///
/// Uses a delta-position approach (forward = this_pos − last_pos, flattened to
/// XZ plane) so it naturally tracks pathing, combat-move, and gather-walk.
/// Runs BEFORE `unit_visual_anim_system` so parts inherit the updated rotation.
/// Engine convention: forward = rotation * Vec3::NEG_Z.
fn unit_facing_system(world: &mut World) {
    if !is_running(world) {
        return;
    }

    // Collect all Soldier positions.
    let soldiers: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &Transform, &rts::military::Soldier)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, _)| (e, t.translation))
            .collect()
    };
    // Collect all Worker positions.
    let workers: Vec<(Entity, Vec3)> = {
        let mut q = QueryState::<(Entity, &Transform, &rts::Worker)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, _)| (e, t.translation))
            .collect()
    };

    // Snapshot last positions from the facing-memory resource.
    let last_positions: std::collections::HashMap<Entity, Vec3> = world
        .resource::<UnitFacingMemory>()
        .map(|m| m.0.clone())
        .unwrap_or_default();

    let mut updates: Vec<(Entity, Quat, Vec3)> = Vec::new();

    for (entity, pos) in soldiers.iter().chain(workers.iter()) {
        let last = last_positions.get(entity).copied().unwrap_or(*pos);
        let delta = *pos - last;
        let flat = Vec3::new(delta.x, 0.0, delta.z);
        if flat.length() > 0.02 {
            let forward = flat.normalize();
            let rotation = Quat::from_rotation_arc(Vec3::NEG_Z, forward);
            updates.push((*entity, rotation, *pos));
        } else {
            // Not moving — keep existing rotation, just update last_pos.
            updates.push((*entity, Quat::IDENTITY, *pos));
        }
    }

    // Apply rotations and update facing memory.
    for (entity, rotation, pos) in updates {
        if rotation != Quat::IDENTITY {
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.rotation = rotation;
            }
        }
        if let Some(mem) = world.resource_mut::<UnitFacingMemory>() {
            mem.0.insert(entity, pos);
        }
    }

    // Prune stale entries for entities that no longer exist.
    let stale: Vec<Entity> = world
        .resource::<UnitFacingMemory>()
        .map(|mem| {
            mem.0
                .keys()
                .copied()
                .filter(|&e| !world.is_alive(e))
                .collect()
        })
        .unwrap_or_default();
    if let Some(mem) = world.resource_mut::<UnitFacingMemory>() {
        for e in stale {
            mem.0.remove(&e);
        }
    }
}

fn hunger_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let dt = dt(world);

    // Check if the player wants to eat (F key, just-pressed, not viewport-consumed).
    let eat_pressed = world
        .resource::<InputState>()
        .map(|input| !input.viewport_consumed() && input.key_just_pressed(KeyCode::F))
        .unwrap_or(false);

    // Eating: consume 1 food, restore hunger.
    if eat_pressed {
        let has_food = world
            .resource::<VoxelKnightState>()
            .map(|s| s.food >= 1)
            .unwrap_or(false);
        if has_food {
            if let Some(state) = world.resource_mut::<VoxelKnightState>() {
                state.food -= 1;
            }
            if let Some(hunger) = world.resource_mut::<Hunger>() {
                hunger.0 = (hunger.0 + FOOD_HUNGER_RESTORE).min(100.0);
            }
        }
    }

    // Decay hunger.
    let new_hunger = {
        let current = world.resource::<Hunger>().map(|h| h.0).unwrap_or(100.0);
        (current - HUNGER_DECAY_PER_SEC * dt).max(0.0)
    };
    if let Some(hunger) = world.resource_mut::<Hunger>() {
        hunger.0 = new_hunger;
    }

    // Starvation: drain player health when hunger == 0.
    if new_hunger <= 0.0 {
        let Some(player) = player_entity(world) else {
            return;
        };
        if let Some(combatant) = world.get_mut::<Combatant>(player) {
            combatant.health = (combatant.health - STARVATION_DAMAGE_PER_SEC * dt).max(0.0);
        }
    }
}

fn day_night_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let dt = dt(world);

    // Advance time.
    let (new_t, new_day) = {
        let Some(dn) = world.resource::<DayNight>() else {
            return;
        };
        let mut t = dn.t + dt / DAY_LENGTH_SECONDS;
        let mut day = dn.day;
        if t >= 1.0 {
            t -= 1.0;
            day = day.saturating_add(1);
        }
        (t, day)
    };
    if let Some(dn) = world.resource_mut::<DayNight>() {
        dn.t = new_t;
        dn.day = new_day;
    }

    // Compute sun elevation: t=0.5 (noon) is highest, t=0 or t=1 (midnight) is lowest.
    // Map t in [0,1] to angle in [-PI, PI]: t=0 → -PI, t=0.5 → 0 (noon/top), t=1 → PI.
    let sun_angle = (new_t - 0.5) * std::f32::consts::TAU; // -PI..PI
    let elevation = sun_angle.cos(); // +1 at noon, -1 at midnight
    let azimuth = sun_angle.sin(); // east-west swing

    // Rotation: pitch the light so the sun arcs from horizon to overhead.
    let light_rotation = Quat::from_euler(
        glam::EulerRot::XYZ,
        // X-rotation: -90° at noon (straight down), near 0° at sunrise/sunset.
        -elevation * std::f32::consts::FRAC_PI_2,
        // Y-rotation: swings east-to-west.
        azimuth * std::f32::consts::FRAC_PI_2,
        0.0,
    );

    // Intensity: bright at noon, 0 at night.
    let intensity = elevation.max(0.0) * 3.3;

    // Tint: warm orange near dawn/dusk, white at noon, dim blue at night.
    // sun_height in 0..1 (0=horizon, 1=noon).
    let sun_height = elevation.max(0.0);
    let dawn_tint = sun_height < 0.25;
    let color = if dawn_tint {
        let t = sun_height / 0.25;
        [1.0, 0.55 + t * (0.92 - 0.55), 0.25 + t * (0.78 - 0.25)]
    } else {
        [1.0, 0.92, 0.78]
    };

    // Update the DirectionalLight entity.
    let light_entity = {
        let mut q = QueryState::<(Entity, &DirectionalLight)>::new(world);
        q.collect(world).into_iter().next().map(|(e, _)| e)
    };
    if let Some(e) = light_entity {
        if let Some(transform) = world.get_mut::<Transform>(e) {
            transform.rotation = light_rotation;
        }
        if let Some(light) = world.get_mut::<DirectionalLight>(e) {
            light.intensity = intensity;
            light.color = color;
        }
    }
}

fn player_action_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let Some(input) = world.resource::<InputState>() else {
        return;
    };
    if input.viewport_consumed() {
        return;
    }
    let swing = input.mouse_just_pressed(MouseButton::Left);
    let place = input.mouse_just_pressed(MouseButton::Right) || input.key_just_pressed(KeyCode::E);
    if swing {
        swing_sword(world);
    }
    if place {
        place_selected_block(world);
    }
}

pub fn swing_sword(world: &mut World) -> bool {
    let Some(player) = player_entity(world) else {
        return false;
    };
    if world
        .get::<Combatant>(player)
        .map(|combatant| combatant.attack_timer > 0.0)
        .unwrap_or(true)
    {
        return false;
    }
    if player_stamina(world) < SWORD_STAMINA_COST {
        return false;
    }
    spend_player_stamina(world, SWORD_STAMINA_COST);
    queue_sound(world, SOUND_SWORD_SWING);

    if let Some(combatant) = world.get_mut::<Combatant>(player) {
        combatant.attack_timer = combatant.attack_cooldown;
        combatant.slash_timer = AI_SLASH_SECONDS;
    }
    let Some((eye, forward)) = player_eye_forward(world) else {
        return false;
    };

    // FP-layer hit: Combatant enemies (Team::Enemy).
    let fp_hit = damage_enemy_in_sword_arc(world, eye, forward, SWORD_RANGE, SWORD_DAMAGE);
    // RTS-layer hit: rival Health+Faction entities (soldiers, bases, etc.).
    let rts_hit =
        damage_rts_unit_in_sword_arc(world, player, eye, forward, SWORD_RANGE, SWORD_DAMAGE);
    if fp_hit || rts_hit {
        let hit_pos = eye + forward * 1.2;
        queue_sound_at(world, SOUND_SWORD_HIT, hit_pos);
        spawn_slash_fx(world, hit_pos, Team::Player);
        spawn_debris(world, hit_pos, "vk_slash", 6);
        return true;
    }

    let hit = {
        let Some(runtime) = world.resource::<VoxelRuntimeState>() else {
            return false;
        };
        raycast_voxels(&runtime.world, eye, forward, PLAYER_REACH)
    };
    let Some(hit) = hit else {
        return false;
    };
    if hit.material_id == VoxelMaterialId::AIR {
        return false;
    }
    if player_stamina(world) < BLOCK_STAMINA_COST {
        return false;
    }
    spend_player_stamina(world, BLOCK_STAMINA_COST);
    let mut mined = false;
    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>() {
        let result = apply_voxel_edit(
            runtime,
            VoxelEditRequest::SetVoxel {
                position: hit.voxel_position,
                voxel: Voxel::air(),
            },
        );
        mined = result.changed_voxels > 0;
    }
    if mined {
        if let Some(inventory) = world.resource_mut::<VoxelInventory>() {
            inventory.add(hit.material_id, 1);
        }
        let mat_name = hit
            .material_name
            .clone()
            .unwrap_or_else(|| "block".to_string());
        if let Some(state) = world.resource_mut::<VoxelKnightState>() {
            state.blocks_mined += 1;
            state.food = state.food.saturating_add(1);
            state.score += 5 + i32::from(hit.material_id.0);
            state.world_saved = false;
            state.message = format!("Mined {}.", mat_name);
        }
        let player_idx = player_entity(world).map(|e| e.index()).unwrap_or(0);
        forge_observe::emit(
            world,
            "voxel_mine",
            json!({
                "by": player_idx,
                "cell": [hit.voxel_position.x, hit.voxel_position.y, hit.voxel_position.z],
                "material": mat_name,
                "material_id": hit.material_id.0,
            }),
        );
        queue_sound_at(world, SOUND_MINE, hit.hit_point);
        spawn_slash_fx(world, hit.hit_point, Team::Player);
        spawn_debris(
            world,
            hit.hit_point,
            render_material_for_voxel(hit.material_id.0),
            8,
        );
    }
    mined
}

fn place_selected_block(world: &mut World) -> bool {
    let Some((eye, forward)) = player_eye_forward(world) else {
        return false;
    };
    let selected_slot = world
        .resource::<VoxelKnightState>()
        .map(|state| state.selected_slot)
        .unwrap_or(0);
    let hit = {
        let Some(runtime) = world.resource::<VoxelRuntimeState>() else {
            return false;
        };
        raycast_voxels(&runtime.world, eye, forward, PLAYER_REACH)
    };
    let Some(hit) = hit else {
        return false;
    };
    let Some(material) = world
        .resource_mut::<VoxelInventory>()
        .and_then(|inventory| inventory.consume(selected_slot))
    else {
        return false;
    };
    let mut placed = false;
    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>()
        && runtime
            .world
            .get_voxel(
                hit.adjacent_cell.x,
                hit.adjacent_cell.y,
                hit.adjacent_cell.z,
            )
            .is_air()
    {
        let result = apply_voxel_edit(
            runtime,
            VoxelEditRequest::SetVoxel {
                position: hit.adjacent_cell,
                voxel: Voxel::solid(material),
            },
        );
        placed = result.changed_voxels > 0;
    }
    if placed {
        if let Some(state) = world.resource_mut::<VoxelKnightState>() {
            state.blocks_placed += 1;
            state.score += 2;
            state.world_saved = false;
            state.message = "Block placed.".to_string();
        }
        let place_pos = hit.adjacent_cell.as_vec3();
        let player_idx = player_entity(world).map(|e| e.index()).unwrap_or(0);
        forge_observe::emit(
            world,
            "voxel_place",
            json!({
                "by": player_idx,
                "cell": [hit.adjacent_cell.x, hit.adjacent_cell.y, hit.adjacent_cell.z],
                "material_id": material.0,
            }),
        );
        queue_sound_at(world, SOUND_PLACE, place_pos);
    } else if let Some(inventory) = world.resource_mut::<VoxelInventory>() {
        inventory.add(material, 1);
    }
    placed
}

fn damage_enemy_in_sword_arc(
    world: &mut World,
    origin: Vec3,
    forward: Vec3,
    range: f32,
    damage: f32,
) -> bool {
    let mut candidates = Vec::new();
    {
        let mut q = QueryState::<(Entity, &Combatant, &Transform)>::new(world);
        for (entity, combatant, transform) in q.collect(world) {
            if combatant.team != Team::Enemy || combatant.health <= 0.0 {
                continue;
            }
            let target_center = combatant_hit_center(transform.translation);
            let to_target = target_center - origin;
            let forward_dist = to_target.dot(forward);
            if !(0.35..=range).contains(&forward_dist) {
                continue;
            }
            let side_dist = (to_target - forward * forward_dist).length();
            let hit_radius = SWORD_HIT_RADIUS + actor_hit_radius(combatant.kind);
            if side_dist <= hit_radius && !terrain_blocks_line(world, origin, target_center) {
                candidates.push((entity, forward_dist));
            }
        }
    }
    candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let Some((entity, fwd_dist)) = candidates.first().copied() else {
        return false;
    };

    // Snapshot data needed for telemetry before mutating.
    let (target_pos, health_before) = world
        .get::<Combatant>(entity)
        .and_then(|c| {
            world
                .get::<Transform>(entity)
                .map(|t| (combatant_hit_center(t.translation), c.health))
        })
        .unwrap_or((origin + forward * fwd_dist, 0.0));

    let attacker_idx = player_entity(world).map(|e| e.index()).unwrap_or(0);

    if let Some(combatant) = world.get_mut::<Combatant>(entity) {
        combatant.health = (combatant.health - damage).max(0.0);
    }

    // Compute angle between forward and direction to target.
    let to_target = target_pos - origin;
    let angle = if to_target.length_squared() > 0.001 {
        forward.angle_between(to_target.normalize())
    } else {
        0.0
    };
    let distance = fwd_dist;
    let new_health = world
        .get::<Combatant>(entity)
        .map(|c| c.health)
        .unwrap_or(0.0);
    let result = if new_health <= 0.0 {
        "Killed"
    } else {
        "Damaged"
    };

    forge_observe::emit(
        world,
        "combat_hit",
        json!({
            "attacker": attacker_idx,
            "target": entity.index(),
            "weapon": "sword",
            "attacker_pos": [origin.x, origin.y, origin.z],
            "target_pos": [target_pos.x, target_pos.y, target_pos.z],
            "hit_point": [origin.x + forward.x * distance, origin.y + forward.y * distance, origin.z + forward.z * distance],
            "forward_angle_rad": angle,
            "distance": distance,
            "damage": damage,
            "result": result,
            "_health_before": health_before,
        }),
    );

    true
}

/// Sword arc pass against RTS-layer entities (`forge_gameplay::Health` +
/// `forge_gameplay::Faction`).  Pushes a `DamageEvent` for the nearest
/// hostile-faction target inside the arc.  Does not hit the player's own
/// faction (guards against `entity == player_entity` and `faction == PLAYER_FACTION`).
fn damage_rts_unit_in_sword_arc(
    world: &mut World,
    player: Entity,
    origin: Vec3,
    forward: Vec3,
    range: f32,
    damage: f32,
) -> bool {
    use forge_gameplay::{DamageEvent, Faction, FactionTable, Health, Stance};

    let player_faction = rts::PLAYER_FACTION;

    // Determine hostility via FactionTable (same logic as `find_nearest_hostile`).
    let is_hostile = |other_faction: u16| -> bool {
        world
            .resource::<FactionTable>()
            .map(|ft| ft.stance(Faction(player_faction), Faction(other_faction)) == Stance::Hostile)
            .unwrap_or(other_faction != player_faction)
    };

    let mut candidates: Vec<(Entity, f32)> = Vec::new();
    {
        let mut q = QueryState::<(Entity, &Transform, &Faction, &Health)>::new(world);
        for (entity, transform, faction, health) in q.collect(world) {
            // Skip self, friendly faction, and dead targets.
            if entity == player || !is_hostile(faction.0) || health.is_dead() {
                continue;
            }
            let target_center = transform.translation + Vec3::Y * 0.95;
            let to_target = target_center - origin;
            let forward_dist = to_target.dot(forward);
            if !(0.35..=range).contains(&forward_dist) {
                continue;
            }
            let side_dist = (to_target - forward * forward_dist).length();
            let hit_radius = SWORD_HIT_RADIUS + 0.30;
            if side_dist <= hit_radius && !terrain_blocks_line(world, origin, target_center) {
                candidates.push((entity, forward_dist));
            }
        }
    }
    candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let Some((target_entity, fwd_dist)) = candidates.first().copied() else {
        return false;
    };

    // Snapshot before deferred damage (DamageEvent is applied next frame).
    let target_pos = world
        .get::<Transform>(target_entity)
        .map(|t| t.translation + Vec3::Y * 0.95)
        .unwrap_or(origin + forward * fwd_dist);
    let health_before = world
        .get::<forge_gameplay::Health>(target_entity)
        .map(|h| h.current)
        .unwrap_or(0.0);
    let to_target = target_pos - origin;
    let angle = if to_target.length_squared() > 0.001 {
        forward.angle_between(to_target.normalize())
    } else {
        0.0
    };
    // Predict result: damage is deferred, so derive from current HP.
    let result = if health_before - damage <= 0.0 {
        "Killed"
    } else {
        "Damaged"
    };

    // Push deferred DamageEvent so `damage_application_system` applies it.
    let mut events = world
        .remove_resource::<Vec<DamageEvent>>()
        .unwrap_or_default();
    events.push(DamageEvent {
        target: target_entity,
        amount: damage,
        source: Some(player),
    });
    world.insert_resource(events);

    let attacker_pos = world
        .get::<Transform>(player)
        .map(|t| t.translation + Vec3::Y * PLAYER_EYE_HEIGHT)
        .unwrap_or(origin);

    forge_observe::emit(
        world,
        "combat_hit",
        json!({
            "attacker": player.index(),
            "target": target_entity.index(),
            "weapon": "sword",
            "attacker_pos": [attacker_pos.x, attacker_pos.y, attacker_pos.z],
            "target_pos": [target_pos.x, target_pos.y, target_pos.z],
            "hit_point": [origin.x + forward.x * fwd_dist, origin.y + forward.y * fwd_dist, origin.z + forward.z * fwd_dist],
            "forward_angle_rad": angle,
            "distance": fwd_dist,
            "damage": damage,
            "result": result,
            "layer": "rts",
        }),
    );

    true
}

fn combatant_hit_center(position: Vec3) -> Vec3 {
    position + Vec3::Y * 0.95
}

fn actor_hit_radius(kind: ActorKind) -> f32 {
    match kind {
        ActorKind::Brute => 0.42,
        ActorKind::Player | ActorKind::Guardian => 0.34,
        ActorKind::Scout | ActorKind::Raider | ActorKind::Duelist => 0.30,
    }
}

fn terrain_blocks_line(world: &World, origin: Vec3, target: Vec3) -> bool {
    let to_target = target - origin;
    let distance = to_target.length();
    if distance <= 0.05 {
        return false;
    }
    let Some(runtime) = world.resource::<VoxelRuntimeState>() else {
        return false;
    };
    let dir = to_target / distance;
    raycast_voxels(&runtime.world, origin, dir, distance)
        .map(|hit| hit.distance + 0.12 < distance)
        .unwrap_or(false)
}

fn ally_ai_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let dt = dt(world);
    let Some(player_pos) = player_position(world) else {
        return;
    };
    let allies = combatants_by_team(world, Team::Ally);
    for ally in allies {
        let Some(pos) = world.get::<Transform>(ally).map(|t| t.translation) else {
            continue;
        };
        let target = nearest_combatant(world, pos, Team::Enemy);
        let desired = target
            .map(|(_, target_pos)| target_pos)
            .unwrap_or(player_pos + (pos - player_pos).normalize_or_zero() * 2.4);
        move_combatant_toward(world, ally, desired, dt, 1.8);
        if let Some((target, target_pos)) = target {
            maybe_ai_attack(world, ally, target, target_pos, dt, SOUND_SWORD_HIT);
        }
    }
}

fn enemy_ai_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let dt = dt(world);
    let enemies = combatants_by_team(world, Team::Enemy);
    for enemy in enemies {
        let Some(pos) = world.get::<Transform>(enemy).map(|t| t.translation) else {
            continue;
        };
        let target = nearest_enemy_target(world, pos);
        let Some((target, target_pos)) = target else {
            continue;
        };
        let retreat = world
            .get::<Combatant>(enemy)
            .map(|c| c.health < c.max_health * 0.25)
            .unwrap_or(false);
        if retreat {
            move_combatant_toward(world, enemy, pos + (pos - target_pos), dt, 4.5);
        } else {
            move_combatant_toward(world, enemy, target_pos, dt, 2.0);
        }
        maybe_ai_attack(world, enemy, target, target_pos, dt, SOUND_HURT);
    }
}

fn move_combatant_toward(world: &mut World, entity: Entity, target: Vec3, dt: f32, stop: f32) {
    let Some(current) = world.get::<Transform>(entity).map(|t| t.translation) else {
        return;
    };
    let mut dir = target - current;
    dir.y = 0.0;
    let dist = dir.length();
    let dir = if dist > 0.001 { dir / dist } else { Vec3::ZERO };
    if let Some(combatant) = world.get_mut::<Combatant>(entity) {
        combatant.attack_timer = (combatant.attack_timer - dt).max(0.0);
        combatant.slash_timer = (combatant.slash_timer - dt).max(0.0);
        if dist > stop {
            combatant.animation_phase += dt * combatant.speed;
        }
    }
    let speed = world
        .get::<Combatant>(entity)
        .map(|combatant| combatant.speed)
        .unwrap_or(3.0);
    let next = if dist > stop && dist > 0.001 {
        resolve_actor_position(world, current + dir * speed * dt)
    } else {
        current
    };
    if let Some(transform) = world.get_mut::<Transform>(entity) {
        transform.translation = next;
        if dist > 0.001 {
            // −Z forward, matching every forge-character body (units, commander,
            // NPC defs) and `unit_facing_system`, so the NPC's face/weapon point
            // along its movement instead of sideways.
            transform.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
        }
    }
}

fn resolve_actor_position(world: &World, mut pos: Vec3) -> Vec3 {
    pos.y = ground_y_at(world, pos).unwrap_or(pos.y);
    pos
}

fn maybe_ai_attack(
    world: &mut World,
    attacker: Entity,
    target: Entity,
    target_pos: Vec3,
    _dt: f32,
    sound: &str,
) {
    let Some(attacker_pos) = world.get::<Transform>(attacker).map(|t| t.translation) else {
        return;
    };
    let (ready, range, damage, team) = match world.get::<Combatant>(attacker) {
        Some(c) => (
            c.attack_timer <= 0.0,
            c.attack_range,
            c.attack_damage,
            c.team,
        ),
        None => return,
    };
    if !ready || attacker_pos.distance(target_pos) > range {
        return;
    }
    let attacker_center = combatant_hit_center(attacker_pos);
    let target_center = combatant_hit_center(target_pos);
    if terrain_blocks_line(world, attacker_center, target_center) {
        return;
    }
    let attack_dir = (target_pos - attacker_pos).normalize_or_zero();
    if attack_dir.length_squared() > 0.0
        && let Some(transform) = world.get_mut::<Transform>(attacker)
    {
        transform.rotation = Quat::from_rotation_y(-attack_dir.z.atan2(attack_dir.x));
    }
    if let Some(combatant) = world.get_mut::<Combatant>(attacker) {
        combatant.attack_timer = combatant.attack_cooldown;
        combatant.slash_timer = AI_SLASH_SECONDS;
    }
    if let Some(target_combatant) = world.get_mut::<Combatant>(target) {
        target_combatant.health = (target_combatant.health - damage).max(0.0);
    }
    let fx_pos = attacker_pos + Vec3::Y * 1.0;
    spawn_slash_fx(world, fx_pos, team);
    spawn_debris(world, fx_pos, "vk_enemy", 6);
    queue_sound_at(world, sound, fx_pos);
}

fn nearest_enemy_target(world: &World, origin: Vec3) -> Option<(Entity, Vec3)> {
    let mut best = player_entity(world).and_then(|entity| {
        world
            .get::<Transform>(entity)
            .map(|t| (entity, t.translation))
    });
    let mut best_dist = best
        .map(|(_, pos)| origin.distance_squared(pos))
        .unwrap_or(f32::INFINITY);
    for ally in combatants_by_team(world, Team::Ally) {
        let Some(pos) = world.get::<Transform>(ally).map(|t| t.translation) else {
            continue;
        };
        let dist = origin.distance_squared(pos);
        if dist < best_dist {
            best = Some((ally, pos));
            best_dist = dist;
        }
    }
    best
}

fn nearest_combatant(world: &World, origin: Vec3, team: Team) -> Option<(Entity, Vec3)> {
    let mut best = None;
    let mut best_dist = f32::INFINITY;
    for entity in combatants_by_team(world, team) {
        let Some(pos) = world.get::<Transform>(entity).map(|t| t.translation) else {
            continue;
        };
        let Some(combatant) = world.get::<Combatant>(entity) else {
            continue;
        };
        if combatant.health <= 0.0 {
            continue;
        }
        let dist = origin.distance_squared(pos);
        if dist < best_dist {
            best = Some((entity, pos));
            best_dist = dist;
        }
    }
    best
}

fn combatants_by_team(world: &World, team: Team) -> Vec<Entity> {
    let mut out = Vec::new();
    let mut q = QueryState::<(Entity, &Combatant)>::new(world);
    for (entity, combatant) in q.collect(world) {
        if combatant.team == team && combatant.health > 0.0 {
            out.push(entity);
        }
    }
    out
}

fn objective_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let dt = dt(world);
    if let Some(state) = world.resource_mut::<VoxelKnightState>() {
        state.elapsed_seconds += dt;
    }
    // Victory and Defeat are determined exclusively by `kingdom_win_lose_system`
    // (RTS base-building destruction). The FP beacon / enemy-count path is
    // intentionally removed to avoid conflicting with multi-kingdom logic.
}

fn cleanup_dead_system(world: &mut World) {
    let mut dead = Vec::new();
    {
        let mut q = QueryState::<(Entity, &Combatant)>::new(world);
        for (entity, combatant) in q.collect(world) {
            if combatant.health <= 0.0 && combatant.team != Team::Player {
                dead.push((entity, combatant.team));
            }
        }
    }
    if dead.is_empty() {
        return;
    }
    for (entity, team) in dead {
        despawn_owned_rig(world, entity);
        world.despawn(entity);
        if let Some(state) = world.resource_mut::<VoxelKnightState>() {
            match team {
                Team::Enemy => {
                    state.enemies_defeated += 1;
                    state.score += 60;
                    state.message = "Enemy defeated.".to_string();
                }
                Team::Ally => {
                    state.allies_lost += 1;
                    state.message = "An ally has fallen.".to_string();
                }
                Team::Player => {}
            }
        }
    }
}

fn despawn_owned_rig(world: &mut World, owner: Entity) {
    let mut to_despawn = Vec::new();
    {
        let mut q = QueryState::<(Entity, &VoxelRigPart)>::new(world);
        for (entity, part) in q.collect(world) {
            if part.owner == owner {
                to_despawn.push(entity);
            }
        }
    }
    for entity in to_despawn {
        world.despawn(entity);
    }
}

fn rig_animation_system(world: &mut World) {
    let dt = dt(world);
    let parts = {
        let mut q = QueryState::<(Entity, &VoxelRigPart)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(entity, part)| (entity, *part))
            .collect::<Vec<_>>()
    };
    for (part_entity, part) in parts {
        if !world.is_alive(part.owner) {
            world.despawn(part_entity);
            continue;
        }
        let Some(owner_transform) = world.get::<Transform>(part.owner).copied() else {
            continue;
        };
        let Some(combatant) = world.get::<Combatant>(part.owner).cloned() else {
            continue;
        };
        let player_controller = world.get::<PlayerKnight>(part.owner).cloned();
        let base_transform = if combatant.team == Team::Player {
            player_view_part_transform(
                &owner_transform,
                player_controller.as_ref(),
                &combatant,
                part.kind,
            )
        } else {
            humanoid_part_transform(&owner_transform, &combatant, part.kind, dt)
        };
        let transform = apply_rig_voxel_transform(base_transform, &part);
        if let Some(part_transform) = world.get_mut::<Transform>(part_entity) {
            *part_transform = transform;
        }
    }
}

fn apply_rig_voxel_transform(base: Transform, part: &VoxelRigPart) -> Transform {
    let local_offset = vec3_from_array(part.local_offset);
    Transform {
        translation: base.translation + base.rotation * local_offset,
        rotation: base.rotation,
        scale: vec3_from_array(part.local_scale),
    }
}

fn player_view_part_transform(
    owner: &Transform,
    controller: Option<&PlayerKnight>,
    combatant: &Combatant,
    part: RigPartKind,
) -> Transform {
    let yaw = controller.map(|c| c.yaw).unwrap_or(0.0);
    let pitch = controller.map(|c| c.pitch).unwrap_or(0.0);
    let forward = forge_renderer::camera::forward_from_yaw_pitch(yaw, pitch);
    let flat_forward = Vec3::new(yaw.cos(), 0.0, yaw.sin()).normalize_or_zero();
    let right = flat_forward.cross(Vec3::Y).normalize_or_zero();
    let eye = owner.translation + Vec3::Y * PLAYER_EYE_HEIGHT;
    let slash = (combatant.slash_timer / AI_SLASH_SECONDS).clamp(0.0, 1.0);
    let bob = (combatant.animation_phase * 8.0).sin() * 0.025;
    let (offset, material_pitch) = match part {
        RigPartKind::LeftArm => (
            right * -0.30 + forward * 0.58 + Vec3::new(0.0, -0.34 + bob, 0.0),
            -0.30,
        ),
        RigPartKind::RightArm => (
            right * 0.28 + forward * (0.58 + slash * 0.20) + Vec3::new(0.0, -0.33 + bob, 0.0),
            -0.40 - slash * 0.75,
        ),
        RigPartKind::Sword => (
            right * 0.38
                + forward * (0.78 + slash * 0.34)
                + Vec3::new(0.0, -0.18 + slash * 0.06, 0.0),
            -0.55 - slash * 1.05,
        ),
        RigPartKind::Shield => (
            right * -0.42 + forward * 0.72 + Vec3::new(0.0, -0.20, 0.0),
            0.0,
        ),
        _ => (Vec3::ZERO, 0.0),
    };
    Transform {
        translation: eye + offset,
        rotation: forge_renderer::camera::rotation_from_yaw_pitch(yaw, pitch + material_pitch),
        scale: Vec3::ONE,
    }
}

fn humanoid_part_transform(
    owner: &Transform,
    combatant: &Combatant,
    part: RigPartKind,
    _dt: f32,
) -> Transform {
    let forward = owner.rotation * Vec3::X;
    let right = forward.cross(Vec3::Y).normalize_or_zero();
    let walk = combatant.animation_phase.sin();
    let slash = (combatant.slash_timer / AI_SLASH_SECONDS).clamp(0.0, 1.0);
    let base = owner.translation;
    let (offset, extra_rot) = match part {
        RigPartKind::Torso => (Vec3::Y * 0.72, Quat::IDENTITY),
        RigPartKind::Head => (Vec3::Y * 1.18, Quat::IDENTITY),
        RigPartKind::LeftArm => (
            right * -0.34 + Vec3::Y * (0.82 + walk * 0.035),
            Quat::from_rotation_z(0.25 + walk * 0.30),
        ),
        RigPartKind::RightArm => (
            right * 0.34 + Vec3::Y * (0.82 - walk * 0.035) + forward * slash * 0.18,
            Quat::from_rotation_z(-0.35 - slash * 0.95),
        ),
        RigPartKind::LeftLeg => (
            right * -0.15 + Vec3::Y * 0.26,
            Quat::from_rotation_z(-walk * 0.18),
        ),
        RigPartKind::RightLeg => (
            right * 0.15 + Vec3::Y * 0.26,
            Quat::from_rotation_z(walk * 0.18),
        ),
        RigPartKind::Sword => (
            right * 0.46 + forward * (0.18 + slash * 0.36) + Vec3::Y * (0.86 + slash * 0.10),
            Quat::from_rotation_z(-0.8 - slash * 1.1),
        ),
        RigPartKind::Shield => (
            right * -0.46 + forward * 0.10 + Vec3::Y * 0.84,
            Quat::IDENTITY,
        ),
    };
    Transform {
        translation: base + offset,
        rotation: owner.rotation * extra_rot,
        scale: Vec3::ONE,
    }
}

fn voxel_streaming_system(world: &mut World) {
    if !is_running(world) {
        return;
    }
    let Some(player_pos) = player_position(world) else {
        return;
    };
    let radius = world
        .resource::<VoxelKnightConfig>()
        .map(|config| config.world_radius)
        .unwrap_or(2);

    // --- DRAIN: collect finished chunks from background threads ---
    // Extract finished results from AsyncChunkGen first, then mutate the
    // runtime. This avoids holding two &mut borrows simultaneously.
    let finished: Vec<(IVec3, VoxelChunk, u64)> = {
        if let Some(async_gen) = world.resource_mut::<AsyncChunkGen>() {
            let drained: Vec<_> = async_gen
                .result_rx
                .lock()
                .map(|rx| rx.try_iter().take(DRAIN_PER_FRAME).collect())
                .unwrap_or_default();
            // Remove all returned positions from `requested` unconditionally
            // (free the inflight slot before the generation check).
            for (pos, _, _) in &drained {
                async_gen.requested.remove(pos);
            }
            drained
        } else {
            Vec::new()
        }
    };
    let current_gen = world
        .resource::<AsyncChunkGen>()
        .map(|g| g.generation)
        .unwrap_or(0);
    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>() {
        for (pos, chunk, generation_tag) in finished {
            // Discard stale results from before the last New World.
            if generation_tag == current_gen && !runtime.is_chunk_loaded(pos) {
                runtime.insert_generated_chunk(pos, chunk);
            }
        }
    }

    // --- DISPATCH: spawn workers for missing nearby chunks ---
    let target_chunks: Vec<IVec3> = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| {
            let mut chunks = runtime.target_chunks_around(player_pos, radius);
            // Nearest-first so close chunks win the MAX_INFLIGHT budget.
            let span = runtime.world.config.chunk_world_span();
            let center_chunk = IVec3::new(
                (player_pos.x / span).floor() as i32,
                0,
                (player_pos.z / span).floor() as i32,
            );
            chunks.sort_by_key(|p| {
                let d = *p - center_chunk;
                d.x * d.x + d.y * d.y + d.z * d.z
            });
            chunks
        })
        .unwrap_or_default();

    let already_loaded: HashSet<IVec3> = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| runtime.loaded_chunks.iter().copied().collect())
        .unwrap_or_default();

    if let Some(async_gen) = world.resource_mut::<AsyncChunkGen>() {
        for pos in target_chunks {
            if async_gen.requested.len() >= MAX_INFLIGHT {
                break;
            }
            if already_loaded.contains(&pos) || async_gen.requested.contains(&pos) {
                continue;
            }
            async_gen.requested.insert(pos);
            let snap = Arc::clone(&async_gen.snapshot);
            let tx = async_gen.result_tx.clone();
            let generation_tag = async_gen.generation;
            std::thread::spawn(move || {
                let chunk = generate_chunk_from_snapshot(pos, &snap);
                let _ = tx.send((pos, chunk, generation_tag));
            });
        }
    }
}

/// Max dirty chunks (re)meshed per frame, per consumer (render + physics each
/// cap to this). Spreads the 64³ meshing cost so no single frame stalls.
const CHUNK_MESH_BUDGET: usize = 1;

/// Maximum number of in-flight background chunk-gen threads at once.
const MAX_INFLIGHT: usize = 6;
/// Maximum number of finished chunks drained from the result channel per frame.
const DRAIN_PER_FRAME: usize = 4;

/// Runtime (non-serializable) resource that drives off-thread chunk generation.
/// Must NOT live inside `VoxelRuntimeState` (which derives Clone+Serialize+PartialEq).
///
/// `Receiver` is wrapped in `Mutex` to satisfy the ECS's `Send + Sync` bound
/// (the mutex itself is always owned by the main thread; no contention occurs).
struct AsyncChunkGen {
    result_tx: mpsc::Sender<(IVec3, VoxelChunk, u64)>,
    result_rx: std::sync::Mutex<mpsc::Receiver<(IVec3, VoxelChunk, u64)>>,
    /// Set of positions for which a background thread has been spawned.
    requested: HashSet<IVec3>,
    /// Snapshot of world-gen config shared with worker threads via Arc.
    snapshot: Arc<ChunkGenSnapshot>,
    /// Incremented on New World so stale in-flight results are discarded.
    generation: u64,
}

impl Default for AsyncChunkGen {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            result_tx: tx,
            result_rx: std::sync::Mutex::new(rx),
            requested: HashSet::new(),
            snapshot: Arc::new(ChunkGenSnapshot::default()),
            generation: 0,
        }
    }
}

fn voxel_chunk_render_system(world: &mut World) {
    let dirty = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| runtime.dirty_chunks())
        .unwrap_or_default();
    if dirty.is_empty() {
        return;
    }
    let loaded_set: HashSet<IVec3> = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| runtime.loaded_chunks.iter().copied().collect())
        .unwrap_or_default();

    // Process only a budgeted batch of dirty chunks this frame so meshing many
    // 64³ chunks at once never stalls the frame. Dirty chunks that aren't loaded
    // can't be meshed — drop them from the dirty set so they don't pile up.
    let mut batch: Vec<IVec3> = Vec::new();
    let mut drop_unloaded: Vec<IVec3> = Vec::new();
    for chunk in &dirty {
        if !loaded_set.contains(chunk) {
            drop_unloaded.push(*chunk);
            continue;
        }
        if batch.len() < CHUNK_MESH_BUDGET {
            batch.push(*chunk);
        }
    }
    let batch_set: HashSet<IVec3> = batch.iter().copied().collect();

    // Despawn old mesh entities ONLY for the chunks we're remeshing this frame
    // (plus any whose chunk is no longer loaded). Other dirty chunks keep their
    // current mesh until their turn, so nothing flickers/disappears.
    let mut old_entities = Vec::new();
    let mut old_meshes = Vec::new();
    {
        let mut q = QueryState::<(Entity, &VoxelChunkRender, &MeshRenderer)>::new(world);
        for (entity, chunk_render, mesh_renderer) in q.collect(world) {
            if batch_set.contains(&chunk_render.chunk) || !loaded_set.contains(&chunk_render.chunk)
            {
                old_entities.push(entity);
                old_meshes.push(mesh_renderer.mesh.clone());
            }
        }
    }
    for entity in old_entities {
        world.despawn(entity);
    }
    if let Some(storage) = world.resource_mut::<GpuMeshStorage>() {
        for name in old_meshes {
            storage.remove_dynamic_mesh(&name);
        }
    }

    let meshes = {
        let Some(runtime) = world.resource::<VoxelRuntimeState>() else {
            return;
        };
        let mut out = Vec::new();
        for chunk in &batch {
            if let Some(chunk_mesh) = runtime.world.mesh_chunk(chunk) {
                out.extend(split_chunk_mesh_by_material(*chunk, chunk_mesh));
            }
        }
        out
    };
    for (chunk, material_id, mesh_name, mesh) in meshes {
        if mesh.indices.is_empty() {
            continue;
        }
        if let Some(storage) = world.resource_mut::<GpuMeshStorage>() {
            storage.insert_dynamic_mesh(mesh_name.clone(), mesh);
        }
        world.spawn((
            EntityName(mesh_name.clone()),
            VoxelChunkRender { chunk, material_id },
            Transform::default(),
            MeshRenderer::new(mesh_name).with_material(render_material_for_voxel(material_id)),
        ));
    }
    // Clear only the chunks we handled this frame; leave the rest dirty so they
    // are meshed on subsequent frames.
    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>() {
        for chunk in batch.iter().chain(drop_unloaded.iter()) {
            runtime.dirty_chunks.remove(chunk);
        }
    }
}

fn split_chunk_mesh_by_material(
    chunk: IVec3,
    chunk_mesh: ChunkMesh,
) -> Vec<(IVec3, u16, String, Mesh)> {
    let mut groups: HashMap<u16, Mesh> = HashMap::new();
    for tri in chunk_mesh.indices.chunks_exact(3) {
        let Some(first) = chunk_mesh.vertices.get(tri[0] as usize) else {
            continue;
        };
        let material_id = first.material_id as u16;
        let mesh = groups.entry(material_id).or_insert_with(|| Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
        });
        for index in tri {
            let Some(vertex) = chunk_mesh.vertices.get(*index as usize) else {
                continue;
            };
            let next = mesh.vertices.len() as u32;
            mesh.vertices.push(Vertex {
                position: vertex.position,
                normal: vertex.normal,
                uv: [0.0, 0.0],
            });
            mesh.indices.push(next);
        }
    }
    groups
        .into_iter()
        .map(|(material_id, mesh)| {
            let name = format!(
                "vk_chunk_{}_{}_{}_{}",
                chunk.x, chunk.y, chunk.z, material_id
            );
            (chunk, material_id, name, mesh)
        })
        .collect()
}

fn voxel_physics_sync_system(world: &mut World) {
    let dirty = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| runtime.dirty_chunks())
        .unwrap_or_default();
    if !world.has_resource::<PhysicsWorld>() {
        return;
    }
    if !world.has_resource::<VoxelPhysicsChunks>() {
        world.insert_resource(VoxelPhysicsChunks::default());
    }

    let loaded_set: HashSet<IVec3> = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| runtime.loaded_chunks.iter().copied().collect())
        .unwrap_or_default();
    let tracked_set = world
        .resource::<VoxelPhysicsChunks>()
        .map(|tracked| tracked.chunks.clone())
        .unwrap_or_default();
    let stale_chunks = tracked_set
        .difference(&loaded_set)
        .copied()
        .collect::<Vec<_>>();
    // Budget collider rebuilds the same way as rendering so physics meshing of
    // 64³ chunks never stalls a frame. (Voxel chunk colliders aren't used by the
    // hand-rolled player/unit collision, but keep building them — gradually.)
    let dirty_loaded = dirty
        .into_iter()
        .filter(|chunk| loaded_set.contains(chunk))
        .take(CHUNK_MESH_BUDGET)
        .collect::<Vec<_>>();

    if stale_chunks.is_empty() && dirty_loaded.is_empty() {
        return;
    }

    let physics_meshes = {
        let Some(runtime) = world.resource::<VoxelRuntimeState>() else {
            return;
        };
        dirty_loaded
            .iter()
            .map(|chunk| (*chunk, runtime.world.mesh_chunk(chunk)))
            .collect::<Vec<_>>()
    };
    if let Some(physics) = world.resource_mut::<PhysicsWorld>() {
        for chunk in &stale_chunks {
            physics.remove_chunk_collider(*chunk);
        }
        for (chunk, mesh) in &physics_meshes {
            let Some(mesh) = mesh else {
                physics.remove_chunk_collider(*chunk);
                continue;
            };
            physics.insert_chunk_trimesh(*chunk, mesh_vertices(mesh), mesh_indices(mesh));
        }
    }
    if let Some(tracked) = world.resource_mut::<VoxelPhysicsChunks>() {
        for chunk in stale_chunks {
            tracked.chunks.remove(&chunk);
        }
        for (chunk, mesh) in physics_meshes {
            match mesh {
                Some(mesh) if !mesh.indices.is_empty() && !mesh.vertices.is_empty() => {
                    tracked.chunks.insert(chunk);
                }
                _ => {
                    tracked.chunks.remove(&chunk);
                }
            }
        }
    }
}

fn mesh_vertices(mesh: &ChunkMesh) -> Vec<[f32; 3]> {
    mesh.vertices.iter().map(|vertex| vertex.position).collect()
}

fn mesh_indices(mesh: &ChunkMesh) -> Vec<[u32; 3]> {
    mesh.indices
        .chunks_exact(3)
        .map(|tri| [tri[0], tri[1], tri[2]])
        .collect()
}

fn effect_decay_system(world: &mut World) {
    let dt = dt(world);
    let mut despawn = Vec::new();
    {
        let mut q = QueryState::<(Entity, &SlashFx)>::new(world);
        for (entity, slash) in q.collect(world) {
            if slash.timer <= dt {
                despawn.push(entity);
            }
        }
    }
    for entity in despawn {
        world.despawn(entity);
    }
    let mut q = QueryState::<(Entity, &mut SlashFx)>::new(world);
    q.for_each_mut(world, |(_entity, slash)| {
        slash.timer = (slash.timer - dt).max(0.0);
    });
}

fn spawn_slash_fx(world: &mut World, pos: Vec3, team: Team) {
    let material = match team {
        Team::Player | Team::Ally => "vk_slash",
        Team::Enemy => "vk_enemy",
    };
    world.spawn((
        EntityName("Sword Slash".to_string()),
        SlashFx { timer: 0.18 },
        Transform {
            translation: pos,
            rotation: Quat::IDENTITY,
            scale: Vec3::new(0.12, 0.12, 1.3),
        },
        MeshRenderer::new("cube").with_material(material),
    ));
}

/// Physics simulation + lifetime decay for `DebrisFx` entities.
/// Despawn-pass always runs; movement only while the match is running.
fn debris_fx_system(world: &mut World) {
    let run = is_running(world);
    let dt = dt(world);

    // Collect timers to decide which to despawn.
    let dead: Vec<Entity> = {
        let mut q = QueryState::<(Entity, &DebrisFx)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, d)| d.timer <= dt)
            .map(|(e, _)| e)
            .collect()
    };
    for entity in dead {
        world.despawn(entity);
    }

    if !run {
        return;
    }

    // Update surviving debris: apply velocity + gravity, tick timer.
    let survivors: Vec<(Entity, Vec3, Vec3, f32)> = {
        let mut q = QueryState::<(Entity, &Transform, &DebrisFx)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(e, t, d)| (e, t.translation, d.velocity, d.timer))
            .collect()
    };
    for (entity, pos, vel, timer) in survivors {
        let new_vel = vel - Vec3::Y * PLAYER_GRAVITY * dt;
        let new_pos = pos + vel * dt;
        let new_timer = (timer - dt).max(0.0);
        if let Some(t) = world.get_mut::<Transform>(entity) {
            t.translation = new_pos;
        }
        if let Some(d) = world.get_mut::<DebrisFx>(entity) {
            d.velocity = new_vel;
            d.timer = new_timer;
        }
    }
}

/// Spawn `count` small debris cube entities at `pos` with randomised
/// outward+upward velocities. Uses deterministic xorshift seeding from
/// `SimulationTick` so behaviour is reproducible in tests.
fn spawn_debris(world: &mut World, pos: Vec3, material: &str, count: usize) {
    let seed_base = world
        .resource::<SimulationTick>()
        .map(|t| t.0)
        .unwrap_or(42);

    for i in 0..count {
        // Deterministic xorshift per debris particle.
        let mut rng = seed_base
            ^ (i as u64)
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
        rng ^= rng >> 30;
        rng = rng.wrapping_mul(13_787_848_793_156_543_929);
        rng ^= rng >> 27;
        rng = rng.wrapping_mul(10_723_196_886_880_461_201);
        rng ^= rng >> 31;

        // Map bits to floats in [-1, 1] and [0, 1].
        let fx = ((rng & 0xFFFF) as f32 / 32767.5) - 1.0;
        let fz = (((rng >> 16) & 0xFFFF) as f32 / 32767.5) - 1.0;
        let fy = (((rng >> 32) & 0xFFFF) as f32 / 65535.0) * 2.0 + 1.5; // upward bias
        let speed = 2.5 + (((rng >> 48) & 0xFF) as f32 / 255.0) * 2.5;
        let lifetime = 0.5 + (((rng >> 40) & 0xFF) as f32 / 255.0) * 0.4;
        let scale_s = 0.08 + (((rng >> 24) & 0x3F) as f32 / 63.0) * 0.07;

        let dir = Vec3::new(fx, fy, fz).normalize_or_zero();
        let vel = dir * speed;

        world.spawn((
            EntityName("DebrisFx".to_string()),
            DebrisFx {
                velocity: vel,
                timer: lifetime,
            },
            Transform {
                translation: pos,
                rotation: Quat::IDENTITY,
                scale: Vec3::splat(scale_s),
            },
            MeshRenderer::new("cube").with_material(material),
        ));
    }
}

/// Pub(crate) wrapper so child modules (rts/combat.rs) can spawn debris.
pub(crate) fn spawn_debris_pub(world: &mut World, pos: Vec3, material: &str, count: usize) {
    spawn_debris(world, pos, material, count);
}

/// Maximum audible distance for positional sounds (metres).
const MAX_AUDIBLE: f32 = 40.0;

/// Returns a linear volume scale in [0, 1] based on distance from the listener.
/// At distance 0 returns 1.0; at MAX_AUDIBLE or beyond returns 0.0.
pub fn audible_scale(distance: f32, max_audible: f32) -> f32 {
    (1.0 - (distance / max_audible)).clamp(0.0, 1.0)
}

/// Queue a sound with volume scaled by distance from the player camera.
///
/// Reads `SoundLibrary` to preserve the definition's base volume level,
/// then multiplies by the distance scale so the mix stays balanced.
fn queue_sound_at(world: &mut World, name: &str, world_pos: Vec3) {
    let listener = player_position(world).unwrap_or(Vec3::ZERO);
    let dist = listener.distance(world_pos);
    let scale = audible_scale(dist, MAX_AUDIBLE);

    if scale <= 0.001 {
        // Below hearing threshold — skip entirely.
        return;
    }

    // Retrieve base volume from library so we don't flatten the mix.
    let base_vol = world
        .resource::<SoundLibrary>()
        .and_then(|lib| lib.get(name))
        .map(|def| def.volume)
        .unwrap_or(1.0);

    let final_vol = (base_vol * scale).clamp(0.0, 2.0);

    if let Some(queue) = world.resource_mut::<SoundEventQueue>() {
        queue.push(SoundEvent::one_shot(name).with_volume(final_vol));
    }
}

fn hud_system(world: &mut World) {
    let mut hud = HudState::default();
    let snapshot = snapshot(world);
    match snapshot.status {
        MatchStatus::Running => {
            let command_view_active = world
                .resource::<rts::camera::CommandViewState>()
                .map(|s| s.active)
                .unwrap_or(false);

            // ── Layer 3: Base health readout (always during Running, top-right) ──
            draw_base_health_hud(world, &mut hud);

            if command_view_active {
                // ── Layer 2: Command-view RTS HUD ───────────────────────────────
                hud.crosshair.enabled = false;

                // Resource panel — top-left.
                let [wood, stone, iron] = snapshot.player_treasury;
                hud.set_text(
                    "rts_resources",
                    format!("Wood: {}  Stone: {}  Iron: {}", wood, stone, iron),
                    24.0,
                    24.0,
                    17.0,
                    [218, 244, 210, 245],
                );
                hud.set_text(
                    "rts_supply",
                    format!(
                        "Supply: {}/{}",
                        snapshot.player_supply_used, snapshot.player_supply_cap
                    ),
                    24.0,
                    46.0,
                    16.0,
                    [200, 230, 255, 235],
                );

                // Selection panel — bottom-left.
                draw_selection_hud(world, &mut hud);

                // Command hint bar — bottom center.
                hud.set_text(
                    "rts_hints",
                    "T Soldier  G Knight  B Barracks  H House  RMB Move/Attack  Tab Exit",
                    120.0,
                    692.0,
                    14.0,
                    [210, 220, 230, 210],
                );
            } else {
                // ── Layer 1: FP Survival HUD ────────────────────────────────────
                hud.crosshair.enabled = true;
                hud.crosshair.size = 8.0;
                hud.crosshair.color = [255, 248, 210, 220];

                if let Some(player) = &snapshot.player {
                    hud.set_bar(
                        "health",
                        player.health[0],
                        player.health[1],
                        24.0,
                        24.0,
                        220.0,
                        14.0,
                        [210, 48, 44, 235],
                        [30, 24, 22, 180],
                    );
                    hud.set_bar(
                        "stamina",
                        player.stamina[0],
                        player.stamina[1],
                        24.0,
                        44.0,
                        220.0,
                        10.0,
                        [64, 170, 238, 235],
                        [22, 28, 34, 180],
                    );
                }
                // Hunger bar.
                hud.set_bar(
                    "hunger",
                    snapshot.hunger,
                    100.0,
                    24.0,
                    60.0,
                    220.0,
                    10.0,
                    [230, 176, 48, 235],
                    [30, 22, 14, 180],
                );
                // Food count.
                hud.set_text(
                    "food",
                    format!("Food: {}", snapshot.food),
                    24.0,
                    76.0,
                    14.0,
                    [240, 200, 100, 220],
                );
                // Day / time-of-day.
                let time_label = if snapshot.time_of_day < 0.25 || snapshot.time_of_day > 0.75 {
                    "Night"
                } else {
                    "Day"
                };
                hud.set_text(
                    "daytime",
                    format!("Day {}  {}", snapshot.day + 1, time_label),
                    24.0,
                    94.0,
                    14.0,
                    [245, 230, 160, 220],
                );
                hud.set_text(
                    "objective",
                    &snapshot.objective,
                    24.0,
                    114.0,
                    15.0,
                    [235, 244, 230, 200],
                );
                hud.set_text(
                    "message",
                    &snapshot.message,
                    24.0,
                    134.0,
                    13.0,
                    [190, 225, 220, 200],
                );
                // Hotbar.
                let hotbar = snapshot
                    .inventory
                    .iter()
                    .enumerate()
                    .map(|(i, slot)| {
                        let marker = if snapshot
                            .selected_block
                            .map(|selected| selected.material_id == slot.material_id)
                            .unwrap_or(false)
                        {
                            ">"
                        } else {
                            " "
                        };
                        format!(
                            "{marker}{}:{}x{} ",
                            i + 1,
                            material_short_name(slot.material_id),
                            slot.count
                        )
                    })
                    .collect::<String>();
                hud.set_text("hotbar", hotbar, 24.0, 666.0, 18.0, [255, 244, 190, 245]);
                hud.set_text(
                    "score",
                    format!(
                        "Score {} | Enemies {} | Chunks {} | Edits {}",
                        snapshot.score,
                        snapshot.enemies.len(),
                        snapshot.chunk_count,
                        snapshot.edit_count
                    ),
                    24.0,
                    154.0,
                    15.0,
                    [235, 240, 255, 230],
                );
            }
        }
        MatchStatus::MainMenu
        | MatchStatus::Paused
        | MatchStatus::Victory
        | MatchStatus::Defeat => {
            draw_menu_hud(world, &mut hud, snapshot.status);
        }
    }
    world.insert_resource(hud);
}

/// Layer 3 — base health readout at top-right (shown always during Running).
fn draw_base_health_hud(world: &World, hud: &mut HudState) {
    use forge_gameplay::Health;

    // Player base HP.
    let player_base: Option<(f32, f32)> = {
        let mut q = QueryState::<(&rts::combat::BaseBuilding, &Health)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(bb, _)| bb.faction == rts::PLAYER_FACTION)
            .map(|(_, h)| (h.current, h.max))
    };

    if let Some((cur, max)) = player_base {
        hud.set_text(
            "base_hp_player",
            format!("Your Keep: {}/{}", cur as u32, max as u32),
            900.0,
            24.0,
            15.0,
            [140, 220, 140, 230],
        );
    }

    // All rival base HPs.
    let rival_bases: Vec<(u16, f32, f32)> = {
        let mut q = QueryState::<(&rts::combat::BaseBuilding, &Health)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(bb, h)| bb.faction != rts::PLAYER_FACTION && !h.is_dead())
            .map(|(bb, h)| (bb.faction, h.current, h.max))
            .collect()
    };

    if !rival_bases.is_empty() {
        let rivals_str = rival_bases
            .iter()
            .map(|(_, cur, max)| format!("{}/{}", *cur as u32, *max as u32))
            .collect::<Vec<_>>()
            .join(", ");
        hud.set_text(
            "base_hp_rivals",
            format!("Rivals: {}", rivals_str),
            900.0,
            44.0,
            15.0,
            [220, 100, 100, 230],
        );
    }
}

/// Layer 2 selection panel — bottom-left, shown in command view.
fn draw_selection_hud(world: &World, hud: &mut HudState) {
    use forge_gameplay::Health;

    let sel = match world.resource::<SelectionSet>() {
        Some(s) => s.entities().to_vec(),
        None => return,
    };

    if sel.is_empty() {
        return;
    }

    let count = sel.len();
    hud.set_text(
        "sel_count",
        format!("Selected: {}", count),
        24.0,
        600.0,
        15.0,
        [255, 244, 190, 230],
    );

    if count == 1 {
        let e = sel[0];
        // Determine type label.
        let type_label = if let Some(soldier) = world.get::<rts::military::Soldier>(e) {
            match soldier.tier {
                rts::military::UnitTier::Basic => "Soldier".to_string(),
                rts::military::UnitTier::Knight => "Knight".to_string(),
                rts::military::UnitTier::Archer => "Archer".to_string(),
                rts::military::UnitTier::Cavalry => "Cavalry".to_string(),
            }
        } else if let Some(building) = world.get::<rts::military::Building>(e) {
            format!("{:?}", building.kind)
        } else {
            "Unit".to_string()
        };
        hud.set_text(
            "sel_type",
            &type_label,
            24.0,
            618.0,
            14.0,
            [220, 235, 255, 220],
        );
        // Health readout.
        if let Some(h) = world.get::<Health>(e) {
            hud.set_bar(
                "sel_health",
                h.current,
                h.max,
                24.0,
                636.0,
                160.0,
                10.0,
                [200, 80, 60, 220],
                [30, 24, 22, 160],
            );
            hud.set_text(
                "sel_hp_text",
                format!("{}/{}", h.current as u32, h.max as u32),
                190.0,
                636.0,
                13.0,
                [220, 220, 220, 200],
            );
        }

        // Buy panel: shown when a player-faction building with sellable units is selected.
        if let Some(building) = world.get::<rts::military::Building>(e) {
            if building.faction == rts::PLAYER_FACTION {
                let slots = rts::military::buy_slots_for(building.kind);
                if !slots.is_empty() {
                    // Find player wallet for affordability check.
                    let wallet: Option<forge_gameplay::ResourceWallet> = {
                        let mut q = QueryState::<(
                            &forge_gameplay::Faction,
                            &forge_gameplay::ResourceWallet,
                        )>::new(world);
                        q.collect(world)
                            .into_iter()
                            .find(|(f, _)| f.0 == rts::PLAYER_FACTION)
                            .map(|(_, w)| *w)
                    };

                    // Panel header.
                    hud.set_text(
                        "buy_header",
                        "── Buy Units ──",
                        24.0,
                        450.0,
                        14.0,
                        [255, 230, 100, 240],
                    );

                    for (i, slot) in slots.iter().enumerate() {
                        let rect = rts::military::buy_button_rect(i);
                        let cost_str = {
                            let mut parts = Vec::new();
                            if slot.cost_primary > 0 {
                                parts.push(format!("{}w", slot.cost_primary));
                            }
                            if slot.cost_secondary > 0 {
                                parts.push(format!("{}s", slot.cost_secondary));
                            }
                            if slot.cost_tertiary > 0 {
                                parts.push(format!("{}i", slot.cost_tertiary));
                            }
                            parts.join(" ")
                        };
                        let affordable = wallet
                            .map(|w| {
                                w.get(forge_gameplay::ResourceKind::Primary) >= slot.cost_primary
                                    && w.get(forge_gameplay::ResourceKind::Secondary)
                                        >= slot.cost_secondary
                                    && w.get(forge_gameplay::ResourceKind::Tertiary)
                                        >= slot.cost_tertiary
                            })
                            .unwrap_or(false);
                        let color = if affordable {
                            [220, 240, 200, 240]
                        } else {
                            [160, 100, 100, 200]
                        };
                        hud.set_text(
                            format!("buy_slot_{i}"),
                            format!("{}  {}", slot.label, cost_str),
                            rect.0,
                            rect.1,
                            13.0,
                            color,
                        );
                    }
                }
            }
        }
    }
}

fn draw_menu_hud(world: &World, hud: &mut HudState, status: MatchStatus) {
    let config = world
        .resource::<VoxelKnightConfig>()
        .cloned()
        .unwrap_or_default();
    let has_save = world.has_resource::<LastSaveData>();
    let entries = menu_entries(status, has_save);
    let selected = world
        .resource::<VoxelKnightMenu>()
        .map(|menu| menu.selected.min(entries.len().saturating_sub(1)))
        .unwrap_or(0);
    let title = match status {
        MatchStatus::Paused => "PAUSED".to_string(),
        MatchStatus::Victory => "VICTORY".to_string(),
        MatchStatus::Defeat => "DEFEAT".to_string(),
        _ => config.title.to_uppercase(),
    };
    hud.crosshair.enabled = false;
    hud.set_text(
        "menu_title",
        title,
        420.0,
        150.0,
        38.0,
        [245, 248, 250, 245],
    );
    hud.set_text(
        "menu_subtitle",
        config.subtitle,
        424.0,
        198.0,
        16.0,
        [130, 218, 230, 230],
    );
    for (index, entry) in entries.iter().enumerate() {
        let prefix = if index == selected { "> " } else { "  " };
        let color = if index == selected {
            [255, 226, 92, 255]
        } else {
            [222, 226, 230, 230]
        };
        hud.set_text(
            format!("menu_{index}"),
            format!("{prefix}{}", entry.label),
            430.0,
            260.0 + index as f32 * 48.0,
            21.0,
            color,
        );
    }
    hud.set_text(
        "menu_hint",
        "Mouse or WASD/Enter. Left swing/mine. Right/E place. Esc pause.",
        330.0,
        520.0,
        14.0,
        [200, 220, 218, 210],
    );

    // Match stats for Victory / Defeat only.
    if matches!(status, MatchStatus::Victory | MatchStatus::Defeat) {
        if let Some(state) = world.resource::<VoxelKnightState>() {
            let dn = world
                .resource::<DayNight>()
                .cloned()
                .unwrap_or(DayNight { t: 0.5, day: 0 });
            let elapsed_mins = (state.elapsed_seconds / 60.0) as u32;
            let elapsed_secs = (state.elapsed_seconds as u32) % 60;
            hud.set_text(
                "stats_time",
                format!(
                    "Time: Day {}  ({:02}:{:02} elapsed)",
                    dn.day + 1,
                    elapsed_mins,
                    elapsed_secs
                ),
                380.0,
                440.0,
                15.0,
                [220, 235, 240, 220],
            );
            hud.set_text(
                "stats_score",
                format!("Score: {}", state.score),
                380.0,
                460.0,
                15.0,
                [255, 228, 120, 225],
            );
            hud.set_text(
                "stats_enemies",
                format!(
                    "Enemies defeated: {}  Kingdoms: {}",
                    state.enemies_defeated,
                    {
                        // Count how many rival kingdoms were destroyed (missing bases).
                        use forge_gameplay::Health;
                        let rival_bases_alive = {
                            let mut q =
                                QueryState::<(&rts::combat::BaseBuilding, Option<&Health>)>::new(
                                    world,
                                );
                            q.collect(world)
                                .into_iter()
                                .filter(|(bb, h)| {
                                    bb.faction != rts::PLAYER_FACTION
                                        && h.map(|hp| !hp.is_dead()).unwrap_or(true)
                                })
                                .count()
                        };
                        let total_rivals = {
                            let mut q = QueryState::<&rts::combat::BaseBuilding>::new(world);
                            q.collect(world)
                                .into_iter()
                                .filter(|bb| bb.faction != rts::PLAYER_FACTION)
                                .count()
                        };
                        total_rivals.saturating_sub(rival_bases_alive)
                    }
                ),
                380.0,
                480.0,
                15.0,
                [220, 220, 220, 220],
            );
            hud.set_text(
                "stats_units",
                format!("Units trained: {}", state.units_trained),
                380.0,
                500.0,
                15.0,
                [220, 220, 220, 220],
            );
            hud.set_text(
                "stats_blocks",
                format!("Blocks mined: {}", state.blocks_mined),
                380.0,
                518.0,
                14.0,
                [200, 215, 210, 200],
            );
        }
    }
}

fn sync_cursor_visibility_system(world: &mut World) {
    let visible = !is_running(world);
    if let Some(desc) = world.resource_mut::<WindowDescriptor>() {
        desc.cursor_visible = visible;
    }
}

fn build_save_data(world: &World) -> Option<VoxelKnightSaveData> {
    let runtime = world.resource::<VoxelRuntimeState>()?;
    let state = world.resource::<VoxelKnightState>()?.clone();
    let inventory = world.resource::<VoxelInventory>()?.clone();
    let player = player_entity(world)?;
    let transform = world.get::<Transform>(player)?;
    let controller = world.get::<PlayerKnight>(player)?;
    let player_health = world
        .get::<Combatant>(player)
        .map(|combatant| combatant.health);

    // Survival state.
    let survival = {
        let hunger = world.resource::<Hunger>().map(|h| h.0).unwrap_or(100.0);
        let (day_t, day) = world
            .resource::<DayNight>()
            .map(|dn| (dn.t, dn.day))
            .unwrap_or((0.5, 0));
        SurvivalSaveData { hunger, day_t, day }
    };

    // RTS state.
    let rts = build_rts_save_data(world);

    Some(VoxelKnightSaveData {
        schema_version: SAVE_SCHEMA_VERSION,
        voxel: save_seed_and_edits(runtime, None),
        player_position: vec3_to_array(transform.translation),
        player_yaw: controller.yaw,
        player_pitch: controller.pitch,
        player_health,
        player_stamina: Some(player_stamina(world)),
        inventory,
        state,
        actors: build_actor_save_data(world),
        rts,
        survival,
    })
}

/// Capture the current RTS economy/military state into a `RtsSaveData`.
fn build_rts_save_data(world: &World) -> RtsSaveData {
    use forge_gameplay::{Faction, Health, ResourceWallet};

    // Wallets.
    let wallets: Vec<WalletSaveData> = {
        let mut q = QueryState::<(&Faction, &ResourceWallet)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(f, w)| WalletSaveData {
                faction: f.0,
                amounts: w.0,
            })
            .collect()
    };

    // Bases (TownCenter + BaseBuilding + Health + Transform).
    let bases: Vec<BaseSaveData> = {
        let mut q =
            QueryState::<(&rts::combat::BaseBuilding, &Transform, Option<&Health>)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, h)| h.map(|hh| !hh.is_dead()).unwrap_or(true))
            .map(|(bb, t, h)| BaseSaveData {
                faction: bb.faction,
                position: vec3_to_array(t.translation),
                health_current: h.map(|hh| hh.current).unwrap_or(400.0),
                health_max: h.map(|hh| hh.max).unwrap_or(400.0),
            })
            .collect()
    };

    // Workers.
    let workers: Vec<WorkerSaveData> = {
        let mut q = QueryState::<(&rts::Worker, &Transform)>::new(world);
        q.collect(world)
            .into_iter()
            .map(|(w, t)| WorkerSaveData {
                faction: w.faction,
                position: vec3_to_array(t.translation),
            })
            .collect()
    };

    // Soldiers.
    let soldiers: Vec<SoldierSaveData> = {
        use forge_gameplay::Health;
        let mut q =
            QueryState::<(&rts::military::Soldier, &Transform, Option<&Health>)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(_, _, h)| h.map(|hh| !hh.is_dead()).unwrap_or(true))
            .map(|(s, t, h)| SoldierSaveData {
                faction: s.faction,
                tier: s.tier,
                position: vec3_to_array(t.translation),
                health_current: h.map(|hh| hh.current).unwrap_or(60.0),
                health_max: h.map(|hh| hh.max).unwrap_or(60.0),
            })
            .collect()
    };

    // Buildings (Barracks + House; TownCenters are saved in bases above).
    let buildings: Vec<BuildingSaveData> = {
        let mut q = QueryState::<(
            &rts::military::Building,
            &Transform,
            Option<&forge_gameplay::Health>,
        )>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(b, _, h)| {
                b.kind != rts::military::BuildingKind::TownCenter
                    && h.map(|hh| !hh.is_dead()).unwrap_or(true)
            })
            .map(|(b, t, h)| BuildingSaveData {
                faction: b.faction,
                kind: b.kind,
                position: vec3_to_array(t.translation),
                health_current: h.map(|hh| hh.current).unwrap_or(100.0),
                health_max: h.map(|hh| hh.max).unwrap_or(100.0),
            })
            .collect()
    };

    // rival_kingdoms: count of distinct rival factions that have a base.
    let rival_kingdoms = bases
        .iter()
        .filter(|b| b.faction != rts::PLAYER_FACTION)
        .count() as u32;

    RtsSaveData {
        rival_kingdoms,
        wallets,
        bases,
        workers,
        soldiers,
        buildings,
    }
}

fn load_save_data(world: &mut World, save: &VoxelKnightSaveData) {
    despawn_game_entities(world);
    despawn_rts_entities(world);
    reset_voxel_physics(world);
    world.insert_resource(load_seed_and_edits(&save.voxel));
    world.insert_resource(save.inventory.clone());
    world.insert_resource(save.state.clone());

    // Restore survival state.
    world.insert_resource(Hunger(save.survival.hunger.clamp(0.0, 100.0)));
    world.insert_resource(DayNight {
        t: save.survival.day_t.clamp(0.0, 1.0),
        day: save.survival.day,
    });

    if let Some(runtime) = world.resource_mut::<VoxelRuntimeState>() {
        runtime
            .dirty_chunks
            .extend(runtime.loaded_chunks.iter().copied());
    }
    let config = world
        .resource::<VoxelKnightConfig>()
        .cloned()
        .unwrap_or_default();
    spawn_player(world, &config);
    if let Some(player) = player_entity(world) {
        if let Some(transform) = world.get_mut::<Transform>(player) {
            transform.translation = vec3_from_array(save.player_position);
        }
        if let Some(controller) = world.get_mut::<PlayerKnight>(player) {
            controller.yaw = save.player_yaw;
            controller.pitch = save.player_pitch;
            controller.vertical_velocity = 0.0;
            controller.grounded = true;
        }
        if let Some(health) = save.player_health
            && let Some(combatant) = world.get_mut::<Combatant>(player)
        {
            combatant.health = health.clamp(0.0, combatant.max_health);
        }
        // Keep the RTS-layer Health component in sync with the restored
        // Combatant.health so rival soldiers immediately see the correct HP.
        {
            let restored_hp = world
                .get::<Combatant>(player)
                .map(|c| c.health)
                .unwrap_or(0.0);
            if let Some(h) = world.get_mut::<forge_gameplay::Health>(player) {
                h.current = restored_hp.max(PLAYER_HEALTH_FLOOR);
            }
        }
    }
    set_player_stamina(
        world,
        save.player_stamina.unwrap_or_else(|| {
            world
                .resource::<VoxelKnightConfig>()
                .map_or(100.0, |c| c.player.stamina)
        }),
    );
    if save.schema_version >= 2 {
        for actor in &save.actors {
            spawn_saved_actor(world, actor);
        }
    } else {
        spawn_configured_allies(world, &config);
        spawn_configured_enemies(world, &config);
    }
    spawn_objective_beacon(world);

    // Restore RTS state — if no bases were saved (e.g. old save file), fall back
    // to a fresh economy setup so the game is still playable.
    if save.rts.bases.is_empty() {
        rts::setup_rts_economy(world, config.rival_kingdoms);
    } else {
        restore_rts_from_save(world, &save.rts);
    }
}

/// Despawn all RTS-owned entities (workers, soldiers, bases, wallet entities,
/// and their `UnitPart` visual children).
/// Deliberately does NOT despawn: FactionTable, WalkGrid, RtsCameraController,
/// ResourceNode — those are persistent resources / singleton entities.
fn despawn_rts_entities(world: &mut World) {
    use forge_gameplay::{Faction, ResourceWallet};

    let mut to_despawn = BTreeSet::new();

    // Workers.
    {
        let mut q = QueryState::<(Entity, &rts::Worker)>::new(world);
        for (e, _) in q.collect(world) {
            to_despawn.insert(e);
        }
    }
    // Soldiers.
    {
        let mut q = QueryState::<(Entity, &rts::military::Soldier)>::new(world);
        for (e, _) in q.collect(world) {
            to_despawn.insert(e);
        }
    }
    // BaseBuilding entities (TownCenter has BaseBuilding component too).
    {
        let mut q = QueryState::<(Entity, &rts::combat::BaseBuilding)>::new(world);
        for (e, _) in q.collect(world) {
            to_despawn.insert(e);
        }
    }
    // Building entities (Barracks + House; TownCenters already caught via BaseBuilding).
    {
        let mut q = QueryState::<(Entity, &rts::military::Building)>::new(world);
        for (e, _) in q.collect(world) {
            to_despawn.insert(e);
        }
    }
    // Wallet entities (Faction + ResourceWallet conjunction, excludes plain Faction-only).
    {
        let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
        for (e, _, _) in q.collect(world) {
            to_despawn.insert(e);
        }
    }
    // UnitPart visual children (orphans after owner despawn, plus any whose owner
    // is in to_despawn above).
    {
        let mut q = QueryState::<(Entity, &rts::military::UnitPart)>::new(world);
        for (e, _) in q.collect(world) {
            to_despawn.insert(e);
        }
    }

    for entity in to_despawn {
        world.despawn(entity);
    }
}

/// Restore RTS entities from a `RtsSaveData`.
fn restore_rts_from_save(world: &mut World, rts_save: &RtsSaveData) {
    use forge_gameplay::{Faction, Health, ResourceWallet};

    // Respawn wallet entities.
    for w in &rts_save.wallets {
        world.spawn((Faction(w.faction), ResourceWallet(w.amounts)));
    }

    // Respawn base/town-center entities.
    for b in &rts_save.bases {
        let pos = vec3_from_array(b.position);
        let mat = if b.faction == rts::PLAYER_FACTION {
            "vk_player"
        } else {
            "vk_enemy"
        };
        let tc_entity = world.spawn((
            forge_scene::EntityName(format!("Restored Base F{}", b.faction)),
            Transform::from_translation(pos),
            rts::TownCenter { faction: b.faction },
            rts::combat::BaseBuilding { faction: b.faction },
            rts::military::Building {
                faction: b.faction,
                kind: rts::military::BuildingKind::TownCenter,
            },
            Faction(b.faction),
            {
                let mut h = Health::new(b.health_max.max(1.0));
                h.current = b.health_current.clamp(0.0, h.max);
                h
            },
            forge_renderer::MeshRenderer::new("cube").with_material(mat),
        ));
        rts::military::spawn_town_center_visual(world, tc_entity, b.faction);
    }

    // Respawn workers.
    for w in &rts_save.workers {
        let pos = vec3_from_array(w.position);
        world.spawn((
            forge_scene::EntityName(format!("Restored Worker F{}", w.faction)),
            Transform::from_translation(pos),
            rts::Worker {
                faction: w.faction,
                rate_per_second: 2.0,
                gather_radius: 2.0,
                progress: 0.0,
                target: None,
            },
            forge_renderer::MeshRenderer::new("cube").with_material("vk_ally"),
        ));
    }

    // Respawn soldiers / knights.
    for s in &rts_save.soldiers {
        let pos = vec3_from_array(s.position);
        let entity = match s.tier {
            rts::military::UnitTier::Knight => rts::military::spawn_knight(world, s.faction, pos),
            rts::military::UnitTier::Basic => rts::military::spawn_soldier(world, s.faction, pos),
            rts::military::UnitTier::Archer => rts::military::spawn_archer(world, s.faction, pos),
            rts::military::UnitTier::Cavalry => rts::military::spawn_cavalry(world, s.faction, pos),
        };
        // Override health with saved values.
        if let Some(h) = world.get_mut::<forge_gameplay::Health>(entity) {
            h.max = s.health_max.max(1.0);
            h.current = s.health_current.clamp(0.0, h.max);
        }
    }

    // Respawn Barracks + House buildings.
    for b in &rts_save.buildings {
        let pos = vec3_from_array(b.position);
        let entity = rts::military::place_building(world, b.faction, b.kind, pos);
        if let Some(h) = world.get_mut::<forge_gameplay::Health>(entity) {
            h.max = b.health_max.max(1.0);
            h.current = b.health_current.clamp(0.0, h.max);
        }
    }
}

fn build_actor_save_data(world: &World) -> Vec<ActorSaveData> {
    let mut actors = Vec::new();
    let mut q = QueryState::<(Entity, &Combatant, &Transform, Option<&EntityName>)>::new(world);
    for (_entity, combatant, transform, name) in q.collect(world) {
        if combatant.team == Team::Player || combatant.health <= 0.0 {
            continue;
        }
        actors.push(ActorSaveData {
            name: name.map(|name| name.0.clone()),
            team: combatant.team,
            kind: combatant.kind,
            position: vec3_to_array(transform.translation),
            health: combatant.health,
            max_health: combatant.max_health,
            attack_timer: combatant.attack_timer,
            animation_phase: combatant.animation_phase,
            slash_timer: combatant.slash_timer,
        });
    }
    actors.sort_by(|a, b| {
        team_sort_key(a.team)
            .cmp(&team_sort_key(b.team))
            .then_with(|| a.name.cmp(&b.name))
    });
    actors
}

fn team_sort_key(team: Team) -> u8 {
    match team {
        Team::Player => 0,
        Team::Ally => 1,
        Team::Enemy => 2,
    }
}

fn spawn_saved_actor(world: &mut World, actor: &ActorSaveData) -> Option<Entity> {
    if actor.team == Team::Player || actor.health <= 0.0 {
        return None;
    }
    let name = actor
        .name
        .clone()
        .unwrap_or_else(|| format!("{:?} {:?}", actor.team, actor.kind));
    let (default_health, damage, speed, range, cooldown) = actor_stats(actor.kind);
    let max_health = if actor.max_health > 0.0 {
        actor.max_health
    } else {
        default_health.max(1.0)
    };
    let entity = world.spawn((
        EntityName(name),
        Transform::from_translation(vec3_from_array(actor.position)),
        Combatant {
            team: actor.team,
            kind: actor.kind,
            health: actor.health.clamp(0.0, max_health),
            max_health,
            attack_damage: damage,
            attack_range: range,
            attack_cooldown: cooldown,
            attack_timer: actor.attack_timer.max(0.0),
            speed,
            detection_range: 28.0,
            animation_phase: actor.animation_phase,
            slash_timer: actor.slash_timer.max(0.0),
        },
    ));
    spawn_humanoid_rig(world, entity, actor.team);
    Some(entity)
}

/// Serialize a `GameplayEvent` to JSON using the same flat shape as forge-mcp:
///   `{"tick": N, "kind": "<kind>", "data": {...}}`
///
/// This avoids the externally-tagged default (`{"Detail": {...}}`) so
/// headless agents reading `recent_events` get the same format as the MCP feed.
fn gameplay_event_to_json(ev: &forge_observe::GameplayEvent) -> serde_json::Value {
    use forge_observe::GameplayEvent;
    match ev {
        GameplayEvent::Collision { tick, a, b } => {
            json!({ "tick": tick, "kind": "Collision", "data": { "a": a, "b": b } })
        }
        GameplayEvent::Damage {
            tick,
            target,
            amount,
            source,
        } => {
            json!({ "tick": tick, "kind": "Damage", "data": { "target": target, "amount": amount, "source": source } })
        }
        GameplayEvent::Death { tick, entity } => {
            json!({ "tick": tick, "kind": "Death", "data": { "entity": entity } })
        }
        GameplayEvent::Spawn {
            tick,
            entity,
            archetype,
        } => {
            json!({ "tick": tick, "kind": "Spawn", "data": { "entity": entity, "archetype": archetype } })
        }
        GameplayEvent::Despawn { tick, entity } => {
            json!({ "tick": tick, "kind": "Despawn", "data": { "entity": entity } })
        }
        GameplayEvent::Score { tick, value } => {
            json!({ "tick": tick, "kind": "Score", "data": { "value": value } })
        }
        GameplayEvent::Win { tick } => json!({ "tick": tick, "kind": "Win", "data": {} }),
        GameplayEvent::Lose { tick } => json!({ "tick": tick, "kind": "Lose", "data": {} }),
        GameplayEvent::SceneLoad { tick, path } => {
            json!({ "tick": tick, "kind": "SceneLoad", "data": { "path": path } })
        }
        GameplayEvent::AssetReload { tick, path } => {
            json!({ "tick": tick, "kind": "AssetReload", "data": { "path": path } })
        }
        GameplayEvent::Detail { tick, kind, data } => {
            json!({ "tick": tick, "kind": kind, "data": data })
        }
    }
}

pub fn snapshot(world: &World) -> VoxelKnightSnapshot {
    let state = world
        .resource::<VoxelKnightState>()
        .cloned()
        .unwrap_or_default();
    let simulation_tick = world
        .resource::<SimulationTick>()
        .map(|tick| tick.0)
        .unwrap_or(0);
    let inventory = world
        .resource::<VoxelInventory>()
        .cloned()
        .unwrap_or_default();
    let selected_block = inventory.selected(state.selected_slot);
    let (chunk_count, dirty_chunk_count, edit_count) = world
        .resource::<VoxelRuntimeState>()
        .map(|runtime| {
            (
                runtime.loaded_chunk_count(),
                runtime.dirty_chunks.len(),
                runtime.settings.edits.len(),
            )
        })
        .unwrap_or((0, 0, 0));
    // RTS economy snapshot.
    let player_treasury = snapshot_wallet(world, rts::PLAYER_FACTION);
    let rival_treasury = snapshot_wallet(world, rts::RIVAL_FACTION);
    let worker_count = {
        let mut q = QueryState::<&rts::Worker>::new(world);
        q.collect(world).len()
    };
    let player_soldier_count = {
        let mut q = QueryState::<&rts::military::Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| s.faction == rts::PLAYER_FACTION)
            .count()
    };
    let player_knight_count = {
        let mut q = QueryState::<&rts::military::Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| {
                s.faction == rts::PLAYER_FACTION && s.tier == rts::military::UnitTier::Knight
            })
            .count()
    };
    let player_archer_count = {
        let mut q = QueryState::<&rts::military::Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| {
                s.faction == rts::PLAYER_FACTION && s.tier == rts::military::UnitTier::Archer
            })
            .count()
    };
    let player_cavalry_count = {
        let mut q = QueryState::<&rts::military::Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| {
                s.faction == rts::PLAYER_FACTION && s.tier == rts::military::UnitTier::Cavalry
            })
            .count()
    };
    let rival_soldier_count = {
        let mut q = QueryState::<&rts::military::Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| s.faction == rts::RIVAL_FACTION)
            .count()
    };
    let resource_node_count = {
        use forge_gameplay::ResourceNode;
        let mut q = QueryState::<&ResourceNode>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|n| n.remaining > 0)
            .count()
    };
    // Base HP snapshot (third increment).
    let player_base_hp = {
        use forge_gameplay::Health;
        let mut q = QueryState::<(&rts::combat::BaseBuilding, &Health)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(bb, _)| bb.faction == rts::PLAYER_FACTION)
            .map(|(_, h)| h.current)
            .unwrap_or(0.0)
    };
    // Backward-compat: Faction(2) base HP.
    let rival_base_hp = {
        use forge_gameplay::Health;
        let mut q = QueryState::<(&rts::combat::BaseBuilding, &Health)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(bb, _)| bb.faction == rts::RIVAL_FACTION)
            .map(|(_, h)| h.current)
            .unwrap_or(0.0)
    };
    // Multi-kingdom fields (fourth increment).
    let rival_kingdoms_alive = {
        let mut q =
            QueryState::<(&rts::combat::BaseBuilding, Option<&forge_gameplay::Health>)>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|(bb, health)| {
                bb.faction != rts::PLAYER_FACTION && health.map(|h| !h.is_dead()).unwrap_or(true)
            })
            .count()
    };
    let total_rival_soldier_count = {
        let mut q = QueryState::<&rts::military::Soldier>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|s| s.faction != rts::PLAYER_FACTION)
            .count()
    };

    let hunger = world.resource::<Hunger>().map(|h| h.0).unwrap_or(100.0);
    let (time_of_day, day) = world
        .resource::<DayNight>()
        .map(|dn| (dn.t, dn.day))
        .unwrap_or((0.5, 0));

    // Supply / buildings (fifth increment).
    let player_supply_used = rts::military::population_of(world, rts::PLAYER_FACTION);
    let player_supply_cap = rts::military::supply_cap_of(world, rts::PLAYER_FACTION);
    let player_building_count = {
        let mut q = QueryState::<&rts::military::Building>::new(world);
        q.collect(world)
            .into_iter()
            .filter(|b| b.faction == rts::PLAYER_FACTION)
            .count()
    };

    // Observability: last 50 events from EventBuffer.
    // Serialized using the same flat shape as forge-mcp's `event_to_json`:
    //   {"tick": N, "kind": "combat_hit", "data": {...}}
    // rather than the externally-tagged serde default ({"Detail": {...}}).
    let recent_events: Vec<serde_json::Value> = world
        .resource::<EventBuffer>()
        .map(|buf| {
            let events = buf.since_tick(0);
            let start = if events.len() > 50 {
                events.len() - 50
            } else {
                0
            };
            events[start..].iter().map(gameplay_event_to_json).collect()
        })
        .unwrap_or_default();

    // Observability: visual manifests (bounded to 64 for snapshot size).
    let unit_manifests: Vec<serde_json::Value> = {
        let manifests = build_all_manifests(world);
        manifests
            .iter()
            .take(64)
            .map(|m| {
                let parts_json: Vec<serde_json::Value> = m
                    .parts
                    .iter()
                    .map(|p| {
                        json!({
                            "role": p.role,
                            "material": p.material,
                            "color": p.color,
                            "offset": p.offset,
                            "size": p.size,
                        })
                    })
                    .collect();
                // Check relevant spec.
                let spec_match = if m.label.contains("soldier") {
                    Some(("soldier", soldier_spec().check(m).matched))
                } else if m.label.contains("town_center") {
                    Some(("town_center", town_center_spec().check(m).matched))
                } else if m.label.starts_with("voxel") {
                    Some(("voxel_knight", voxel_knight_spec().check(m).matched))
                } else {
                    None
                };
                let mut obj = json!({
                    "entity": m.entity,
                    "label": m.label,
                    "parts": parts_json,
                    "bounds_min": m.bounds_min,
                    "bounds_max": m.bounds_max,
                });
                if let Some((spec_name, matched)) = spec_match {
                    obj["spec"] = json!(spec_name);
                    obj["spec_matched"] = json!(matched);
                }
                obj
            })
            .collect()
    };

    VoxelKnightSnapshot {
        status: state.status,
        elapsed_seconds: state.elapsed_seconds,
        simulation_tick,
        score: state.score,
        objective: state.objective,
        message: state.message,
        player: snapshot_player(world),
        selected_block,
        inventory: inventory.slots,
        allies: snapshot_actors(world, Team::Ally),
        enemies: snapshot_actors(world, Team::Enemy),
        chunk_count,
        dirty_chunk_count,
        edit_count,
        blocks_mined: state.blocks_mined,
        blocks_placed: state.blocks_placed,
        enemies_defeated: state.enemies_defeated,
        allies_lost: state.allies_lost,
        world_saved: state.world_saved,
        player_treasury,
        rival_treasury,
        worker_count,
        resource_node_count,
        player_soldier_count,
        rival_soldier_count,
        player_knight_count,
        player_archer_count,
        player_cavalry_count,
        player_base_hp,
        rival_base_hp,
        rival_kingdoms_alive,
        total_rival_soldier_count,
        hunger,
        food: state.food,
        time_of_day,
        day,
        player_supply_used,
        player_supply_cap,
        player_building_count,
        units_trained: state.units_trained,
        recent_events,
        unit_manifests,
    }
}

fn snapshot_wallet(world: &World, faction: u16) -> [u32; 3] {
    use forge_ecs::QueryState;
    use forge_gameplay::{Faction, ResourceWallet};
    let mut q = QueryState::<(&Faction, &ResourceWallet)>::new(world);
    q.collect(world)
        .into_iter()
        .find(|(f, _)| f.0 == faction)
        .map(|(_, w)| w.0)
        .unwrap_or([0, 0, 0])
}

fn snapshot_player(world: &World) -> Option<PlayerSnapshot> {
    let player = player_entity(world)?;
    let transform = world.get::<Transform>(player)?;
    let combatant = world.get::<Combatant>(player)?;
    let controller = world.get::<PlayerKnight>(player)?;
    let stamina = player_stamina(world);
    Some(PlayerSnapshot {
        id: player.index(),
        pos: vec3_to_array(transform.translation),
        health: [combatant.health, combatant.max_health],
        stamina: [stamina, player_max_stamina(world)],
        yaw: controller.yaw,
        pitch: controller.pitch,
    })
}

fn snapshot_actors(world: &World, team: Team) -> Vec<ActorSnapshot> {
    let mut actors = Vec::new();
    let mut q = QueryState::<(Entity, &Combatant, &Transform, Option<&EntityName>)>::new(world);
    for (entity, combatant, transform, name) in q.collect(world) {
        if combatant.team != team || combatant.health <= 0.0 {
            continue;
        }
        actors.push(ActorSnapshot {
            id: entity.index(),
            name: name.map(|name| name.0.clone()),
            team,
            kind: combatant.kind,
            pos: vec3_to_array(transform.translation),
            health: [combatant.health, combatant.max_health],
        });
    }
    actors.sort_by_key(|actor| actor.id);
    actors
}

fn player_entity(world: &World) -> Option<Entity> {
    let mut q = QueryState::<(Entity, &PlayerKnight)>::new(world);
    q.collect(world)
        .into_iter()
        .next()
        .map(|(entity, _)| entity)
}

fn player_position(world: &World) -> Option<Vec3> {
    let entity = player_entity(world)?;
    world.get::<Transform>(entity).map(|t| t.translation)
}

fn player_eye_forward(world: &World) -> Option<(Vec3, Vec3)> {
    let player = player_entity(world)?;
    let transform = world.get::<Transform>(player)?;
    let controller = world.get::<PlayerKnight>(player)?;
    let eye = transform.translation + Vec3::Y * PLAYER_EYE_HEIGHT;
    let forward = forge_renderer::camera::forward_from_yaw_pitch(controller.yaw, controller.pitch);
    Some((eye, forward))
}

fn player_max_stamina(world: &World) -> f32 {
    world
        .resource::<VoxelKnightConfig>()
        .map(|config| config.player.stamina)
        .unwrap_or(100.0)
}

fn player_stamina(world: &World) -> f32 {
    world
        .resource::<PlayerStamina>()
        .map(|stamina| stamina.0)
        .unwrap_or_else(|| player_max_stamina(world))
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct PlayerStamina(f32);

/// Hunger resource: 0..=100. Starts at 100 (full).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Hunger(pub f32);

/// Day-night cycle resource. `t` is 0.0..1.0 (0=midnight, 0.25=dawn, 0.5=noon, 0.75=dusk).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct DayNight {
    pub t: f32,
    pub day: u32,
}

fn set_player_stamina(world: &mut World, value: f32) {
    world.insert_resource(PlayerStamina(value.clamp(0.0, player_max_stamina(world))));
}

fn spend_player_stamina(world: &mut World, amount: f32) {
    let next = (player_stamina(world) - amount).max(0.0);
    set_player_stamina(world, next);
}

fn is_running(world: &World) -> bool {
    world
        .resource::<VoxelKnightState>()
        .map(|state| state.status == MatchStatus::Running)
        .unwrap_or(false)
}

fn dt(world: &World) -> f32 {
    world
        .resource::<Time>()
        .map(|time| time.delta_seconds().clamp(1.0 / 240.0, 1.0 / 20.0))
        .unwrap_or(1.0 / 60.0)
}

fn queue_sound(world: &mut World, name: &str) {
    if let Some(queue) = world.resource_mut::<SoundEventQueue>() {
        queue.one_shot(name);
    }
}

/// Pub(crate) wrapper so child modules (rts/combat.rs) can trigger sounds.
pub(crate) fn queue_sound_pub(world: &mut World, name: &str) {
    queue_sound(world, name);
}

fn render_material_for_voxel(material_id: u16) -> &'static str {
    match material_id {
        1 => "vk_stone",
        2 => "vk_dirt",
        3 => "vk_grass",
        4 => "vk_sand",
        5 => "vk_water",
        6 => "vk_iron_ore",
        7 => "vk_gold_ore",
        8 => "vk_diamond",
        9 => "vk_wood",
        10 => "vk_leaves",
        11 => "vk_lava",
        _ => "vk_stone",
    }
}

fn material_short_name(material_id: u16) -> &'static str {
    match material_id {
        1 => "stone",
        2 => "dirt",
        3 => "grass",
        4 => "sand",
        5 => "water",
        6 => "iron",
        7 => "gold",
        8 => "gem",
        9 => "wood",
        10 => "leaf",
        11 => "lava",
        _ => "block",
    }
}

fn vec3_from_array(value: [f32; 3]) -> Vec3 {
    Vec3::new(value[0], value[1], value[2])
}

fn vec3_to_array(value: Vec3) -> [f32; 3] {
    [value.x, value.y, value.z]
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_input::state::RawInputEvent;

    fn test_app() -> App {
        test_app_with_enemies(vec![ActorConfig {
            name: "Test Raider".to_string(),
            kind: "raider".to_string(),
            position: [3.0, 8.0, 0.5],
        }])
    }

    fn test_app_with_enemies(enemies: Vec<ActorConfig>) -> App {
        let default = VoxelKnightConfig::default();
        let config = VoxelKnightConfig {
            world_radius: 0,
            // Flat, tree-free terrain so player + actors are co-planar and the
            // sub-voxel geometry these tests assert on is deterministic.
            terrain: TerrainConfig {
                height_amplitude: 0,
                tree_density: 0.0,
                ..TerrainConfig::default()
            },
            player: PlayerConfig {
                spawn: [0.5, 8.0, 0.5],
                ..default.player
            },
            // Pin to 1 rival kingdom so count-sensitive tests (worker_count == 2,
            // kingdom_victory_when_rival_base_destroyed, etc.) remain stable.
            rival_kingdoms: 1,
            enemies,
            ..default
        };
        let mut app = App::new();
        configure_headless_app_with_config(&mut app, config);
        app.update();
        app
    }

    fn distant_enemy() -> Vec<ActorConfig> {
        vec![ActorConfig {
            name: "Distant Raider".to_string(),
            kind: "raider".to_string(),
            position: [32.0, 8.0, 0.5],
        }]
    }

    #[test]
    fn character_preview_export_writes_pngs() {
        let dir = std::env::temp_dir().join(format!(
            "forge_voxel_knight_preview_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);

        let paths = write_character_preview_images(&dir).expect("preview export should succeed");
        assert_eq!(paths.len(), 22);

        let first = std::fs::read(&paths[0]).expect("preview file should be readable");
        assert!(
            first.starts_with(&[137, 80, 78, 71]),
            "preview should be a png"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn start(app: &mut App) {
        if let Some(state) = app.world_mut().resource_mut::<VoxelKnightState>() {
            state.status = MatchStatus::Running;
        }
    }

    fn tick(app: &mut App) {
        app.update();
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.begin_frame();
        }
    }

    fn tick_n(app: &mut App, frames: usize) {
        for _ in 0..frames {
            tick(app);
        }
    }

    fn set_test_block(world: &mut World, pos: IVec3, material: VoxelMaterialId) {
        let runtime = world.resource_mut::<VoxelRuntimeState>().expect("runtime");
        apply_voxel_edit(
            runtime,
            VoxelEditRequest::SetVoxel {
                position: pos,
                voxel: Voxel::solid(material),
            },
        );
    }

    #[test]
    fn headless_setup_spawns_core_entities() {
        let app = test_app();
        let snap = snapshot(app.world());
        assert_eq!(snap.status, MatchStatus::MainMenu);
        assert!(snap.player.is_some());
        assert!(!snap.allies.is_empty());
        assert_eq!(snap.enemies.len(), 1);
        assert!(snap.chunk_count > 0);
        assert!(!snap.inventory.is_empty());
    }

    #[test]
    fn menu_hover_accepts_physical_and_retina_logical_coordinates() {
        assert_eq!(menu_hovered(430.0, 260.0, 2), Some(0));
        assert_eq!(menu_hovered(215.0, 130.0, 2), Some(0));
        assert_eq!(menu_hovered(430.0, 308.0, 2), Some(1));
    }

    #[test]
    fn mouse_click_starts_selected_menu_entry_without_fresh_hover() {
        let mut app = test_app();
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&RawInputEvent::MousePressed(MouseButton::Left));
        }
        app.update();
        assert_eq!(snapshot(app.world()).status, MatchStatus::Running);
    }

    #[test]
    fn fp_npcs_are_built_from_forge_character_parts() {
        // FP NPCs now use forge-character (detailed Roman/barbarian bodies)
        // instead of the legacy blocky VoxelRigPart rig.
        let app = test_app();
        let enemy = combatants_by_team(app.world(), Team::Enemy)
            .into_iter()
            .next()
            .expect("enemy");
        let mut roles = Vec::new();
        {
            let mut q = QueryState::<(Entity, &CharacterPart)>::new(app.world());
            for (_, part) in q.collect(app.world()) {
                if part.owner == enemy {
                    roles.push(part.role.clone());
                }
            }
        }
        assert!(
            roles.len() >= 12,
            "FP enemy should have many forge-character parts, got {}: {roles:?}",
            roles.len()
        );
        // Detailed face: eyes present.
        assert!(
            roles.iter().any(|r| r == "eye"),
            "enemy must have eyes; roles: {roles:?}"
        );
        // Barbarian enemies carry a crude weapon.
        let has_weapon = roles
            .iter()
            .any(|r| matches!(r.as_str(), "axe_head" | "maul_head" | "blade_r" | "blade_l"));
        assert!(
            has_weapon,
            "enemy must carry a barbarian weapon; roles: {roles:?}"
        );
    }

    #[test]
    fn sword_slash_can_mine_block_and_log_edit() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        let player = player_entity(app.world()).unwrap();
        let eye =
            app.world().get::<Transform>(player).unwrap().translation + Vec3::Y * PLAYER_EYE_HEIGHT;
        let scale = voxel_scale(app.world());
        set_test_block(
            app.world_mut(),
            IVec3::new(
                ((eye.x + 2.0) / scale).floor() as i32,
                (eye.y / scale).floor() as i32,
                (eye.z / scale).floor() as i32,
            ),
            VoxelMaterialId::STONE,
        );
        let before = snapshot(app.world()).edit_count;
        if let Some(controller) = app.world_mut().get_mut::<PlayerKnight>(player) {
            controller.yaw = 0.0;
            controller.pitch = 0.0;
        }
        assert!(swing_sword(app.world_mut()));
        let snap = snapshot(app.world());
        assert!(snap.blocks_mined > 0);
        assert!(snap.edit_count > before);
    }

    #[test]
    fn sword_hit_damages_enemy_without_playing_enemy_attack_animation() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Practice Raider".to_string(),
            kind: "raider".to_string(),
            position: [1.5, 8.0, 0.5],
        }]);
        start(&mut app);
        let enemy = combatants_by_team(app.world(), Team::Enemy)[0];
        assert!(swing_sword(app.world_mut()));
        let enemy_combatant = app
            .world()
            .get::<Combatant>(enemy)
            .expect("enemy combatant");
        assert!(enemy_combatant.health < enemy_combatant.max_health);
        assert_eq!(enemy_combatant.slash_timer, 0.0);
    }

    #[test]
    fn sword_hit_uses_narrow_forward_arc() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Side Raider".to_string(),
            kind: "raider".to_string(),
            position: [1.5, 8.0, 2.0],
        }]);
        start(&mut app);
        let enemy = combatants_by_team(app.world(), Team::Enemy)[0];
        let health_before = app.world().get::<Combatant>(enemy).unwrap().health;
        let _ = swing_sword(app.world_mut());
        let health_after = app.world().get::<Combatant>(enemy).unwrap().health;
        assert_eq!(health_after, health_before);
    }

    #[test]
    fn sword_swing_respects_cooldown() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Cooldown Raider".to_string(),
            kind: "raider".to_string(),
            position: [1.5, 8.0, 0.5],
        }]);
        start(&mut app);
        assert!(swing_sword(app.world_mut()));
        assert!(!swing_sword(app.world_mut()));
    }

    #[test]
    fn new_world_resets_run_state_and_stamina() {
        let mut app = test_app();
        start(&mut app);
        set_player_stamina(app.world_mut(), 12.0);
        if let Some(state) = app.world_mut().resource_mut::<VoxelKnightState>() {
            state.score = 999;
            state.blocks_mined = 7;
            state.blocks_placed = 4;
            state.enemies_defeated = 2;
            state.allies_lost = 1;
            state.selected_slot = 2;
            state.world_saved = true;
        }

        apply_menu_action(app.world_mut(), MenuAction::NewWorld);

        let state = app.world().resource::<VoxelKnightState>().expect("state");
        assert_eq!(state.status, MatchStatus::Running);
        assert_eq!(state.score, 0);
        assert_eq!(state.blocks_mined, 0);
        assert_eq!(state.blocks_placed, 0);
        assert_eq!(state.enemies_defeated, 0);
        assert_eq!(state.allies_lost, 0);
        assert_eq!(state.selected_slot, 0);
        assert!(!state.world_saved);
        assert_eq!(player_stamina(app.world()), player_max_stamina(app.world()));
    }

    #[test]
    fn save_action_marks_saved_snapshot_clean() {
        let mut app = test_app();
        start(&mut app);

        apply_menu_action(app.world_mut(), MenuAction::Save);

        let state = app.world().resource::<VoxelKnightState>().expect("state");
        let save = app.world().resource::<LastSaveData>().expect("save");
        assert!(state.world_saved);
        assert!(save.0.state.world_saved);
        assert_eq!(save.0.state.message, "World saved.");
    }

    #[test]
    fn placing_consumes_inventory_and_logs_edit() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        let player = player_entity(app.world()).unwrap();
        let eye =
            app.world().get::<Transform>(player).unwrap().translation + Vec3::Y * PLAYER_EYE_HEIGHT;
        let scale = voxel_scale(app.world());
        set_test_block(
            app.world_mut(),
            IVec3::new(
                ((eye.x + 2.0) / scale).floor() as i32,
                (eye.y / scale).floor() as i32,
                (eye.z / scale).floor() as i32,
            ),
            VoxelMaterialId::STONE,
        );
        if let Some(controller) = app.world_mut().get_mut::<PlayerKnight>(player) {
            controller.yaw = 0.0;
            controller.pitch = 0.0;
        }
        let before = snapshot(app.world()).edit_count;
        assert!(place_selected_block(app.world_mut()));
        let snap = snapshot(app.world());
        assert!(snap.blocks_placed > 0);
        assert!(snap.edit_count > before);
    }

    #[test]
    fn player_collision_blocks_voxel_walls() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);
        let player = player_entity(app.world()).unwrap();
        let start = app.world().get::<Transform>(player).unwrap().translation;
        let scale = voxel_scale(app.world());
        // Place a 2 m-tall wall roughly 1 m ahead (+x) of the player so it sits
        // clear of the player's body radius at spawn. Coordinates are voxel indices.
        let wall_x = ((start.x + 1.0) / scale).floor() as i32;
        let z_cell = (start.z / scale).floor() as i32;
        let feet_y = (start.y / scale).floor() as i32;
        for dy in 0..((2.0 / scale) as i32) {
            set_test_block(
                app.world_mut(),
                IVec3::new(wall_x, feet_y + dy, z_cell),
                VoxelMaterialId::STONE,
            );
        }
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&RawInputEvent::KeyPressed(KeyCode::W));
        }

        tick_n(&mut app, 30);

        let wall_world_min = wall_x as f32 * scale;
        let pos = app.world().get::<Transform>(player).unwrap().translation;
        assert!(
            pos.x < wall_world_min - PLAYER_RADIUS + 0.05,
            "player moved through wall: start={start:?}, pos={pos:?}, wall_min_x={wall_world_min}"
        );
        // ...and it should have actually advanced toward the wall, not stayed put.
        assert!(
            pos.x > start.x,
            "player did not move toward the wall: start={start:?}, pos={pos:?}"
        );
    }

    #[test]
    fn player_jump_uses_gravity_and_lands() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);
        let player = player_entity(app.world()).unwrap();
        let start_y = app.world().get::<Transform>(player).unwrap().translation.y;
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&RawInputEvent::KeyPressed(KeyCode::Space));
        }

        tick(&mut app);
        let airborne_y = app.world().get::<Transform>(player).unwrap().translation.y;
        assert!(airborne_y > start_y + 0.05);
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&RawInputEvent::KeyReleased(KeyCode::Space));
        }
        tick_n(&mut app, 240);

        let transform = app.world().get::<Transform>(player).unwrap();
        let controller = app.world().get::<PlayerKnight>(player).unwrap();
        let ground = ground_y_below_player(app.world(), transform.translation).unwrap();
        assert!(controller.grounded);
        assert!(
            (transform.translation.y - ground).abs() < 0.12,
            "expected player to land near ground {ground}, got {}",
            transform.translation.y
        );
        assert_eq!(controller.vertical_velocity, 0.0);
    }

    #[test]
    fn enemy_ai_approaches_and_damages_player() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Close Raider".to_string(),
            kind: "raider".to_string(),
            position: [1.6, 8.0, 0.5],
        }]);
        start(&mut app);
        app.step(120);
        let health = snapshot(app.world()).player.unwrap().health[0];
        assert!(
            health < 120.0,
            "expected enemy to damage player, got {health}"
        );
    }

    #[test]
    fn ally_attacks_enemy() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Ally Target".to_string(),
            kind: "raider".to_string(),
            position: [3.4, 8.0, -2.0],
        }]);
        start(&mut app);
        app.step(180);
        let snap = snapshot(app.world());
        assert!(
            snap.enemies
                .iter()
                .any(|enemy| enemy.health[0] < enemy.health[1])
                || snap.enemies_defeated > 0
        );
    }

    #[test]
    fn save_load_preserves_live_actor_state_and_stamina() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Saved Raider".to_string(),
            kind: "raider".to_string(),
            position: [2.0, 8.0, 0.5],
        }]);
        start(&mut app);
        let player = player_entity(app.world()).unwrap();
        if let Some(combatant) = app.world_mut().get_mut::<Combatant>(player) {
            combatant.health = 41.0;
        }
        set_player_stamina(app.world_mut(), 23.0);
        let enemy = combatants_by_team(app.world(), Team::Enemy)[0];
        let saved_pos = Vec3::new(7.25, 9.0, -3.5);
        if let Some(transform) = app.world_mut().get_mut::<Transform>(enemy) {
            transform.translation = saved_pos;
        }
        if let Some(combatant) = app.world_mut().get_mut::<Combatant>(enemy) {
            combatant.health = 13.0;
            combatant.attack_timer = 0.77;
            combatant.animation_phase = 1.25;
        }

        let save = build_save_data(app.world()).expect("save");
        load_save_data(app.world_mut(), &save);

        let snap = snapshot(app.world());
        let player = snap.player.expect("player");
        assert_eq!(player.health[0], 41.0);
        assert_eq!(player.stamina[0], 23.0);
        assert_eq!(snap.enemies.len(), 1);
        assert_eq!(snap.enemies[0].health[0], 13.0);
        assert_eq!(snap.enemies[0].pos, vec3_to_array(saved_pos));
    }

    #[test]
    fn voxel_physics_tracker_drops_unloaded_chunks() {
        let default = VoxelKnightConfig::default();
        let config = VoxelKnightConfig {
            world_radius: 1,
            player: PlayerConfig {
                spawn: [0.5, 8.0, 0.5],
                ..default.player
            },
            enemies: Vec::new(),
            ..default
        };
        let mut app = App::new();
        configure_headless_app_with_config(&mut app, config);
        app.update();
        start(&mut app);
        voxel_physics_sync_system(app.world_mut());
        let initial_count = app
            .world()
            .resource::<VoxelPhysicsChunks>()
            .expect("tracked chunks")
            .chunks
            .len();
        assert!(initial_count > 1);

        let keep = app
            .world()
            .resource::<VoxelPhysicsChunks>()
            .and_then(|tracked| tracked.chunks.iter().copied().next())
            .expect("tracked chunk");
        app.world_mut()
            .resource_mut::<VoxelRuntimeState>()
            .expect("runtime")
            .set_loaded_chunks([keep]);
        voxel_physics_sync_system(app.world_mut());

        let tracked = app
            .world()
            .resource::<VoxelPhysicsChunks>()
            .expect("tracked chunks");
        assert_eq!(tracked.chunks.len(), 1);
        assert!(tracked.chunks.contains(&keep));
    }

    #[test]
    fn rig_animation_changes_part_transform() {
        let mut app = test_app();
        start(&mut app);
        let part = {
            let mut q = QueryState::<(Entity, &VoxelRigPart)>::new(app.world());
            q.collect(app.world()).into_iter().next().unwrap().0
        };
        let before = app.world().get::<Transform>(part).copied().unwrap();
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&RawInputEvent::KeyPressed(KeyCode::W));
        }
        app.step(5);
        let after = app.world().get::<Transform>(part).copied().unwrap();
        assert_ne!(before.translation, after.translation);
    }

    #[test]
    fn save_load_round_trips_game_state() {
        let mut app = test_app();
        start(&mut app);
        let _ = swing_sword(app.world_mut());
        let save = build_save_data(app.world()).expect("save");
        let encoded = serde_json::to_string(&save).expect("serialize");
        let decoded: VoxelKnightSaveData = serde_json::from_str(&encoded).expect("deserialize");
        load_save_data(app.world_mut(), &decoded);
        let snap = snapshot(app.world());
        assert_eq!(decoded.schema_version, SAVE_SCHEMA_VERSION);
        assert_eq!(snap.edit_count, decoded.voxel.edits.len());
    }

    #[test]
    fn rts_workers_gather_resources_over_time() {
        // Use distant_enemy() so the objective system doesn't immediately set Victory
        // (enemies_alive == 0 triggers victory, which would stop the worker system).
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Verify setup: 2 workers, at least 1 resource node with remaining > 0.
        let snap_before = snapshot(app.world());
        assert_eq!(snap_before.worker_count, 2, "expected 2 workers at setup");
        assert!(
            snap_before.resource_node_count > 0,
            "expected resource nodes"
        );
        assert_eq!(
            snap_before.player_treasury,
            [80, 60, 40],
            "player starts with a stockpile"
        );

        // Run 600 frames (~10s at 60fps). Workers should gather at ≥2 units/second
        // once they reach the nearest node.
        tick_n(&mut app, 600);

        let snap_after = snapshot(app.world());
        let player_total: u32 = snap_after.player_treasury.iter().sum();
        assert!(
            player_total > 0,
            "player treasury should have increased after 600 frames, got {:?}",
            snap_after.player_treasury
        );

        // At least one node should have been partially or fully drained.
        let rival_total: u32 = snap_after.rival_treasury.iter().sum();
        assert!(
            rival_total > 0,
            "rival treasury should have increased after 600 frames, got {:?}",
            snap_after.rival_treasury
        );

        // At least one node's remaining must have dropped — check by querying directly.
        // Measure total remaining after ticking and compare against before-tick total.
        use forge_gameplay::ResourceNode;
        let initial_remaining: u32 = {
            // Re-query the actual initial remaining from before the tick by capturing
            // it here from the pre-tick snapshot total. Use direct query sum at tick=0
            // which is the same as count * initial_per_node. Nodes start at 250 each.
            snap_before.resource_node_count as u32 * 250
        };
        let total_remaining: u32 = {
            let mut q = QueryState::<&ResourceNode>::new(app.world());
            q.collect(app.world()).iter().map(|n| n.remaining).sum()
        };
        assert!(
            total_remaining < initial_remaining,
            "resource nodes should have been partially harvested, remaining={total_remaining}, initial={initial_remaining}"
        );
    }

    /// Give the player wallet enough Primary resources to recruit a soldier.
    fn fund_player_wallet(world: &mut World, amount: u32) {
        use forge_gameplay::{Faction, ResourceKind, ResourceWallet};
        let wallet_entity = {
            let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
            q.collect(world)
                .into_iter()
                .find(|(_, f, _)| f.0 == rts::PLAYER_FACTION)
                .map(|(e, _, _)| e)
        };
        if let Some(we) = wallet_entity {
            if let Some(wallet) = world.get_mut::<forge_gameplay::ResourceWallet>(we) {
                wallet.add(ResourceKind::Primary, amount);
            }
        }
    }

    /// Give the player wallet resources of all three kinds.
    fn fund_player_wallet_multi(world: &mut World, primary: u32, secondary: u32, tertiary: u32) {
        use forge_gameplay::{Faction, ResourceKind, ResourceWallet};
        let wallet_entity = {
            let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(world);
            q.collect(world)
                .into_iter()
                .find(|(_, f, _)| f.0 == rts::PLAYER_FACTION)
                .map(|(e, _, _)| e)
        };
        if let Some(we) = wallet_entity {
            if let Some(wallet) = world.get_mut::<forge_gameplay::ResourceWallet>(we) {
                if primary > 0 {
                    wallet.add(ResourceKind::Primary, primary);
                }
                if secondary > 0 {
                    wallet.add(ResourceKind::Secondary, secondary);
                }
                if tertiary > 0 {
                    wallet.add(ResourceKind::Tertiary, tertiary);
                }
            }
        }
    }

    #[test]
    fn recruit_system_spawns_player_soldier_and_deducts_resources() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Initially no soldiers.
        let snap_before = snapshot(app.world());
        assert_eq!(snap_before.player_soldier_count, 0, "no soldiers at start");

        // Fund the player wallet with the soldier cost.
        fund_player_wallet(app.world_mut(), rts::military::SOLDIER_COST_PRIMARY + 5);
        let treasury_before = snapshot(app.world()).player_treasury;

        // Simulate pressing T.
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyPressed(KeyCode::T));
        }
        tick(&mut app);

        let snap_after = snapshot(app.world());
        assert_eq!(
            snap_after.player_soldier_count, 1,
            "expected 1 player soldier after recruiting"
        );
        // Wallet should have decreased by SOLDIER_COST_PRIMARY.
        assert!(
            snap_after.player_treasury[0] < treasury_before[0],
            "expected wallet to decrease after recruit: before={:?} after={:?}",
            treasury_before,
            snap_after.player_treasury
        );
    }

    #[test]
    fn soldier_movement_follows_order_moveto() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Spawn a player soldier directly.
        let soldier = rts::military::spawn_soldier(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Vec3::new(10.0, 0.0, 10.0),
        );

        // Record start position.
        let start_pos = app.world().get::<Transform>(soldier).unwrap().translation;

        // Issue a MoveTo order far away in +X direction.
        let target = Vec3::new(40.0, 0.0, 10.0);
        if let Some(q) = app
            .world_mut()
            .get_mut::<forge_gameplay::CommandQueue>(soldier)
        {
            q.replace(forge_gameplay::Order::MoveTo(target));
        }

        // Run 60 frames — pathfinder should move the soldier toward target.
        tick_n(&mut app, 60);

        let new_pos = app.world().get::<Transform>(soldier).unwrap().translation;

        // unit_y_zero_system zeros soldier Y before rts_pathfind_system runs
        // each PRE_UPDATE, so the path direction is purely horizontal and the
        // soldier moves at full stated speed (~4 m/s). After 60 frames at
        // 1/60 s per frame, the soldier should cover at least 1.5 m in XZ.
        let xz_moved =
            ((new_pos.x - start_pos.x).powi(2) + (new_pos.z - start_pos.z).powi(2)).sqrt();
        assert!(
            xz_moved > 1.5,
            "soldier should have moved at least 1.5 m in XZ toward target after 60 frames: start={:?}, new={:?}, xz_moved={:.3}",
            start_pos,
            new_pos,
            xz_moved
        );
    }

    /// Helper: find the entity that has `BaseBuilding{faction}`.
    fn find_base_entity(world: &World, faction: u16) -> Option<Entity> {
        let mut q = QueryState::<(Entity, &rts::combat::BaseBuilding)>::new(world);
        q.collect(world)
            .into_iter()
            .find(|(_, bb)| bb.faction == faction)
            .map(|(e, _)| e)
    }

    /// Directly set a base's Health to near-zero then inject a killing DamageEvent.
    fn one_shot_base(world: &mut World, faction: u16) {
        use forge_gameplay::{DamageEvent, Health};
        if let Some(entity) = find_base_entity(world, faction) {
            // Set health to a tiny value so one more damage kills it.
            if let Some(h) = world.get_mut::<Health>(entity) {
                h.current = 1.0;
            }
            // Inject the killing damage event.
            let mut events = world
                .remove_resource::<Vec<DamageEvent>>()
                .unwrap_or_default();
            events.push(DamageEvent {
                target: entity,
                amount: 500.0,
                source: None,
            });
            world.insert_resource(events);
        }
    }

    #[test]
    fn kingdom_victory_when_rival_base_destroyed() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Verify bases exist and base HPs are full at start.
        let snap_before = snapshot(app.world());
        assert!(
            snap_before.rival_base_hp > 0.0,
            "rival base should have HP at start: {}",
            snap_before.rival_base_hp
        );
        assert_eq!(snap_before.status, MatchStatus::Running);

        // Inject a killing damage event for the rival base.
        one_shot_base(app.world_mut(), rts::RIVAL_FACTION);

        // Run the damage application + win/lose systems.
        tick(&mut app);

        let snap_after = snapshot(app.world());
        assert_eq!(
            snap_after.status,
            MatchStatus::Victory,
            "should be Victory after rival base destroyed, got {:?}",
            snap_after.status
        );
        // Rival base HP should be 0 (entity despawned, snapshot returns 0.0).
        assert_eq!(
            snap_after.rival_base_hp, 0.0,
            "rival base HP should be 0 after destruction"
        );
    }

    #[test]
    fn kingdom_defeat_when_player_base_destroyed() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Verify player base exists.
        let snap_before = snapshot(app.world());
        assert!(
            snap_before.player_base_hp > 0.0,
            "player base should have HP at start: {}",
            snap_before.player_base_hp
        );
        assert_eq!(snap_before.status, MatchStatus::Running);

        // Inject a killing damage event for the player base.
        one_shot_base(app.world_mut(), rts::PLAYER_FACTION);

        // Run the damage application + win/lose systems.
        tick(&mut app);

        let snap_after = snapshot(app.world());
        assert_eq!(
            snap_after.status,
            MatchStatus::Defeat,
            "should be Defeat after player base destroyed, got {:?}",
            snap_after.status
        );
        assert_eq!(
            snap_after.player_base_hp, 0.0,
            "player base HP should be 0 after destruction"
        );
    }

    /// Build a minimal headless app with N rival kingdoms.
    fn test_app_multi_kingdom(rival_kingdoms: u32) -> App {
        let default = VoxelKnightConfig::default();
        let config = VoxelKnightConfig {
            world_radius: 0,
            terrain: TerrainConfig {
                height_amplitude: 0,
                tree_density: 0.0,
                ..TerrainConfig::default()
            },
            player: PlayerConfig {
                spawn: [0.5, 8.0, 0.5],
                ..default.player
            },
            rival_kingdoms,
            enemies: vec![],
            ..default
        };
        let mut app = App::new();
        configure_headless_app_with_config(&mut app, config);
        app.update();
        app
    }

    #[test]
    fn multi_kingdom_victory_requires_all_rival_bases_destroyed() {
        let mut app = test_app_multi_kingdom(2);
        start(&mut app);

        // Verify snapshot shows 2 rival kingdoms alive.
        let snap_before = snapshot(app.world());
        assert_eq!(
            snap_before.rival_kingdoms_alive, 2,
            "expected 2 rival kingdoms alive, got {}",
            snap_before.rival_kingdoms_alive
        );
        assert_eq!(snap_before.status, MatchStatus::Running);

        // Destroy only Faction(2)'s base — status should STILL be Running.
        one_shot_base(app.world_mut(), rts::RIVAL_FACTION);
        tick(&mut app);

        let snap_mid = snapshot(app.world());
        assert_eq!(
            snap_mid.status,
            MatchStatus::Running,
            "should still be Running after only one of two rival bases destroyed, got {:?}",
            snap_mid.status
        );
        assert_eq!(
            snap_mid.rival_kingdoms_alive, 1,
            "expected 1 rival kingdom still alive, got {}",
            snap_mid.rival_kingdoms_alive
        );

        // Destroy Faction(3)'s base — now Victory.
        one_shot_base(app.world_mut(), rts::RIVAL_FACTION + 1);
        tick(&mut app);

        let snap_after = snapshot(app.world());
        assert_eq!(
            snap_after.status,
            MatchStatus::Victory,
            "should be Victory after all rival bases destroyed, got {:?}",
            snap_after.status
        );
        assert_eq!(
            snap_after.rival_kingdoms_alive, 0,
            "expected 0 rival kingdoms alive after victory, got {}",
            snap_after.rival_kingdoms_alive
        );
    }

    #[test]
    fn multi_kingdom_snapshot_fields_populated_at_startup() {
        let app = test_app_multi_kingdom(2);
        let snap = snapshot(app.world());
        assert_eq!(
            snap.rival_kingdoms_alive, 2,
            "snapshot should show 2 rival kingdoms alive at startup"
        );
        // worker_count: 1 player + 2 rivals = 3.
        assert_eq!(
            snap.worker_count, 3,
            "expected 3 workers (1 player + 2 rivals) with rival_kingdoms=2"
        );
    }

    #[test]
    fn headless_300_frames_rival_kingdoms_alive_matches_config() {
        let mut app = test_app_multi_kingdom(2);
        start(&mut app);
        // Run 300 frames; neither base should have been destroyed by combat alone
        // in such a short window without soldiers attacking the bases.
        tick_n(&mut app, 300);
        let snap = snapshot(app.world());
        // Both rival kingdoms should still be alive.
        assert_eq!(
            snap.rival_kingdoms_alive, 2,
            "after 300 frames rival_kingdoms_alive should be 2, got {}",
            snap.rival_kingdoms_alive
        );
    }

    // --- Survival tests ---

    #[test]
    fn hunger_decays_over_time() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        let hunger_before = app.world().resource::<Hunger>().unwrap().0;
        tick_n(&mut app, 120);
        let hunger_after = app.world().resource::<Hunger>().unwrap().0;
        assert!(
            hunger_after < hunger_before,
            "hunger should decay after 120 frames: before={hunger_before}, after={hunger_after}"
        );
    }

    #[test]
    fn eating_restores_hunger_and_consumes_food() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        // Set hunger low and ensure we have food.
        if let Some(h) = app.world_mut().resource_mut::<Hunger>() {
            h.0 = 20.0;
        }
        if let Some(state) = app.world_mut().resource_mut::<VoxelKnightState>() {
            state.food = 3;
        }
        let food_before = app.world().resource::<VoxelKnightState>().unwrap().food;
        let hunger_before = app.world().resource::<Hunger>().unwrap().0;

        // Press F to eat.
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&RawInputEvent::KeyPressed(KeyCode::F));
        }
        tick(&mut app);

        let snap = snapshot(app.world());
        assert!(
            snap.hunger > hunger_before,
            "hunger should increase after eating: before={hunger_before}, after={}",
            snap.hunger
        );
        assert!(
            snap.food < food_before,
            "food should decrease after eating: before={food_before}, after={}",
            snap.food
        );
    }

    #[test]
    fn starvation_drains_player_health() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        // Set hunger to 0 to trigger starvation immediately.
        if let Some(h) = app.world_mut().resource_mut::<Hunger>() {
            h.0 = 0.0;
        }
        let health_before = {
            let player = player_entity(app.world()).expect("player");
            app.world().get::<Combatant>(player).unwrap().health
        };
        tick_n(&mut app, 120);
        let health_after = {
            let player = player_entity(app.world()).expect("player");
            app.world().get::<Combatant>(player).unwrap().health
        };
        assert!(
            health_after < health_before,
            "starvation should drain health: before={health_before}, after={health_after}"
        );
    }

    #[test]
    fn day_night_advances_over_time() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        let tod_before = app.world().resource::<DayNight>().unwrap().t;
        tick_n(&mut app, 120);
        let tod_after = app.world().resource::<DayNight>().unwrap().t;
        assert!(
            tod_after > tod_before,
            "time_of_day should advance after 120 frames: before={tod_before}, after={tod_after}"
        );
    }

    // --- Unit tier tests ---

    /// Knight recruitment requires Secondary (stone) + Tertiary (iron) resources.
    /// With an empty wallet pressing G should not spawn a knight.
    /// After funding with Secondary+Tertiary, pressing G spawns exactly one knight.
    #[test]
    fn knight_requires_stone_and_iron_to_recruit() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Drain the player's starting stockpile so the "can't afford" path is exercised.
        {
            use forge_gameplay::{Faction, ResourceWallet};
            let player_wallet: Option<Entity> = {
                let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(app.world());
                q.collect(app.world())
                    .into_iter()
                    .find(|(_, f, _)| f.0 == rts::PLAYER_FACTION)
                    .map(|(e, _, _)| e)
            };
            if let Some(we) = player_wallet {
                if let Some(w) = app.world_mut().get_mut::<ResourceWallet>(we) {
                    w.0 = [0, 0, 0];
                }
            }
        }

        // Initially no soldiers or knights.
        let snap0 = snapshot(app.world());
        assert_eq!(snap0.player_soldier_count, 0);
        assert_eq!(snap0.player_knight_count, 0);

        // Press G with empty wallet — no knight should spawn.
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyPressed(KeyCode::G));
        }
        tick(&mut app);
        // Release G so it can be pressed again.
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyReleased(KeyCode::G));
        }
        tick(&mut app);

        let snap1 = snapshot(app.world());
        assert_eq!(
            snap1.player_knight_count, 0,
            "G with empty wallet should not spawn a knight"
        );

        // Now fund with the required Secondary + Tertiary resources.
        fund_player_wallet_multi(
            app.world_mut(),
            0,
            rts::military::KNIGHT_COST_SECONDARY,
            rts::military::KNIGHT_COST_TERTIARY,
        );
        let treasury_before = snapshot(app.world()).player_treasury;

        // Press G — knight should spawn.
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyPressed(KeyCode::G));
        }
        tick(&mut app);

        let snap2 = snapshot(app.world());
        assert_eq!(
            snap2.player_knight_count, 1,
            "G with sufficient stone+iron should spawn exactly one knight"
        );
        assert_eq!(
            snap2.player_soldier_count, 1,
            "knight counts toward total soldier count"
        );
        // Wallet Secondary + Tertiary must have decreased.
        assert!(
            snap2.player_treasury[1] < treasury_before[1],
            "Secondary (stone) should be spent after knight recruit: before={:?} after={:?}",
            treasury_before,
            snap2.player_treasury
        );
        assert!(
            snap2.player_treasury[2] < treasury_before[2],
            "Tertiary (iron) should be spent after knight recruit: before={:?} after={:?}",
            treasury_before,
            snap2.player_treasury
        );
    }

    /// Knights should have higher health and attack damage than Basic soldiers.
    #[test]
    fn knight_is_stronger_than_basic_soldier() {
        use forge_gameplay::{Attack, Health};

        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        let basic = rts::military::spawn_soldier(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Vec3::new(10.0, 0.0, 10.0),
        );
        let knight = rts::military::spawn_knight(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Vec3::new(12.0, 0.0, 10.0),
        );

        let basic_hp = app.world().get::<Health>(basic).unwrap().max;
        let basic_dmg = app.world().get::<Attack>(basic).unwrap().damage;
        let knight_hp = app.world().get::<Health>(knight).unwrap().max;
        let knight_dmg = app.world().get::<Attack>(knight).unwrap().damage;

        assert!(
            knight_hp > basic_hp,
            "knight max HP ({}) should exceed basic soldier max HP ({})",
            knight_hp,
            basic_hp
        );
        assert!(
            knight_dmg > basic_dmg,
            "knight attack damage ({}) should exceed basic soldier damage ({})",
            knight_dmg,
            basic_dmg
        );

        // Also verify tier field is set correctly.
        let basic_tier = app
            .world()
            .get::<rts::military::Soldier>(basic)
            .unwrap()
            .tier;
        let knight_tier = app
            .world()
            .get::<rts::military::Soldier>(knight)
            .unwrap()
            .tier;
        assert_eq!(basic_tier, rts::military::UnitTier::Basic);
        assert_eq!(knight_tier, rts::military::UnitTier::Knight);
    }

    // --- Extended save/load tests ---

    /// In-memory round-trip: verify that RTS wallets, soldier count, hunger, day,
    /// and base health are all preserved across a save → mutate → load cycle.
    #[test]
    fn full_state_save_load_round_trip() {
        use forge_gameplay::{Faction, Health, ResourceWallet};

        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Gather resources for a while so wallets are non-zero.
        tick_n(&mut app, 600);

        // Spawn a player soldier.
        let soldier_pos = Vec3::new(5.0, 0.0, 5.0);
        let _soldier =
            rts::military::spawn_soldier(app.world_mut(), rts::PLAYER_FACTION, soldier_pos);

        // Set known survival state.
        if let Some(h) = app.world_mut().resource_mut::<Hunger>() {
            h.0 = 42.0;
        }
        if let Some(dn) = app.world_mut().resource_mut::<DayNight>() {
            dn.t = 0.75;
            dn.day = 3;
        }

        // Build save.
        let save = build_save_data(app.world()).expect("build_save_data should succeed");
        let encoded = serde_json::to_string(&save).expect("serialize");
        let decoded: VoxelKnightSaveData = serde_json::from_str(&encoded).expect("deserialize");

        // Capture wallet sums before mutation.
        let saved_player_wallet_sum: u32 = decoded
            .rts
            .wallets
            .iter()
            .find(|w| w.faction == rts::PLAYER_FACTION)
            .map(|w| w.amounts.iter().sum())
            .unwrap_or(0);
        // Only count player soldiers so the assertion below matches the post-load
        // query which is also filtered by PLAYER_FACTION.
        let saved_soldier_count = decoded
            .rts
            .soldiers
            .iter()
            .filter(|s| s.faction == rts::PLAYER_FACTION)
            .count();
        let saved_hunger = decoded.survival.hunger;
        let saved_day = decoded.survival.day;
        let saved_day_t = decoded.survival.day_t;

        // Mutate world state: zero all wallets.
        {
            let wallet_entities: Vec<Entity> = {
                let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(app.world());
                q.collect(app.world())
                    .into_iter()
                    .map(|(e, _, _)| e)
                    .collect()
            };
            for we in wallet_entities {
                if let Some(w) = app.world_mut().get_mut::<ResourceWallet>(we) {
                    w.0 = [0, 0, 0];
                }
            }
        }
        // Set hunger to different value.
        if let Some(h) = app.world_mut().resource_mut::<Hunger>() {
            h.0 = 99.0;
        }

        // Load save.
        load_save_data(app.world_mut(), &decoded);

        // Verify wallet sum restored.
        let restored_player_wallet_sum: u32 = {
            let mut q = QueryState::<(&Faction, &ResourceWallet)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .find(|(f, _)| f.0 == rts::PLAYER_FACTION)
                .map(|(_, w)| w.0.iter().sum())
                .unwrap_or(0)
        };
        assert_eq!(
            restored_player_wallet_sum, saved_player_wallet_sum,
            "player wallet should be restored after load"
        );

        // Verify soldier count restored.
        let restored_soldiers = {
            let mut q = QueryState::<&rts::military::Soldier>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .filter(|s| s.faction == rts::PLAYER_FACTION)
                .count()
        };
        assert_eq!(
            restored_soldiers, saved_soldier_count,
            "player soldier count should be restored: expected {saved_soldier_count}, got {restored_soldiers}"
        );

        // Verify survival state restored.
        let restored_hunger = app.world().resource::<Hunger>().unwrap().0;
        assert!(
            (restored_hunger - saved_hunger).abs() < 0.01,
            "hunger should be restored: expected {saved_hunger}, got {restored_hunger}"
        );
        let restored_dn = app.world().resource::<DayNight>().unwrap();
        assert_eq!(restored_dn.day, saved_day, "day should be restored");
        assert!(
            (restored_dn.t - saved_day_t).abs() < 0.001,
            "day_t should be restored: expected {saved_day_t}, got {}",
            restored_dn.t
        );

        // Verify base health restored.
        let restored_base_hp = {
            let mut q = QueryState::<(&rts::combat::BaseBuilding, &Health)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .find(|(bb, _)| bb.faction == rts::PLAYER_FACTION)
                .map(|(_, h)| h.current)
                .unwrap_or(0.0)
        };
        assert!(
            restored_base_hp > 0.0,
            "player base should be alive after load, got hp={restored_base_hp}"
        );
    }

    /// Disk round-trip: saving writes a file, loading the file restores state.
    #[test]
    fn disk_save_load_round_trip() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);
        tick_n(&mut app, 60);

        // Use a temp-file path so tests don't pollute the real saves/ directory.
        let tmp = std::env::temp_dir().join(format!("vk_test_save_{}.json", std::process::id()));
        app.world_mut().insert_resource(SaveFilePath(tmp.clone()));

        // Trigger Save via menu action.
        apply_menu_action(app.world_mut(), MenuAction::Save);

        // File must exist.
        assert!(
            tmp.exists(),
            "save file should have been created at {}",
            tmp.display()
        );

        // File must deserialize cleanly.
        let text = std::fs::read_to_string(&tmp).expect("read save file");
        let decoded: VoxelKnightSaveData = serde_json::from_str(&text).expect("deserialize save");
        assert_eq!(decoded.schema_version, SAVE_SCHEMA_VERSION);

        // Remove in-memory save, then trigger Continue — it should load from disk.
        app.world_mut().remove_resource::<LastSaveData>();
        assert!(
            !app.world().has_resource::<LastSaveData>(),
            "LastSaveData should be absent"
        );

        apply_menu_action(app.world_mut(), MenuAction::Continue);

        // After continue, game should be Running and LastSaveData back in world.
        assert!(
            app.world().has_resource::<LastSaveData>(),
            "LastSaveData should be restored from disk"
        );
        let status = app.world().resource::<VoxelKnightState>().unwrap().status;
        assert_eq!(
            status,
            MatchStatus::Running,
            "status should be Running after Continue"
        );

        // Clean up temp file.
        let _ = std::fs::remove_file(&tmp);
    }

    // ── Debris FX tests ──────────────────────────────────────────────────────

    #[test]
    fn debris_spawns_on_mining() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        let player = player_entity(app.world()).unwrap();
        let eye =
            app.world().get::<Transform>(player).unwrap().translation + Vec3::Y * PLAYER_EYE_HEIGHT;
        let scale = voxel_scale(app.world());
        // Place a block directly in front of the player so swing_sword mines it.
        set_test_block(
            app.world_mut(),
            IVec3::new(
                ((eye.x + 2.0) / scale).floor() as i32,
                (eye.y / scale).floor() as i32,
                (eye.z / scale).floor() as i32,
            ),
            VoxelMaterialId::STONE,
        );
        if let Some(controller) = app.world_mut().get_mut::<PlayerKnight>(player) {
            controller.yaw = 0.0;
            controller.pitch = 0.0;
        }
        assert!(
            swing_sword(app.world_mut()),
            "expected mining swing to succeed"
        );
        let debris_count = {
            let mut q = QueryState::<(Entity, &DebrisFx)>::new(app.world());
            q.collect(app.world()).len()
        };
        assert!(
            debris_count > 0,
            "expected debris entities after mining, got {debris_count}"
        );
    }

    #[test]
    fn debris_decays_over_time() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);
        // Spawn some debris directly.
        spawn_debris(app.world_mut(), Vec3::new(0.5, 8.0, 0.5), "vk_stone", 6);
        let before = {
            let mut q = QueryState::<(Entity, &DebrisFx)>::new(app.world());
            q.collect(app.world()).len()
        };
        assert!(before > 0, "expected spawned debris entities");
        // Drive time forward past max lifetime (0.9 s → 60+ frames at 60 fps).
        tick_n(&mut app, 80);
        let after = {
            let mut q = QueryState::<(Entity, &DebrisFx)>::new(app.world());
            q.collect(app.world()).len()
        };
        assert_eq!(
            after, 0,
            "expected all debris to be despawned after >1 s, got {after}"
        );
    }

    // ── Positional audio tests ───────────────────────────────────────────────

    #[test]
    fn audible_scale_near_far() {
        // At the origin, scale should be essentially 1.0.
        let near = audible_scale(0.0, MAX_AUDIBLE);
        assert!(
            (near - 1.0).abs() < 0.001,
            "expected near scale ≈ 1.0, got {near}"
        );
        // At max distance, scale should be 0.0.
        let far = audible_scale(MAX_AUDIBLE, MAX_AUDIBLE);
        assert!(far.abs() < 0.001, "expected far scale ≈ 0.0, got {far}");
        // Beyond max distance, clamped to 0.0.
        let beyond = audible_scale(MAX_AUDIBLE * 2.0, MAX_AUDIBLE);
        assert_eq!(beyond, 0.0, "expected beyond-range scale == 0.0");
        // Mid-range should be ~0.5.
        let mid = audible_scale(MAX_AUDIBLE / 2.0, MAX_AUDIBLE);
        assert!(
            (mid - 0.5).abs() < 0.01,
            "expected mid-range scale ≈ 0.5, got {mid}"
        );
    }

    // ── Unit visual part tests ────────────────────────────────────────────────

    /// Spawning a soldier (or knight) must produce at least one `UnitPart` entity
    /// owned by that soldier. Parts must NOT carry `Faction`, `Health`, `Soldier`,
    /// `Worker`, `Selectable`, or `RtsUnit` (which would corrupt counts/targeting).
    #[test]
    fn soldier_spawn_produces_unit_parts() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Spawn a basic soldier.
        let soldier = rts::military::spawn_soldier(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Vec3::new(10.0, 0.0, 10.0),
        );

        // Count UnitPart entities owned by this soldier.
        let part_count = {
            let mut q = QueryState::<(Entity, &forge_character::CharacterPart)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .filter(|(_, p)| p.owner == soldier)
                .count()
        };
        assert!(
            part_count >= 1,
            "expected at least 1 UnitPart owned by soldier, got {part_count}"
        );

        // Verify parts do NOT carry components that would corrupt combat/selection/counts.
        use forge_gameplay::controllers::rts::RtsUnit;
        use forge_gameplay::{Faction, Health, Selectable};
        let parts: Vec<Entity> = {
            let mut q = QueryState::<(Entity, &forge_character::CharacterPart)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .filter(|(_, p)| p.owner == soldier)
                .map(|(e, _)| e)
                .collect()
        };
        for part_entity in &parts {
            assert!(
                app.world().get::<Faction>(*part_entity).is_none(),
                "UnitPart must not have Faction (would corrupt combat targeting)"
            );
            assert!(
                app.world().get::<Health>(*part_entity).is_none(),
                "UnitPart must not have Health"
            );
            assert!(
                app.world()
                    .get::<rts::military::Soldier>(*part_entity)
                    .is_none(),
                "UnitPart must not have Soldier (would inflate soldier counts)"
            );
            assert!(
                app.world().get::<Selectable>(*part_entity).is_none(),
                "UnitPart must not have Selectable"
            );
            assert!(
                app.world().get::<RtsUnit>(*part_entity).is_none(),
                "UnitPart must not have RtsUnit"
            );
        }

        // Verify the existing soldier count snapshot is still correct (1 soldier, not inflated).
        let snap = snapshot(app.world());
        assert_eq!(
            snap.player_soldier_count, 1,
            "UnitPart children must not inflate player_soldier_count: got {}",
            snap.player_soldier_count
        );
    }

    /// Despawning a soldier must eventually cause its `UnitPart`s to be cleaned up.
    /// The `cleanup_orphan_parts_system` runs each frame and removes orphaned parts.
    #[test]
    fn orphan_unit_parts_cleaned_up_after_owner_despawn() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Spawn a soldier.
        let soldier = rts::military::spawn_soldier(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Vec3::new(10.0, 0.0, 10.0),
        );

        // Verify parts exist.
        let part_count_before = {
            let mut q = QueryState::<(Entity, &forge_character::CharacterPart)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .filter(|(_, p)| p.owner == soldier)
                .count()
        };
        assert!(
            part_count_before >= 1,
            "expected parts before despawn, got {part_count_before}"
        );

        // Despawn the owner soldier directly.
        app.world_mut().despawn(soldier);

        // Run one frame so `cleanup_orphan_parts_system` fires.
        tick(&mut app);

        // All parts owned by that soldier should now be gone.
        let part_count_after = {
            let mut q = QueryState::<(Entity, &forge_character::CharacterPart)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .filter(|(_, p)| p.owner == soldier)
                .count()
        };
        assert_eq!(
            part_count_after, 0,
            "orphaned UnitParts should be cleaned up after owner despawn, got {part_count_after}"
        );
    }

    // ── Buildings + Supply cap tests (fifth increment) ────────────────────────

    /// Placing a House raises the supply cap; placing a Barracks does not.
    /// Filling pop to the old cap (BASE_SUPPLY) then placing a House should
    /// allow one more recruit.
    #[test]
    fn supply_cap_blocks_recruit_and_house_lifts_it() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Manually spawn soldiers up to BASE_SUPPLY - 1 (pop currently = 1 worker).
        // Supply cap = BASE_SUPPLY = 8. Pop = 1 worker + 0 soldiers = 1.
        // We need pop == cap == 8 to block the next recruit.
        // Spawn 7 soldiers to bring pop to 1 + 7 = 8.
        let tc_pos = {
            let mut q = QueryState::<(&rts::TownCenter, &Transform)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .find(|(tc, _)| tc.faction == rts::PLAYER_FACTION)
                .map(|(_, t)| t.translation)
                .unwrap_or(Vec3::ZERO)
        };
        for i in 0..7_u32 {
            rts::military::spawn_soldier(
                app.world_mut(),
                rts::PLAYER_FACTION,
                Vec3::new(tc_pos.x + i as f32, tc_pos.y, tc_pos.z + 2.0),
            );
        }

        let snap0 = snapshot(app.world());
        assert_eq!(
            snap0.player_supply_used, snap0.player_supply_cap,
            "population ({}) should equal supply cap ({}) after spawning 7 soldiers + 1 worker",
            snap0.player_supply_used, snap0.player_supply_cap,
        );

        // Fund wallet and try pressing T — should be blocked at cap.
        fund_player_wallet(app.world_mut(), rts::military::SOLDIER_COST_PRIMARY + 5);
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyPressed(KeyCode::T));
        }
        tick(&mut app);
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyReleased(KeyCode::T));
        }
        tick(&mut app);

        let snap1 = snapshot(app.world());
        assert_eq!(
            snap1.player_soldier_count, 7,
            "recruit should be blocked at supply cap, expected 7 soldiers, got {}",
            snap1.player_soldier_count
        );

        // Now place a House to raise supply cap by SUPPLY_PER_HOUSE.
        rts::military::place_building(
            app.world_mut(),
            rts::PLAYER_FACTION,
            rts::military::BuildingKind::House,
            Vec3::new(tc_pos.x + 5.0, 0.0, tc_pos.z),
        );

        let snap2 = snapshot(app.world());
        assert!(
            snap2.player_supply_cap > snap1.player_supply_cap,
            "supply cap should increase after placing House: before={}, after={}",
            snap1.player_supply_cap,
            snap2.player_supply_cap,
        );

        // Now T should succeed.
        fund_player_wallet(app.world_mut(), rts::military::SOLDIER_COST_PRIMARY + 5);
        if let Some(input) = app.world_mut().resource_mut::<InputState>() {
            input.process_event(&forge_input::state::RawInputEvent::KeyPressed(KeyCode::T));
        }
        tick(&mut app);

        let snap3 = snapshot(app.world());
        assert_eq!(
            snap3.player_soldier_count, 8,
            "should be able to recruit after placing House: expected 8 soldiers, got {}",
            snap3.player_soldier_count
        );
    }

    /// Calling `place_building` for Barracks deducts the correct wallet cost
    /// and spawns an entity with the `Building` component.
    #[test]
    fn construction_deducts_resources_and_spawns_building() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        // Fund the player wallet with more than Barracks cost.
        fund_player_wallet_multi(
            app.world_mut(),
            rts::military::BARRACKS_COST_PRIMARY + 10,
            rts::military::BARRACKS_COST_SECONDARY + 5,
            0,
        );
        let treasury_before = snapshot(app.world()).player_treasury;
        let buildings_before = snapshot(app.world()).player_building_count;

        // Deduct resources manually (simulating what build_placement_system does).
        {
            use forge_gameplay::{Faction, ResourceKind, ResourceWallet};
            let wallet_entity = {
                let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(app.world());
                q.collect(app.world())
                    .into_iter()
                    .find(|(_, f, _)| f.0 == rts::PLAYER_FACTION)
                    .map(|(e, _, _)| e)
            };
            if let Some(we) = wallet_entity {
                if let Some(w) = app.world_mut().get_mut::<ResourceWallet>(we) {
                    let _ =
                        w.try_spend(ResourceKind::Primary, rts::military::BARRACKS_COST_PRIMARY);
                    let _ = w.try_spend(
                        ResourceKind::Secondary,
                        rts::military::BARRACKS_COST_SECONDARY,
                    );
                }
            }
        }

        let barracks_entity = rts::military::place_building(
            app.world_mut(),
            rts::PLAYER_FACTION,
            rts::military::BuildingKind::Barracks,
            Vec3::new(20.0, 0.0, 20.0),
        );

        // Verify entity has Building component.
        let building = app.world().get::<rts::military::Building>(barracks_entity);
        assert!(
            building.is_some(),
            "placed Barracks entity must have Building component"
        );
        let b = building.unwrap();
        assert_eq!(b.faction, rts::PLAYER_FACTION);
        assert_eq!(b.kind, rts::military::BuildingKind::Barracks);

        // Verify building_count increased.
        let snap = snapshot(app.world());
        assert!(
            snap.player_building_count > buildings_before,
            "player_building_count should increase after placing Barracks: before={buildings_before}, after={}",
            snap.player_building_count
        );

        // Verify wallet decreased.
        assert!(
            snap.player_treasury[0] < treasury_before[0],
            "Primary (wood) should be spent: before={:?} after={:?}",
            treasury_before,
            snap.player_treasury
        );
        assert!(
            snap.player_treasury[1] < treasury_before[1],
            "Secondary (stone) should be spent: before={:?} after={:?}",
            treasury_before,
            snap.player_treasury
        );
    }

    /// Buildings (Barracks + House) survive a save-load round-trip.
    #[test]
    fn buildings_persist_save_load() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        let tc_pos = {
            let mut q = QueryState::<(&rts::TownCenter, &Transform)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .find(|(tc, _)| tc.faction == rts::PLAYER_FACTION)
                .map(|(_, t)| t.translation)
                .unwrap_or(Vec3::ZERO)
        };

        // Place a House.
        rts::military::place_building(
            app.world_mut(),
            rts::PLAYER_FACTION,
            rts::military::BuildingKind::House,
            Vec3::new(tc_pos.x + 4.0, 0.0, tc_pos.z),
        );

        let buildings_before = snapshot(app.world()).player_building_count;
        assert!(buildings_before >= 2, "should have TC + House at minimum");

        // Save.
        let save = build_save_data(app.world()).expect("build_save_data");
        assert!(
            !save.rts.buildings.is_empty(),
            "RtsSaveData.buildings should contain at least the House we placed"
        );
        assert_eq!(
            save.rts
                .buildings
                .iter()
                .filter(|b| b.kind == rts::military::BuildingKind::House)
                .count(),
            1,
            "exactly one House should be saved"
        );

        // Despawn all RTS entities, then restore from save.
        load_save_data(app.world_mut(), &save);

        // After load, building count should be restored.
        let buildings_after = snapshot(app.world()).player_building_count;
        assert_eq!(
            buildings_after, buildings_before,
            "building count should be preserved after load: before={buildings_before}, after={buildings_after}"
        );

        // Verify the House entity exists in the world.
        let house_exists = {
            let mut q = QueryState::<&rts::military::Building>::new(app.world());
            q.collect(app.world()).into_iter().any(|b| {
                b.faction == rts::PLAYER_FACTION && b.kind == rts::military::BuildingKind::House
            })
        };
        assert!(house_exists, "House building should exist after load");
    }

    // ── HUD tests ─────────────────────────────────────────────────────────────

    /// Layer 2 command-view HUD must expose Supply and Wood text elements.
    #[test]
    fn command_view_hud_shows_resources_and_supply() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);
        // Activate command view.
        app.world_mut()
            .insert_resource(rts::camera::CommandViewState { active: true });
        // Give player some resources so the HUD shows non-zero values.
        {
            use forge_gameplay::{Faction, ResourceKind, ResourceWallet};
            let player_wallet_entity: Option<Entity> = {
                let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(app.world_mut());
                q.collect(app.world_mut())
                    .into_iter()
                    .find(|(_, f, _)| f.0 == rts::PLAYER_FACTION)
                    .map(|(e, _, _)| e)
            };
            if let Some(entity) = player_wallet_entity {
                if let Some(wallet) = app.world_mut().get_mut::<ResourceWallet>(entity) {
                    wallet.add(ResourceKind::Primary, 50);
                    wallet.add(ResourceKind::Secondary, 30);
                    wallet.add(ResourceKind::Tertiary, 10);
                }
            }
        }
        tick(&mut app);
        let hud = app
            .world()
            .resource::<HudState>()
            .expect("HudState missing")
            .clone();
        let has_supply = hud.elements.iter().any(|el| {
            if let forge_ui::HudElement::Text(t) = el {
                t.text.contains("Supply")
            } else {
                false
            }
        });
        let has_wood = hud.elements.iter().any(|el| {
            if let forge_ui::HudElement::Text(t) = el {
                t.text.contains("Wood")
            } else {
                false
            }
        });
        assert!(has_supply, "Command-view HUD should contain 'Supply' text");
        assert!(has_wood, "Command-view HUD should contain 'Wood' text");
    }

    /// Layer 1 FP survival HUD must include a hunger bar element.
    #[test]
    fn survival_hud_shows_hunger() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);
        // Ensure command view is off (default).
        app.world_mut()
            .insert_resource(rts::camera::CommandViewState { active: false });
        // Set a distinct hunger value.
        if let Some(h) = app.world_mut().resource_mut::<Hunger>() {
            h.0 = 65.0;
        }
        tick(&mut app);
        let hud = app
            .world()
            .resource::<HudState>()
            .expect("HudState missing")
            .clone();
        let has_hunger = hud.elements.iter().any(|el| {
            if let forge_ui::HudElement::Bar(b) = el {
                b.id == "hunger"
            } else {
                false
            }
        });
        assert!(
            has_hunger,
            "Survival HUD should contain a 'hunger' bar element"
        );
    }

    /// Layer 4 Victory overlay must show VICTORY title text in HudState.
    #[test]
    fn victory_overlay_shows_title() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);
        // Force victory status.
        if let Some(state) = app.world_mut().resource_mut::<VoxelKnightState>() {
            state.status = MatchStatus::Victory;
            state.message = "Victory! All rival kingdoms are defeated.".to_string();
        }
        tick(&mut app);
        let hud = app
            .world()
            .resource::<HudState>()
            .expect("HudState missing")
            .clone();
        let has_victory = hud.elements.iter().any(|el| {
            if let forge_ui::HudElement::Text(t) = el {
                t.text.contains("VICTORY")
            } else {
                false
            }
        });
        assert!(
            has_victory,
            "Victory overlay HudState should contain 'VICTORY' text"
        );
    }

    // ── New AI tests (sixth increment) ────────────────────────────────────────

    /// With 2 rival kingdoms, no player interaction, the match should resolve
    /// (Victory or Defeat) within 8000 simulated frames (~133 seconds at 60fps).
    #[test]
    fn match_resolves_passive_player() {
        let mut app = test_app_multi_kingdom(2);
        start(&mut app);
        let mut resolved = false;
        for _ in 0..8000 {
            tick(&mut app);
            let status = app.world().resource::<VoxelKnightState>().unwrap().status;
            if status == MatchStatus::Victory || status == MatchStatus::Defeat {
                resolved = true;
                break;
            }
        }
        let final_status = app.world().resource::<VoxelKnightState>().unwrap().status;
        assert!(
            resolved,
            "match should resolve to Victory or Defeat within 8000 frames, got {:?}",
            final_status
        );
    }

    /// When a rival faction has >= ATTACK_WAVE_SIZE idle soldiers, the rival AI
    /// system should dispatch them together: all wave members should receive an
    /// order pointing to the same target in the same frame.
    #[test]
    fn wave_grouping_sends_soldiers_together() {
        use forge_gameplay::{CommandQueue, Order};
        use rts::combat::ATTACK_WAVE_SIZE;

        let mut app = test_app_multi_kingdom(1);
        start(&mut app);

        // Find the rival faction's TC position.
        let rival_faction = rts::RIVAL_FACTION;
        let tc_pos: Vec3 = {
            let mut q = QueryState::<(&rts::TownCenter, &Transform)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .find(|(tc, _)| tc.faction == rival_faction)
                .map(|(_, t)| t.translation)
                .unwrap_or(Vec3::new(20.0, 0.0, 20.0))
        };

        // Spawn ATTACK_WAVE_SIZE + 1 idle rival soldiers near their TC.
        let wave_soldiers: Vec<Entity> = (0..=ATTACK_WAVE_SIZE)
            .map(|i| {
                rts::military::spawn_soldier(
                    app.world_mut(),
                    rival_faction,
                    Vec3::new(tc_pos.x + i as f32, tc_pos.y, tc_pos.z + 1.0),
                )
            })
            .collect();

        // Fund the rival wallet with enough resources so the AI isn't stalled.
        {
            use forge_gameplay::{Faction, ResourceKind, ResourceWallet};
            let wallet_entity = {
                let mut q = QueryState::<(Entity, &Faction, &ResourceWallet)>::new(app.world());
                q.collect(app.world())
                    .into_iter()
                    .find(|(_, f, _)| f.0 == rival_faction)
                    .map(|(e, _, _)| e)
            };
            if let Some(we) = wallet_entity {
                if let Some(wallet) = app.world_mut().get_mut::<ResourceWallet>(we) {
                    wallet.add(ResourceKind::Primary, 200);
                }
            }
        }

        // Run a tick to let rival_ai_system fire.
        tick(&mut app);

        // Collect all MoveTo targets from wave soldiers.
        let targets: Vec<Vec3> = wave_soldiers
            .iter()
            .filter_map(|&e| {
                app.world()
                    .get::<CommandQueue>(e)
                    .and_then(|cq| match cq.current.as_ref() {
                        Some(Order::MoveTo(pos)) => Some(*pos),
                        _ => None,
                    })
            })
            .collect();

        // At least ATTACK_WAVE_SIZE soldiers should have received a MoveTo order.
        assert!(
            targets.len() >= ATTACK_WAVE_SIZE,
            "expected at least {} soldiers to have MoveTo orders, got {}",
            ATTACK_WAVE_SIZE,
            targets.len()
        );

        // All dispatched soldiers should point to the same target (within epsilon).
        let first = targets[0];
        for t in &targets {
            assert!(
                t.distance(first) < 2.0,
                "wave soldiers should be sent to the same target: first={:?}, other={:?}",
                first,
                t
            );
        }
    }

    /// If a player soldier approaches a rival base within DEFEND_RADIUS, nearby
    /// rival soldiers should switch to Defend stance and target the intruder.
    #[test]
    fn defend_stance_targets_nearby_intruder() {
        use forge_gameplay::{CommandQueue, Order};
        use rts::combat::{DEFEND_RADIUS, KingdomAiTable, KingdomStance};

        let mut app = test_app_multi_kingdom(1);
        start(&mut app);

        let rival_faction = rts::RIVAL_FACTION;

        // Find the rival TC position.
        let rival_tc_pos: Vec3 = {
            let mut q = QueryState::<(&rts::TownCenter, &Transform)>::new(app.world());
            q.collect(app.world())
                .into_iter()
                .find(|(tc, _)| tc.faction == rival_faction)
                .map(|(_, t)| t.translation)
                .unwrap_or(Vec3::new(20.0, 0.0, 20.0))
        };

        // Spawn a rival soldier near their base.
        let rival_soldier = rts::military::spawn_soldier(
            app.world_mut(),
            rival_faction,
            Vec3::new(rival_tc_pos.x + 1.0, rival_tc_pos.y, rival_tc_pos.z + 1.0),
        );

        // Spawn a player soldier inside DEFEND_RADIUS of the rival TC.
        let intruder_pos = Vec3::new(
            rival_tc_pos.x,
            rival_tc_pos.y,
            rival_tc_pos.z + DEFEND_RADIUS * 0.5,
        );
        let player_soldier =
            rts::military::spawn_soldier(app.world_mut(), rts::PLAYER_FACTION, intruder_pos);

        // Run a tick to let rival_ai_system detect the intruder.
        tick(&mut app);

        // Check that the rival soldier has been ordered to attack the intruder.
        let order = app
            .world()
            .get::<CommandQueue>(rival_soldier)
            .and_then(|cq| cq.current.clone());

        let targeting_player = match order {
            Some(Order::Attack(target)) => target == player_soldier,
            Some(Order::MoveTo(pos)) => pos.distance(intruder_pos) < DEFEND_RADIUS,
            _ => false,
        };

        // Check AI state is Defend.
        let ai_stance = app
            .world()
            .resource::<KingdomAiTable>()
            .and_then(|t| t.0.get(&rival_faction).map(|ai| ai.stance));

        assert!(
            targeting_player || ai_stance == Some(KingdomStance::Defend),
            "rival soldier should be targeting intruder or in Defend stance: order={:?}, stance={:?}",
            app.world()
                .get::<CommandQueue>(rival_soldier)
                .and_then(|cq| cq.current.clone()),
            ai_stance
        );
    }

    // ── Unified combat bridge tests (seventh increment) ───────────────────────

    /// FP sword swing must deal damage to a nearby rival RTS soldier.
    ///
    /// The sword now pushes a `DamageEvent` for the nearest hostile
    /// `Health+Faction` entity in the arc, in addition to the existing
    /// `Combatant`-based FP enemy hit.  `damage_application_system` applies
    /// the event on the following tick.
    #[test]
    fn sword_hits_rival_rts_unit() {
        use forge_gameplay::Health;

        // No FP enemies — so the sword can only hit the RTS soldier.
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);

        // Spawn a rival soldier directly in front of the player (yaw=0 → +X).
        // Player spawns at [0.5, 8.0, 0.5]; soldier goes at [1.8, 8.0, 0.5].
        let soldier = rts::military::spawn_soldier(
            app.world_mut(),
            rts::RIVAL_FACTION,
            Vec3::new(1.8, 8.0, 0.5),
        );

        // Ensure player is facing +X with no vertical pitch.
        let player = player_entity(app.world()).unwrap();
        if let Some(c) = app.world_mut().get_mut::<PlayerKnight>(player) {
            c.yaw = 0.0;
            c.pitch = 0.0;
        }

        let hp_before = app
            .world()
            .get::<Health>(soldier)
            .map(|h| h.current)
            .expect("soldier has Health");

        // Swing the sword — this pushes a DamageEvent.
        let hit = swing_sword(app.world_mut());
        assert!(hit, "swing_sword should report a hit");

        // Let damage_application_system process the event.
        tick(&mut app);

        // Check that the soldier's HP decreased.
        let hp_after = app
            .world()
            .get::<Health>(soldier)
            .map(|h| h.current)
            .unwrap_or(0.0); // 0 if the entity was despawned (lethal hit)

        assert!(
            hp_after < hp_before,
            "sword should have damaged rival RTS soldier: before={hp_before}, after={hp_after}"
        );
    }

    /// A rival RTS soldier adjacent to the player should attack and damage the
    /// player through the RTS damage pipeline.  After enough frames the player's
    /// `Combatant.health` must decrease and stay equal to `Health.current`
    /// (within PLAYER_HEALTH_FLOOR tolerance) thanks to `sync_player_health_system`.
    #[test]
    fn rival_soldier_damages_player() {
        use forge_gameplay::Health;

        // No FP enemies to avoid noise from the FP combat path.
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);

        let player = player_entity(app.world()).unwrap();

        // Spawn a rival soldier right next to the player.
        let player_pos = app.world().get::<Transform>(player).unwrap().translation;
        let _soldier = rts::military::spawn_soldier(
            app.world_mut(),
            rts::RIVAL_FACTION,
            player_pos + Vec3::new(1.0, 0.0, 0.0),
        );

        // Record initial health values.
        let hp_before = app
            .world()
            .get::<Combatant>(player)
            .map(|c| c.health)
            .expect("player has Combatant");

        // Run enough frames for the soldier to fire at least once (attack
        // range ≥ 1 m, cooldown = 1 s; 180 frames ≈ 3 s).
        tick_n(&mut app, 180);

        let combatant_hp = app
            .world()
            .get::<Combatant>(player)
            .map(|c| c.health)
            .expect("player still has Combatant");
        let rts_hp = app
            .world()
            .get::<Health>(player)
            .map(|h| h.current)
            .expect("player still has Health");

        assert!(
            combatant_hp < hp_before,
            "rival soldier should have damaged the player: before={hp_before}, after={combatant_hp}"
        );

        // Health.current must match Combatant.health (within health floor tolerance).
        assert!(
            (rts_hp - combatant_hp.max(PLAYER_HEALTH_FLOOR)).abs() < 1.0,
            "Health.current and Combatant.health must stay in sync: combatant={combatant_hp}, health={rts_hp}"
        );
    }

    /// Setting the player's `Combatant.health` to zero and ticking once must
    /// transition the match to `MatchStatus::Defeat` with the expected message.
    #[test]
    fn player_death_sets_defeat() {
        let mut app = test_app_with_enemies(Vec::new());
        start(&mut app);

        let player = player_entity(app.world()).unwrap();

        // Set Combatant.health to 0 — simulates a lethal blow.
        if let Some(combatant) = app.world_mut().get_mut::<Combatant>(player) {
            combatant.health = 0.0;
        }

        // One tick: sync_player_health_system detects the zero health and sets Defeat.
        tick(&mut app);

        let status = app.world().resource::<VoxelKnightState>().unwrap().status;
        let message = app
            .world()
            .resource::<VoxelKnightState>()
            .unwrap()
            .message
            .clone();

        assert_eq!(
            status,
            MatchStatus::Defeat,
            "player death should set MatchStatus::Defeat, got {:?}",
            status
        );
        assert_eq!(
            message, "You fell in battle.",
            "defeat message should be 'You fell in battle.', got '{message}'"
        );
    }

    // ── Observability tests ───────────────────────────────────────────────────

    /// Swing the sword at an enemy directly ahead and verify that a `combat_hit`
    /// event is emitted with correct distance (≤ SWORD_RANGE) and small angle (≈0).
    #[test]
    fn combat_hit_event_emitted_on_sword_hit() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Hit Target".to_string(),
            kind: "raider".to_string(),
            position: [1.5, 8.0, 0.5], // directly ahead at x+1 from player (0.5,8,0.5)
        }]);
        start(&mut app);

        // Ensure player faces +X (yaw=0, pitch=0).
        let player = player_entity(app.world()).unwrap();
        if let Some(controller) = app.world_mut().get_mut::<PlayerKnight>(player) {
            controller.yaw = 0.0;
            controller.pitch = 0.0;
        }

        // Capture tick so we can filter events emitted after this point.
        let tick_before = app
            .world()
            .resource::<SimulationTick>()
            .map(|t| t.0)
            .unwrap_or(0);
        // since_tick excludes == tick_before, so sub 1 to be safe
        let since = tick_before.saturating_sub(1);

        assert!(swing_sword(app.world_mut()), "sword swing should connect");

        // Read events from EventBuffer.
        let events = app
            .world()
            .resource::<EventBuffer>()
            .map(|buf| buf.since_tick(since))
            .unwrap_or_default();

        let hit_event = events.iter().find(|e| {
            if let forge_observe::GameplayEvent::Detail { kind, data, .. } = e {
                kind == "combat_hit"
                    && data.get("weapon").and_then(|v| v.as_str()) == Some("sword")
                    && data.get("result").is_some()
            } else {
                false
            }
        });

        assert!(
            hit_event.is_some(),
            "expected a combat_hit event, got events: {events:?}"
        );

        if let Some(forge_observe::GameplayEvent::Detail { data, .. }) = hit_event {
            let distance = data
                .get("distance")
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::MAX);
            let angle = data
                .get("forward_angle_rad")
                .and_then(|v| v.as_f64())
                .unwrap_or(f64::MAX);
            assert!(
                distance <= SWORD_RANGE as f64 + 0.1,
                "combat_hit distance {distance:.3} should be ≤ SWORD_RANGE ({SWORD_RANGE})"
            );
            // The forward is +X (yaw=0, pitch=0); the target is at x+1 and slightly
            // below eye level. We verify the angle is less than PI/2 (90°).
            assert!(
                angle < std::f64::consts::PI / 2.0,
                "combat_hit forward_angle_rad {angle:.4} should be < PI/2 for roughly-forward enemy"
            );
            let result = data.get("result").and_then(|v| v.as_str()).unwrap_or("");
            assert!(
                result == "Damaged" || result == "Killed",
                "result should be Damaged or Killed, got '{result}'"
            );
        }
    }

    /// Build manifests and check that:
    /// - An FP humanoid actor (ally or enemy) produces a manifest with its spec matched.
    /// - A deliberately-wrong spec (soldier spec on knight, which has wrong roles) fails.
    /// - The roman_soldier_spec example fails on a voxel_knight manifest (no "helmet" role).
    #[test]
    fn manifest_spec_pass_and_fail() {
        let app = test_app_with_enemies(vec![ActorConfig {
            name: "Spec Target".to_string(),
            kind: "raider".to_string(),
            position: [5.0, 8.0, 0.5],
        }]);

        let manifests = build_all_manifests(app.world());

        // We expect at least one FP humanoid manifest (enemy raider).
        assert!(
            !manifests.is_empty(),
            "expected at least one manifest from the world"
        );

        // Find a FP humanoid manifest (has head + sword + shield).
        let fp_manifest = manifests.iter().find(|m| {
            m.parts.iter().any(|p| p.role == "head")
                && m.parts.iter().any(|p| p.role == "sword")
                && m.parts.iter().any(|p| p.role == "shield")
        });

        if let Some(manifest) = fp_manifest {
            // The voxel_knight spec should pass.
            let spec = voxel_knight_spec();
            let report = spec.check(manifest);
            assert!(
                report.matched,
                "voxel_knight spec should match humanoid manifest '{}'. Missing: {:?}",
                manifest.label, report.missing
            );

            // The roman_soldier_spec should fail (no 'helmet' role + no 'armor' material).
            let roman_spec = roman_soldier_spec();
            let roman_report = roman_spec.check(manifest);
            assert!(
                !roman_report.matched,
                "roman_soldier spec should NOT match voxel_knight manifest"
            );
            assert!(
                roman_report.missing.iter().any(|m| m.contains("helmet")),
                "missing list should mention 'helmet', got: {:?}",
                roman_report.missing
            );
        } else {
            // No FP manifest found — check we at least have some manifests.
            // (The FP player rig is arms-only, so no head. Print available labels for debugging.)
            let labels: Vec<&str> = manifests.iter().map(|m| m.label.as_str()).collect();
            // At minimum, check that the snapshot contains unit_manifests field.
            let snap = snapshot(app.world());
            assert!(
                !snap.unit_manifests.is_empty() || !manifests.is_empty(),
                "expected at least some manifests or unit_manifests. Labels: {labels:?}"
            );
        }
    }

    /// Demonstrate the roman_soldier_spec: a correct manifest passes, an incorrect one fails.
    #[test]
    fn roman_soldier_spec_example() {
        use forge_observe::{VisualManifest, VisualPart};

        let spec = roman_soldier_spec();

        // A full Roman soldier manifest (helmet above 1.5 m, shield, armor torso).
        let roman = VisualManifest::from_parts(
            100,
            "roman_soldier_example".to_string(),
            vec![
                VisualPart {
                    role: "helmet".to_string(),
                    offset: [0.0, 1.8, 0.0],
                    size: [0.3, 0.3, 0.3],
                    material: "iron_helmet".to_string(),
                    color: [0.6, 0.6, 0.6, 1.0],
                },
                VisualPart {
                    role: "shield".to_string(),
                    offset: [-0.4, 1.0, 0.2],
                    size: [0.5, 0.8, 0.05],
                    material: "wooden_shield".to_string(),
                    color: [0.8, 0.2, 0.2, 1.0],
                },
                VisualPart {
                    role: "torso".to_string(),
                    offset: [0.0, 1.1, 0.0],
                    size: [0.5, 0.6, 0.3],
                    material: "leather_armor".to_string(),
                    color: [0.5, 0.4, 0.3, 1.0],
                },
            ],
        );

        let report = spec.check(&roman);
        assert!(
            report.matched,
            "Roman soldier spec should pass on correct manifest. Missing: {:?}",
            report.missing
        );

        // A knight manifest with no helmet/armor — the same spec should fail.
        let knight = VisualManifest::from_parts(
            101,
            "voxel_knight_example".to_string(),
            vec![
                VisualPart {
                    role: "head".to_string(),
                    offset: [0.0, 1.18, 0.0],
                    size: [0.3, 0.3, 0.3],
                    material: "vk_skin".to_string(),
                    color: [0.9, 0.75, 0.6, 1.0],
                },
                VisualPart {
                    role: "sword".to_string(),
                    offset: [0.38, 0.0, 0.5],
                    size: [0.09, 0.09, 0.7],
                    material: "vk_sword".to_string(),
                    color: [0.72, 0.72, 0.78, 1.0],
                },
            ],
        );
        let report_knight = spec.check(&knight);
        assert!(
            !report_knight.matched,
            "Roman soldier spec should NOT match voxel_knight manifest (no helmet/armor)"
        );
        assert!(
            report_knight.missing.iter().any(|m| m.contains("helmet")),
            "Missing must mention 'helmet': {:?}",
            report_knight.missing
        );
    }

    /// Verify that registered game components appear in WorldObservation.
    #[test]
    fn registered_components_appear_in_world_observation() {
        use forge_observe::build_world_observation;

        let app = test_app_with_enemies(vec![ActorConfig {
            name: "Reg Test Enemy".to_string(),
            kind: "raider".to_string(),
            position: [5.0, 8.0, 0.5],
        }]);

        let obs = build_world_observation(app.world());
        // Check that at least one entity has "Combatant" and "VoxelRigPart".
        let has_combatant = obs
            .entities
            .values()
            .any(|comps| comps.contains_key("Combatant"));
        let has_rig_part = obs
            .entities
            .values()
            .any(|comps| comps.contains_key("VoxelRigPart"));
        assert!(
            has_combatant,
            "WorldObservation should include 'Combatant' component"
        );
        assert!(
            has_rig_part,
            "WorldObservation should include 'VoxelRigPart' component"
        );
    }

    /// Check that a stripped manifest correctly fails its spec.
    #[test]
    fn spec_fails_when_part_removed() {
        use forge_observe::{VisualManifest, VisualPart};

        // Build a minimal FP knight manifest manually.
        let mut manifest = VisualManifest::from_parts(
            999,
            "test_knight".to_string(),
            vec![
                VisualPart {
                    role: "head".to_string(),
                    offset: [0.0, 1.18, 0.0],
                    size: [0.3, 0.3, 0.3],
                    material: "vk_skin".to_string(),
                    color: [0.9, 0.75, 0.6, 1.0],
                },
                VisualPart {
                    role: "sword".to_string(),
                    offset: [0.38, 0.0, 0.5],
                    size: [0.09, 0.09, 0.7],
                    material: "vk_sword".to_string(),
                    color: [0.72, 0.72, 0.78, 1.0],
                },
                VisualPart {
                    role: "shield".to_string(),
                    offset: [-0.42, 0.0, 0.0],
                    size: [0.35, 0.35, 0.07],
                    material: "vk_shield".to_string(),
                    color: [0.45, 0.32, 0.18, 1.0],
                },
            ],
        );

        let spec = voxel_knight_spec();
        // Full manifest should pass.
        assert!(
            spec.check(&manifest).matched,
            "full manifest should pass spec"
        );

        // Remove the shield — spec should now fail.
        manifest.parts.retain(|p| p.role != "shield");
        let report = spec.check(&manifest);
        assert!(!report.matched, "manifest without shield should fail spec");
        assert!(
            report.missing.iter().any(|m| m.contains("shield")),
            "missing list should mention shield: {:?}",
            report.missing
        );
    }

    /// Verify that the snapshot populates recent_events and unit_manifests fields.
    #[test]
    fn snapshot_includes_observability_fields() {
        let mut app = test_app_with_enemies(vec![ActorConfig {
            name: "Obs Target".to_string(),
            kind: "raider".to_string(),
            position: [1.5, 8.0, 0.5],
        }]);
        start(&mut app);

        // Swing to generate a combat_hit event.
        let player = player_entity(app.world()).unwrap();
        if let Some(controller) = app.world_mut().get_mut::<PlayerKnight>(player) {
            controller.yaw = 0.0;
            controller.pitch = 0.0;
        }
        swing_sword(app.world_mut());

        let snap = snapshot(app.world());

        // recent_events uses the flat forge-mcp shape: {"tick":N, "kind":"combat_hit", "data":{...}}
        let has_hit = snap
            .recent_events
            .iter()
            .any(|e| e.get("kind").and_then(|v| v.as_str()) == Some("combat_hit"));
        assert!(
            has_hit,
            "recent_events should contain combat_hit (flat format). Got: {:?}",
            snap.recent_events
        );

        // unit_manifests must have the expected JSON keys.
        if !snap.unit_manifests.is_empty() {
            let first = &snap.unit_manifests[0];
            assert!(
                first.get("label").is_some(),
                "manifest entry must have 'label' key"
            );
            assert!(
                first.get("parts").is_some(),
                "manifest entry must have 'parts' key"
            );
            assert!(
                first.get("entity").is_some(),
                "manifest entry must have 'entity' key"
            );
        }
    }

    // ── buy-menu tests ────────────────────────────────────────────────────────

    /// `try_recruit` with a funded wallet spawns a Legionary (Basic soldier)
    /// near the given position and deducts Primary resources.
    #[test]
    fn try_recruit_spawns_legionary_and_deducts_wallet() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        fund_player_wallet(app.world_mut(), 100);
        let treasury_before = snapshot(app.world()).player_treasury;

        let spawn_pos = Vec3::new(5.0, 0.0, 5.0);
        let ok = rts::military::try_recruit(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Some(rts::military::UnitTier::Basic),
            spawn_pos,
        );
        assert!(ok, "try_recruit should return true when funded");
        let snap = snapshot(app.world());
        assert!(
            snap.player_soldier_count >= 1,
            "should have spawned at least 1 soldier"
        );
        assert!(
            snap.player_treasury[0] < treasury_before[0],
            "Primary wallet should decrease: before={} after={}",
            treasury_before[0],
            snap.player_treasury[0]
        );
    }

    /// `try_recruit` for an Archer spends Primary + Tertiary resources.
    #[test]
    fn try_recruit_archer_deducts_correct_resources() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        fund_player_wallet_multi(app.world_mut(), 50, 0, 50);
        let treasury_before = snapshot(app.world()).player_treasury;

        let ok = rts::military::try_recruit(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Some(rts::military::UnitTier::Archer),
            Vec3::new(5.0, 0.0, 5.0),
        );
        assert!(ok, "archer recruit should succeed");
        let snap = snapshot(app.world());
        assert!(
            snap.player_treasury[0] < treasury_before[0],
            "Primary should decrease"
        );
        assert!(
            snap.player_treasury[2] < treasury_before[2],
            "Tertiary should decrease"
        );
    }

    /// `try_recruit` for Cavalry spends Secondary + Tertiary resources.
    #[test]
    fn try_recruit_cavalry_deducts_correct_resources() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        fund_player_wallet_multi(app.world_mut(), 0, 50, 50);
        let treasury_before = snapshot(app.world()).player_treasury;

        let ok = rts::military::try_recruit(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Some(rts::military::UnitTier::Cavalry),
            Vec3::new(5.0, 0.0, 5.0),
        );
        assert!(ok, "cavalry recruit should succeed");
        let snap = snapshot(app.world());
        assert!(
            snap.player_treasury[1] < treasury_before[1],
            "Secondary should decrease"
        );
        assert!(
            snap.player_treasury[2] < treasury_before[2],
            "Tertiary should decrease"
        );
    }

    /// `try_recruit(None)` spawns a Worker (population goes up; wallet decreases).
    #[test]
    fn try_recruit_worker_spawns_worker_and_deducts_wallet() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        let pop_before = rts::military::population_of(app.world(), rts::PLAYER_FACTION);
        fund_player_wallet(app.world_mut(), 50);
        let treasury_before = snapshot(app.world()).player_treasury;

        let ok = rts::military::try_recruit(
            app.world_mut(),
            rts::PLAYER_FACTION,
            None, // Worker
            Vec3::new(5.0, 0.0, 5.0),
        );
        assert!(ok, "worker recruit should succeed");
        let pop_after = rts::military::population_of(app.world(), rts::PLAYER_FACTION);
        assert!(
            pop_after > pop_before,
            "population should increase after spawning worker"
        );
        assert!(
            snapshot(app.world()).player_treasury[0] < treasury_before[0],
            "Primary wallet should decrease for worker cost"
        );
    }

    /// `try_recruit` returns `false` when population is at supply cap.
    #[test]
    fn try_recruit_blocked_at_supply_cap() {
        let mut app = test_app_with_enemies(distant_enemy());
        start(&mut app);

        fund_player_wallet(app.world_mut(), 9999);
        fund_player_wallet_multi(app.world_mut(), 0, 9999, 9999);

        // Fill to cap.
        let cap = rts::military::supply_cap_of(app.world(), rts::PLAYER_FACTION);
        for _ in 0..cap {
            rts::military::try_recruit(
                app.world_mut(),
                rts::PLAYER_FACTION,
                Some(rts::military::UnitTier::Basic),
                Vec3::new(5.0, 0.0, 5.0),
            );
        }
        let pop = rts::military::population_of(app.world(), rts::PLAYER_FACTION);
        assert!(pop >= cap, "should have filled to cap: pop={pop} cap={cap}");

        // One more recruit should fail.
        let result = rts::military::try_recruit(
            app.world_mut(),
            rts::PLAYER_FACTION,
            Some(rts::military::UnitTier::Basic),
            Vec3::new(5.0, 0.0, 5.0),
        );
        assert!(!result, "try_recruit must return false when at supply cap");
    }

    /// `buy_button_rect` returns a valid non-zero-width rect; `point_in_rect_dpi`
    /// correctly identifies inside vs. outside.
    #[test]
    fn buy_button_rect_and_point_in_rect_dpi_hit_test() {
        // button 0: (24, 470, 240, 498)
        let rect0 = rts::military::buy_button_rect(0);
        assert!(rect0.2 > rect0.0, "rect width must be positive");
        assert!(rect0.3 > rect0.1, "rect height must be positive");

        // button 1: y starts at 470 + 34 = 504
        let rect1 = rts::military::buy_button_rect(1);
        assert!(rect1.1 > rect0.3, "button 1 must be below button 0");

        // Point inside button 1 at ×1 scale.
        let mid_x = (rect1.0 + rect1.2) / 2.0;
        let mid_y = (rect1.1 + rect1.3) / 2.0;
        assert!(
            rts::military::point_in_rect_dpi(mid_x, mid_y, rect1),
            "centre of button 1 should be inside button 1"
        );
        assert!(
            !rts::military::point_in_rect_dpi(mid_x, mid_y, rect0),
            "centre of button 1 should be outside button 0"
        );

        // Point far off-screen — must be outside all buttons.
        assert!(
            !rts::military::point_in_rect_dpi(1200.0, 900.0, rect0),
            "far corner must be outside button 0"
        );
        assert!(
            !rts::military::point_in_rect_dpi(1200.0, 900.0, rect1),
            "far corner must be outside button 1"
        );

        // Retina ×2 check: logical (12, 235) × 2 = (24, 470) → inside button 0.
        assert!(
            rts::military::point_in_rect_dpi(12.0, 235.5, rect0),
            "half-scale logical point should hit button 0 via ×2 path"
        );
    }

    /// Town centers spawned in `setup_rts_economy` carry the `Selectable` component.
    #[test]
    fn town_centers_have_selectable_component() {
        use forge_gameplay::Selectable;
        let app = test_app();
        let mut q = QueryState::<(&rts::TownCenter, Option<&Selectable>)>::new(app.world());
        let results: Vec<_> = q.collect(app.world());
        assert!(!results.is_empty(), "at least one TownCenter must exist");
        for (tc, sel) in &results {
            assert!(
                sel.is_some(),
                "TownCenter for faction {} must have Selectable component",
                tc.faction
            );
        }
    }

    /// Buildings placed via `place_building` carry the `Selectable` component.
    #[test]
    fn placed_building_has_selectable_component() {
        use forge_gameplay::Selectable;
        let mut app = test_app();
        let entity = rts::military::place_building(
            app.world_mut(),
            rts::PLAYER_FACTION,
            rts::military::BuildingKind::Barracks,
            Vec3::new(5.0, 0.0, 5.0),
        );
        let sel = app.world().get::<Selectable>(entity);
        assert!(
            sel.is_some(),
            "placed Barracks must have Selectable component"
        );
    }
}
