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

use crate::common::{
    DEFAULT_HALF_RES, DEFAULT_INTENSITY, PostProcessEffect, Quality, QualityPreset, ValidateConfig,
    clamp_f32, clamp_u32, postprocess_config, temporal_blend_default,
};

postprocess_config! {
    /// Configuration for the GTAO ambient-occlusion pass.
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
        pub temporal_enabled: bool,
        /// Blend factor for temporal AO (0.0-1.0). Higher = more history.
        #[serde(default = "temporal_blend_default::value")]
        pub temporal_blend: f32,
        /// Enable multi-bounce approximation (accounts for light bouncing in concavities).
        pub multi_bounce: bool,
        /// Enable bilateral upsampling when using half_res mode.
        pub bilateral_upsample: bool,
    }
}

impl Default for GtaoConfig {
    fn default() -> Self {
        Self {
            radius: 1.5,
            intensity: DEFAULT_INTENSITY,
            slices: 4,
            steps: 4,
            half_res: DEFAULT_HALF_RES,
            temporal_enabled: false,
            temporal_blend: temporal_blend_default::value(),
            multi_bounce: false,
            bilateral_upsample: false,
        }
    }
}

// Fix 8: PostProcessEffect — GTAO has no `enabled` toggle; it is active when
// intensity > 0.
impl PostProcessEffect for GtaoConfig {
    fn is_enabled(&self) -> bool {
        self.intensity > 0.0
    }

    fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.intensity = 0.0;
        }
    }

    fn effect_name(&self) -> &'static str {
        "GTAO"
    }
}

// Fix 9: Quality presets.
impl QualityPreset for GtaoConfig {
    fn from_quality(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self {
                slices: 2,
                steps: 2,
                half_res: true,
                temporal_enabled: false,
                multi_bounce: false,
                bilateral_upsample: false,
                ..Self::default()
            },
            Quality::Medium => Self::default(),
            Quality::High => Self {
                slices: 6,
                steps: 6,
                half_res: false,
                temporal_enabled: true,
                multi_bounce: true,
                bilateral_upsample: true,
                ..Self::default()
            },
            Quality::Ultra => Self {
                slices: 8,
                steps: 8,
                half_res: false,
                temporal_enabled: true,
                multi_bounce: true,
                bilateral_upsample: true,
                ..Self::default()
            },
        }
    }
}

// Fix 10: Validate/clamp fields.
impl ValidateConfig for GtaoConfig {
    fn validated(self) -> Self {
        Self {
            radius: clamp_f32(self.radius, 0.1, 10.0),
            intensity: clamp_f32(self.intensity, 0.0, 5.0),
            slices: clamp_u32(self.slices, 1, 16),
            steps: clamp_u32(self.steps, 1, 16),
            temporal_blend: clamp_f32(self.temporal_blend, 0.0, 1.0),
            ..self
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
        assert_eq!(cfg.intensity, DEFAULT_INTENSITY);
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
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            GtaoConfig {
                radius: 2.0,
                intensity: 0.8,
                slices: 8,
                steps: 6,
                half_res: false,
                temporal_enabled: true,
                temporal_blend: 0.85,
                multi_bounce: true,
                bilateral_upsample: true,
            },
            GtaoConfig
        );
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
        let ao = 0.5;
        assert_eq!(multi_bounce_ao(ao, 0.0), ao);
    }

    #[test]
    fn multi_bounce_ao_white_surface() {
        let ao = 0.5_f32;
        let result = multi_bounce_ao(ao, 1.0);
        assert!((result - 0.75).abs() < 1e-6);
    }

    #[test]
    fn multi_bounce_ao_extremes() {
        assert_eq!(multi_bounce_ao(0.0, 1.0), 0.0);
        assert_eq!(multi_bounce_ao(1.0, 1.0), 1.0);
    }

    #[test]
    fn gtao_effect_trait() {
        let mut cfg = GtaoConfig::default();
        assert!(cfg.is_enabled());
        assert_eq!(cfg.effect_name(), "GTAO");
        cfg.set_enabled(false);
        assert!(!cfg.is_enabled());
    }

    #[test]
    fn gtao_quality_presets() {
        let low = GtaoConfig::from_quality(Quality::Low);
        let ultra = GtaoConfig::from_quality(Quality::Ultra);
        assert!(low.slices < ultra.slices);
        assert!(low.steps < ultra.steps);
    }

    #[test]
    fn gtao_validate_clamps() {
        let cfg = GtaoConfig {
            radius: 0.0,
            intensity: -1.0,
            slices: 0,
            steps: 100,
            temporal_blend: 2.0,
            ..GtaoConfig::default()
        }
        .validated();
        assert_eq!(cfg.radius, 0.1);
        assert_eq!(cfg.intensity, 0.0);
        assert_eq!(cfg.slices, 1);
        assert_eq!(cfg.steps, 16);
        assert_eq!(cfg.temporal_blend, 1.0);
    }
}
