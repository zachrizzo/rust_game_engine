//! Distance and height-based fog system.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Configuration for distance/height fog.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FogConfig {
    /// Fog color (typically matches the horizon/sky color).
    pub color: [f32; 3],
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
        // Exponential distance fog
        let distance_factor = 1.0 - (-dist * self.density).exp();
        // Height-based falloff: fog is denser near ground
        let height_factor = (-height.max(0.0) * self.height_falloff).exp();

        (distance_factor * height_factor).clamp(0.0, 1.0)
    }
}

/// ECS component for fog applied to a scene/camera.
pub struct FogComponent {
    pub config: FogConfig,
}

impl Component for FogComponent {}

impl Default for FogComponent {
    fn default() -> Self {
        Self {
            config: FogConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_config_serde_roundtrip() {
        let config = FogConfig {
            color: [0.5, 0.6, 0.7],
            density: 0.05,
            start_distance: 100.0,
            height_falloff: 0.2,
            enabled: true,
        };
        let json = serde_json::to_string(&config).unwrap();
        let deserialized: FogConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config.color, deserialized.color);
        assert_eq!(config.density, deserialized.density);
        assert_eq!(config.start_distance, deserialized.start_distance);
        assert_eq!(config.height_falloff, deserialized.height_falloff);
        assert_eq!(config.enabled, deserialized.enabled);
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
}
