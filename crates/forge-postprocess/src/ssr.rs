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

use crate::common::{
    DEFAULT_ENABLED, DEFAULT_HALF_RES, DEFAULT_MAX_DISTANCE, PostProcessEffect, Quality,
    QualityPreset, ValidateConfig, clamp_f32, clamp_u32, postprocess_config,
};

postprocess_config! {
    /// Configuration for the Screen-Space Reflections post-processing pass.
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
}

impl Default for SsrConfig {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_ENABLED,
            max_steps: 64,
            max_distance: 100.0,
            thickness: 0.1,
            stride: 2.0,
            roughness_threshold: 0.5,
            half_res: DEFAULT_HALF_RES,
        }
    }
}

// Fix 8: Shared trait implementation.
impl PostProcessEffect for SsrConfig {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    fn effect_name(&self) -> &'static str {
        "SSR"
    }
}

// Fix 9: Quality presets.
impl QualityPreset for SsrConfig {
    fn from_quality(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self {
                enabled: true,
                max_steps: 32,
                max_distance: 50.0,
                thickness: 0.2,
                stride: 4.0,
                roughness_threshold: 0.3,
                half_res: true,
            },
            Quality::Medium => Self {
                enabled: true,
                ..Self::default()
            },
            Quality::High => Self {
                enabled: true,
                max_steps: 96,
                max_distance: 150.0,
                thickness: 0.1,
                stride: 1.0,
                roughness_threshold: 0.5,
                half_res: false,
            },
            Quality::Ultra => Self {
                enabled: true,
                max_steps: 128,
                max_distance: DEFAULT_MAX_DISTANCE,
                thickness: 0.05,
                stride: 1.0,
                roughness_threshold: 0.7,
                half_res: false,
            },
        }
    }
}

// Fix 10: Validate/clamp fields.
impl ValidateConfig for SsrConfig {
    fn validated(self) -> Self {
        Self {
            max_steps: clamp_u32(self.max_steps, 1, 512),
            max_distance: clamp_f32(self.max_distance, 1.0, 1000.0),
            thickness: clamp_f32(self.thickness, 0.001, 10.0),
            stride: clamp_f32(self.stride, 0.5, 16.0),
            roughness_threshold: clamp_f32(self.roughness_threshold, 0.0, 1.0),
            ..self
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
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            SsrConfig {
                enabled: true,
                max_steps: 128,
                max_distance: 200.0,
                thickness: 0.2,
                stride: 4.0,
                roughness_threshold: 0.3,
                half_res: false,
            },
            SsrConfig
        );
    }

    #[test]
    fn ssr_effect_trait() {
        let mut cfg = SsrConfig::default();
        assert!(!cfg.is_enabled());
        assert_eq!(cfg.effect_name(), "SSR");
        cfg.set_enabled(true);
        assert!(cfg.is_enabled());
    }

    #[test]
    fn ssr_quality_presets() {
        let low = SsrConfig::from_quality(Quality::Low);
        let ultra = SsrConfig::from_quality(Quality::Ultra);
        assert!(low.max_steps < ultra.max_steps);
        assert!(low.stride > ultra.stride);
    }

    #[test]
    fn ssr_validate_clamps() {
        let cfg = SsrConfig {
            max_steps: 0,
            max_distance: 0.0,
            thickness: 0.0,
            stride: 0.0,
            roughness_threshold: 5.0,
            ..SsrConfig::default()
        }
        .validated();
        assert_eq!(cfg.max_steps, 1);
        assert_eq!(cfg.max_distance, 1.0);
        assert_eq!(cfg.thickness, 0.001);
        assert_eq!(cfg.stride, 0.5);
        assert_eq!(cfg.roughness_threshold, 1.0);
    }
}
