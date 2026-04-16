//! Shared types, traits, constants, and helpers for post-processing configs.
//!
//! This module consolidates patterns that were previously duplicated across
//! individual effect modules: enable/disable toggles, common default values,
//! parameter clamping, serde default helpers, quality presets, and the
//! `PostProcessEffect` trait.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Fix 1 & 2: Shared default constants for `enabled`, `half_res`, etc.
// ---------------------------------------------------------------------------

/// Default for `enabled` fields on optional effects (SSR, TAA, IBL, fog, etc.).
pub const DEFAULT_ENABLED: bool = false;

/// Default for `half_res` fields (GTAO, SSR, volumetric fog).
pub const DEFAULT_HALF_RES: bool = true;

// ---------------------------------------------------------------------------
// Fix 3: Shared default constants for common numeric fields
// ---------------------------------------------------------------------------

/// Default intensity multiplier shared by BloomConfig, GtaoConfig, IblConfig.
pub const DEFAULT_INTENSITY: f32 = 1.0;

/// Default max ray/march distance shared by SsrConfig and VolumetricFogConfig.
pub const DEFAULT_MAX_DISTANCE: f32 = 200.0;

// ---------------------------------------------------------------------------
// Fix 5: Macro to eliminate standalone serde default functions
// ---------------------------------------------------------------------------

/// Generate a module containing a `value()` function suitable for
/// `#[serde(default = "...")]` without hand-writing a free function each time.
///
/// # Example
///
/// ```ignore
/// serde_default!(temporal_blend_default, f32, 0.9);
///
/// #[serde(default = "temporal_blend_default::value")]
/// pub temporal_blend: f32,
/// ```
macro_rules! serde_default {
    ($mod_name:ident, $ty:ty, $val:expr) => {
        pub mod $mod_name {
            #[inline]
            pub fn value() -> $ty {
                $val
            }
        }
    };
}

// Pre-defined serde defaults used by multiple modules.
serde_default!(temporal_blend_default, f32, 0.9);

// ---------------------------------------------------------------------------
// Fix 6: Macro for uniform derive attributes on config structs
// ---------------------------------------------------------------------------

/// Apply the canonical set of derive attributes for a post-processing config
/// struct. This ensures every config struct has a consistent, correctly-ordered
/// derive list and the `#[serde(default)]` attribute when desired.
///
/// # Usage
///
/// ```ignore
/// postprocess_config! {
///     /// Doc comment for SsrConfig.
///     pub struct SsrConfig {
///         pub enabled: bool,
///         pub max_steps: u32,
///     }
/// }
/// ```
macro_rules! postprocess_config {
    (
        $( #[doc = $doc:literal] )*
        pub struct $name:ident {
            $(
                $( #[$field_meta:meta] )*
                pub $field:ident : $ty:ty,
            )*
        }
    ) => {
        $( #[doc = $doc] )*
        #[derive(Clone, Debug, PartialEq, ::serde::Serialize, ::serde::Deserialize)]
        #[serde(default)]
        pub struct $name {
            $(
                $( #[$field_meta] )*
                pub $field: $ty,
            )*
        }
    };
}

pub(crate) use postprocess_config;

// ---------------------------------------------------------------------------
// Fix 8: PostProcessEffect trait — shared interface for all configs
// ---------------------------------------------------------------------------

/// Uniform interface for querying and toggling individual post-processing
/// effects. Implemented by every config struct that carries an `enabled` flag.
pub trait PostProcessEffect {
    /// Returns `true` if this effect is active.
    fn is_enabled(&self) -> bool;

    /// Set whether the effect is active.
    fn set_enabled(&mut self, enabled: bool);

    /// Human-readable effect name (e.g. "SSR", "Bloom").
    fn effect_name(&self) -> &'static str;
}

// ---------------------------------------------------------------------------
// Fix 9: Quality presets
// ---------------------------------------------------------------------------

/// Predefined quality tiers that each effect can map to concrete parameter
/// values via the [`QualityPreset`] trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quality {
    /// Minimal cost — suitable for low-end GPUs.
    Low,
    /// Balanced quality vs. performance.
    Medium,
    /// High quality — default for desktop GPUs.
    High,
    /// Maximum quality regardless of cost.
    Ultra,
}

/// Construct a config from a predefined quality tier.
pub trait QualityPreset: Sized {
    fn from_quality(quality: Quality) -> Self;
}

// ---------------------------------------------------------------------------
// Fix 10: Clamping / validation helpers
// ---------------------------------------------------------------------------

/// Clamp `value` to `[min, max]` — a trivial wrapper that reads more
/// clearly at call-sites than the chained `.max().min()` idiom and avoids
/// accidentally swapping the bounds.
#[inline]
pub fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
    value.clamp(min, max)
}

/// Clamp `value` to `[min, max]` for `u32`.
#[inline]
pub fn clamp_u32(value: u32, min: u32, max: u32) -> u32 {
    value.clamp(min, max)
}

/// Validate and clamp all fields of a config that lie within known safe ranges.
///
/// Each effect module implements this for its config type.
pub trait ValidateConfig {
    /// Return a copy with all fields clamped to their valid ranges.
    fn validated(self) -> Self;
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_f32_within_range() {
        assert_eq!(clamp_f32(0.5, 0.0, 1.0), 0.5);
    }

    #[test]
    fn clamp_f32_below() {
        assert_eq!(clamp_f32(-1.0, 0.0, 1.0), 0.0);
    }

    #[test]
    fn clamp_f32_above() {
        assert_eq!(clamp_f32(5.0, 0.0, 1.0), 1.0);
    }

    #[test]
    fn clamp_u32_works() {
        assert_eq!(clamp_u32(0, 1, 10), 1);
        assert_eq!(clamp_u32(5, 1, 10), 5);
        assert_eq!(clamp_u32(99, 1, 10), 10);
    }

    #[test]
    fn quality_ron_roundtrip() {
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(Quality::Ultra, Quality);
    }

    #[test]
    fn serde_default_macro_produces_correct_value() {
        assert_eq!(temporal_blend_default::value(), 0.9);
    }
}
