//! Settings panel — rendering, environment, and game mode settings.

use crate::panels::helpers::{
    apply_deferred_delete, checkbox_with_options, labeled_color_row, labeled_drag_row,
    labeled_slider_row, selectable_enum_combo,
};
use crate::theme;
use crate::widgets::ui;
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

    // ── Editor-only UI state ────────────────────────────────────────
    pub search_filter: String,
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

            // Editor UI state
            search_filter: String::new(),
        }
    }
}

/// Case-insensitive substring test, with empty filter always matching.
fn matches_filter(filter: &str, label: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    label.to_lowercase().contains(&filter.to_lowercase())
}

/// True if any label in `labels` passes the filter, or if the section title itself matches.
fn any_match(filter: &str, section_title: &str, labels: &[&str]) -> bool {
    if filter.is_empty() {
        return true;
    }
    let f = filter.to_lowercase();
    if section_title.to_lowercase().contains(&f) {
        return true;
    }
    labels.iter().any(|l| l.to_lowercase().contains(&f))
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
        // Sticky header — stays visible while scrolling.
        ui::panel_title(ui, "Settings");
        ui::search_box(ui, &mut self.search_filter, "Filter settings...");
        ui.add_space(4.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            self.game_mode_section(ui);
            self.rendering_section(ui);
            self.environment_section(ui);

            // If the search filter hides every section, give the user something
            // to look at instead of a blank panel.
            if !self.search_filter.is_empty() && !self.any_section_matches() {
                ui::empty_state(
                    ui,
                    "🔍",
                    "No settings match your filter.",
                    Some("Try clearing the search box."),
                );
            }
        });
    }

    /// Quick check whether at least one section has a label that matches the
    /// current filter — used to drive the "no results" empty state.
    fn any_section_matches(&self) -> bool {
        let f = &self.search_filter;
        any_match(f, "Game Mode", GAME_MODE_LABELS)
            || any_match(f, "Rendering", RENDERING_LABELS)
            || any_match(f, "Environment", ENVIRONMENT_LABELS)
    }

    // ── Rendering ───────────────────────────────────────────────────

    fn rendering_section(&mut self, ui: &mut egui::Ui) {
        let filter = self.search_filter.clone();
        if !any_match(&filter, "Rendering", RENDERING_LABELS) {
            return;
        }

        ui::persisted_collapsing(
            ui,
            "settings_section_rendering",
            "Rendering",
            Some("🎨"),
            true,
            |ui| {
                // ── Shadows ────────────────────────────────────────
                if any_match(&filter, "Shadows", &["Shadow Quality", "PCSS Light Size"]) {
                    ui::section_header(ui, "Shadows", Some("🌑"));

                    if matches_filter(&filter, "Shadow Quality") {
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
                        ui::hint(
                            ui,
                            "Higher quality filters soften shadow edges at some GPU cost.",
                        );
                    }

                    if self.shadow_quality == ShadowQuality::Pcss
                        && matches_filter(&filter, "PCSS Light Size")
                    {
                        labeled_slider_row(
                            ui,
                            "PCSS Light Size",
                            egui::Slider::new(&mut self.pcss_light_size, 0.001..=0.1)
                                .logarithmic(true),
                        );
                        ui::hint(ui, "Larger values make contact shadows softer further away.");
                    }

                    ui.add_space(2.0);
                }

                // ── Anti-Aliasing ─────────────────────────────────
                if matches_filter(&filter, "Temporal Anti-Aliasing") {
                    ui::section_header(ui, "Anti-Aliasing", Some("📐"));
                    ui.checkbox(&mut self.taa_enabled, "Temporal Anti-Aliasing");
                    ui::hint(ui, "TAA reduces shimmer on fine detail by blending frames.");
                    ui.add_space(2.0);
                }

                // ── Post-Processing ───────────────────────────────
                let post_labels: &[&str] = &[
                    "Ambient Occlusion (GTAO)",
                    "Radius",
                    "Intensity",
                    "Screen-Space Reflections",
                    "Max Steps",
                    "Bloom",
                    "Threshold",
                    "Volumetric Fog",
                    "Density",
                ];
                if any_match(&filter, "Post-Processing", post_labels) {
                    ui::section_header(ui, "Post-Processing", Some("✨"));

                    if matches_filter(&filter, "Ambient Occlusion (GTAO)") {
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
                    }

                    if matches_filter(&filter, "Screen-Space Reflections") {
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
                    }

                    if matches_filter(&filter, "Bloom") {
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
                    }

                    if matches_filter(&filter, "Volumetric Fog") {
                        checkbox_with_options(
                            ui,
                            "Volumetric Fog",
                            "settings_vol_fog_opts",
                            &mut self.volumetric_fog_enabled,
                            |ui| {
                                labeled_slider_row(
                                    ui,
                                    "Density",
                                    egui::Slider::new(
                                        &mut self.volumetric_fog_density,
                                        0.001..=1.0,
                                    )
                                    .logarithmic(true),
                                );
                            },
                        );
                    }

                    ui.add_space(2.0);
                }

                // ── Tone Mapping & Global Illumination ────────────
                if any_match(
                    &filter,
                    "Tone & GI",
                    &["Tone Mapping", "GI Mode", "Image-Based Lighting"],
                ) {
                    ui::section_header(ui, "Tone & Global Illumination", Some("🌈"));

                    if matches_filter(&filter, "Tone Mapping") {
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
                    }

                    if matches_filter(&filter, "GI Mode") {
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
                        ui::hint(
                            ui,
                            "Hardware needs a ray-tracing capable GPU; Hybrid falls back gracefully.",
                        );
                    }

                    if matches_filter(&filter, "Image-Based Lighting") {
                        ui.checkbox(&mut self.ibl_enabled, "Image-Based Lighting");
                    }

                    ui.add_space(2.0);
                }

                // ── Debug ─────────────────────────────────────────
                if matches_filter(&filter, "Debug View") {
                    ui::section_header(ui, "Debug", Some("🪲"));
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
                    ui::hint(ui, "Visualize intermediate render passes for debugging.");
                }

                // ── Reset ─────────────────────────────────────────
                ui.add_space(6.0);
                ui::divider(ui);
                ui.horizontal(|ui| {
                    let resp = ui::ghost_button(ui, "Reset");
                    let resp = ui::tooltip_with_shortcut(
                        resp,
                        "Reset Rendering settings to defaults",
                        "",
                    );
                    if resp.clicked() {
                        self.reset_rendering();
                    }
                });
            },
        );
    }

    fn reset_rendering(&mut self) {
        let d = SettingsPanel::default();
        self.shadow_quality = d.shadow_quality;
        self.pcss_light_size = d.pcss_light_size;
        self.taa_enabled = d.taa_enabled;
        self.gtao_enabled = d.gtao_enabled;
        self.gtao_radius = d.gtao_radius;
        self.gtao_intensity = d.gtao_intensity;
        self.ssr_enabled = d.ssr_enabled;
        self.ssr_max_steps = d.ssr_max_steps;
        self.bloom_enabled = d.bloom_enabled;
        self.bloom_threshold = d.bloom_threshold;
        self.bloom_intensity = d.bloom_intensity;
        self.volumetric_fog_enabled = d.volumetric_fog_enabled;
        self.volumetric_fog_density = d.volumetric_fog_density;
        self.tonemap_operator = d.tonemap_operator;
        self.gi_mode = d.gi_mode;
        self.debug_view = d.debug_view;
        self.ibl_enabled = d.ibl_enabled;
    }

    // ── Environment ─────────────────────────────────────────────────

    fn environment_section(&mut self, ui: &mut egui::Ui) {
        let filter = self.search_filter.clone();
        if !any_match(&filter, "Environment", ENVIRONMENT_LABELS) {
            return;
        }

        ui::persisted_collapsing(
            ui,
            "settings_section_environment",
            "Environment",
            Some("🌄"),
            true,
            |ui| {
                // ── Sky ────────────────────────────────────────────
                if any_match(&filter, "Sky", &["Sky Enabled", "Time of Day"]) {
                    ui::section_header(ui, "Sky", Some("☀"));

                    if matches_filter(&filter, "Sky Enabled") {
                        ui.checkbox(&mut self.sky_enabled, "Sky Enabled");
                    }
                    if self.sky_enabled && matches_filter(&filter, "Time of Day") {
                        labeled_slider_row(
                            ui,
                            "Time of Day",
                            egui::Slider::new(&mut self.time_of_day, 0.0..=24.0).suffix("h"),
                        );
                        ui::hint(ui, "Drives sun position and atmospheric scattering.");
                    }
                    ui.add_space(2.0);
                }

                // ── Sun ────────────────────────────────────────────
                if any_match(&filter, "Sun", &["Sun Color", "Sun Intensity"]) {
                    ui::section_header(ui, "Sun", Some("🔆"));

                    if matches_filter(&filter, "Sun Color") {
                        labeled_color_row(ui, "Sun Color", &mut self.sun_color);
                    }
                    if matches_filter(&filter, "Sun Intensity") {
                        labeled_slider_row(
                            ui,
                            "Sun Intensity",
                            egui::Slider::new(&mut self.sun_intensity, 0.0..=10.0),
                        );
                    }
                    ui.add_space(2.0);
                }

                // ── Fog ────────────────────────────────────────────
                if any_match(&filter, "Fog", &["Fog Enabled", "Density", "Color"]) {
                    ui::section_header(ui, "Fog", Some("🌫"));

                    if matches_filter(&filter, "Fog Enabled") {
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
                    }
                    ui.add_space(2.0);
                }

                // ── Ambient ────────────────────────────────────────
                if any_match(
                    &filter,
                    "Ambient",
                    &["Ambient Color", "Ambient Intensity"],
                ) {
                    ui::section_header(ui, "Ambient", Some("🕯"));

                    if matches_filter(&filter, "Ambient Color") {
                        labeled_color_row(ui, "Ambient Color", &mut self.ambient_color);
                    }
                    if matches_filter(&filter, "Ambient Intensity") {
                        labeled_slider_row(
                            ui,
                            "Ambient Intensity",
                            egui::Slider::new(&mut self.ambient_intensity, 0.0..=2.0),
                        );
                        ui::hint(ui, "Flat light added everywhere — lifts shadowed areas.");
                    }
                }

                // ── Reset ─────────────────────────────────────────
                ui.add_space(6.0);
                ui::divider(ui);
                ui.horizontal(|ui| {
                    let resp = ui::ghost_button(ui, "Reset");
                    let resp = ui::tooltip_with_shortcut(
                        resp,
                        "Reset Environment settings to defaults",
                        "",
                    );
                    if resp.clicked() {
                        self.reset_environment();
                    }
                });
            },
        );
    }

    fn reset_environment(&mut self) {
        let d = SettingsPanel::default();
        self.sky_enabled = d.sky_enabled;
        self.time_of_day = d.time_of_day;
        self.sun_color = d.sun_color;
        self.sun_intensity = d.sun_intensity;
        self.fog_enabled = d.fog_enabled;
        self.fog_density = d.fog_density;
        self.fog_color = d.fog_color;
        self.ambient_color = d.ambient_color;
        self.ambient_intensity = d.ambient_intensity;
    }

    // ── Game Mode ───────────────────────────────────────────────────

    fn game_mode_section(&mut self, ui: &mut egui::Ui) {
        let filter = self.search_filter.clone();
        if !any_match(&filter, "Game Mode", GAME_MODE_LABELS) {
            return;
        }

        ui::persisted_collapsing(
            ui,
            "settings_section_game_mode",
            "Game Mode",
            Some("🎮"),
            true,
            |ui| {
                // ── Player Classes ────────────────────────────────
                ui::section_header(ui, "Player Classes", Some("👤"));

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
                        ui::labeled_row(ui, "Name", |ui| {
                            ui.text_edit_singleline(&mut bp.name);
                        });

                        // Mesh
                        ui::labeled_row(ui, "Mesh", |ui| {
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

                        // Movement
                        labeled_slider_row(
                            ui,
                            "Move Speed",
                            egui::Slider::new(&mut bp.move_speed, 1.0..=20.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Jump Force",
                            egui::Slider::new(&mut bp.jump_force, 1.0..=20.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Sprint Multiplier",
                            egui::Slider::new(&mut bp.sprint_multiplier, 1.0..=5.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Crouch Multiplier",
                            egui::Slider::new(&mut bp.crouch_multiplier, 0.1..=1.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Mouse Sensitivity",
                            egui::Slider::new(&mut bp.mouse_sensitivity, 0.0005..=0.01)
                                .logarithmic(true),
                        );

                        // Camera
                        labeled_slider_row(
                            ui,
                            "Camera Distance",
                            egui::Slider::new(&mut bp.camera_distance, 1.0..=20.0),
                        );
                        labeled_slider_row(
                            ui,
                            "Camera Height Offset",
                            egui::Slider::new(&mut bp.camera_height_offset, 0.0..=5.0),
                        );

                        // Collider
                        labeled_drag_row(
                            ui,
                            "Collider Half Height",
                            egui::DragValue::new(&mut bp.collider_half_height)
                                .speed(0.01)
                                .range(0.1..=2.0),
                        );
                        labeled_drag_row(
                            ui,
                            "Collider Radius",
                            egui::DragValue::new(&mut bp.collider_radius)
                                .speed(0.01)
                                .range(0.1..=1.0),
                        );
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
                if ui::ghost_button(ui, "+ Add Player Class").clicked() {
                    let new_name = format!("Player {}", self.game_mode.player_classes.len() + 1);
                    self.game_mode.player_classes.push(PlayerClass {
                        name: new_name,
                        ..Default::default()
                    });
                }

                ui.add_space(6.0);

                // ── World ─────────────────────────────────────────
                ui::section_header(ui, "World", Some("🌍"));

                // Default Player
                if matches_filter(&filter, "Default Player") {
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
                    ui::labeled_row(ui, "Default Player", |ui| {
                        egui::ComboBox::from_id_salt("settings_default_player")
                            .selected_text(&default_name)
                            .show_ui(ui, |ui| {
                                for (i, name) in bp_names.iter().enumerate() {
                                    if ui
                                        .selectable_label(
                                            self.game_mode.default_player_class == i,
                                            name,
                                        )
                                        .clicked()
                                    {
                                        self.game_mode.default_player_class = i;
                                    }
                                }
                            });
                    });
                }

                // Spawn Behavior
                if matches_filter(&filter, "Spawn Behavior") {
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
                }

                // Gravity
                if matches_filter(&filter, "Gravity") {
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

                // Checkboxes
                if matches_filter(&filter, "Lock Cursor on Play") {
                    ui.checkbox(
                        &mut self.game_mode.cursor_lock_on_play,
                        "Lock Cursor on Play",
                    );
                }
                if matches_filter(&filter, "Show Crosshair") {
                    ui.checkbox(&mut self.game_mode.show_crosshair, "Show Crosshair");
                }

                // ── Reset ─────────────────────────────────────────
                ui.add_space(6.0);
                ui::divider(ui);
                ui.horizontal(|ui| {
                    let resp = ui::ghost_button(ui, "Reset");
                    let resp = ui::tooltip_with_shortcut(
                        resp,
                        "Reset Game Mode settings to defaults",
                        "",
                    );
                    if resp.clicked() {
                        self.reset_game_mode();
                    }
                });
            },
        );
    }

    fn reset_game_mode(&mut self) {
        self.game_mode = GameModeConfig::default();
    }
}

// ── Searchable label catalogs — keep in sync with the UI below. ────────────
const RENDERING_LABELS: &[&str] = &[
    "Shadows",
    "Shadow Quality",
    "PCSS Light Size",
    "Anti-Aliasing",
    "Temporal Anti-Aliasing",
    "Post-Processing",
    "Ambient Occlusion (GTAO)",
    "Radius",
    "Intensity",
    "Screen-Space Reflections",
    "Max Steps",
    "Bloom",
    "Threshold",
    "Volumetric Fog",
    "Density",
    "Tone Mapping",
    "GI Mode",
    "Image-Based Lighting",
    "Debug View",
];

const ENVIRONMENT_LABELS: &[&str] = &[
    "Sky",
    "Sky Enabled",
    "Time of Day",
    "Sun",
    "Sun Color",
    "Sun Intensity",
    "Fog",
    "Fog Enabled",
    "Density",
    "Color",
    "Ambient",
    "Ambient Color",
    "Ambient Intensity",
];

const GAME_MODE_LABELS: &[&str] = &[
    "Player Classes",
    "Default Player",
    "Spawn Behavior",
    "Gravity",
    "Lock Cursor on Play",
    "Show Crosshair",
    "World",
];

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
