//! Procedural sky system with Rayleigh/Mie scattering.

use forge_ecs::Component;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Configuration for the procedural sky rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkyConfig {
    /// Normalized direction TO the sun.
    pub sun_direction: [f32; 3],
    /// Sun brightness (default 20.0).
    pub sun_intensity: f32,
    /// Sun color (default warm white).
    pub sun_color: [f32; 3],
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

    /// Compute the ambient sky color based on sun elevation.
    ///
    /// Dawn/dusk = warm orange, noon = bright blue, night = dark blue.
    pub fn ambient_color(&self) -> [f32; 3] {
        let sun_dir = self.sun_direction();
        let sun_height = sun_dir.y.clamp(-1.0, 1.0);

        // Night color (dark blue)
        let night = [0.02, 0.02, 0.08];
        // Day color (sky blue)
        let day = [0.4, 0.6, 1.0];
        // Sunset/sunrise color (warm orange)
        let sunset = [0.8, 0.4, 0.1];

        if sun_height < 0.0 {
            // Night
            night
        } else if sun_height < 0.2 {
            // Transition through sunset/sunrise colors
            let t = sun_height / 0.2;
            lerp_color(&night, &sunset, t)
        } else if sun_height < 0.4 {
            // Transition from sunset to day
            let t = (sun_height - 0.2) / 0.2;
            lerp_color(&sunset, &day, t)
        } else {
            day
        }
    }

    /// Update a `SkyConfig`'s sun direction from the current time.
    pub fn apply_to(&self, config: &mut SkyConfig) {
        let dir = self.sun_direction();
        config.sun_direction = [dir.x, dir.y, dir.z];
    }
}

impl Default for TimeOfDay {
    fn default() -> Self {
        Self { hour: 12.0 }
    }
}

/// ECS component that marks an entity as the sky.
pub struct SkyComponent {
    pub config: SkyConfig,
    pub time_of_day: TimeOfDay,
}

impl Component for SkyComponent {}

fn lerp_color(a: &[f32; 3], b: &[f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noon_sun_points_up() {
        let tod = TimeOfDay::new(12.0);
        let dir = tod.sun_direction();
        // At noon the sun should be above the horizon (y > 0)
        assert!(dir.y > 0.5, "Noon sun y={} should be > 0.5", dir.y);
    }

    #[test]
    fn midnight_sun_points_down() {
        let tod = TimeOfDay::new(0.0);
        let dir = tod.sun_direction();
        // At midnight the sun should be below the horizon (y < 0)
        assert!(dir.y < 0.0, "Midnight sun y={} should be < 0", dir.y);
    }

    #[test]
    fn sunrise_sun_near_horizon() {
        let tod = TimeOfDay::new(6.0);
        let dir = tod.sun_direction();
        // At 6am, sun should be roughly at horizon level (y near 0 or slightly above)
        assert!(
            dir.y.abs() < 0.5,
            "Sunrise sun y={} should be near horizon",
            dir.y
        );
    }

    #[test]
    fn sky_config_serde_roundtrip() {
        let config = SkyConfig::default();
        let json = serde_json::to_string(&config).unwrap();
        let deserialized: SkyConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config.sun_intensity, deserialized.sun_intensity);
        assert_eq!(config.sun_color, deserialized.sun_color);
        assert_eq!(
            config.rayleigh_coefficient,
            deserialized.rayleigh_coefficient
        );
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
        // Blue channel should dominate at noon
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
}
