//! Top-level post-processing pipeline configuration.

use serde::{Deserialize, Serialize};

use crate::bloom::BloomConfig;
use crate::common::{Quality, QualityPreset, ValidateConfig};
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

// Fix 9: Construct the entire pipeline from a single quality tier.
impl QualityPreset for PostProcessConfig {
    fn from_quality(quality: Quality) -> Self {
        Self {
            gtao: GtaoConfig::from_quality(quality),
            bloom: BloomConfig::from_quality(quality),
            tonemap: ToneMapConfig::from_quality(quality),
            ibl: IblConfig::from_quality(quality),
            taa: TaaConfig::from_quality(quality),
            ssr: SsrConfig::from_quality(quality),
            volumetric_fog: VolumetricFogConfig::from_quality(quality),
            enabled: true,
        }
    }
}

// Fix 10: Validate/clamp all sub-configs in one call.
impl ValidateConfig for PostProcessConfig {
    fn validated(self) -> Self {
        Self {
            gtao: self.gtao.validated(),
            bloom: self.bloom.validated(),
            tonemap: self.tonemap.validated(),
            ibl: self.ibl.validated(),
            taa: self.taa.validated(),
            ssr: self.ssr.validated(),
            volumetric_fog: self.volumetric_fog.validated(),
            enabled: self.enabled,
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
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            PostProcessConfig {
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
            },
            PostProcessConfig
        );
    }

    #[test]
    fn postprocess_from_quality_low() {
        let cfg = PostProcessConfig::from_quality(Quality::Low);
        assert!(cfg.enabled);
        // Low quality disables expensive optional effects
        assert!(!cfg.taa.enabled);
        assert!(!cfg.ibl.enabled);
    }

    #[test]
    fn postprocess_from_quality_ultra() {
        let cfg = PostProcessConfig::from_quality(Quality::Ultra);
        assert!(cfg.enabled);
        assert!(cfg.taa.enabled);
        assert!(cfg.ssr.enabled);
    }

    #[test]
    fn postprocess_validated_propagates() {
        let cfg = PostProcessConfig {
            bloom: BloomConfig {
                threshold: -10.0,
                intensity: 99.0,
                passes: 0,
            },
            ssr: SsrConfig {
                max_steps: 0,
                ..SsrConfig::default()
            },
            ..PostProcessConfig::default()
        }
        .validated();
        assert_eq!(cfg.bloom.threshold, 0.0);
        assert_eq!(cfg.bloom.intensity, 2.0);
        assert_eq!(cfg.bloom.passes, 1);
        assert_eq!(cfg.ssr.max_steps, 1);
    }
}
