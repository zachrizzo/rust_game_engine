//! Ground Truth Ambient Occlusion (GTAO) configuration.
//!
//! GTAO uses horizon-based integration against the depth buffer to produce
//! a per-pixel occlusion factor.  The compute shader lives in
//! `assets/shaders/postprocess/gtao.wgsl`.

use serde::{Deserialize, Serialize};

/// Configuration for the GTAO ambient-occlusion pass.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GtaoConfig {
    /// World-space AO search radius.
    pub radius: f32,
    /// Strength multiplier applied to the final AO value.
    pub intensity: f32,
    /// Number of directional slices sampled around each pixel.
    pub slices: u32,
    /// Number of depth-buffer steps taken along each slice.
    pub steps: u32,
    /// When true the AO pass runs at half the framebuffer resolution
    /// and is upsampled before compositing.
    pub half_res: bool,
}

impl Default for GtaoConfig {
    fn default() -> Self {
        Self {
            radius: 1.5,
            intensity: 1.0,
            slices: 4,
            steps: 4,
            half_res: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gtao_config_default() {
        let cfg = GtaoConfig::default();
        assert_eq!(cfg.radius, 1.5);
        assert_eq!(cfg.intensity, 1.0);
        assert_eq!(cfg.slices, 4);
        assert_eq!(cfg.steps, 4);
        assert!(cfg.half_res);
    }

    #[test]
    fn gtao_config_ron_roundtrip() {
        let cfg = GtaoConfig {
            radius: 2.0,
            intensity: 0.8,
            slices: 8,
            steps: 6,
            half_res: false,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: GtaoConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }
}
