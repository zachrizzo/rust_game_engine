//! Settings panel — rendering, environment, and game mode settings.

use crate::panels::helpers::{
    apply_deferred_delete, checkbox_with_options, labeled_color_row, labeled_drag_row,
    labeled_slider_row, selectable_enum_combo, themed_collapsing_header,
};
use crate::theme;
use forge_physics::{GameModeConfig, PlayerClass, SpawnBehavior, character_controller::CameraMode};
use forge_postprocess::{PostProcessConfig, ToneMapOperator as RendererToneMapOperator};
use forge_renderer::{
    RendererDebugView, RendererSettings, ShadowConfig as RendererShadowConfig,
    ShadowQuality as RendererShadowQuality, TracingBackend,
};
use tracing::warn;

/// Shadow filtering quality preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShadowQuality {
    Hard = 0,
    #[default]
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
}

/// Tone-mapping operator selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TonemapOperator {
    #[default]
    Aces = 0,
    Reinhard = 1,
    AgX = 2,
    None = 3,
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

    pub fn from_index(i: u32) -> Self {
        match i {
            0 => Self::Aces,
            1 => Self::Reinhard,
            2 => Self::AgX,
            _ => Self::None,
        }
    }
}

/// GI mode selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GiMode {
    ScreenOnly = 0,
    Software = 1,
    #[default]
    Hybrid = 2,
    Hardware = 3,
}

impl GiMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::ScreenOnly => "Screen Only",
            Self::Software => "Software",
            Self::Hybrid => "Hybrid",
            Self::Hardware => "Hardware",
        }
    }

    pub fn from_index(i: u32) -> Self {
        match i {
            0 => Self::ScreenOnly,
            1 => Self::Software,
            3 => Self::Hardware,
            _ => Self::Hybrid,
        }
    }
}

/// Debug view mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DebugViewMode {
    #[default]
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
    pub fn label(&self) -> &'static str {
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

    pub fn all() -> &'static [DebugViewMode] {
        &[
            Self::None,
            Self::GBufferAlbedo,
            Self::GBufferNormal,
            Self::GBufferMaterial,
            Self::MotionVectors,
            Self::SdfCoverage,
            Self::TerrainDistance,
            Self::SurfaceCache,
            Self::RadianceCache,
            Self::ReflectionConfidence,
            Self::TraceSource,
        ]
    }
}

/// Settings panel state — shown when Settings mode is active.
pub struct SettingsPanel {
    // ── Rendering settings ──────────────────────────────────────────
    pub shadow_quality: ShadowQuality,
    pub pcss_light_size: f32,
    pub taa_enabled: bool,
    pub gtao_enabled: bool,
    pub gtao_radius: f32,
    pub gtao_intensity: f32,
    pub ssr_enabled: bool,
    pub ssr_max_steps: u32,
    pub bloom_enabled: bool,
    pub bloom_threshold: f32,
    pub bloom_intensity: f32,
    pub volumetric_fog_enabled: bool,
    pub volumetric_fog_density: f32,
    pub tonemap_operator: TonemapOperator,
    pub gi_mode: GiMode,
    pub debug_view: DebugViewMode,
    pub ibl_enabled: bool,

    // ── Environment settings ────────────────────────────────────────
    pub sky_enabled: bool,
    pub time_of_day: f32,
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub fog_enabled: bool,
    pub fog_density: f32,
    pub fog_color: [f32; 3],
    pub ambient_color: [f32; 3],
    pub ambient_intensity: f32,

    // ── Game mode settings ──────────────────────────────────────────
    pub game_mode: GameModeConfig,
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self {
            // Rendering defaults
            shadow_quality: ShadowQuality::default(),
            pcss_light_size: 0.02,
            taa_enabled: false,
            gtao_enabled: false,
            gtao_radius: 1.5,
            gtao_intensity: 1.0,
            ssr_enabled: false,
            ssr_max_steps: 64,
            bloom_enabled: false,
            bloom_threshold: 1.0,
            bloom_intensity: 0.04,
            volumetric_fog_enabled: false,
            volumetric_fog_density: 0.02,
            tonemap_operator: TonemapOperator::default(),
            gi_mode: GiMode::default(),
            debug_view: DebugViewMode::default(),
            ibl_enabled: false,

            // Environment defaults
            sky_enabled: true,
            time_of_day: 12.0,
            sun_color: [1.0, 0.95, 0.85],
            sun_intensity: 1.0,
            fog_enabled: false,
            fog_density: 0.01,
            fog_color: [0.7, 0.75, 0.8],
            ambient_color: [0.6, 0.7, 0.9],
            ambient_intensity: 0.35,

            // Game mode defaults
            game_mode: GameModeConfig::default(),
        }
    }
}

