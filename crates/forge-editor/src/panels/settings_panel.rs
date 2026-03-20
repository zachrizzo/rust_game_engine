//! Settings panel — rendering, environment, and game mode settings.

use crate::theme;
use forge_physics::{
    character_controller::CameraMode, GameModeConfig, PlayerBlueprint, SpawnBehavior,
};
use forge_postprocess::{PostProcessConfig, ToneMapOperator as RendererToneMapOperator};
use forge_renderer::{
    RendererDebugView, RendererSettings, ShadowConfig as RendererShadowConfig,
    ShadowQuality as RendererShadowQuality, TracingBackend,
};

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
}

/// Tone-mapping operator selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TonemapOperator {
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
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiMode {
    ScreenOnly = 0,
    Software = 1,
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
    pub shadow_quality: u32,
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
    pub tonemap_operator: u32,
    pub gi_mode: u32,
    pub debug_view: u32,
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
    pub gravity: [f32; 3],
    pub spawn_behavior: u32,
    pub cursor_lock_on_play: bool,
    pub show_crosshair: bool,

    // ── Player Blueprint settings ───────────────────────────────────
    pub player_blueprints: Vec<PlayerBlueprint>,
    pub default_player_index: usize,
}

impl Default for SettingsPanel {
    fn default() -> Self {
        Self {
            // Rendering defaults
            shadow_quality: 1, // PCF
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
            tonemap_operator: 0, // ACES
            gi_mode: 2,          // Hybrid
            debug_view: 0,       // None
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
            gravity: [0.0, -9.81, 0.0],
            spawn_behavior: 0, // Auto
            cursor_lock_on_play: true,
            show_crosshair: true,

            // Player Blueprint defaults
            player_blueprints: vec![PlayerBlueprint::default()],
            default_player_index: 0,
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
            RendererShadowQuality::Hard => 0,
            RendererShadowQuality::PCF => 1,
            RendererShadowQuality::PCSS => 2,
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
            RendererToneMapOperator::AcesFilmic => 0,
            RendererToneMapOperator::Reinhard => 1,
            RendererToneMapOperator::AgX => 2,
            RendererToneMapOperator::None => 3,
        };

        // GI mode — derived from tracing backends
        self.gi_mode = match (
            renderer_settings.global_illumination.tracing_backend,
            renderer_settings.reflections.tracing_backend,
        ) {
            (TracingBackend::ScreenOnly, TracingBackend::ScreenOnly) => 0,
            (TracingBackend::Software, TracingBackend::Software) => 1,
            (TracingBackend::Hardware, TracingBackend::Hardware) => 3,
            _ => 2, // Hybrid
        };

        // Debug view
        self.debug_view = renderer_debug_view_to_index(renderer_settings.debug_view);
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
            0 => RendererShadowQuality::Hard,
            2 => RendererShadowQuality::PCSS,
            _ => RendererShadowQuality::PCF,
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
            0 => RendererToneMapOperator::AcesFilmic,
            1 => RendererToneMapOperator::Reinhard,
            2 => RendererToneMapOperator::AgX,
            _ => RendererToneMapOperator::None,
        };

        // GI mode → tracing backends
        let backend = match self.gi_mode {
            0 => TracingBackend::ScreenOnly,
            1 => TracingBackend::Software,
            3 => TracingBackend::Hardware,
            _ => TracingBackend::Hybrid,
        };
        renderer_settings.global_illumination.tracing_backend = backend;
        renderer_settings.reflections.tracing_backend = backend;

