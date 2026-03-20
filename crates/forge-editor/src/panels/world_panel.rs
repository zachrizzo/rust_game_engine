//! World panel — voxel world authoring UI.

use forge_postprocess::{PostProcessConfig, ToneMapOperator as RendererToneMapOperator};
use forge_renderer::{
    RendererDebugView, RendererSettings, ShadowConfig as RendererShadowConfig,
    ShadowQuality as RendererShadowQuality, TracingBackend,
};
use forge_terrain::voxel::config::{BiomeConfig, MeshingMode, OreConfig};
use forge_terrain::voxel::tree::{TreeConfig, TreeSpecies};
use forge_terrain::{VoxelEditOp, VoxelMaterial, VoxelMaterialId, VoxelWorldSettings};

/// Sculpting tool selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SculptTool {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Paint,
    Erase,
    Noise,
}

impl SculptTool {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Raise => "Raise",
            Self::Lower => "Lower",
            Self::Smooth => "Smooth",
            Self::Flatten => "Flatten",
            Self::Paint => "Paint",
            Self::Erase => "Erase",
            Self::Noise => "Noise",
        }
    }

    pub fn all() -> &'static [SculptTool] {
        &[
            Self::Raise,
            Self::Lower,
            Self::Smooth,
            Self::Flatten,
            Self::Paint,
            Self::Erase,
            Self::Noise,
        ]
    }
}

/// Shadow filtering quality preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShadowQuality {
    Hard = 0,
    Pcf = 1,
    Pcss = 2,
}

impl ShadowQuality {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Hard => "Hard",
            Self::Pcf => "PCF",
            Self::Pcss => "PCSS",
        }
    }

    pub fn from_index(i: u32) -> Self {
        match i {
            0 => Self::Hard,
            2 => Self::Pcss,
            _ => Self::Pcf,
        }
    }

    pub fn index(&self) -> u32 {
        *self as u32
    }
}

/// Tone-mapping operator selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TonemapOperator {
    Aces,
    Reinhard,
    AgX,
    None,
}

impl TonemapOperator {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Aces => "ACES",
            Self::Reinhard => "Reinhard",
            Self::AgX => "AgX",
            Self::None => "None (Linear)",
        }
    }
}

fn tracing_mode_from_backend(
    reflection_backend: TracingBackend,
    gi_backend: TracingBackend,
) -> TracingMode {
    use TracingBackend as Backend;

    match (reflection_backend, gi_backend) {
        (Backend::Hardware, Backend::Hardware) => TracingMode::Hardware,
        (Backend::Software, Backend::Software) => TracingMode::Software,
        (Backend::ScreenOnly, Backend::ScreenOnly) => TracingMode::ScreenOnly,
        _ => TracingMode::Hybrid,
    }
}

fn tracing_backend_from_mode(mode: TracingMode) -> TracingBackend {
    match mode {
        TracingMode::ScreenOnly => TracingBackend::ScreenOnly,
        TracingMode::Software => TracingBackend::Software,
        TracingMode::Hybrid => TracingBackend::Hybrid,
        TracingMode::Hardware => TracingBackend::Hardware,
    }
}

fn lighting_quality_from_renderer(settings: &RendererSettings) -> LightingQualityPreset {
    match settings.lighting_quality {
        forge_renderer::LightingQuality::Low => LightingQualityPreset::Low,
        forge_renderer::LightingQuality::Medium => LightingQualityPreset::Medium,
        forge_renderer::LightingQuality::High => LightingQualityPreset::High,
        forge_renderer::LightingQuality::Cinematic => LightingQualityPreset::Cinematic,
    }
}

fn lighting_quality_to_renderer(preset: LightingQualityPreset) -> forge_renderer::LightingQuality {
    match preset {
        LightingQualityPreset::Low => forge_renderer::LightingQuality::Low,
        LightingQualityPreset::Medium => forge_renderer::LightingQuality::Medium,
        LightingQualityPreset::High => forge_renderer::LightingQuality::High,
        LightingQualityPreset::Cinematic => forge_renderer::LightingQuality::Cinematic,
    }
}

fn debug_view_from_renderer(view: RendererDebugView) -> DebugViewMode {
    match view {
        RendererDebugView::None => DebugViewMode::None,
        RendererDebugView::GBufferAlbedo => DebugViewMode::GBufferAlbedo,
        RendererDebugView::GBufferNormal => DebugViewMode::GBufferNormal,
        RendererDebugView::GBufferMaterial => DebugViewMode::GBufferMaterial,
        RendererDebugView::MotionVectors => DebugViewMode::MotionVectors,
        RendererDebugView::SdfCoverage => DebugViewMode::SdfCoverage,
        RendererDebugView::TerrainDistance => DebugViewMode::TerrainDistance,
        RendererDebugView::SurfaceCache => DebugViewMode::SurfaceCache,
        RendererDebugView::RadianceCache => DebugViewMode::RadianceCache,
        RendererDebugView::ReflectionConfidence => DebugViewMode::ReflectionConfidence,
        RendererDebugView::TraceSource => DebugViewMode::TraceSource,
    }
}

