//! Light components — directional, point, spot, and ambient lights.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// A directional light (e.g., the sun). Direction comes from the entity's Transform.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct DirectionalLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub shadows: bool,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
            shadows: true,
        }
    }
}

impl Component for DirectionalLight {}

/// A point light that emits in all directions from the entity's position.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PointLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0],
            intensity: 100.0,
            range: 20.0,
        }
    }
}

impl Component for PointLight {}

/// A spot light — cone-shaped light from the entity's position along its forward direction.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SpotLight {
    pub color: [f32; 3],
    pub intensity: f32,
    pub range: f32,
    /// Inner cone angle in radians (full intensity within this angle).
    pub inner_angle: f32,
    /// Outer cone angle in radians (light fades to zero between inner and outer).
    pub outer_angle: f32,
}

impl Default for SpotLight {
    fn default() -> Self {
        Self {
            color: [1.0, 1.0, 1.0],
            intensity: 200.0,
            range: 30.0,
            inner_angle: std::f32::consts::FRAC_PI_6, // 30 degrees
            outer_angle: std::f32::consts::FRAC_PI_4, // 45 degrees
        }
    }
}

impl Component for SpotLight {}

/// Ambient light contribution — a flat color added to all objects.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct AmbientLight {
    pub color: [f32; 3],
    pub intensity: f32,
}

impl Default for AmbientLight {
    fn default() -> Self {
        Self {
            color: [0.6, 0.7, 0.9], // slight sky-blue tint
            intensity: 0.35,
        }
    }
}

impl Component for AmbientLight {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_directional_light() {
        let light = DirectionalLight::default();
        assert_eq!(light.color, [1.0, 1.0, 1.0]);
        assert!((light.intensity - 1.0).abs() < 1e-6);
        assert!(light.shadows);
    }

    #[test]
    fn default_point_light() {
        let light = PointLight::default();
        assert_eq!(light.color, [1.0, 1.0, 1.0]);
        assert!((light.range - 20.0).abs() < 1e-6);
    }

    #[test]
    fn default_spot_light() {
        let light = SpotLight::default();
        assert!(light.inner_angle < light.outer_angle);
    }

    #[test]
    fn directional_light_serde_roundtrip() {
        let light = DirectionalLight {
            color: [1.0, 0.9, 0.8],
            intensity: 2.5,
            shadows: false,
        };
        let json = serde_json::to_string(&light).unwrap();
        let deserialized: DirectionalLight = serde_json::from_str(&json).unwrap();
        assert_eq!(light, deserialized);
    }

    #[test]
    fn point_light_serde_roundtrip() {
        let light = PointLight {
            color: [1.0, 0.5, 0.2],
            intensity: 300.0,
            range: 50.0,
        };
        let json = serde_json::to_string(&light).unwrap();
        let deserialized: PointLight = serde_json::from_str(&json).unwrap();
        assert_eq!(light, deserialized);
    }

    #[test]
    fn spot_light_serde_roundtrip() {
        let light = SpotLight {
            color: [0.0, 1.0, 0.0],
            intensity: 150.0,
            range: 25.0,
            inner_angle: 0.3,
            outer_angle: 0.6,
        };
        let json = serde_json::to_string(&light).unwrap();
        let deserialized: SpotLight = serde_json::from_str(&json).unwrap();
        assert_eq!(light, deserialized);
    }

    #[test]
    fn ambient_light_serde_roundtrip() {
        let light = AmbientLight {
            color: [0.2, 0.2, 0.3],
            intensity: 0.05,
        };
        let json = serde_json::to_string(&light).unwrap();
        let deserialized: AmbientLight = serde_json::from_str(&json).unwrap();
        assert_eq!(light, deserialized);
    }
}
