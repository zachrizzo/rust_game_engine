//! Screen-Space Reflections (SSR) post-processing effect.
//!
//! SSR uses Hi-Z ray marching against the depth buffer to find reflections
//! for smooth surfaces. The technique works by:
//!
//! 1. **Hi-Z depth downsample** — build a mip chain of max-depth values
//! 2. **Ray march** — trace reflected rays through screen space using the
//!    Hi-Z pyramid for early termination
//! 3. **Resolve** — sample the HDR color buffer at hit locations with
//!    edge-fade and roughness-based confidence
//!
//! Shaders are in `assets/shaders/postprocess/ssr.wgsl` and
//! `assets/shaders/postprocess/depth_downsample.wgsl`.

use serde::{Deserialize, Serialize};

/// Configuration for the Screen-Space Reflections post-processing pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SsrConfig {
    /// Master switch for SSR.
    pub enabled: bool,
    /// Maximum ray march steps.
    pub max_steps: u32,
    /// Maximum ray march distance in world units.
    pub max_distance: f32,
    /// Thickness for depth comparison (world units).
    pub thickness: f32,
    /// Initial ray stride (pixels).
    pub stride: f32,
    /// Maximum roughness for SSR (rougher surfaces skip SSR).
    pub roughness_threshold: f32,
    /// Run at half resolution for performance.
    pub half_res: bool,
}

impl Default for SsrConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_steps: 64,
            max_distance: 100.0,
            thickness: 0.1,
            stride: 2.0,
            roughness_threshold: 0.5,
            half_res: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssr_config_default() {
        let cfg = SsrConfig::default();
        assert!(!cfg.enabled);
        assert_eq!(cfg.max_steps, 64);
        assert!((cfg.max_distance - 100.0).abs() < f32::EPSILON);
        assert!((cfg.thickness - 0.1).abs() < f32::EPSILON);
        assert!((cfg.stride - 2.0).abs() < f32::EPSILON);
        assert!((cfg.roughness_threshold - 0.5).abs() < f32::EPSILON);
        assert!(cfg.half_res);
    }

    #[test]
    fn ssr_config_ron_roundtrip() {
        let cfg = SsrConfig {
            enabled: true,
            max_steps: 128,
            max_distance: 200.0,
            thickness: 0.2,
            stride: 4.0,
            roughness_threshold: 0.3,
            half_res: false,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: SsrConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }
}
