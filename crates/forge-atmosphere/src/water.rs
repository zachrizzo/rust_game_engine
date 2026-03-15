//! Water rendering system with animated normals, fresnel, and depth-based coloring.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Configuration for the water surface rendering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WaterConfig {
    /// Water surface Y position in world space.
    pub height: f32,
    /// Shallow water color (default: teal).
    pub color_shallow: [f32; 3],
    /// Deep water color (default: dark blue).
    pub color_deep: [f32; 3],
    /// Normal map scroll speed for wave animation.
    pub wave_speed: f32,
    /// Normal map tiling scale.
    pub wave_scale: f32,
    /// Base opacity of the water surface (0.0..1.0).
    pub opacity: f32,
    /// Depth threshold at which foam appears.
    pub foam_threshold: f32,
}

impl Default for WaterConfig {
    fn default() -> Self {
        Self {
            height: 0.0,
            color_shallow: [0.1, 0.4, 0.5],
            color_deep: [0.02, 0.05, 0.1],
            wave_speed: 0.03,
            wave_scale: 10.0,
            opacity: 0.8,
            foam_threshold: 0.5,
        }
    }
}

/// ECS component for a water surface entity.
pub struct WaterComponent {
    pub config: WaterConfig,
}

impl Component for WaterComponent {}

impl WaterComponent {
    /// Create a new water component with default configuration.
    pub fn new() -> Self {
        Self {
            config: WaterConfig::default(),
        }
    }

    /// Create a water component at the specified height.
    pub fn at_height(height: f32) -> Self {
        Self {
            config: WaterConfig {
                height,
                ..Default::default()
            },
        }
    }
}

impl Default for WaterComponent {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_config_serde_roundtrip() {
        let config = WaterConfig {
            height: 5.0,
            color_shallow: [0.2, 0.5, 0.6],
            color_deep: [0.01, 0.03, 0.08],
            wave_speed: 0.05,
            wave_scale: 15.0,
            opacity: 0.9,
            foam_threshold: 0.3,
        };
        let json = serde_json::to_string(&config).unwrap();
        let deserialized: WaterConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config.height, deserialized.height);
        assert_eq!(config.color_shallow, deserialized.color_shallow);
        assert_eq!(config.color_deep, deserialized.color_deep);
        assert_eq!(config.wave_speed, deserialized.wave_speed);
        assert_eq!(config.wave_scale, deserialized.wave_scale);
        assert_eq!(config.opacity, deserialized.opacity);
        assert_eq!(config.foam_threshold, deserialized.foam_threshold);
    }

    #[test]
    fn water_component_default_height() {
        let water = WaterComponent::new();
        assert_eq!(water.config.height, 0.0);
    }

    #[test]
    fn water_component_at_height() {
        let water = WaterComponent::at_height(10.0);
        assert_eq!(water.config.height, 10.0);
        // Other fields should be default
        assert_eq!(water.config.opacity, 0.8);
    }
}