fn debug_view_to_renderer(view: DebugViewMode) -> RendererDebugView {
    match view {
        DebugViewMode::None => RendererDebugView::None,
        DebugViewMode::GBufferAlbedo => RendererDebugView::GBufferAlbedo,
        DebugViewMode::GBufferNormal => RendererDebugView::GBufferNormal,
        DebugViewMode::GBufferMaterial => RendererDebugView::GBufferMaterial,
        DebugViewMode::MotionVectors => RendererDebugView::MotionVectors,
        DebugViewMode::SdfCoverage => RendererDebugView::SdfCoverage,
        DebugViewMode::TerrainDistance => RendererDebugView::TerrainDistance,
        DebugViewMode::SurfaceCache => RendererDebugView::SurfaceCache,
        DebugViewMode::RadianceCache => RendererDebugView::RadianceCache,
        DebugViewMode::ReflectionConfidence => RendererDebugView::ReflectionConfidence,
        DebugViewMode::TraceSource => RendererDebugView::TraceSource,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightingQualityPreset {
    Low,
    Medium,
    High,
    Cinematic,
}

impl LightingQualityPreset {
    fn label(&self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Cinematic => "Cinematic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TracingMode {
    ScreenOnly,
    Software,
    Hybrid,
    Hardware,
}

impl TracingMode {
    fn label(&self) -> &'static str {
        match self {
            Self::ScreenOnly => "Screen Only",
            Self::Software => "Software",
            Self::Hybrid => "Hybrid",
            Self::Hardware => "Hardware",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugViewMode {
    None,
    GBufferAlbedo,
    GBufferNormal,
    GBufferMaterial,
    MotionVectors,
    SdfCoverage,
    TerrainDistance,
    SurfaceCache,
    RadianceCache,
    ReflectionConfidence,
    TraceSource,
}

impl DebugViewMode {
    fn label(&self) -> &'static str {
        match self {
            Self::None => "None",
            Self::GBufferAlbedo => "GBuffer Albedo",
            Self::GBufferNormal => "GBuffer Normal",
            Self::GBufferMaterial => "GBuffer Material",
            Self::MotionVectors => "Motion Vectors",
            Self::SdfCoverage => "SDF Coverage",
            Self::TerrainDistance => "Terrain Distance",
            Self::SurfaceCache => "Surface Cache",
            Self::RadianceCache => "Radiance Cache",
            Self::ReflectionConfidence => "Reflection Confidence",
            Self::TraceSource => "Trace Source",
        }
    }
}

pub struct WorldPanel {
    pub settings: VoxelWorldSettings,
    pub generate_requested: bool,
    pub active_tool: Option<SculptTool>,
    pub brush_size: f32,
    pub brush_strength: f32,
    pub paint_material_index: usize,
    add_material_name: String,
    add_material_color: [f32; 3],

    // ── Rendering / Post-Process state ──────────────────────────────
    // TODO: Wire these to the actual renderer / PostProcessConfig.
    /// Shadow filtering quality (0=Hard, 1=PCF, 2=PCSS).
    pub shadow_quality: ShadowQuality,
    /// Light source size used by PCSS soft shadows.
    pub pcss_light_size: f32,

    /// Temporal Anti-Aliasing.
    pub taa_enabled: bool,

    /// Ground-Truth Ambient Occlusion.
    pub gtao_enabled: bool,
    pub gtao_temporal: bool,
    pub gtao_half_res: bool,

    /// Screen-Space Reflections.
    pub ssr_enabled: bool,
    pub ssr_max_steps: u32,
    pub ssr_roughness_threshold: f32,

    /// Volumetric Fog.
    pub vol_fog_enabled: bool,
    pub vol_fog_density: f32,
    pub vol_fog_scattering: f32,
    pub vol_fog_step_count: u32,

    /// Image-Based Lighting.
    pub ibl_enabled: bool,

    /// Bloom toggle.
    pub bloom_enabled: bool,

    /// Tone-mapping.
    pub tonemap_operator: TonemapOperator,
    pub tonemap_exposure: f32,

    /// Lumen-style renderer controls.
    pub gi_enabled: bool,
    pub reflections_enabled: bool,
    pub tracing_mode: TracingMode,
    pub lighting_quality: LightingQualityPreset,
    pub debug_view: DebugViewMode,

    // ── Game Mode settings ─────────────────────────────────────────
    /// Gravity vector.
    pub game_mode_gravity: [f32; 3],
    /// Default camera mode (0=FirstPerson, 1=ThirdPerson).
    pub game_mode_camera_mode: u8,
    /// Spawn behavior (0=Auto, 1=AtEditorCamera, 2=AtSpawnPoint, 3=AtOrigin).
    pub game_mode_spawn_behavior: u8,
    /// Whether to lock the cursor when entering play mode.
    pub game_mode_cursor_lock: bool,
    /// Whether to show a crosshair in play mode.
    pub game_mode_show_crosshair: bool,
    /// Player movement speed.
    pub game_mode_move_speed: f32,
    /// Player jump force.
    pub game_mode_jump_force: f32,
    /// Player sprint speed multiplier.
    pub game_mode_sprint_multiplier: f32,
}

impl WorldPanel {
    pub fn new() -> Self {
        Self {
            settings: VoxelWorldSettings::default(),
            generate_requested: false,
            active_tool: None,
            brush_size: 3.0,
            brush_strength: 0.5,
            paint_material_index: 0,
            add_material_name: String::new(),
            add_material_color: [0.5, 0.5, 0.5],

            // Rendering defaults
            shadow_quality: ShadowQuality::Pcf,
            pcss_light_size: 0.02,

            taa_enabled: false,

            gtao_enabled: false,
            gtao_temporal: true,
            gtao_half_res: false,

            ssr_enabled: false,
            ssr_max_steps: 64,
            ssr_roughness_threshold: 0.5,

            vol_fog_enabled: false,
            vol_fog_density: 0.02,
            vol_fog_scattering: 0.7,
            vol_fog_step_count: 64,

            ibl_enabled: false,

            bloom_enabled: false,

            tonemap_operator: TonemapOperator::Aces,
            tonemap_exposure: 1.0,
            gi_enabled: false,
            reflections_enabled: false,
            tracing_mode: TracingMode::Hybrid,
            lighting_quality: LightingQualityPreset::High,
            debug_view: DebugViewMode::None,

            game_mode_gravity: [0.0, -9.81, 0.0],
            game_mode_camera_mode: 0,
            game_mode_spawn_behavior: 0,
            game_mode_cursor_lock: true,
            game_mode_show_crosshair: true,
            game_mode_move_speed: 6.0,
            game_mode_jump_force: 8.0,
            game_mode_sprint_multiplier: 1.8,
        }
    }

    pub fn sync_from_settings(&mut self, settings: &VoxelWorldSettings) {
        self.settings = settings.clone();
        if self.paint_material_index >= self.settings.materials.len()
            && !self.settings.materials.is_empty()
        {
            self.paint_material_index = self.settings.materials.len() - 1;
        }
    }

    pub fn snapshot_settings(&self) -> VoxelWorldSettings {
        self.settings.clone()
    }

    pub fn sync_rendering_from_resources(
        &mut self,
        shadow: &RendererShadowConfig,
        post_process: &PostProcessConfig,
        renderer_settings: &RendererSettings,
    ) {
        self.shadow_quality = match shadow.quality {
            RendererShadowQuality::Hard => ShadowQuality::Hard,
            RendererShadowQuality::PCF => ShadowQuality::Pcf,
            RendererShadowQuality::PCSS => ShadowQuality::Pcss,
        };
        self.pcss_light_size = shadow.light_size;

        self.taa_enabled = post_process.taa.enabled;
        self.gtao_enabled = post_process.gtao.intensity > 0.0;
        self.gtao_temporal = post_process.gtao.temporal_enabled;
        self.gtao_half_res = post_process.gtao.half_res;
        self.ssr_enabled = post_process.ssr.enabled;
        self.ssr_max_steps = post_process.ssr.max_steps;
        self.ssr_roughness_threshold = post_process.ssr.roughness_threshold;
        self.vol_fog_enabled = post_process.volumetric_fog.enabled;
        self.vol_fog_density = post_process.volumetric_fog.density;
        self.vol_fog_scattering = post_process.volumetric_fog.scattering;
        self.vol_fog_step_count = post_process.volumetric_fog.step_count;
        self.ibl_enabled = post_process.ibl.enabled;
        self.bloom_enabled = post_process.bloom.intensity > 0.0;
        self.tonemap_operator = match post_process.tonemap.operator {
            RendererToneMapOperator::AcesFilmic => TonemapOperator::Aces,
            RendererToneMapOperator::Reinhard => TonemapOperator::Reinhard,
            RendererToneMapOperator::AgX => TonemapOperator::AgX,
            RendererToneMapOperator::None => TonemapOperator::None,
        };
        self.tonemap_exposure = post_process.tonemap.exposure;

        self.gi_enabled = renderer_settings.global_illumination.enabled;
        self.reflections_enabled = renderer_settings.reflections.enabled;
        self.tracing_mode = tracing_mode_from_backend(
            renderer_settings.reflections.tracing_backend,
            renderer_settings.global_illumination.tracing_backend,
        );
        self.lighting_quality = lighting_quality_from_renderer(renderer_settings);
        self.debug_view = debug_view_from_renderer(renderer_settings.debug_view);
    }

    pub fn apply_rendering_to_resources(
        &self,
        shadow: &mut RendererShadowConfig,
        post_process: &mut PostProcessConfig,
        renderer_settings: &mut RendererSettings,
    ) {
        shadow.quality = match self.shadow_quality {
            ShadowQuality::Hard => RendererShadowQuality::Hard,
            ShadowQuality::Pcf => RendererShadowQuality::PCF,
            ShadowQuality::Pcss => RendererShadowQuality::PCSS,
        };
        shadow.light_size = self.pcss_light_size;

        post_process.taa.enabled = self.taa_enabled;
        post_process.gtao.intensity = if self.gtao_enabled {
            post_process.gtao.intensity.max(1.0)
        } else {
            0.0
        };
        post_process.gtao.temporal_enabled = self.gtao_temporal;
        post_process.gtao.half_res = self.gtao_half_res;
        post_process.ssr.enabled = self.ssr_enabled;
        post_process.ssr.max_steps = self.ssr_max_steps;
        post_process.ssr.roughness_threshold = self.ssr_roughness_threshold;
        post_process.volumetric_fog.enabled = self.vol_fog_enabled;
        post_process.volumetric_fog.density = self.vol_fog_density;
        post_process.volumetric_fog.scattering = self.vol_fog_scattering;
        post_process.volumetric_fog.step_count = self.vol_fog_step_count;
        post_process.ibl.enabled = self.ibl_enabled;
        post_process.bloom.intensity = if self.bloom_enabled {
            post_process.bloom.intensity.max(0.04)
        } else {
            0.0
        };
        post_process.tonemap.operator = match self.tonemap_operator {
            TonemapOperator::Aces => RendererToneMapOperator::AcesFilmic,
            TonemapOperator::Reinhard => RendererToneMapOperator::Reinhard,
            TonemapOperator::AgX => RendererToneMapOperator::AgX,
            TonemapOperator::None => RendererToneMapOperator::None,
        };
        post_process.tonemap.exposure = self.tonemap_exposure;

        renderer_settings.global_illumination.enabled = self.gi_enabled;
        renderer_settings.reflections.enabled = self.reflections_enabled;
        let tracing_backend = tracing_backend_from_mode(self.tracing_mode);
        renderer_settings.global_illumination.tracing_backend = tracing_backend;
        renderer_settings.reflections.tracing_backend = tracing_backend;
        renderer_settings.lighting_quality = lighting_quality_to_renderer(self.lighting_quality);
        renderer_settings.debug_view = debug_view_to_renderer(self.debug_view);
    }

    /// Build a `GameModeConfig` from the current panel state.
    pub fn game_mode_config(&self) -> forge_physics::GameModeConfig {
        use forge_physics::{CameraMode, GameModeConfig, PlayerClass, SpawnBehavior};
        GameModeConfig {
            gravity: glam::Vec3::new(
                self.game_mode_gravity[0],
                self.game_mode_gravity[1],
                self.game_mode_gravity[2],
            ),
            default_camera_mode: if self.game_mode_camera_mode == 0 {
                CameraMode::FirstPerson
            } else {
                CameraMode::ThirdPerson
            },
            spawn_behavior: match self.game_mode_spawn_behavior {
                1 => SpawnBehavior::AtEditorCamera,
                2 => SpawnBehavior::AtSpawnPoint,
                3 => SpawnBehavior::AtOrigin,
                _ => SpawnBehavior::Auto,
            },
            cursor_lock_on_play: self.game_mode_cursor_lock,
            show_crosshair: self.game_mode_show_crosshair,
            player_move_speed: self.game_mode_move_speed,
            player_jump_force: self.game_mode_jump_force,
            player_sprint_multiplier: self.game_mode_sprint_multiplier,
            player_class: PlayerClass::Default,
        }
    }

    /// Update panel state from an existing `GameModeConfig`.
    pub fn sync_from_game_mode_config(&mut self, config: &forge_physics::GameModeConfig) {
        use forge_physics::{CameraMode, SpawnBehavior};
        self.game_mode_gravity = [config.gravity.x, config.gravity.y, config.gravity.z];
        self.game_mode_camera_mode = if config.default_camera_mode == CameraMode::FirstPerson {
            0
        } else {
            1
        };
        self.game_mode_spawn_behavior = match config.spawn_behavior {
            SpawnBehavior::Auto => 0,
            SpawnBehavior::AtEditorCamera => 1,
            SpawnBehavior::AtSpawnPoint => 2,
            SpawnBehavior::AtOrigin => 3,
        };
        self.game_mode_cursor_lock = config.cursor_lock_on_play;
        self.game_mode_show_crosshair = config.show_crosshair;
        self.game_mode_move_speed = config.player_move_speed;
        self.game_mode_jump_force = config.player_jump_force;
        self.game_mode_sprint_multiplier = config.player_sprint_multiplier;
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("Voxel World");
        ui.separator();

        // ── Game Mode ──────────────────────────────────────────────
        egui::CollapsingHeader::new("Game Mode")
            .default_open(true)
            .show(ui, |ui| {
                ui.label("Gravity");
                ui.horizontal(|ui| {
                    ui.label("X:");
                    ui.add(egui::DragValue::new(&mut self.game_mode_gravity[0]).speed(0.1));
                    ui.label("Y:");
                    ui.add(egui::DragValue::new(&mut self.game_mode_gravity[1]).speed(0.1));
                    ui.label("Z:");
                    ui.add(egui::DragValue::new(&mut self.game_mode_gravity[2]).speed(0.1));
                });

                ui.separator();
                ui.label("Default Camera Mode");
                egui::ComboBox::from_id_salt("camera_mode")
                    .selected_text(match self.game_mode_camera_mode {
                        0 => "First Person",
                        _ => "Third Person",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.game_mode_camera_mode, 0, "First Person");
                        ui.selectable_value(&mut self.game_mode_camera_mode, 1, "Third Person");
                    });

                ui.label("Spawn Behavior");
                egui::ComboBox::from_id_salt("spawn_behavior")
                    .selected_text(match self.game_mode_spawn_behavior {
                        0 => "Auto",
                        1 => "At Editor Camera",
                        2 => "At Player Start",
                        3 => "At Origin",
                        _ => "Auto",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.game_mode_spawn_behavior, 0, "Auto");
                        ui.selectable_value(
                            &mut self.game_mode_spawn_behavior,
                            1,
                            "At Editor Camera",
                        );
                        ui.selectable_value(
                            &mut self.game_mode_spawn_behavior,
                            2,
                            "At Player Start",
                        );
                        ui.selectable_value(&mut self.game_mode_spawn_behavior, 3, "At Origin");
                    });

                ui.separator();
                ui.checkbox(&mut self.game_mode_cursor_lock, "Lock Cursor on Play");
                ui.checkbox(&mut self.game_mode_show_crosshair, "Show Crosshair");

                ui.separator();
                ui.label("Player Defaults");
                ui.add(
                    egui::Slider::new(&mut self.game_mode_move_speed, 1.0..=20.0)
                        .text("Move Speed"),
                );
                ui.add(
                    egui::Slider::new(&mut self.game_mode_jump_force, 1.0..=20.0)
                        .text("Jump Force"),
                );
                ui.add(
                    egui::Slider::new(&mut self.game_mode_sprint_multiplier, 1.0..=5.0)
                        .text("Sprint Multiplier"),
                );
            });

        ui.separator();

        egui::CollapsingHeader::new("Derived")
            .default_open(true)
            .show(ui, |ui| {
                ui.label(format!("Chunk Span: {:.1} units", 16.0));
                ui.label(format!(
                    "Chunk Resolution: {} samples",
                    self.settings.chunk_resolution()
                ));
                ui.label(format!(
                    "Effective Voxel Size: {:.3}",
                    self.settings.effective_voxel_scale()
                ));
                ui.label(format!(
                    "Vertical Chunks: {}",
                    self.settings.vertical_chunk_count()
                ));
                ui.label(format!(
                    "Estimated Chunk Count: {}",
                    self.settings.estimated_chunk_count()
                ));
            });

        ui.separator();

        egui::CollapsingHeader::new("Voxel Settings")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Meshing");
                    egui::ComboBox::from_id_salt("voxel_meshing_mode")
                        .selected_text(match self.settings.meshing_mode {
                            MeshingMode::Blocky => "Blocky",
                            MeshingMode::MarchingCubes => "Marching Cubes",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.settings.meshing_mode,
                                MeshingMode::Blocky,
                                "Blocky",
                            );
                            ui.selectable_value(
                                &mut self.settings.meshing_mode,
                                MeshingMode::MarchingCubes,
                                "Marching Cubes",
                            );
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Smoothness");
                    ui.add(egui::Slider::new(&mut self.settings.smoothness, 0.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Render Radius");
                    ui.add(
                        egui::DragValue::new(&mut self.settings.chunk_load_radius)
                            .range(0..=32)
                            .suffix(" chunks"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Voxel Size");
                    ui.add(
                        egui::Slider::new(&mut self.settings.voxel_size, 0.1..=2.0)
                            .text("detail only"),
                    );
                });
            });

        ui.separator();

        egui::CollapsingHeader::new("Generation")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Seed");
                    let mut seed_i64 = self.settings.world_gen.seed as i64;
                    if ui
                        .add(egui::DragValue::new(&mut seed_i64).speed(1.0))
                        .changed()
                    {
                        self.settings.world_gen.seed = seed_i64.max(0) as u64;
                    }
                    if ui.button("Random").clicked() {
                        self.settings.world_gen.seed = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|duration| duration.as_nanos() as u64)
                            .unwrap_or(42);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Sea Level");
                    ui.add(egui::DragValue::new(&mut self.settings.world_gen.sea_level));
                });
                ui.horizontal(|ui| {
                    ui.label("Base Height");
                    ui.add(egui::Slider::new(
                        &mut self.settings.world_gen.base_height,
                        0..=256,
                    ));
                });
                ui.horizontal(|ui| {
                    ui.label("Height Amplitude");
                    ui.add(egui::Slider::new(
                        &mut self.settings.world_gen.height_amplitude,
                        0..=128,
                    ));
                });
                ui.horizontal(|ui| {
                    ui.label("Terrain Frequency");
                    ui.add(
                        egui::DragValue::new(&mut self.settings.world_gen.terrain_frequency)
                            .speed(0.001)
                            .range(0.001..=1.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Terrain Octaves");
                    ui.add(
                        egui::DragValue::new(&mut self.settings.world_gen.terrain_octaves)
                            .range(1..=12),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Lacunarity");
                    ui.add(
                        egui::DragValue::new(&mut self.settings.world_gen.terrain_lacunarity)
                            .speed(0.05)
                            .range(1.0..=6.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Persistence");
                    ui.add(
                        egui::DragValue::new(&mut self.settings.world_gen.terrain_persistence)
                            .speed(0.01)
                            .range(0.0..=1.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Cave Frequency");
                    ui.add(
                        egui::DragValue::new(&mut self.settings.world_gen.cave_frequency)
                            .speed(0.001)
                            .range(0.0..=1.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Cave Threshold");
                    ui.add(egui::Slider::new(
                        &mut self.settings.world_gen.cave_threshold,
                        0.0..=1.0,
                    ));
                });
            });

        ui.separator();

        egui::CollapsingHeader::new("Biomes")
            .default_open(false)
            .show(ui, |ui| {
                let mut delete_index = None;
                for (index, biome) in self.settings.world_gen.biomes.iter_mut().enumerate() {
                    ui.push_id(("biome", index), |ui| {
                        egui::CollapsingHeader::new(format!("Biome {}", index + 1))
                            .default_open(index == 0)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Name");
                                    ui.text_edit_singleline(&mut biome.name);
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Surface Material");
                                    ui.add(
                                        egui::DragValue::new(&mut biome.surface_material)
                                            .range(0..=u16::MAX),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Sub Surface Material");
                                    ui.add(
                                        egui::DragValue::new(&mut biome.sub_surface_material)
                                            .range(0..=u16::MAX),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Tree Density");
                                    ui.add(egui::Slider::new(&mut biome.tree_density, 0.0..=1.0));
                                });
                                egui::CollapsingHeader::new("Tree Settings")
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        let tree_config = biome
                                            .tree_config
                                            .get_or_insert_with(TreeConfig::default);

                                        // Species dropdown
                                        ui.horizontal(|ui| {
                                            ui.label("Species");
                                            egui::ComboBox::from_id_salt(("tree_species", index))
                                                .selected_text(format!("{:?}", tree_config.species))
                                                .show_ui(ui, |ui| {
                                                    ui.selectable_value(
                                                        &mut tree_config.species,
                                                        TreeSpecies::Oak,
                                                        "Oak",
                                                    );
                                                    ui.selectable_value(
                                                        &mut tree_config.species,
                                                        TreeSpecies::Pine,
                                                        "Pine",
                                                    );
                                                    ui.selectable_value(
                                                        &mut tree_config.species,
                                                        TreeSpecies::Birch,
                                                        "Birch",
                                                    );
                                                    ui.selectable_value(
                                                        &mut tree_config.species,
                                                        TreeSpecies::Willow,
                                                        "Willow",
                                                    );
                                                    ui.selectable_value(
                                                        &mut tree_config.species,
                                                        TreeSpecies::Custom,
                                                        "Custom",
                                                    );
                                                });
                                        });

                                        // Trunk sliders
                                        ui.horizontal(|ui| {
                                            ui.label("Trunk Height");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.trunk_height[0],
                                                )
                                                .speed(0.1)
                                                .prefix("min: "),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.trunk_height[1],
                                                )
                                                .speed(0.1)
                                                .prefix("max: "),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Trunk Base Radius");
                                            ui.add(egui::Slider::new(
                                                &mut tree_config.trunk_base_radius,
                                                0.1..=2.0,
                                            ));
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Root Flare");
                                            ui.add(egui::Slider::new(
                                                &mut tree_config.root_flare_radius,
                                                0.0..=1.0,
                                            ));
                                        });

                                        // Branch sliders
                                        ui.horizontal(|ui| {
                                            ui.label("Branch Count");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.primary_branch_count[0],
                                                )
                                                .prefix("min: "),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.primary_branch_count[1],
                                                )
                                                .prefix("max: "),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Branch Angle");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.branch_angle[0],
                                                )
                                                .speed(1.0)
                                                .prefix("min: ")
                                                .suffix("\u{00b0}"),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.branch_angle[1],
                                                )
                                                .speed(1.0)
                                                .prefix("max: ")
                                                .suffix("\u{00b0}"),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Branch Length");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.branch_length[0],
                                                )
                                                .speed(0.1)
                                                .prefix("min: "),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.branch_length[1],
                                                )
                                                .speed(0.1)
                                                .prefix("max: "),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Max Branch Depth");
                                            ui.add(egui::Slider::new(
                                                &mut tree_config.max_branch_depth,
                                                0..=4,
                                            ));
                                        });

                                        // Leaf sliders
                                        ui.horizontal(|ui| {
                                            ui.label("Leaf Cluster Radius");
                                            ui.add(egui::Slider::new(
                                                &mut tree_config.leaf_cluster_radius,
                                                0.1..=4.0,
                                            ));
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Leaf Voxel Scale");
                                            ui.add(egui::Slider::new(
                                                &mut tree_config.leaf_voxel_scale,
                                                0.1..=1.0,
                                            ));
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Scale Range");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.scale_range[0],
                                                )
                                                .speed(0.05)
                                                .prefix("min: "),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut tree_config.scale_range[1],
                                                )
                                                .speed(0.05)
                                                .prefix("max: "),
                                            );
                                        });
                                    });
                                // TODO: Vegetation Settings UI (requires BiomeConfig.vegetation field)
                                ui.horizontal(|ui| {
                                    ui.label("Min Height");
                                    ui.add(egui::Slider::new(&mut biome.min_height, 0.0..=1.0));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Max Height");
                                    ui.add(egui::Slider::new(&mut biome.max_height, 0.0..=1.0));
                                });
                                if ui.button("Delete Biome").clicked() {
                                    delete_index = Some(index);
                                }
                            });
                    });
                }
                if let Some(index) = delete_index {
                    self.settings.world_gen.biomes.remove(index);
                }
                if ui.button("Add Biome").clicked() {
                    self.settings.world_gen.biomes.push(BiomeConfig::default());
                }
            });

        ui.separator();

        egui::CollapsingHeader::new("Ores")
            .default_open(false)
            .show(ui, |ui| {
                let mut delete_index = None;
                for (index, ore) in self.settings.world_gen.ores.iter_mut().enumerate() {
                    ui.push_id(("ore", index), |ui| {
                        egui::CollapsingHeader::new(format!("Ore {}", index + 1))
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Material Id");
                                    ui.add(
                                        egui::DragValue::new(&mut ore.material_id)
                                            .range(0..=u16::MAX),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Min Depth");
                                    ui.add(egui::DragValue::new(&mut ore.min_depth));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Max Depth");
                                    ui.add(egui::DragValue::new(&mut ore.max_depth));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Vein Size");
                                    ui.add(
                                        egui::DragValue::new(&mut ore.vein_size)
                                            .speed(0.01)
                                            .range(0.0..=1.0),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Frequency");
                                    ui.add(
                                        egui::DragValue::new(&mut ore.frequency)
                                            .speed(0.01)
                                            .range(0.0..=2.0),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Threshold");
                                    ui.add(egui::Slider::new(&mut ore.threshold, 0.0..=1.0));
                                });
                                if ui.button("Delete Ore").clicked() {
                                    delete_index = Some(index);
                                }
                            });
                    });
                }
                if let Some(index) = delete_index {
                    self.settings.world_gen.ores.remove(index);
                }
                if ui.button("Add Ore").clicked() {
                    self.settings.world_gen.ores.push(OreConfig {
                        material_id: VoxelMaterialId::STONE.0,
                        min_depth: 0,
                        max_depth: 32,
                        vein_size: 0.05,
                        frequency: 0.1,
                        threshold: 0.75,
                    });
                }
            });

        ui.separator();

        egui::CollapsingHeader::new("Voxel Physics")
            .default_open(false)
            .show(ui, |ui| {
                ui.checkbox(&mut self.settings.physics.enabled, "Enable Physics");

                if self.settings.physics.enabled {
                    ui.horizontal(|ui| {
                        ui.label("Max Evaluations/Tick");
                        ui.add(egui::Slider::new(
                            &mut self.settings.physics.max_evaluations_per_tick,
                            64..=4096,
                        ));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Max Collapses/Tick");
                        ui.add(egui::Slider::new(
                            &mut self.settings.physics.max_collapses_per_tick,
                            8..=512,
                        ));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Tick Interval");
                        ui.add(egui::Slider::new(
                            &mut self.settings.physics.tick_interval,
                            1..=10,
                        ));
                    });
                    ui.checkbox(
                        &mut self.settings.physics.validate_tree_placement,
                        "Validate Tree Placement",
                    );
                }
            });

        ui.separator();

        // ── Shadow Quality ──────────────────────────────────────────
        egui::CollapsingHeader::new("Shadow Quality")
            .default_open(false)
            .show(ui, |ui| {
                // TODO: Wire shadow_quality / pcss_light_size to the renderer.
                ui.horizontal(|ui| {
                    ui.label("Filter");
                    egui::ComboBox::from_id_salt("shadow_quality")
                        .selected_text(self.shadow_quality.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.shadow_quality,
                                ShadowQuality::Hard,
                                ShadowQuality::Hard.label(),
                            );
                            ui.selectable_value(
                                &mut self.shadow_quality,
                                ShadowQuality::Pcf,
                                ShadowQuality::Pcf.label(),
                            );
                            ui.selectable_value(
                                &mut self.shadow_quality,
                                ShadowQuality::Pcss,
                                ShadowQuality::Pcss.label(),
                            );
                        });
                });
                if self.shadow_quality == ShadowQuality::Pcss {
                    ui.horizontal(|ui| {
                        ui.label("Light Size");
                        ui.add(
                            egui::Slider::new(&mut self.pcss_light_size, 0.001..=0.1)
                                .logarithmic(true),
                        );
                    });
                }
            });

        ui.separator();

        // ── Post Process ────────────────────────────────────────────
        egui::CollapsingHeader::new("Post Process")
            .default_open(false)
            .show(ui, |ui| {
                // TODO: Wire all post-process toggles to PostProcessConfig / renderer.

                // ── TAA ─────────────────────────────────────────────
                ui.checkbox(&mut self.taa_enabled, "Temporal Anti-Aliasing");

                ui.separator();

                // ── GTAO ────────────────────────────────────────────
                ui.checkbox(&mut self.gtao_enabled, "Ambient Occlusion (GTAO)");
                if self.gtao_enabled {
                    ui.indent("gtao_opts", |ui| {
                        ui.checkbox(&mut self.gtao_temporal, "Temporal Filter");
                        ui.checkbox(&mut self.gtao_half_res, "Half Resolution");
                    });
                }

                ui.separator();

                // ── SSR ─────────────────────────────────────────────
                ui.checkbox(&mut self.ssr_enabled, "Screen-Space Reflections");
                if self.ssr_enabled {
                    ui.indent("ssr_opts", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Max Steps");
                            ui.add(egui::Slider::new(&mut self.ssr_max_steps, 8..=256));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Roughness Threshold");
                            ui.add(egui::Slider::new(
                                &mut self.ssr_roughness_threshold,
                                0.0..=1.0,
                            ));
                        });
                    });
                }

                ui.separator();

                // ── Volumetric Fog ──────────────────────────────────
                ui.checkbox(&mut self.vol_fog_enabled, "Volumetric Fog");
                if self.vol_fog_enabled {
                    ui.indent("vol_fog_opts", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Density");
                            ui.add(
                                egui::Slider::new(&mut self.vol_fog_density, 0.0..=1.0)
                                    .logarithmic(true),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("Scattering");
                            ui.add(egui::Slider::new(&mut self.vol_fog_scattering, 0.0..=1.0));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Step Count");
                            ui.add(egui::Slider::new(&mut self.vol_fog_step_count, 8..=256));
                        });
                    });
                }

                ui.separator();

                // ── IBL ─────────────────────────────────────────────
                ui.checkbox(&mut self.ibl_enabled, "Image-Based Lighting");

                // ── Bloom ───────────────────────────────────────────
                ui.checkbox(&mut self.bloom_enabled, "Bloom");

                ui.separator();

                // ── Tone-mapping ────────────────────────────────────
                ui.horizontal(|ui| {
                    ui.label("Tonemap");
                    egui::ComboBox::from_id_salt("tonemap_op")
                        .selected_text(self.tonemap_operator.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.tonemap_operator,
                                TonemapOperator::Aces,
                                TonemapOperator::Aces.label(),
                            );
                            ui.selectable_value(
                                &mut self.tonemap_operator,
                                TonemapOperator::Reinhard,
                                TonemapOperator::Reinhard.label(),
                            );
                            ui.selectable_value(
                                &mut self.tonemap_operator,
                                TonemapOperator::AgX,
                                TonemapOperator::AgX.label(),
                            );
                            ui.selectable_value(
                                &mut self.tonemap_operator,
                                TonemapOperator::None,
                                TonemapOperator::None.label(),
                            );
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Exposure");
                    ui.add(
                        egui::Slider::new(&mut self.tonemap_exposure, 0.1..=10.0).logarithmic(true),
                    );
                });
            });

        ui.separator();

        egui::CollapsingHeader::new("Renderer")
            .default_open(false)
            .show(ui, |ui| {
                ui.checkbox(&mut self.gi_enabled, "Global Illumination");
                ui.checkbox(&mut self.reflections_enabled, "Glossy Reflections");

                ui.horizontal(|ui| {
                    ui.label("Tracing");
                    egui::ComboBox::from_id_salt("tracing_mode")
                        .selected_text(self.tracing_mode.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.tracing_mode,
                                TracingMode::ScreenOnly,
                                TracingMode::ScreenOnly.label(),
                            );
                            ui.selectable_value(
                                &mut self.tracing_mode,
                                TracingMode::Software,
                                TracingMode::Software.label(),
                            );
                            ui.selectable_value(
                                &mut self.tracing_mode,
                                TracingMode::Hybrid,
                                TracingMode::Hybrid.label(),
                            );
                            ui.selectable_value(
                                &mut self.tracing_mode,
                                TracingMode::Hardware,
                                TracingMode::Hardware.label(),
                            );
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("Lighting");
                    egui::ComboBox::from_id_salt("lighting_quality")
                        .selected_text(self.lighting_quality.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.lighting_quality,
                                LightingQualityPreset::Low,
                                LightingQualityPreset::Low.label(),
                            );
                            ui.selectable_value(
                                &mut self.lighting_quality,
                                LightingQualityPreset::Medium,
                                LightingQualityPreset::Medium.label(),
                            );
                            ui.selectable_value(
                                &mut self.lighting_quality,
                                LightingQualityPreset::High,
                                LightingQualityPreset::High.label(),
                            );
                            ui.selectable_value(
                                &mut self.lighting_quality,
                                LightingQualityPreset::Cinematic,
                                LightingQualityPreset::Cinematic.label(),
                            );
                        });
                });

                ui.horizontal(|ui| {
                    ui.label("Debug View");
                    egui::ComboBox::from_id_salt("renderer_debug_view")
                        .selected_text(self.debug_view.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::None,
                                DebugViewMode::None.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::GBufferAlbedo,
                                DebugViewMode::GBufferAlbedo.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::GBufferNormal,
                                DebugViewMode::GBufferNormal.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::GBufferMaterial,
                                DebugViewMode::GBufferMaterial.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::MotionVectors,
                                DebugViewMode::MotionVectors.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::SdfCoverage,
                                DebugViewMode::SdfCoverage.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::TerrainDistance,
                                DebugViewMode::TerrainDistance.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::SurfaceCache,
                                DebugViewMode::SurfaceCache.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::RadianceCache,
                                DebugViewMode::RadianceCache.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::ReflectionConfidence,
                                DebugViewMode::ReflectionConfidence.label(),
                            );
                            ui.selectable_value(
                                &mut self.debug_view,
                                DebugViewMode::TraceSource,
                                DebugViewMode::TraceSource.label(),
                            );
                        });
                });
            });

        ui.separator();

        egui::CollapsingHeader::new("Sculpt Tools")
            .default_open(false)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tool in SculptTool::all() {
                        let selected = self.active_tool == Some(*tool);
                        if ui.selectable_label(selected, tool.label()).clicked() {
                            self.active_tool = if selected { None } else { Some(*tool) };
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Brush Size");
                    ui.add(egui::Slider::new(&mut self.brush_size, 0.5..=20.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Brush Strength");
                    ui.add(egui::Slider::new(&mut self.brush_strength, 0.01..=1.0));
                });
            });

        ui.separator();

        egui::CollapsingHeader::new("Edits")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Add Set").clicked() {
                        self.settings.edits.push(VoxelEditOp::SetVoxel {
                            pos: [0, 0, 0],
                            material: "Stone".into(),
                            density: 1.0,
                        });
                    }
                    if ui.button("Add Fill").clicked() {
                        self.settings.edits.push(VoxelEditOp::FillRegion {
                            min: [0, 0, 0],
                            max: [4, 4, 4],
                            material: "Stone".into(),
                            density: 1.0,
                        });
                    }
                    if ui.button("Add Sphere").clicked() {
                        self.settings.edits.push(VoxelEditOp::SculptSphere {
                            center: [8.0, 8.0, 8.0],
                            radius: 4.0,
                            material: "Stone".into(),
                            density: 1.0,
                        });
                    }
                });

                let mut delete_index = None;
                for (index, edit) in self.settings.edits.iter_mut().enumerate() {
                    ui.push_id(("edit", index), |ui| {
                        egui::CollapsingHeader::new(match edit {
                            VoxelEditOp::SetVoxel { .. } => format!("Set {}", index + 1),
                            VoxelEditOp::FillRegion { .. } => format!("Fill {}", index + 1),
                            VoxelEditOp::SculptSphere { .. } => format!("Sphere {}", index + 1),
                        })
                        .default_open(false)
                        .show(ui, |ui| {
                            match edit {
                                VoxelEditOp::SetVoxel {
                                    pos,
                                    material,
                                    density,
                                } => {
                                    edit_i32_triplet(ui, "Position", pos);
                                    edit_material(ui, material);
                                    ui.horizontal(|ui| {
                                        ui.label("Density");
                                        ui.add(egui::Slider::new(density, 0.0..=1.0));
                                    });
                                }
                                VoxelEditOp::FillRegion {
                                    min,
                                    max,
                                    material,
                                    density,
                                } => {
                                    edit_i32_triplet(ui, "Min", min);
                                    edit_i32_triplet(ui, "Max", max);
                                    edit_material(ui, material);
                                    ui.horizontal(|ui| {
                                        ui.label("Density");
                                        ui.add(egui::Slider::new(density, 0.0..=1.0));
                                    });
                                }
                                VoxelEditOp::SculptSphere {
                                    center,
                                    radius,
                                    material,
                                    density,
                                } => {
                                    edit_f32_triplet(ui, "Center", center);
                                    ui.horizontal(|ui| {
                                        ui.label("Radius");
                                        ui.add(
                                            egui::DragValue::new(radius)
                                                .speed(0.1)
                                                .range(0.0..=256.0),
                                        );
                                    });
                                    edit_material(ui, material);
                                    ui.horizontal(|ui| {
                                        ui.label("Density");
                                        ui.add(egui::Slider::new(density, 0.0..=1.0));
                                    });
                                }
                            }
                            if ui.button("Delete Edit").clicked() {
                                delete_index = Some(index);
                            }
                        });
                    });
                }
                if let Some(index) = delete_index {
                    self.settings.edits.remove(index);
                }
            });

        ui.separator();

        egui::CollapsingHeader::new("Materials")
            .default_open(false)
            .show(ui, |ui| {
                let mut delete_index = None;
                for (index, material) in self.settings.materials.iter_mut().enumerate() {
                    ui.push_id(("material", index), |ui| {
                        egui::CollapsingHeader::new(material.name.clone())
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Name");
                                    ui.text_edit_singleline(&mut material.name);
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Color");
                                    ui.color_edit_button_rgb(&mut material.color);
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Hardness");
                                    ui.add(
                                        egui::DragValue::new(&mut material.hardness)
                                            .speed(0.1)
                                            .range(0.0..=10.0),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Rarity");
                                    ui.add(egui::Slider::new(&mut material.rarity, 0.0..=1.0));
                                });
                                ui.checkbox(&mut material.emissive, "Emissive");
                                ui.checkbox(&mut material.transparent, "Transparent");

                                ui.separator();
                                ui.label("PBR Properties");

                                ui.horizontal(|ui| {
                                    ui.label("Roughness");
                                    ui.add(egui::Slider::new(&mut material.roughness, 0.0..=1.0));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Metallic");
                                    ui.add(egui::Slider::new(&mut material.metallic, 0.0..=1.0));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Texture Scale");
                                    ui.add(
                                        egui::DragValue::new(&mut material.texture_scale)
                                            .speed(0.1)
                                            .range(0.01..=10.0),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Detail Fade Start");
                                    ui.add(
                                        egui::DragValue::new(&mut material.detail_fade_start)
                                            .speed(1.0)
                                            .range(1.0..=200.0),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Detail Fade End");
                                    ui.add(
                                        egui::DragValue::new(&mut material.detail_fade_end)
                                            .speed(1.0)
                                            .range(1.0..=500.0),
                                    );
                                });

                                ui.separator();
                                ui.label("Textures");

                                // Albedo texture
                                ui.horizontal(|ui| {
                                    let display = material
                                        .albedo_texture
                                        .as_ref()
                                        .and_then(|p| std::path::Path::new(p).file_name())
                                        .map(|f| f.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "None".to_string());
                                    ui.label("Albedo:");
                                    ui.label(&display);
                                    if ui.button("Browse...").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .add_filter(
                                                "Images",
                                                &["png", "jpg", "jpeg", "tga", "bmp"],
                                            )
                                            .set_title("Select Albedo Texture")
                                            .pick_file()
                                        {
                                            material.albedo_texture =
                                                Some(path.to_string_lossy().to_string());
                                        }
                                    }
                                    if material.albedo_texture.is_some() && ui.button("X").clicked()
                                    {
                                        material.albedo_texture = None;
                                    }
                                });

                                // Normal texture
                                ui.horizontal(|ui| {
                                    let display = material
                                        .normal_texture
                                        .as_ref()
                                        .and_then(|p| std::path::Path::new(p).file_name())
                                        .map(|f| f.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "None".to_string());
                                    ui.label("Normal:");
                                    ui.label(&display);
                                    if ui.button("Browse...").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .add_filter(
                                                "Images",
                                                &["png", "jpg", "jpeg", "tga", "bmp"],
                                            )
                                            .set_title("Select Normal Map")
                                            .pick_file()
                                        {
                                            material.normal_texture =
                                                Some(path.to_string_lossy().to_string());
                                        }
                                    }
                                    if material.normal_texture.is_some() && ui.button("X").clicked()
                                    {
                                        material.normal_texture = None;
                                    }
                                });

                                // ARM texture
                                ui.horizontal(|ui| {
                                    let display = material
                                        .roughness_metallic_texture
                                        .as_ref()
                                        .and_then(|p| std::path::Path::new(p).file_name())
                                        .map(|f| f.to_string_lossy().to_string())
                                        .unwrap_or_else(|| "None".to_string());
                                    ui.label("Rough/Metal:");
                                    ui.label(&display);
                                    if ui.button("Browse...").clicked() {
                                        if let Some(path) = rfd::FileDialog::new()
                                            .add_filter(
                                                "Images",
                                                &["png", "jpg", "jpeg", "tga", "bmp"],
                                            )
                                            .set_title("Select Roughness/Metallic Texture")
                                            .pick_file()
                                        {
                                            material.roughness_metallic_texture =
                                                Some(path.to_string_lossy().to_string());
                                        }
                                    }
                                    if material.roughness_metallic_texture.is_some()
                                        && ui.button("X").clicked()
                                    {
                                        material.roughness_metallic_texture = None;
                                    }
                                });

                                if ui.button("Delete Material").clicked() {
                                    delete_index = Some(index);
                                }
                            });
                    });
                }

                if let Some(index) = delete_index {
                    self.settings.materials.remove(index);
                }

                ui.separator();
                ui.label("Add Material");
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut self.add_material_name);
                });
                ui.horizontal(|ui| {
                    ui.label("Color");
                    ui.color_edit_button_rgb(&mut self.add_material_color);
                });
                if ui.button("Add Material").clicked() && !self.add_material_name.trim().is_empty()
                {
                    let next_id = self
                        .settings
                        .materials
                        .iter()
                        .map(|material| material.id.0)
                        .max()
                        .unwrap_or(0)
                        .saturating_add(1);
                    self.settings.materials.push(VoxelMaterial {
                        id: VoxelMaterialId(next_id),
                        name: self.add_material_name.trim().to_string(),
                        color: self.add_material_color,
                        hardness: 1.0,
                        rarity: 0.0,
                        emissive: false,
                        transparent: false,
                        albedo_texture: None,
                        normal_texture: None,
                        roughness_metallic_texture: None,
                        texture_scale: 1.0,
                        roughness: 0.8,
                        metallic: 0.0,
                        detail_fade_start: 32.0,
                        detail_fade_end: 64.0,
                    });
                    self.add_material_name.clear();
                    self.add_material_color = [0.5, 0.5, 0.5];
                }
            });

        ui.separator();
        if ui.button("Generate World").clicked() {
            self.generate_requested = true;
        }
    }
}

impl Default for WorldPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn edit_i32_triplet(ui: &mut egui::Ui, label: &str, value: &mut [i32; 3]) {
    ui.horizontal(|ui| {
        ui.label(label);
        for axis in value.iter_mut() {
            ui.add(egui::DragValue::new(axis));
        }
    });
}

fn edit_f32_triplet(ui: &mut egui::Ui, label: &str, value: &mut [f32; 3]) {
    ui.horizontal(|ui| {
        ui.label(label);
        for axis in value.iter_mut() {
            ui.add(egui::DragValue::new(axis).speed(0.1));
        }
    });
}

fn edit_material(ui: &mut egui::Ui, material: &mut String) {
    ui.horizontal(|ui| {
        ui.label("Material");
        ui.text_edit_singleline(material);
    });
}