impl SettingsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    // ── Sync methods ──────────────────────────────────────────────

    /// Sync panel state FROM world resources (called each frame before rendering UI).
    pub fn sync_from_resources(
        &mut self,
        shadow: &RendererShadowConfig,
        post_process: &PostProcessConfig,
        renderer_settings: &RendererSettings,
    ) {
        // Shadow quality
        self.shadow_quality = match shadow.quality {
            RendererShadowQuality::Hard => ShadowQuality::Hard,
            RendererShadowQuality::PCF => ShadowQuality::Pcf,
            RendererShadowQuality::PCSS => ShadowQuality::Pcss,
        };
        self.pcss_light_size = shadow.light_size;

        // Post-process toggles
        self.taa_enabled = post_process.taa.enabled;
        self.gtao_enabled = post_process.gtao.intensity > 0.0;
        if self.gtao_enabled {
            self.gtao_intensity = post_process.gtao.intensity;
        }
        self.ssr_enabled = post_process.ssr.enabled;
        self.ssr_max_steps = post_process.ssr.max_steps;
        self.bloom_enabled = post_process.bloom.intensity > 0.0;
        if self.bloom_enabled {
            self.bloom_intensity = post_process.bloom.intensity;
        }
        self.volumetric_fog_enabled = post_process.volumetric_fog.enabled;
        self.volumetric_fog_density = post_process.volumetric_fog.density;
        self.ibl_enabled = post_process.ibl.enabled;
        self.tonemap_operator = match post_process.tonemap.operator {
            RendererToneMapOperator::AcesFilmic => TonemapOperator::Aces,
            RendererToneMapOperator::Reinhard => TonemapOperator::Reinhard,
            RendererToneMapOperator::AgX => TonemapOperator::AgX,
            RendererToneMapOperator::None => TonemapOperator::None,
        };

        // GI mode — derived from tracing backends
        self.gi_mode = match (
            renderer_settings.global_illumination.tracing_backend,
            renderer_settings.reflections.tracing_backend,
        ) {
            (TracingBackend::ScreenOnly, TracingBackend::ScreenOnly) => GiMode::ScreenOnly,
            (TracingBackend::Software, TracingBackend::Software) => GiMode::Software,
            (TracingBackend::Hardware, TracingBackend::Hardware) => GiMode::Hardware,
            _ => GiMode::Hybrid,
        };

        // Debug view
        self.debug_view = renderer_settings.debug_view.into();
    }

    /// Write panel state TO world resources (called each frame after UI changes).
    pub fn apply_to_resources(
        &self,
        shadow: &mut RendererShadowConfig,
        post_process: &mut PostProcessConfig,
        renderer_settings: &mut RendererSettings,
    ) {
        // Shadow quality
        shadow.quality = match self.shadow_quality {
            ShadowQuality::Hard => RendererShadowQuality::Hard,
            ShadowQuality::Pcf => RendererShadowQuality::PCF,
            ShadowQuality::Pcss => RendererShadowQuality::PCSS,
        };
        shadow.light_size = self.pcss_light_size;

        // Post-process
        post_process.taa.enabled = self.taa_enabled;
        post_process.gtao.intensity = if self.gtao_enabled {
            self.gtao_intensity.max(0.01)
        } else {
            0.0
        };
        post_process.ssr.enabled = self.ssr_enabled;
        post_process.ssr.max_steps = self.ssr_max_steps;
        post_process.bloom.intensity = if self.bloom_enabled {
            self.bloom_intensity.max(0.001)
        } else {
            0.0
        };
        post_process.bloom.threshold = self.bloom_threshold;
        post_process.volumetric_fog.enabled = self.volumetric_fog_enabled;
        post_process.volumetric_fog.density = self.volumetric_fog_density;
        post_process.ibl.enabled = self.ibl_enabled;
        post_process.tonemap.operator = match self.tonemap_operator {
            TonemapOperator::Aces => RendererToneMapOperator::AcesFilmic,
            TonemapOperator::Reinhard => RendererToneMapOperator::Reinhard,
            TonemapOperator::AgX => RendererToneMapOperator::AgX,
            TonemapOperator::None => RendererToneMapOperator::None,
        };

        // GI mode → tracing backends
        let backend = match self.gi_mode {
            GiMode::ScreenOnly => TracingBackend::ScreenOnly,
            GiMode::Software => TracingBackend::Software,
            GiMode::Hybrid => TracingBackend::Hybrid,
            GiMode::Hardware => TracingBackend::Hardware,
        };
        renderer_settings.global_illumination.tracing_backend = backend;
        renderer_settings.reflections.tracing_backend = backend;

        // Debug view
        renderer_settings.debug_view = self.debug_view.into();
    }

    /// Build a `GameModeConfig` from the current panel state.
    pub fn game_mode_config(&self) -> GameModeConfig {
        self.game_mode.clone()
    }

    /// Update panel state from an existing `GameModeConfig`.
    pub fn sync_from_game_mode_config(&mut self, config: &GameModeConfig) {
        self.game_mode = config.clone();
    }

    /// Render the settings panel UI.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.game_mode_section(ui);
            ui.add_space(4.0);
            self.rendering_section(ui);
            ui.add_space(4.0);
            self.environment_section(ui);
        });
    }

    // ── Rendering ───────────────────────────────────────────────────

    fn rendering_section(&mut self, ui: &mut egui::Ui) {
        themed_collapsing_header("Rendering")
            .default_open(true)
            .show(ui, |ui| {
                // Shadow Quality
                selectable_enum_combo(
                    ui,
                    "Shadow Quality",
                    "settings_shadow_quality",
                    &mut self.shadow_quality,
                    &[
                        (ShadowQuality::Hard, "Hard"),
                        (ShadowQuality::Pcf, "PCF"),
                        (ShadowQuality::Pcss, "PCSS"),
                    ],
                );

                // PCSS Light Size (only when PCSS is selected)
                if self.shadow_quality == ShadowQuality::Pcss {
                    labeled_slider_row(
                        ui,
                        "PCSS Light Size",
                        egui::Slider::new(&mut self.pcss_light_size, 0.001..=0.1)
                            .logarithmic(true),
                    );
                }

                ui.separator();

                // TAA
                ui.checkbox(&mut self.taa_enabled, "Temporal Anti-Aliasing");

                ui.separator();

                // GTAO
                checkbox_with_options(
                    ui,
                    "Ambient Occlusion (GTAO)",
                    "settings_gtao_opts",
                    &mut self.gtao_enabled,
                    |ui| {
                        labeled_slider_row(
                            ui,
                            "Radius",
                            egui::Slider::new(&mut self.gtao_radius, 0.1..=5.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Intensity",
                            egui::Slider::new(&mut self.gtao_intensity, 0.0..=3.0),
                        );
                    },
                );

                ui.separator();

                // SSR
                checkbox_with_options(
                    ui,
                    "Screen-Space Reflections",
                    "settings_ssr_opts",
                    &mut self.ssr_enabled,
                    |ui| {
                        labeled_slider_row(
                            ui,
                            "Max Steps",
                            egui::Slider::new(&mut self.ssr_max_steps, 8..=256),
                        );
                    },
                );

                ui.separator();

                // Bloom
                checkbox_with_options(
                    ui,
                    "Bloom",
                    "settings_bloom_opts",
                    &mut self.bloom_enabled,
                    |ui| {
                        labeled_slider_row(
                            ui,
                            "Threshold",
                            egui::Slider::new(&mut self.bloom_threshold, 0.0..=5.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Intensity",
                            egui::Slider::new(&mut self.bloom_intensity, 0.0..=1.0),
                        );
                    },
                );

                ui.separator();

                // Volumetric Fog
                checkbox_with_options(
                    ui,
                    "Volumetric Fog",
                    "settings_vol_fog_opts",
                    &mut self.volumetric_fog_enabled,
                    |ui| {
                        labeled_slider_row(
                            ui,
                            "Density",
                            egui::Slider::new(&mut self.volumetric_fog_density, 0.001..=1.0)
                                .logarithmic(true),
                        );
                    },
                );

                ui.separator();

                // Tone Mapping
                selectable_enum_combo(
                    ui,
                    "Tone Mapping",
                    "settings_tonemap_op",
                    &mut self.tonemap_operator,
                    &[
                        (TonemapOperator::Aces, "ACES"),
                        (TonemapOperator::Reinhard, "Reinhard"),
                        (TonemapOperator::AgX, "AgX"),
                        (TonemapOperator::None, "None (Linear)"),
                    ],
                );

                ui.separator();

                // GI Mode
                selectable_enum_combo(
                    ui,
                    "GI Mode",
                    "settings_gi_mode",
                    &mut self.gi_mode,
                    &[
                        (GiMode::ScreenOnly, "Screen Only"),
                        (GiMode::Software, "Software"),
                        (GiMode::Hybrid, "Hybrid"),
                        (GiMode::Hardware, "Hardware"),
                    ],
                );

                ui.separator();

                // IBL
                ui.checkbox(&mut self.ibl_enabled, "Image-Based Lighting");

                ui.separator();

                // Debug View
                selectable_enum_combo(
                    ui,
                    "Debug View",
                    "settings_debug_view",
                    &mut self.debug_view,
                    &DebugViewMode::all()
                        .iter()
                        .map(|m| (*m, m.label()))
                        .collect::<Vec<_>>(),
                );
            });
    }

    // ── Environment ─────────────────────────────────────────────────

    fn environment_section(&mut self, ui: &mut egui::Ui) {
        themed_collapsing_header("Environment")
            .default_open(true)
            .show(ui, |ui| {
                // Sky
                ui.checkbox(&mut self.sky_enabled, "Sky Enabled");
                if self.sky_enabled {
                    labeled_slider_row(
                        ui,
                        "Time of Day",
                        egui::Slider::new(&mut self.time_of_day, 0.0..=24.0).suffix("h"),
                    );
                }

                ui.separator();

                // Sun
                labeled_color_row(ui, "Sun Color", &mut self.sun_color);
                labeled_slider_row(
                    ui,
                    "Sun Intensity",
                    egui::Slider::new(&mut self.sun_intensity, 0.0..=10.0),
                );

                ui.separator();

                // Fog
                checkbox_with_options(
                    ui,
                    "Fog Enabled",
                    "settings_env_fog",
                    &mut self.fog_enabled,
                    |ui| {
                        labeled_slider_row(
                            ui,
                            "Density",
                            egui::Slider::new(&mut self.fog_density, 0.0001..=1.0)
                                .logarithmic(true),
                        );
                        labeled_color_row(ui, "Color", &mut self.fog_color);
                    },
                );

                ui.separator();

                // Ambient
                labeled_color_row(ui, "Ambient Color", &mut self.ambient_color);
                labeled_slider_row(
                    ui,
                    "Ambient Intensity",
                    egui::Slider::new(&mut self.ambient_intensity, 0.0..=2.0),
                );
            });
    }

    // ── Game Mode ───────────────────────────────────────────────────

    fn game_mode_section(&mut self, ui: &mut egui::Ui) {
        themed_collapsing_header("Game Mode")
            .default_open(true)
            .show(ui, |ui| {
            // ── Player Classes ────────────────────────────────────
            ui.label(egui::RichText::new("Player Classes").strong());
            ui.add_space(2.0);

            let mut remove_index: Option<usize> = None;
            let bp_count = self.game_mode.player_classes.len();

            // Snapshot old names so we can detect renames.
            let old_names: Vec<String> = self
                .game_mode
                .player_classes
                .iter()
                .map(|bp| bp.name.clone())
                .collect();

            for i in 0..bp_count {
                let bp_id = format!("settings_bp_{}", i);
                let bp_header = egui::CollapsingHeader::new(
                    egui::RichText::new(format!(
                        "{}{}",
                        self.game_mode.player_classes[i].name,
                        if i == self.game_mode.default_player_class {
                            " (Default)"
                        } else {
                            ""
                        }
                    ))
                    .color(theme::TEXT_PRIMARY),
                )
                .id_salt(&bp_id)
                .default_open(i == 0 && bp_count == 1);

                bp_header.show(ui, |ui| {
                    let bp = &mut self.game_mode.player_classes[i];

                    // Name
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut bp.name);
                    });

                    // Mesh
                    ui.horizontal(|ui| {
                        ui.label("Mesh");
                        crate::widgets::mesh_picker::mesh_picker(
                            ui,
                            &format!("settings_bp_mesh_{}", i),
                            &mut bp.mesh,
                        );
                    });

                    // Camera Mode
                    selectable_enum_combo(
                        ui,
                        "Camera Mode",
                        &format!("settings_bp_cam_{}", i),
                        &mut bp.camera_mode,
                        &[
                            (CameraMode::FirstPerson, "First Person"),
                            (CameraMode::ThirdPerson, "Third Person"),
                        ],
                    );

                    // Move Speed
                    ui.add(egui::Slider::new(&mut bp.move_speed, 1.0..=20.0).text("Move Speed"));

                    // Jump Force
                    ui.add(egui::Slider::new(&mut bp.jump_force, 1.0..=20.0).text("Jump Force"));

                    // Sprint Multiplier
                    ui.add(
                        egui::Slider::new(&mut bp.sprint_multiplier, 1.0..=5.0)
                            .text("Sprint Multiplier"),
                    );

                    // Crouch Multiplier
                    ui.add(
                        egui::Slider::new(&mut bp.crouch_multiplier, 0.1..=1.0)
                            .text("Crouch Multiplier"),
                    );

                    // Mouse Sensitivity
                    ui.add(
                        egui::Slider::new(&mut bp.mouse_sensitivity, 0.0005..=0.01)
                            .text("Mouse Sensitivity")
                            .logarithmic(true),
                    );

                    // Camera Distance (third-person)
                    ui.add(
                        egui::Slider::new(&mut bp.camera_distance, 1.0..=20.0)
                            .text("Camera Distance"),
                    );

                    // Camera Height Offset
                    ui.add(
                        egui::Slider::new(&mut bp.camera_height_offset, 0.0..=5.0)
                            .text("Camera Height Offset"),
                    );

                    // Collider Half Height
                    labeled_drag_row(
                        ui,
                        "Collider Half Height",
                        egui::DragValue::new(&mut bp.collider_half_height)
                            .speed(0.01)
                            .range(0.1..=2.0),
                    );

                    // Collider Radius
                    labeled_drag_row(
                        ui,
                        "Collider Radius",
                        egui::DragValue::new(&mut bp.collider_radius)
                            .speed(0.01)
                            .range(0.1..=1.0),
                    );

                    // Mass
                    labeled_drag_row(
                        ui,
                        "Mass",
                        egui::DragValue::new(&mut bp.mass)
                            .speed(0.5)
                            .range(1.0..=200.0),
                    );

                    // Delete button (only if more than one player class exists)
                    if bp_count > 1 {
                        ui.add_space(4.0);
                        if crate::panels::helpers::danger_button(ui, "Delete Player Class") {
                            remove_index = Some(i);
                        }
                    }
                });
            }

            // Process removal
            if let Some(idx) = remove_index {
                let removed_name = self.game_mode.player_classes[idx].name.clone();
                warn!(
                    "Player class '{}' deleted — any SpawnPoints referencing it will fall back to the default player class",
                    removed_name
                );
                apply_deferred_delete(&mut self.game_mode.player_classes, Some(idx));
                if self.game_mode.default_player_class >= self.game_mode.player_classes.len() {
                    self.game_mode.default_player_class =
                        self.game_mode.player_classes.len().saturating_sub(1);
                } else if self.game_mode.default_player_class > idx {
                    self.game_mode.default_player_class -= 1;
                }
            }

            // Detect renames and warn about orphaned SpawnPoints.
            for (i, old_name) in old_names.iter().enumerate() {
                if i < self.game_mode.player_classes.len()
                    && self.game_mode.player_classes[i].name != *old_name
                {
                    warn!(
                        "Player class renamed from '{}' to '{}' — any SpawnPoints still referencing '{}' will fall back to the default player class",
                        old_name, self.game_mode.player_classes[i].name, old_name
                    );
                }
            }

            // Add button
            ui.add_space(4.0);
            if ui.button("+ Add Player Class").clicked() {
                let new_name = format!("Player {}", self.game_mode.player_classes.len() + 1);
                self.game_mode.player_classes.push(PlayerClass {
                    name: new_name,
                    ..Default::default()
                });
            }

            ui.add_space(4.0);

            // ── Default Player ───────────────────────────────────────
            let bp_names: Vec<String> = self
                .game_mode
                .player_classes
                .iter()
                .map(|bp| bp.name.clone())
                .collect();
            let default_name = bp_names
                .get(self.game_mode.default_player_class)
                .cloned()
                .unwrap_or_else(|| "None".to_string());
            ui.horizontal(|ui| {
                ui.label("Default Player");
                egui::ComboBox::from_id_salt("settings_default_player")
                    .selected_text(&default_name)
                    .show_ui(ui, |ui| {
                        for (i, name) in bp_names.iter().enumerate() {
                            if ui
                                .selectable_label(self.game_mode.default_player_class == i, name)
                                .clicked()
                            {
                                self.game_mode.default_player_class = i;
                            }
                        }
                    });
            });

            ui.separator();

            // ── Spawn Behavior ────────────────────────────────────────
            selectable_enum_combo(
                ui,
                "Spawn Behavior",
                "settings_spawn_behavior",
                &mut self.game_mode.spawn_behavior,
                &[
                    (SpawnBehavior::Auto, "Auto"),
                    (SpawnBehavior::AtEditorCamera, "At Editor Camera"),
                    (SpawnBehavior::AtSpawnPoint, "At Spawn Point"),
                    (SpawnBehavior::AtOrigin, "At Origin"),
                ],
            );

            ui.separator();

            // ── Gravity ───────────────────────────────────────────────
            {
                let mut gravity_arr = [
                    self.game_mode.gravity.x,
                    self.game_mode.gravity.y,
                    self.game_mode.gravity.z,
                ];
                if crate::component_cards::vec3_row(ui, "Gravity", &mut gravity_arr, 0.1) {
                    self.game_mode.gravity.x = gravity_arr[0];
                    self.game_mode.gravity.y = gravity_arr[1];
                    self.game_mode.gravity.z = gravity_arr[2];
                }
            }

            ui.separator();

            // ── Checkboxes ────────────────────────────────────────────
            ui.checkbox(&mut self.game_mode.cursor_lock_on_play, "Lock Cursor on Play");
            ui.checkbox(&mut self.game_mode.show_crosshair, "Show Crosshair");
        });
    }
}

