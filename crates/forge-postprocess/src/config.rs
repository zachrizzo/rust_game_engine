//! Top-level post-processing pipeline configuration.

use serde::{Deserialize, Serialize};

use crate::bloom::BloomConfig;
use crate::gtao::GtaoConfig;
use crate::ibl::IblConfig;
use crate::ssr::SsrConfig;
use crate::taa::TaaConfig;
use crate::tonemap::ToneMapConfig;
use crate::volumetric_fog::VolumetricFogConfig;

/// Master configuration for the entire post-processing stack.
///
/// When `enabled` is `false` the raw HDR framebuffer is presented without
/// any post-processing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PostProcessConfig {
    /// Ground Truth Ambient Occlusion settings.
    pub gtao: GtaoConfig,
    /// Bloom (glow) settings.
    pub bloom: BloomConfig,
    /// HDR → SDR tone mapping settings.
    pub tonemap: ToneMapConfig,
    /// Image-Based Lighting settings.
    #[serde(default)]
    pub ibl: IblConfig,
    /// Temporal Anti-Aliasing settings.
    #[serde(default)]
    pub taa: TaaConfig,
    /// Screen-Space Reflections settings.
    #[serde(default)]
    pub ssr: SsrConfig,
    /// Volumetric fog / god rays settings.
    #[serde(default)]
    pub volumetric_fog: VolumetricFogConfig,
    /// Master switch – disables the entire post-processing stack.
    pub enabled: bool,
}

impl Default for PostProcessConfig {
    fn default() -> Self {
        Self {
            gtao: GtaoConfig::default(),
            bloom: BloomConfig::default(),
            tonemap: ToneMapConfig::default(),
            ibl: IblConfig::default(),
            taa: TaaConfig::default(),
            ssr: SsrConfig::default(),
            volumetric_fog: VolumetricFogConfig::default(),
            enabled: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tonemap::ToneMapOperator;

    #[test]
    fn postprocess_config_default() {
        let cfg = PostProcessConfig::default();
        assert!(cfg.enabled);
        assert_eq!(cfg.gtao, GtaoConfig::default());
        assert_eq!(cfg.bloom, BloomConfig::default());
        assert_eq!(cfg.tonemap, ToneMapConfig::default());
    }

    #[test]
    fn postprocess_config_ron_roundtrip() {
        let cfg = PostProcessConfig {
            gtao: GtaoConfig {
                radius: 3.0,
                intensity: 0.5,
                slices: 8,
                steps: 8,
                half_res: false,
                temporal_enabled: true,
                temporal_blend: 0.85,
                multi_bounce: true,
                bilateral_upsample: false,
            },
            bloom: BloomConfig {
                threshold: 0.5,
                intensity: 0.1,
                passes: 4,
            },
            tonemap: crate::tonemap::ToneMapConfig {
                operator: ToneMapOperator::Reinhard,
                exposure: 2.0,
                gamma: 2.4,
            },
            ibl: IblConfig::default(),
            taa: TaaConfig::default(),
            ssr: SsrConfig::default(),
            volumetric_fog: VolumetricFogConfig::default(),
            enabled: false,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: PostProcessConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }
}
