//! Procedural sky system with Rayleigh/Mie scattering.

use forge_math::interpolation::lerp_color;
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::common::{
    clamp_non_negative, vec3_to_array, Color3, SKY_DAY, SKY_NIGHT, SKY_SUNSET,
};

/// Configuration for the procedural sky rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkyConfig {
    /// Normalized direction TO the sun.
    pub sun_direction: Color3,
    /// Sun brightness (default 20.0).
    pub sun_intensity: f32,
    /// Sun color (default warm white).
    pub sun_color: Color3,
    /// Rayleigh scattering coefficient (default 1.0).
    pub rayleigh_coefficient: f32,
    /// Mie scattering coefficient for haze (default 0.005).
    pub mie_coefficient: f32,
    /// Atmospheric turbidity/clarity (default 2.0).
    pub turbidity: f32,
}

impl Default for SkyConfig {
    fn default() -> Self {
        Self {
            sun_direction: [0.0, 1.0, 0.0],
            sun_intensity: 20.0,
            sun_color: [1.0, 0.95, 0.9],
            rayleigh_coefficient: 1.0,
            mie_coefficient: 0.005,
            turbidity: 2.0,
        }
    }
}

impl SkyConfig {
    // DRY Fix #8 (sky portion): Validate/clamp all fields to physically
    // meaningful ranges. Shared clamping helpers from `common`.
    /// Clamp all fields to valid ranges in-place.
    pub fn validate(&mut self) {
        self.sun_intensity = clamp_non_negative(self.sun_intensity);
        self.rayleigh_coefficient = clamp_non_negative(self.rayleigh_coefficient);
        self.mie_coefficient = clamp_non_negative(self.mie_coefficient);
        self.turbidity = clamp_non_negative(self.turbidity);
    }
}

/// Represents the time of day for driving sun position and sky color.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimeOfDay {
    /// Hour in 0.0..24.0 range (6.0 = sunrise, 12.0 = noon, 18.0 = sunset).
    pub hour: f32,
}

impl TimeOfDay {
    /// Create a new TimeOfDay.
    pub fn new(hour: f32) -> Self {
        Self {
            hour: hour.rem_euclid(24.0),
        }
    }

    /// Compute the sun direction from the current hour.
    ///
    /// The sun traces an arc: 6h = east horizon, 12h = zenith, 18h = west horizon.
    /// Below-horizon hours yield a downward-pointing direction.
    pub fn sun_direction(&self) -> Vec3 {
        let angle = (self.hour / 24.0) * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
        Vec3::new(angle.cos(), angle.sin(), 0.3).normalize()
    }

    // DRY Fix #4: Extract sun elevation as its own method so callers (like
    // ambient_color, fog blending, lighting systems) do not have to repeat
    // `self.sun_direction().y.clamp(-1.0, 1.0)`.
    /// Return the sun's elevation (Y component), clamped to `[-1.0, 1.0]`.
    ///
    /// Positive = above horizon, negative = below horizon.
    pub fn sun_elevation(&self) -> f32 {
        self.sun_direction().y.clamp(-1.0, 1.0)
    }

    /// Compute the ambient sky color based on sun elevation.
    ///
    /// Dawn/dusk = warm orange, noon = bright blue, night = dark blue.
    /// Uses shared palette constants (DRY Fix #2) and `sun_elevation` (DRY Fix #4).
    pub fn ambient_color(&self) -> Color3 {
        let sun_height = self.sun_elevation();

        if sun_height < 0.0 {
            SKY_NIGHT
        } else if sun_height < 0.2 {
            let t = sun_height / 0.2;
            lerp_color(&SKY_NIGHT, &SKY_SUNSET, t)
        } else if sun_height < 0.4 {
            let t = (sun_height - 0.2) / 0.2;
            lerp_color(&SKY_SUNSET, &SKY_DAY, t)
        } else {
            SKY_DAY
        }
    }

    /// Update a `SkyConfig`'s sun direction from the current time.
    /// Uses `vec3_to_array` (DRY Fix #9) instead of manual destructure.
    pub fn apply_to(&self, config: &mut SkyConfig) {
        config.sun_direction = vec3_to_array(self.sun_direction());
    }
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self { hour: 12.0 }
    }
}

// DRY Fix #10: Use the atmosphere_component macro instead of hand-written
// Component + Default + new() boilerplate.
crate::atmosphere_component! {
    /// ECS component that marks an entity as the sky.
    pub struct SkyComponent {
        config_type: SkyConfig,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_sun_points_up() {
        let tod = TimeOfDay::new(12.0);
        let dir = tod.sun_direction();
        assert!(dir.y > 0.5, "Noon sun y={} should be > 0.5", dir.y);
    }

    #[test]
    fn midnight_sun_points_down() {
        let tod = TimeOfDay::new(0.0);
        let dir = tod.sun_direction();
        assert!(dir.y < 0.0, "Midnight sun y={} should be < 0", dir.y);
    }

    #[test]
    fn sunrise_sun_near_horizon() {
        let tod = TimeOfDay::new(6.0);
        let dir = tod.sun_direction();
        assert!(
            dir.y.abs() < 0.5,
            "Sunrise sun y={} should be near horizon",
            dir.y
        );
    }

    #[test]
    fn sky_config_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(SkyConfig::default(), SkyConfig);
    }

    #[test]
    fn time_of_day_wraps() {
        let tod = TimeOfDay::new(25.0);
        assert!((tod.hour - 1.0).abs() < 0.001);

        let tod2 = TimeOfDay::new(-1.0);
        assert!((tod2.hour - 23.0).abs() < 0.001);
    }

    #[test]
    fn ambient_color_noon_is_blue() {
        let tod = TimeOfDay::new(12.0);
        let color = tod.ambient_color();
        assert!(color[2] > color[0], "Noon sky should be blue-ish");
    }

    #[test]
    fn ambient_color_midnight_is_dark() {
        let tod = TimeOfDay::new(0.0);
        let color = tod.ambient_color();
        assert!(
            color[0] < 0.1 && color[1] < 0.1 && color[2] < 0.2,
            "Midnight sky should be dark"
        );
    }

    // DRY Fix #4 test: sun_elevation
    #[test]
    fn sun_elevation_noon_is_high() {
        let tod = TimeOfDay::new(12.0);
        assert!(tod.sun_elevation() > 0.5);
    }

    #[test]
    fn sun_elevation_midnight_is_negative() {
        let tod = TimeOfDay::new(0.0);
        assert!(tod.sun_elevation() < 0.0);
    }

    // DRY Fix #8 test: validate clamps negative values
    #[test]
    fn sky_config_validate_clamps_negatives() {
        let mut cfg = SkyConfig {
            sun_intensity: -5.0,
            rayleigh_coefficient: -1.0,
            mie_coefficient: -0.01,
            turbidity: -3.0,
            ..Default::default()
        };
        cfg.validate();
        assert_eq!(cfg.sun_intensity, 0.0);
        assert_eq!(cfg.rayleigh_coefficient, 0.0);
        assert_eq!(cfg.mie_coefficient, 0.0);
        assert_eq!(cfg.turbidity, 0.0);
    }

    // DRY Fix #10 test: SkyComponent via macro
    #[test]
    fn sky_component_default_matches_sky_config_default() {
        let comp = SkyComponent::default();
        assert_eq!(comp.config, SkyConfig::default());
    }
}
