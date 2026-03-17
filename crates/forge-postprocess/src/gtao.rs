//! Ground Truth Ambient Occlusion (GTAO) configuration.
//!
//! GTAO uses horizon-based integration against the depth buffer to produce
//! a per-pixel occlusion factor.  The compute shader lives in
//! `assets/shaders/postprocess/gtao.wgsl`.
//!
//! ## Temporal filtering
//!
//! When `temporal_enabled` is true, the output of the GTAO pass is blended
//! with the previous frame's AO using a neighborhood-clamped exponential
//! moving average.  The temporal filter runs as a separate compute dispatch
//! (see `assets/shaders/postprocess/gtao_temporal.wgsl`).
//!
//! ## Multi-bounce approximation
//!
//! Standard AO only models single-bounce occlusion which over-darkens
//! concavities on bright surfaces.  When `multi_bounce` is true the
//! compositing pass applies the Jimenez 2016 correction:
//!
//! ```text
//! ao_multi = ao + albedo * (1 - ao) * ao
//! ```
//!
//! This approximation is applied during forward-pass compositing, not inside
//! the GTAO compute shader itself.

use serde::{Deserialize, Serialize};

/// Default value for [`GtaoConfig::temporal_blend`].
fn default_temporal_blend() -> f32 {
    0.9
}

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
    /// Enable temporal reprojection of AO results.
    #[serde(default)]
    pub temporal_enabled: bool,
    /// Blend factor for temporal AO (0.0-1.0). Higher = more history.
    #[serde(default = "default_temporal_blend")]
    pub temporal_blend: f32,
    /// Enable multi-bounce approximation (accounts for light bouncing in concavities).
    #[serde(default)]
    pub multi_bounce: bool,
    /// Enable bilateral upsampling when using half_res mode.
    #[serde(default)]
    pub bilateral_upsample: bool,
}

impl Default for GtaoConfig {
    fn default() -> Self {
        Self {
            radius: 1.5,
            intensity: 1.0,
            slices: 4,
            steps: 4,
            half_res: true,
            temporal_enabled: false,
            temporal_blend: default_temporal_blend(),
            multi_bounce: false,
            bilateral_upsample: false,
        }
    }
}

/// Multi-bounce AO approximation (Jimenez 2016).
///
/// Given single-bounce AO and surface albedo, returns corrected AO
/// that accounts for light bouncing in concavities.
///
/// Bright surfaces bounce more light into concavities, so this
/// correction lifts the AO value proportionally to the albedo.
///
/// # Arguments
/// * `ao` – Single-bounce ambient occlusion in `[0, 1]`.
/// * `albedo` – Surface albedo (average reflectance) in `[0, 1]`.
pub fn multi_bounce_ao(ao: f32, albedo: f32) -> f32 {
    ao + albedo * (1.0 - ao) * ao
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
        assert!(!cfg.temporal_enabled);
        assert_eq!(cfg.temporal_blend, 0.9);
        assert!(!cfg.multi_bounce);
        assert!(!cfg.bilateral_upsample);
    }

    #[test]
    fn gtao_config_ron_roundtrip() {
        let cfg = GtaoConfig {
            radius: 2.0,
            intensity: 0.8,
            slices: 8,
            steps: 6,
            half_res: false,
            temporal_enabled: true,
            temporal_blend: 0.85,
            multi_bounce: true,
            bilateral_upsample: true,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: GtaoConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }

    #[test]
    fn gtao_config_deserialize_without_new_fields() {
        // Existing RON data that predates the new fields should still
        // deserialize thanks to `#[serde(default)]`.
        let ron_str = r#"(
            radius: 1.5,
            intensity: 1.0,
            slices: 4,
            steps: 4,
            half_res: true,
        )"#;
        let cfg: GtaoConfig = ron::from_str(ron_str).expect("deserialize legacy");
        assert!(!cfg.temporal_enabled);
        assert_eq!(cfg.temporal_blend, 0.9);
        assert!(!cfg.multi_bounce);
        assert!(!cfg.bilateral_upsample);
    }

    #[test]
    fn multi_bounce_ao_identity() {
        // With albedo 0 there is no bounce contribution.
        let ao = 0.5;
        assert_eq!(multi_bounce_ao(ao, 0.0), ao);
    }

    #[test]
    fn multi_bounce_ao_white_surface() {
        // With full albedo the AO is lifted.
        let ao = 0.5_f32;
        let result = multi_bounce_ao(ao, 1.0);
        // 0.5 + 1.0 * 0.5 * 0.5 = 0.75
        assert!((result - 0.75).abs() < 1e-6);
    }

    #[test]
    fn multi_bounce_ao_extremes() {
        // Fully occluded (ao=0) stays 0 regardless of albedo.
        assert_eq!(multi_bounce_ao(0.0, 1.0), 0.0);
        // Fully unoccluded (ao=1) stays 1 regardless of albedo.
        assert_eq!(multi_bounce_ao(1.0, 1.0), 1.0);
    }
}
