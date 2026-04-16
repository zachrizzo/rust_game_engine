//! Shared types, constants, and helpers used across the atmosphere crate.

use forge_math::interpolation::lerp_color;
use glam::Vec3;

// ---------------------------------------------------------------------------
// DRY Fix #1: Type alias for the `[f32; 3]` color representation used
// throughout sky, fog, and water configs.
// ---------------------------------------------------------------------------

/// RGB color represented as three f32 components in `[0.0, 1.0]` range.
pub type Color3 = [f32; 3];

// ---------------------------------------------------------------------------
// DRY Fix #2: Named constants for the sky palette used in ambient_color().
// Previously these were anonymous literals buried inside an if/else chain.
// ---------------------------------------------------------------------------

/// Night sky color (dark blue).
pub const SKY_NIGHT: Color3 = [0.02, 0.02, 0.08];
/// Daytime sky color (sky blue).
pub const SKY_DAY: Color3 = [0.4, 0.6, 1.0];
/// Sunset/sunrise sky color (warm orange).
pub const SKY_SUNSET: Color3 = [0.8, 0.4, 0.1];

// ---------------------------------------------------------------------------
// DRY Fix #3: Exponential decay helper — replaces the repeated pattern
//     `1.0 - (-distance * coefficient).exp()`  (distance fog)
//     `(-height * falloff).exp()`               (height fog)
// Both are the same underlying `e^(-x*k)` curve.
// ---------------------------------------------------------------------------

/// Compute exponential decay: `e^(-value * rate)`.
///
/// Useful for fog density, height falloff, and any Beer-Lambert-style
/// attenuation. Returns a value in `(0.0, 1.0]` where 1.0 means no decay.
#[inline]
pub fn exp_decay(value: f32, rate: f32) -> f32 {
    (-value * rate).exp()
}

// ---------------------------------------------------------------------------
// DRY Fix #9: Vec3 <-> [f32; 3] conversion helpers.
// Previously `TimeOfDay::apply_to` manually destructured `Vec3` to an array.
// ---------------------------------------------------------------------------

/// Convert a `Vec3` to a `Color3` / `[f32; 3]` array.
#[inline]
pub fn vec3_to_array(v: Vec3) -> Color3 {
    [v.x, v.y, v.z]
}

/// Convert a `Color3` / `[f32; 3]` array to a `Vec3`.
#[inline]
pub fn array_to_vec3(a: &Color3) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

// ---------------------------------------------------------------------------
// DRY Fix #6: Generic "blend toward a target color by a factor" helper.
// Used by FogConfig::apply_fog and WaterConfig::depth_color to avoid
// every call site manually writing `lerp_color(&src, &target, factor)`.
// ---------------------------------------------------------------------------

/// Blend `source` toward `target` by `factor` (0.0 = all source, 1.0 = all target).
#[inline]
pub fn blend_color(source: &Color3, target: &Color3, factor: f32) -> Color3 {
    lerp_color(source, target, factor.clamp(0.0, 1.0))
}

// ---------------------------------------------------------------------------
// DRY Fix #8: Shared validation/clamping for config fields.
// All three config types (Sky, Fog, Water) have fields that must stay within
// physically meaningful ranges. This helper centralises the clamping logic.
// ---------------------------------------------------------------------------

/// Clamp a non-negative f32 field (density, intensity, speed, etc.).
#[inline]
pub fn clamp_non_negative(value: f32) -> f32 {
    value.max(0.0)
}

/// Clamp an f32 field to `[0.0, 1.0]` (opacity, factors, ratios).
#[inline]
pub fn clamp_unit(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// Clamp each component of a color to `[0.0, 1.0]`.
#[inline]
pub fn clamp_color(color: &Color3) -> Color3 {
    [
        clamp_unit(color[0]),
        clamp_unit(color[1]),
        clamp_unit(color[2]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_decay_zero_rate_returns_one() {
        assert!((exp_decay(100.0, 0.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn exp_decay_large_rate_approaches_zero() {
        assert!(exp_decay(10.0, 10.0) < 1e-6);
    }

    #[test]
    fn vec3_roundtrips_through_array() {
        let v = Vec3::new(1.0, 2.0, 3.0);
        let a = vec3_to_array(v);
        let v2 = array_to_vec3(&a);
        assert_eq!(v, v2);
    }

    #[test]
    fn blend_color_extremes() {
        let black: Color3 = [0.0, 0.0, 0.0];
        let white: Color3 = [1.0, 1.0, 1.0];
        let result_zero = blend_color(&black, &white, 0.0);
        let result_one = blend_color(&black, &white, 1.0);
        assert_eq!(result_zero, black);
        assert_eq!(result_one, white);
    }

    #[test]
    fn clamp_non_negative_floors_at_zero() {
        assert_eq!(clamp_non_negative(-5.0), 0.0);
        assert_eq!(clamp_non_negative(3.0), 3.0);
    }

    #[test]
    fn clamp_unit_clamps_both_ends() {
        assert_eq!(clamp_unit(-0.5), 0.0);
        assert_eq!(clamp_unit(1.5), 1.0);
        assert!((clamp_unit(0.5) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn clamp_color_clamps_all_channels() {
        let c: Color3 = [-0.1, 0.5, 1.2];
        let clamped = clamp_color(&c);
        assert_eq!(clamped, [0.0, 0.5, 1.0]);
    }
}
