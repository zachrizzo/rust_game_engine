//! Settings panel — rendering, environment, and game mode settings.

use crate::theme;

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
    pub default_camera_mode: u32,
    pub spawn_behavior: u32,
    pub cursor_lock_on_play: bool,
    pub show_crosshair: bool,
    pub player_move_speed: f32,
    pub player_jump_force: f32,
    pub player_sprint_multiplier: f32,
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
            default_camera_mode: 0, // FirstPerson
            spawn_behavior: 0,      // AtEditorCamera
            cursor_lock_on_play: true,
            show_crosshair: true,
            player_move_speed: 6.0,
            player_jump_force: 8.0,
            player_sprint_multiplier: 1.8,
        }
    }
}

impl SettingsPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the settings panel UI.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.rendering_section(ui);
            ui.add_space(4.0);
            self.environment_section(ui);
            ui.add_space(4.0);
            self.game_mode_section(ui);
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
                        egui::Slider::new(&mut self.pcss_light_size, 0.001..=0.1)
                            .logarithmic(true),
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
                            .selectable_label(
                                self.gi_mode == 0,
                                GiMode::ScreenOnly.label(),
                            )
                            .clicked()
                        {
                            self.gi_mode = 0;
                        }
                        if ui
                            .selectable_label(
                                self.gi_mode == 1,
                                GiMode::Software.label(),
                            )
                            .clicked()
                        {
                            self.gi_mode = 1;
                        }
                        if ui
                            .selectable_label(
                                self.gi_mode == 2,
                                GiMode::Hybrid.label(),
                            )
                            .clicked()
                        {
                            self.gi_mode = 2;
                        }
                        if ui
                            .selectable_label(
                                self.gi_mode == 3,
                                GiMode::Hardware.label(),
                            )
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
            egui::RichText::new("Game Mode").color(theme::TEXT_PRIMARY),
        )
        .default_open(true);

        header.show(ui, |ui| {
            // Gravity
            ui.label("Gravity");
            ui.horizontal(|ui| {
                ui.label("X:");
                ui.add(egui::DragValue::new(&mut self.gravity[0]).speed(0.1));
                ui.label("Y:");
                ui.add(egui::DragValue::new(&mut self.gravity[1]).speed(0.1));
                ui.label("Z:");
                ui.add(egui::DragValue::new(&mut self.gravity[2]).speed(0.1));
            });

            ui.separator();

            // Camera Mode
            ui.horizontal(|ui| {
                ui.label("Camera Mode");
                egui::ComboBox::from_id_salt("settings_camera_mode")
                    .selected_text(match self.default_camera_mode {
                        0 => "First Person",
                        _ => "Third Person",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.default_camera_mode, 0, "First Person");
                        ui.selectable_value(&mut self.default_camera_mode, 1, "Third Person");
                    });
            });

            // Spawn Behavior
            ui.horizontal(|ui| {
                ui.label("Spawn Behavior");
                egui::ComboBox::from_id_salt("settings_spawn_behavior")
                    .selected_text(match self.spawn_behavior {
                        0 => "At Editor Camera",
                        1 => "At Spawn Point",
                        _ => "At Origin",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.spawn_behavior, 0, "At Editor Camera");
                        ui.selectable_value(&mut self.spawn_behavior, 1, "At Spawn Point");
                        ui.selectable_value(&mut self.spawn_behavior, 2, "At Origin");
                    });
            });

            ui.separator();

            // Checkboxes
            ui.checkbox(&mut self.cursor_lock_on_play, "Lock Cursor on Play");
            ui.checkbox(&mut self.show_crosshair, "Show Crosshair");

            ui.separator();

            // Player defaults
            ui.label("Player Defaults");
            ui.add(
                egui::Slider::new(&mut self.player_move_speed, 1.0..=20.0).text("Move Speed"),
            );
            ui.add(
                egui::Slider::new(&mut self.player_jump_force, 1.0..=20.0).text("Jump Force"),
            );
            ui.add(
                egui::Slider::new(&mut self.player_sprint_multiplier, 1.0..=5.0)
                    .text("Sprint Multiplier"),
            );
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
