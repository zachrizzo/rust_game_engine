//! Tone mapping operators for HDR → SDR conversion.
//!
//! The engine stores lighting in linear HDR; one of the tone-map operators
//! listed here is applied as the final post-processing step to bring values
//! into the displayable [0, 1] range.
//!
//! The GPU shader lives in `assets/shaders/postprocess/tonemap.wgsl`.

use serde::{Deserialize, Serialize};

/// Available tone-mapping operators.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum ToneMapOperator {
    /// ACES Filmic curve – good highlight roll-off and colour preservation.
    AcesFilmic,
    /// Classic Reinhard global operator.
    Reinhard,
    /// AgX – designed for wide-gamut / HDR displays.
    AgX,
    /// Identity (no tone mapping).  Useful for debugging.
    None,
}

impl Default for ToneMapOperator {
    fn default() -> Self {
        Self::AcesFilmic
    }
}

/// Configuration for the tone-mapping pass.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ToneMapConfig {
    /// Which tone-map curve to apply.
    pub operator: ToneMapOperator,
    /// Pre-tonemap exposure multiplier (applied in linear space).
    pub exposure: f32,
    /// Output gamma correction exponent.
    pub gamma: f32,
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
        let cfg = ToneMapConfig {
            operator: ToneMapOperator::AgX,
            exposure: 1.5,
            gamma: 2.4,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: ToneMapConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }

    #[test]
    fn tonemap_operator_none_roundtrip() {
        let cfg = ToneMapConfig {
            operator: ToneMapOperator::None,
            exposure: 0.5,
            gamma: 1.0,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: ToneMapConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }
}