/// Paired variants for converting between `DebugViewMode` and `RendererDebugView`.
/// Defining the mapping in one place eliminates two mirror-image match functions.
const DEBUG_VIEW_PAIRS: &[(DebugViewMode, RendererDebugView)] = &[
    (DebugViewMode::None, RendererDebugView::None),
    (DebugViewMode::GBufferAlbedo, RendererDebugView::GBufferAlbedo),
    (DebugViewMode::GBufferNormal, RendererDebugView::GBufferNormal),
    (DebugViewMode::GBufferMaterial, RendererDebugView::GBufferMaterial),
    (DebugViewMode::MotionVectors, RendererDebugView::MotionVectors),
    (DebugViewMode::SdfCoverage, RendererDebugView::SdfCoverage),
    (DebugViewMode::TerrainDistance, RendererDebugView::TerrainDistance),
    (DebugViewMode::SurfaceCache, RendererDebugView::SurfaceCache),
    (DebugViewMode::RadianceCache, RendererDebugView::RadianceCache),
    (DebugViewMode::ReflectionConfidence, RendererDebugView::ReflectionConfidence),
    (DebugViewMode::TraceSource, RendererDebugView::TraceSource),
];

impl From<RendererDebugView> for DebugViewMode {
    fn from(view: RendererDebugView) -> Self {
        DEBUG_VIEW_PAIRS
            .iter()
            .find(|(_, r)| *r == view)
            .map(|(d, _)| *d)
            .unwrap_or(DebugViewMode::None)
    }
}

impl From<DebugViewMode> for RendererDebugView {
    fn from(mode: DebugViewMode) -> Self {
        DEBUG_VIEW_PAIRS
            .iter()
            .find(|(d, _)| *d == mode)
            .map(|(_, r)| *r)
            .unwrap_or(RendererDebugView::None)
    }
}
