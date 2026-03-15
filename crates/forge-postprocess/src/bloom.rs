//! Bloom post-processing effect.
//!
//! The bloom pipeline consists of three stages:
//! 1. **Bright-pass extraction** – pixels above `threshold` are isolated.
//! 2. **Dual-Kawase downsample** – progressive blur across `passes` mip levels.
//! 3. **Upsample & composite** – the blurred result is blended back at `intensity`.
//!
//! The GPU shader lives in `assets/shaders/postprocess/bloom.wgsl`.

use serde::{Deserialize, Serialize};

/// Configuration for the bloom post-processing pass.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BloomConfig {
    /// Luminance threshold – only pixels brighter than this contribute.
    pub threshold: f32,
    /// Bloom strength multiplier when compositing back onto the scene.
    pub intensity: f32,
    /// Number of downsample passes (mip levels).  More passes produce a
    /// wider, softer bloom at additional GPU cost.
    pub passes: u32,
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
        let cfg = BloomConfig {
            threshold: 0.8,
            intensity: 0.1,
            passes: 4,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: BloomConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }
}
