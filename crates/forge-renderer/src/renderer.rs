//! High-level renderer configuration and frame metadata.

use forge_postprocess::PostProcessConfig;
use serde::{Deserialize, Serialize};

use crate::shadows::ShadowConfig;

/// Opaque pipeline mode for the shared renderer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RendererPipelineMode {
    Forward,
    HybridDeferred,
}

impl Default for RendererPipelineMode {
    fn default() -> Self {
        Self::HybridDeferred
    }
}

/// HDR render target format for the shared renderer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RendererHdrFormat {
    Rgba16Float,
    Rgba32Float,
}

impl Default for RendererHdrFormat {
    fn default() -> Self {
        Self::Rgba16Float
    }
}

impl RendererHdrFormat {
    /// Convert to the corresponding `forge_render_backend::TextureFormat`.
    pub fn to_texture_format(self) -> forge_render_backend::TextureFormat {
        match self {
            Self::Rgba16Float => forge_render_backend::TextureFormat::Rgba16Float,
            Self::Rgba32Float => forge_render_backend::TextureFormat::Rgba32Float,
        }
    }
}

/// High-level lighting quality tiers.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum LightingQuality {
    Low,
    Medium,
    High,
    Cinematic,
}

impl Default for LightingQuality {
    fn default() -> Self {
        Self::High
    }
}

/// Tracing lane selection for GI and reflections.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum TracingBackend {
    ScreenOnly,
    Software,
    Hybrid,
    Hardware,
}

impl Default for TracingBackend {
    fn default() -> Self {
        Self::Hybrid
    }
}

/// Renderer-owned debug views for deferred and tracing inspection.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RendererDebugView {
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

impl Default for RendererDebugView {
    fn default() -> Self {
        Self::None
    }
}

/// Shared renderer diffuse GI settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GlobalIlluminationConfig {
    pub enabled: bool,
    pub tracing_backend: TracingBackend,
    pub screen_traces: bool,
    pub emissive_injection: bool,
    pub clipmap_count: u32,
    pub probe_resolution: u32,
    pub temporal_weight: f32,
}

impl Default for GlobalIlluminationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            tracing_backend: TracingBackend::Hybrid,
            screen_traces: true,
            emissive_injection: true,
            clipmap_count: 3,
            probe_resolution: 24,
            temporal_weight: 0.9,
        }
    }
}

/// Shared renderer glossy reflection settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ReflectionConfig {
    pub enabled: bool,
    pub tracing_backend: TracingBackend,
    pub screen_traces: bool,
    pub max_roughness: f32,
    pub temporal_weight: f32,
}

impl Default for ReflectionConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            tracing_backend: TracingBackend::Hybrid,
            screen_traces: true,
            max_roughness: 0.85,
            temporal_weight: 0.9,
        }
    }
}

/// Shared renderer settings that drive the deferred frame graph and quality modes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RendererSettings {
    pub lighting_quality: LightingQuality,
    pub shadow: ShadowConfig,
    pub post_process: PostProcessConfig,
    pub global_illumination: GlobalIlluminationConfig,
    pub reflections: ReflectionConfig,
    pub debug_view: RendererDebugView,
}

impl Default for RendererSettings {
    fn default() -> Self {
        Self {
            lighting_quality: LightingQuality::default(),
            shadow: ShadowConfig::default(),
            post_process: PostProcessConfig::default(),
            global_illumination: GlobalIlluminationConfig::default(),
            reflections: ReflectionConfig::default(),
            debug_view: RendererDebugView::None,
        }
    }
}

/// Render configuration resource — controls viewport and presentation settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RenderConfig {
    /// Render width in pixels.
    pub width: u32,
    /// Render height in pixels.
    pub height: u32,
    /// VSync mode.
    pub vsync: bool,
    /// MSAA sample count (1 = no MSAA, 4 = 4x, etc.).
    pub msaa_samples: u32,
    /// Whether to enable shadow mapping.
    pub shadows_enabled: bool,
    /// Maximum number of shadow-casting lights.
    pub max_shadow_lights: u32,
    /// HDR lighting format for the shared renderer.
    pub hdr_format: RendererHdrFormat,
    /// Opaque pipeline mode used by the renderer.
    pub pipeline_mode: RendererPipelineMode,
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            width: 1920,
            height: 1080,
            vsync: true,
            msaa_samples: 1,
            shadows_enabled: true,
            max_shadow_lights: 4,
            hdr_format: RendererHdrFormat::default(),
            pipeline_mode: RendererPipelineMode::default(),
        }
    }
}