        // Debug view
        renderer_settings.debug_view = renderer_debug_view_from_index(self.debug_view);
    }

    /// Build a `GameModeConfig` from the current panel state.
    pub fn game_mode_config(&self) -> GameModeConfig {
        GameModeConfig {
            gravity: glam::Vec3::new(self.gravity[0], self.gravity[1], self.gravity[2]),
            spawn_behavior: match self.spawn_behavior {
                1 => SpawnBehavior::AtEditorCamera,
                2 => SpawnBehavior::AtSpawnPoint,
                3 => SpawnBehavior::AtOrigin,
                _ => SpawnBehavior::Auto,
            },
            cursor_lock_on_play: self.cursor_lock_on_play,
            show_crosshair: self.show_crosshair,
            player_blueprints: self.player_blueprints.clone(),
            default_player_index: self.default_player_index,
        }
    }

    /// Update panel state from an existing `GameModeConfig`.
    pub fn sync_from_game_mode_config(&mut self, config: &GameModeConfig) {
        self.gravity = [config.gravity.x, config.gravity.y, config.gravity.z];
        self.spawn_behavior = match config.spawn_behavior {
            SpawnBehavior::Auto => 0,
            SpawnBehavior::AtEditorCamera => 1,
            SpawnBehavior::AtSpawnPoint => 2,
            SpawnBehavior::AtOrigin => 3,
        };
        self.cursor_lock_on_play = config.cursor_lock_on_play;
        self.show_crosshair = config.show_crosshair;
        self.player_blueprints = config.player_blueprints.clone();
        self.default_player_index = config.default_player_index;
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
        let header = egui::CollapsingHeader::new(
            egui::RichText::new("Rendering").color(theme::TEXT_PRIMARY),
        )
        .default_open(true);

        header.show(ui, |ui| {
            // Shadow Quality
            let sq = ShadowQuality::from_index(self.shadow_quality);
            ui.horizontal(|ui| {
                ui.label("Shadow Quality");
                egui::ComboBox::from_id_salt("settings_shadow_quality")
                    .selected_text(sq.label())
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.shadow_quality == 0, ShadowQuality::Hard.label())
                            .clicked()
                        {
                            self.shadow_quality = 0;
                        }
                        if ui
                            .selectable_label(self.shadow_quality == 1, ShadowQuality::Pcf.label())
                            .clicked()
                        {
                            self.shadow_quality = 1;
                        }
                        if ui
                            .selectable_label(self.shadow_quality == 2, ShadowQuality::Pcss.label())
                            .clicked()
                        {
                            self.shadow_quality = 2;
                        }
                    });
            });

            // PCSS Light Size (only when PCSS is selected)
            if self.shadow_quality == 2 {
                ui.horizontal(|ui| {
                    ui.label("PCSS Light Size");
                    ui.add(
                        egui::Slider::new(&mut self.pcss_light_size, 0.001..=0.1).logarithmic(true),
                    );
                });
            }

            ui.separator();

            // TAA
            ui.checkbox(&mut self.taa_enabled, "Temporal Anti-Aliasing");

            ui.separator();

            // GTAO
            ui.checkbox(&mut self.gtao_enabled, "Ambient Occlusion (GTAO)");
            if self.gtao_enabled {
                ui.indent("settings_gtao_opts", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Radius");
                        ui.add(egui::Slider::new(&mut self.gtao_radius, 0.1..=5.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Intensity");
                        ui.add(egui::Slider::new(&mut self.gtao_intensity, 0.0..=3.0));
                    });
                });
            }

            ui.separator();

            // SSR
            ui.checkbox(&mut self.ssr_enabled, "Screen-Space Reflections");
            if self.ssr_enabled {
                ui.indent("settings_ssr_opts", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Max Steps");
                        ui.add(egui::Slider::new(&mut self.ssr_max_steps, 8..=256));
                    });
                });
            }

            ui.separator();

            // Bloom
            ui.checkbox(&mut self.bloom_enabled, "Bloom");
            if self.bloom_enabled {
                ui.indent("settings_bloom_opts", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Threshold");
                        ui.add(egui::Slider::new(&mut self.bloom_threshold, 0.0..=5.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Intensity");
                        ui.add(egui::Slider::new(&mut self.bloom_intensity, 0.0..=1.0));
                    });
                });
            }

            ui.separator();

            // Volumetric Fog
            ui.checkbox(&mut self.volumetric_fog_enabled, "Volumetric Fog");
            if self.volumetric_fog_enabled {
                ui.indent("settings_vol_fog_opts", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Density");
                        ui.add(
                            egui::Slider::new(&mut self.volumetric_fog_density, 0.001..=1.0)
                                .logarithmic(true),
                        );
                    });
                });
            }

            ui.separator();

            // Tone Mapping
            let tm = TonemapOperator::from_index(self.tonemap_operator);
            ui.horizontal(|ui| {
                ui.label("Tone Mapping");
                egui::ComboBox::from_id_salt("settings_tonemap_op")
                    .selected_text(tm.label())
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(
                                self.tonemap_operator == 0,
                                TonemapOperator::Aces.label(),
                            )
                            .clicked()
                        {
                            self.tonemap_operator = 0;
                        }
                        if ui
                            .selectable_label(
                                self.tonemap_operator == 1,
                                TonemapOperator::Reinhard.label(),
                            )
                            .clicked()
                        {
                            self.tonemap_operator = 1;
                        }
                        if ui
                            .selectable_label(
                                self.tonemap_operator == 2,
                                TonemapOperator::AgX.label(),
                            )
                            .clicked()
                        {
                            self.tonemap_operator = 2;
                        }
                        if ui
                            .selectable_label(
                                self.tonemap_operator == 3,
                                TonemapOperator::None.label(),
                            )
                            .clicked()
                        {
                            self.tonemap_operator = 3;
                        }
                    });
            });

            ui.separator();

            // GI Mode
            let gi = GiMode::from_index(self.gi_mode);
            ui.horizontal(|ui| {
                ui.label("GI Mode");
                egui::ComboBox::from_id_salt("settings_gi_mode")
                    .selected_text(gi.label())
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(self.gi_mode == 0, GiMode::ScreenOnly.label())
                            .clicked()
                        {
                            self.gi_mode = 0;
                        }
                        if ui
                            .selectable_label(self.gi_mode == 1, GiMode::Software.label())
                            .clicked()
                        {
                            self.gi_mode = 1;
                        }
                        if ui
                            .selectable_label(self.gi_mode == 2, GiMode::Hybrid.label())
                            .clicked()
                        {
                            self.gi_mode = 2;
                        }
                        if ui
                            .selectable_label(self.gi_mode == 3, GiMode::Hardware.label())
                            .clicked()
                        {
                            self.gi_mode = 3;
                        }
                    });
            });

            ui.separator();

            // IBL
            ui.checkbox(&mut self.ibl_enabled, "Image-Based Lighting");

            ui.separator();

            // Debug View
            let dv = debug_view_from_index(self.debug_view);
            ui.horizontal(|ui| {
                ui.label("Debug View");
                egui::ComboBox::from_id_salt("settings_debug_view")
                    .selected_text(dv.label())
                    .show_ui(ui, |ui| {
                        for (i, mode) in DebugViewMode::all().iter().enumerate() {
                            if ui
                                .selectable_label(self.debug_view == i as u32, mode.label())
                                .clicked()
                            {
                                self.debug_view = i as u32;
                            }
                        }
                    });
            });
        });
    }

    // ── Environment ─────────────────────────────────────────────────

    fn environment_section(&mut self, ui: &mut egui::Ui) {
        let header = egui::CollapsingHeader::new(
            egui::RichText::new("Environment").color(theme::TEXT_PRIMARY),
        )
        .default_open(true);

        header.show(ui, |ui| {
            // Sky
            ui.checkbox(&mut self.sky_enabled, "Sky Enabled");
            if self.sky_enabled {
                ui.horizontal(|ui| {
                    ui.label("Time of Day");
                    ui.add(egui::Slider::new(&mut self.time_of_day, 0.0..=24.0).suffix("h"));
                });
            }

            ui.separator();

            // Sun
            ui.horizontal(|ui| {
                ui.label("Sun Color");
                ui.color_edit_button_rgb(&mut self.sun_color);
            });
            ui.horizontal(|ui| {
                ui.label("Sun Intensity");
                ui.add(egui::Slider::new(&mut self.sun_intensity, 0.0..=10.0));
            });

            ui.separator();

            // Fog
            ui.checkbox(&mut self.fog_enabled, "Fog Enabled");
            if self.fog_enabled {
                ui.indent("settings_env_fog", |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Density");
                        ui.add(
                            egui::Slider::new(&mut self.fog_density, 0.0001..=1.0)
                                .logarithmic(true),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Color");
                        ui.color_edit_button_rgb(&mut self.fog_color);
                    });
                });
            }

            ui.separator();

            // Ambient
            ui.horizontal(|ui| {
                ui.label("Ambient Color");
                ui.color_edit_button_rgb(&mut self.ambient_color);
            });
            ui.horizontal(|ui| {
                ui.label("Ambient Intensity");
                ui.add(egui::Slider::new(&mut self.ambient_intensity, 0.0..=2.0));
            });
        });
    }

    // ── Game Mode ───────────────────────────────────────────────────

    fn game_mode_section(&mut self, ui: &mut egui::Ui) {
        let header = egui::CollapsingHeader::new(
            egui::RichText::new("Game Mode")
                .color(theme::TEXT_PRIMARY)
                .strong(),
        )
        .default_open(true);

        header.show(ui, |ui| {
            // ── Player Blueprints ────────────────────────────────────
            ui.label(egui::RichText::new("Player Blueprints").strong());
            ui.add_space(2.0);

            let mut remove_index: Option<usize> = None;
            let bp_count = self.player_blueprints.len();

            for i in 0..bp_count {
                let bp_id = format!("settings_bp_{}", i);
                let bp_header = egui::CollapsingHeader::new(
                    egui::RichText::new(format!(
                        "{}{}",
                        self.player_blueprints[i].name,
                        if i == self.default_player_index {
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
                    let bp = &mut self.player_blueprints[i];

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
                    ui.horizontal(|ui| {
                        ui.label("Camera Mode");
                        let cam_label = match bp.camera_mode {
                            CameraMode::FirstPerson => "First Person",
                            CameraMode::ThirdPerson => "Third Person",
                        };
                        egui::ComboBox::from_id_salt(format!("settings_bp_cam_{}", i))
                            .selected_text(cam_label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut bp.camera_mode,
                                    CameraMode::FirstPerson,
                                    "First Person",
                                );
                                ui.selectable_value(
                                    &mut bp.camera_mode,
                                    CameraMode::ThirdPerson,
                                    "Third Person",
                                );
                            });
                    });

                    // Move Speed
                    ui.add(
                        egui::Slider::new(&mut bp.move_speed, 1.0..=20.0).text("Move Speed"),
                    );

                    // Jump Force
                    ui.add(
                        egui::Slider::new(&mut bp.jump_force, 1.0..=20.0).text("Jump Force"),
                    );

                    // Sprint Multiplier
                    ui.add(
                        egui::Slider::new(&mut bp.sprint_multiplier, 1.0..=5.0)
                            .text("Sprint Multiplier"),
                    );

                    // Collider Half Height
                    ui.horizontal(|ui| {
                        ui.label("Collider Half Height");
                        ui.add(
                            egui::DragValue::new(&mut bp.collider_half_height)
                                .speed(0.01)
                                .range(0.1..=2.0),
                        );
                    });

                    // Collider Radius
                    ui.horizontal(|ui| {
                        ui.label("Collider Radius");
                        ui.add(
                            egui::DragValue::new(&mut bp.collider_radius)
                                .speed(0.01)
                                .range(0.1..=1.0),
                        );
                    });

                    // Mass
                    ui.horizontal(|ui| {
                        ui.label("Mass");
                        ui.add(
                            egui::DragValue::new(&mut bp.mass)
                                .speed(0.5)
                                .range(1.0..=200.0),
                        );
                    });

                    // Delete button (only if more than one blueprint exists)
                    if bp_count > 1 {
                        ui.add_space(4.0);
                        if ui
                            .button(
                                egui::RichText::new("Delete Blueprint")
                                    .color(theme::STATUS_ERROR),
                            )
                            .clicked()
                        {
                            remove_index = Some(i);
                        }
                    }
                });
            }

            // Process removal
            if let Some(idx) = remove_index {
                self.player_blueprints.remove(idx);
                if self.default_player_index >= self.player_blueprints.len() {
                    self.default_player_index =
                        self.player_blueprints.len().saturating_sub(1);
                } else if self.default_player_index > idx {
                    self.default_player_index -= 1;
                }
            }

            // Add button
            ui.add_space(4.0);
            if ui.button("+ Add Player Blueprint").clicked() {
                let new_name = format!("Player {}", self.player_blueprints.len() + 1);
                self.player_blueprints.push(PlayerBlueprint {
                    name: new_name,
                    ..Default::default()
                });
            }

            ui.add_space(4.0);

            // ── Default Player ───────────────────────────────────────
            let bp_names: Vec<String> = self
                .player_blueprints
                .iter()
                .map(|bp| bp.name.clone())
                .collect();
            let default_name = bp_names
                .get(self.default_player_index)
                .cloned()
                .unwrap_or_else(|| "None".to_string());
            ui.horizontal(|ui| {
                ui.label("Default Player");
                egui::ComboBox::from_id_salt("settings_default_player")
                    .selected_text(&default_name)
                    .show_ui(ui, |ui| {
                        for (i, name) in bp_names.iter().enumerate() {
                            if ui
                                .selectable_label(self.default_player_index == i, name)
                                .clicked()
                            {
                                self.default_player_index = i;
                            }
                        }
                    });
            });

            ui.separator();

            // ── Spawn Behavior ────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.label("Spawn Behavior");
                egui::ComboBox::from_id_salt("settings_spawn_behavior")
                    .selected_text(match self.spawn_behavior {
                        0 => "Auto",
                        1 => "At Editor Camera",
                        2 => "At Player Start",
                        3 => "At Origin",
                        _ => "Auto",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.spawn_behavior, 0, "Auto");
                        ui.selectable_value(&mut self.spawn_behavior, 1, "At Editor Camera");
                        ui.selectable_value(&mut self.spawn_behavior, 2, "At Player Start");
                        ui.selectable_value(&mut self.spawn_behavior, 3, "At Origin");
                    });
            });

            ui.separator();

            // ── Gravity ───────────────────────────────────────────────
            ui.label(egui::RichText::new("Gravity").strong());
            ui.horizontal(|ui| {
                ui.label("X:");
                ui.add(egui::DragValue::new(&mut self.gravity[0]).speed(0.1));
                ui.label("Y:");
                ui.add(egui::DragValue::new(&mut self.gravity[1]).speed(0.1));
                ui.label("Z:");
                ui.add(egui::DragValue::new(&mut self.gravity[2]).speed(0.1));
            });

            ui.separator();

            // ── Checkboxes ────────────────────────────────────────────
            ui.checkbox(&mut self.cursor_lock_on_play, "Lock Cursor on Play");
            ui.checkbox(&mut self.show_crosshair, "Show Crosshair");
        });
    }
}

