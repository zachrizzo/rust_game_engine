//! Bloom post-processing effect.
//!
//! The bloom pipeline consists of three stages:
//! 1. **Bright-pass extraction** – pixels above `threshold` are isolated.
//! 2. **Dual-Kawase downsample** – progressive blur across `passes` mip levels.
//! 3. **Upsample & composite** – the blurred result is blended back at `intensity`.
//!
//! The GPU shader lives in `assets/shaders/postprocess/bloom.wgsl`.

use crate::common::{
    PostProcessEffect, Quality, QualityPreset, ValidateConfig, clamp_f32, clamp_u32,
    postprocess_config,
};

postprocess_config! {
    /// Configuration for the bloom post-processing pass.
    pub struct BloomConfig {
        /// Luminance threshold – only pixels brighter than this contribute.
        pub threshold: f32,
        /// Bloom strength multiplier when compositing back onto the scene.
        pub intensity: f32,
        /// Number of downsample passes (mip levels).  More passes produce a
        /// wider, softer bloom at additional GPU cost.
        pub passes: u32,
    }
}

impl Default for BloomConfig {
    fn default() -> Self {
        Self {
            threshold: 1.0,
            intensity: 0.04,
            passes: 6,
        }
    }
}

// Fix 8: Bloom is always active (no `enabled` toggle), so `is_enabled` returns
// true when intensity > 0.
impl PostProcessEffect for BloomConfig {
    fn is_enabled(&self) -> bool {
        self.intensity > 0.0
    }

    fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.intensity = 0.0;
        }
    }

    fn effect_name(&self) -> &'static str {
        "Bloom"
    }
}

// Fix 9: Quality presets for bloom.
impl QualityPreset for BloomConfig {
    fn from_quality(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self {
                threshold: 1.2,
                intensity: 0.02,
                passes: 3,
            },
            Quality::Medium => Self {
                threshold: 1.0,
                intensity: 0.04,
                passes: 4,
            },
            Quality::High => Self {
                threshold: 1.0,
                intensity: 0.04,
                passes: 6,
            },
            Quality::Ultra => Self {
                threshold: 0.8,
                intensity: 0.06,
                passes: 8,
            },
        }
    }
}

// Fix 10: Validate/clamp fields.
impl ValidateConfig for BloomConfig {
    fn validated(self) -> Self {
        Self {
            threshold: clamp_f32(self.threshold, 0.0, 10.0),
            intensity: clamp_f32(self.intensity, 0.0, 2.0),
            passes: clamp_u32(self.passes, 1, 12),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloom_config_default() {
        let cfg = BloomConfig::default();
        assert_eq!(cfg.threshold, 1.0);
        assert_eq!(cfg.intensity, 0.04);
        assert_eq!(cfg.passes, 6);
    }

    #[test]
    fn bloom_config_ron_roundtrip() {
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            BloomConfig {
                threshold: 0.8,
                intensity: 0.1,
                passes: 4,
            },
            BloomConfig
        );
    }

    #[test]
    fn bloom_effect_trait() {
        let mut cfg = BloomConfig::default();
        assert!(cfg.is_enabled());
        assert_eq!(cfg.effect_name(), "Bloom");
        cfg.set_enabled(false);
        assert!(!cfg.is_enabled());
    }

    #[test]
    fn bloom_quality_presets() {
        let low = BloomConfig::from_quality(Quality::Low);
        let ultra = BloomConfig::from_quality(Quality::Ultra);
        assert!(low.passes < ultra.passes);
    }

    #[test]
    fn bloom_validate_clamps() {
        let cfg = BloomConfig {
            threshold: -1.0,
            intensity: 99.0,
            passes: 0,
        }
        .validated();
        assert_eq!(cfg.threshold, 0.0);
        assert_eq!(cfg.intensity, 2.0);
        assert_eq!(cfg.passes, 1);
    }
}
