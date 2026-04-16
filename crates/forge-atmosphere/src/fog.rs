//! Distance and height-based fog system.

use serde::{Deserialize, Serialize};

use crate::common::{blend_color, clamp_non_negative, clamp_unit, exp_decay, Color3};

/// Configuration for distance/height fog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FogConfig {
    /// Fog color (typically matches the horizon/sky color).
    pub color: Color3,
    /// Fog density (higher = thicker fog).
    pub density: f32,
    /// Distance at which fog begins to appear.
    pub start_distance: f32,
    /// Rate at which fog density decreases with height.
    pub height_falloff: f32,
    /// Whether fog is enabled.
    pub enabled: bool,
}

impl Default for FogConfig {
    fn default() -> Self {
        Self {
            color: [0.7, 0.75, 0.8],
            density: 0.02,
            start_distance: 50.0,
            height_falloff: 0.1,
            enabled: true,
        }
    }
}

impl FogConfig {
    /// Compute the fog factor for a fragment at the given distance and height.
    ///
    /// Returns a value in 0.0..1.0 where 0.0 = no fog, 1.0 = fully fogged.
    /// Usage: `final_color = mix(fragment_color, fog_color, fog_factor)`
    pub fn fog_factor(&self, distance: f32, height: f32) -> f32 {
        if !self.enabled || distance < self.start_distance {
            return 0.0;
        }

        let dist = distance - self.start_distance;
        // DRY Fix #3: Use shared `exp_decay` instead of inline `(-x * k).exp()`.
        // Exponential distance fog: 1.0 - e^(-dist * density)
        let distance_factor = 1.0 - exp_decay(dist, self.density);
        // Height-based falloff: fog is denser near ground
        let height_factor = exp_decay(height.max(0.0), self.height_falloff);

        clamp_unit(distance_factor * height_factor)
    }

    // DRY Fix #6: `apply_fog` method so every consumer does not have to
    // manually write `lerp_color(&fragment, &fog.color, fog.fog_factor(...))`.
    /// Apply fog to a fragment color, blending toward `self.color` by the
    /// computed fog factor.
    ///
    /// Equivalent to `mix(fragment_color, fog_color, fog_factor(distance, height))`.
    pub fn apply_fog(&self, fragment_color: &Color3, distance: f32, height: f32) -> Color3 {
        let factor = self.fog_factor(distance, height);
        blend_color(fragment_color, &self.color, factor)
    }

    // DRY Fix #8 (fog portion): Validate/clamp fields to valid ranges.
    /// Clamp all fields to valid ranges in-place.
    pub fn validate(&mut self) {
        self.color = crate::common::clamp_color(&self.color);
        self.density = clamp_non_negative(self.density);
        self.start_distance = clamp_non_negative(self.start_distance);
        self.height_falloff = clamp_non_negative(self.height_falloff);
    }
}

// DRY Fix #10: Use the atmosphere_component macro instead of hand-written
// Component + Default + new() boilerplate.
crate::atmosphere_component! {
    /// ECS component for fog applied to a scene/camera.
    pub struct FogComponent {
        config_type: FogConfig,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_config_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            FogConfig {
                color: [0.5, 0.6, 0.7],
                density: 0.05,
                start_distance: 100.0,
                height_falloff: 0.2,
                enabled: true,
            },
            FogConfig
        );
    }

    #[test]
    fn no_fog_before_start_distance() {
        let fog = FogConfig {
            start_distance: 100.0,
            ..Default::default()
        };
        assert_eq!(fog.fog_factor(50.0, 0.0), 0.0);
        assert_eq!(fog.fog_factor(99.9, 0.0), 0.0);
    }

    #[test]
    fn fog_increases_with_distance() {
        let fog = FogConfig::default();
        let f1 = fog.fog_factor(100.0, 0.0);
        let f2 = fog.fog_factor(200.0, 0.0);
        assert!(
            f2 > f1,
            "Fog should increase with distance: {} > {}",
            f2,
            f1
        );
    }

    #[test]
    fn fog_decreases_with_height() {
        let fog = FogConfig::default();
        let f_ground = fog.fog_factor(200.0, 0.0);
        let f_high = fog.fog_factor(200.0, 50.0);
        assert!(
            f_ground > f_high,
            "Fog should be less at height: ground={} > high={}",
            f_ground,
            f_high
        );
    }

    #[test]
    fn disabled_fog_returns_zero() {
        let fog = FogConfig {
            enabled: false,
            ..Default::default()
        };
        assert_eq!(fog.fog_factor(1000.0, 0.0), 0.0);
    }

    #[test]
    fn fog_factor_clamps_to_one() {
        let fog = FogConfig {
            density: 10.0,
            start_distance: 0.0,
            ..Default::default()
        };
        let f = fog.fog_factor(10000.0, 0.0);
        assert!(
            (f - 1.0).abs() < 0.001,
            "Far distance should fully fog: {}",
            f
        );
    }

    // DRY Fix #6 test: apply_fog
    #[test]
    fn apply_fog_blends_toward_fog_color() {
        let fog = FogConfig {
            color: [1.0, 1.0, 1.0],
            density: 10.0,
            start_distance: 0.0,
            ..Default::default()
        };
        let fragment: Color3 = [0.0, 0.0, 0.0];
        let result = fog.apply_fog(&fragment, 1000.0, 0.0);
        // With very high density and distance, result should be nearly fog color
        assert!(result[0] > 0.99 && result[1] > 0.99 && result[2] > 0.99);
    }

    #[test]
    fn apply_fog_disabled_returns_fragment() {
        let fog = FogConfig {
            enabled: false,
            ..Default::default()
        };
        let fragment: Color3 = [0.5, 0.3, 0.1];
        let result = fog.apply_fog(&fragment, 1000.0, 0.0);
        assert_eq!(result, fragment);
    }

    // DRY Fix #8 test: validate
    #[test]
    fn fog_config_validate_clamps_negatives() {
        let mut cfg = FogConfig {
            color: [-0.1, 0.5, 1.5],
            density: -1.0,
            start_distance: -10.0,
            height_falloff: -0.5,
            enabled: true,
        };
        cfg.validate();
        assert_eq!(cfg.color, [0.0, 0.5, 1.0]);
        assert_eq!(cfg.density, 0.0);
        assert_eq!(cfg.start_distance, 0.0);
        assert_eq!(cfg.height_falloff, 0.0);
    }

    // DRY Fix #10 test: FogComponent via macro
    #[test]
    fn fog_component_default_matches_fog_config_default() {
        let comp = FogComponent::default();
        assert_eq!(comp.config, FogConfig::default());
    }
}
