//! Tone mapping operators for HDR → SDR conversion.
//!
//! The engine stores lighting in linear HDR; one of the tone-map operators
//! listed here is applied as the final post-processing step to bring values
//! into the displayable [0, 1] range.
//!
//! The GPU shader lives in `assets/shaders/postprocess/tonemap.wgsl`.

use serde::{Deserialize, Serialize};

use crate::common::{
    PostProcessEffect, Quality, QualityPreset, ValidateConfig, clamp_f32, postprocess_config,
};

/// Available tone-mapping operators.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ToneMapOperator {
    /// ACES Filmic curve – good highlight roll-off and colour preservation.
    #[default]
    AcesFilmic,
    /// Classic Reinhard global operator.
    Reinhard,
    /// AgX – designed for wide-gamut / HDR displays.
    AgX,
    /// Identity (no tone mapping).  Useful for debugging.
    None,
}

postprocess_config! {
    /// Configuration for the tone-mapping pass.
    pub struct ToneMapConfig {
        /// Which tone-map curve to apply.
        pub operator: ToneMapOperator,
        /// Pre-tonemap exposure multiplier (applied in linear space).
        pub exposure: f32,
        /// Output gamma correction exponent.
        pub gamma: f32,
    }
}

impl Default for ToneMapConfig {
    fn default() -> Self {
        Self {
            operator: ToneMapOperator::default(),
            exposure: 1.0,
            gamma: 2.2,
        }
    }
}

// Fix 8: Tone mapping is always active unless operator is None.
impl PostProcessEffect for ToneMapConfig {
    fn is_enabled(&self) -> bool {
        self.operator != ToneMapOperator::None
    }

    fn set_enabled(&mut self, enabled: bool) {
        if !enabled {
            self.operator = ToneMapOperator::None;
        }
    }

    fn effect_name(&self) -> &'static str {
        "ToneMap"
    }
}

// Fix 9: Quality presets — tone mapping is not quality-sensitive, but exposure
// can be tuned.
impl QualityPreset for ToneMapConfig {
    fn from_quality(_quality: Quality) -> Self {
        Self::default()
    }
}

// Fix 10: Validate/clamp fields.
impl ValidateConfig for ToneMapConfig {
    fn validated(self) -> Self {
        Self {
            operator: self.operator,
            exposure: clamp_f32(self.exposure, 0.0, 20.0),
            gamma: clamp_f32(self.gamma, 0.1, 5.0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tonemap_config_default() {
        let cfg = ToneMapConfig::default();
        assert_eq!(cfg.operator, ToneMapOperator::AcesFilmic);
        assert_eq!(cfg.exposure, 1.0);
        assert_eq!(cfg.gamma, 2.2);
    }

    #[test]
    fn tonemap_config_ron_roundtrip() {
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            ToneMapConfig {
                operator: ToneMapOperator::AgX,
                exposure: 1.5,
                gamma: 2.4,
            },
            ToneMapConfig
        );
    }

    #[test]
    fn tonemap_operator_none_roundtrip() {
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            ToneMapConfig {
                operator: ToneMapOperator::None,
                exposure: 0.5,
                gamma: 1.0,
            },
            ToneMapConfig
        );
    }

    #[test]
    fn tonemap_effect_trait() {
        let mut cfg = ToneMapConfig::default();
        assert!(cfg.is_enabled());
        assert_eq!(cfg.effect_name(), "ToneMap");
        cfg.set_enabled(false);
        assert!(!cfg.is_enabled());
    }

    #[test]
    fn tonemap_validate_clamps() {
        let cfg = ToneMapConfig {
            operator: ToneMapOperator::AcesFilmic,
            exposure: -1.0,
            gamma: 0.0,
        }
        .validated();
        assert_eq!(cfg.exposure, 0.0);
        assert_eq!(cfg.gamma, 0.1);
    }
}