fn debug_view_from_index(i: u32) -> DebugViewMode {
    let all = DebugViewMode::all();
    if (i as usize) < all.len() {
        all[i as usize]
    } else {
        DebugViewMode::None
    }
}

/// Convert a `RendererDebugView` to a u32 index matching `DebugViewMode::all()` order.
fn renderer_debug_view_to_index(view: RendererDebugView) -> u32 {
    match view {
        RendererDebugView::None => 0,
        RendererDebugView::GBufferAlbedo => 1,
        RendererDebugView::GBufferNormal => 2,
        RendererDebugView::GBufferMaterial => 3,
        RendererDebugView::MotionVectors => 4,
        RendererDebugView::SdfCoverage => 5,
        RendererDebugView::TerrainDistance => 6,
        RendererDebugView::SurfaceCache => 7,
        RendererDebugView::RadianceCache => 8,
        RendererDebugView::ReflectionConfidence => 9,
        RendererDebugView::TraceSource => 10,
    }
}

/// Convert a u32 index back to a `RendererDebugView`.
fn renderer_debug_view_from_index(i: u32) -> RendererDebugView {
    match i {
        1 => RendererDebugView::GBufferAlbedo,
        2 => RendererDebugView::GBufferNormal,
        3 => RendererDebugView::GBufferMaterial,
        4 => RendererDebugView::MotionVectors,
        5 => RendererDebugView::SdfCoverage,
        6 => RendererDebugView::TerrainDistance,
        7 => RendererDebugView::SurfaceCache,
        8 => RendererDebugView::RadianceCache,
        9 => RendererDebugView::ReflectionConfidence,
        10 => RendererDebugView::TraceSource,
        _ => RendererDebugView::None,
    }
}