impl RenderConfig {
    /// Returns the viewport aspect ratio (width / height).
    pub fn aspect_ratio(&self) -> f32 {
        self.width as f32 / self.height.max(1) as f32
    }
}

/// The high-level renderer that tracks frame ownership metadata.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Renderer {
    config: RenderConfig,
    frame_count: u64,
    last_frame_graph: Vec<String>,
}

impl Default for Renderer {
    fn default() -> Self {
        Self::new(RenderConfig::default())
    }
}

impl Renderer {
    /// Create a new renderer with the given config.
    pub fn new(config: RenderConfig) -> Self {
        Self {
            config,
            frame_count: 0,
            last_frame_graph: Vec::new(),
        }
    }

    /// Returns the current render configuration.
    pub fn config(&self) -> &RenderConfig {
        &self.config
    }

    /// Update the render configuration.
    pub fn set_config(&mut self, config: RenderConfig) {
        self.config = config;
    }

    /// Returns the number of frames rendered.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Returns the most recently compiled frame-graph pass labels.
    pub fn last_frame_graph(&self) -> &[String] {
        &self.last_frame_graph
    }

    /// Advance the frame counter (called once per frame).
    pub fn begin_frame(&mut self) {
        self.frame_count += 1;
    }

    /// Record the current frame graph pass labels for tooling/debugging.
    pub fn record_frame_graph<I, S>(&mut self, labels: I)
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.last_frame_graph = labels.into_iter().map(Into::into).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_render_config() {
        let config = RenderConfig::default();
        assert_eq!(config.width, 1920);
        assert_eq!(config.height, 1080);
        assert!(config.vsync);
        assert_eq!(config.msaa_samples, 1);
        assert_eq!(config.hdr_format, RendererHdrFormat::Rgba16Float);
        assert_eq!(config.pipeline_mode, RendererPipelineMode::HybridDeferred);
    }

    #[test]
    fn aspect_ratio() {
        let config = RenderConfig {
            width: 1920,
            height: 1080,
            ..Default::default()
        };
        let aspect = config.aspect_ratio();
        assert!((aspect - 16.0 / 9.0).abs() < 1e-4);
    }

    #[test]
    fn renderer_frame_counting() {
        let mut renderer = Renderer::new(RenderConfig::default());
        assert_eq!(renderer.frame_count(), 0);
        renderer.begin_frame();
        renderer.begin_frame();
        assert_eq!(renderer.frame_count(), 2);
    }

    #[test]
    fn renderer_records_frame_graph_labels() {
        let mut renderer = Renderer::default();
        renderer.record_frame_graph(["shadow_depth", "gbuffer", "present"]);
        assert_eq!(
            renderer.last_frame_graph(),
            &["shadow_depth", "gbuffer", "present"]
        );
    }

    #[test]
    fn render_config_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            RenderConfig {
                width: 2560,
                height: 1440,
                vsync: false,
                msaa_samples: 4,
                shadows_enabled: true,
                max_shadow_lights: 8,
                hdr_format: RendererHdrFormat::Rgba32Float,
                pipeline_mode: RendererPipelineMode::Forward,
            },
            RenderConfig
        );
    }

    #[test]
    fn renderer_settings_enable_lumen_style_features_independently() {
        let mut settings = RendererSettings::default();
        settings.global_illumination.enabled = true;
        settings.reflections.enabled = true;
        settings.debug_view = RendererDebugView::TraceSource;

        let json = serde_json::to_string(&settings).expect("serialize");
        let restored: RendererSettings = serde_json::from_str(&json).expect("deserialize");
        assert!(restored.global_illumination.enabled);
        assert!(restored.reflections.enabled);
        assert_eq!(restored.debug_view, RendererDebugView::TraceSource);
    }
}
