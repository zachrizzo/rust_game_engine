//! High-level renderer and render configuration.

use serde::{Deserialize, Serialize};

/// Render configuration resource — controls global rendering settings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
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
        }
    }
}

impl RenderConfig {
    /// Returns the viewport aspect ratio (width / height).
    pub fn aspect_ratio(&self) -> f32 {
        self.width as f32 / self.height as f32
    }
}

/// The high-level renderer that orchestrates frame rendering.
pub struct Renderer {
    config: RenderConfig,
    frame_count: u64,
}

impl Renderer {
    /// Create a new renderer with the given config.
    pub fn new(config: RenderConfig) -> Self {
        Self {
            config,
            frame_count: 0,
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

    /// Advance the frame counter (called once per frame).
    pub fn begin_frame(&mut self) {
        self.frame_count += 1;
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
    fn render_config_serde_roundtrip() {
        let config = RenderConfig {
            width: 2560,
            height: 1440,
            vsync: false,
            msaa_samples: 4,
            shadows_enabled: true,
            max_shadow_lights: 8,
        };
        let json = serde_json::to_string(&config).unwrap();
        let deserialized: RenderConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, deserialized);
    }
}
