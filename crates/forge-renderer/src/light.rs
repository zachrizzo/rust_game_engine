//! Light components — directional, point, and spot lights.

use forge_ecs::Component;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// A directional light (e.g., the sun). Has no position — only direction matters.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct DirectionalLight {
    /// Light color as linear RGB.
    pub color: Vec3,
    /// Light intensity (typically 1.0 for a standard sun).
    pub intensity: f32,
    /// Whether this light casts shadows.
    pub cast_shadows: bool,
}

impl Default for DirectionalLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            intensity: 1.0,
            cast_shadows: true,
        }
    }
}

impl Component for DirectionalLight {}

/// A point light that emits in all directions from a position.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct PointLight {
    /// Light color as linear RGB.
    pub color: Vec3,
    /// Light intensity (luminous power in lumens).
    pub intensity: f32,
    /// Maximum range of the light. Beyond this distance, the light contributes nothing.
    pub range: f32,
    /// Whether this light casts shadows.
    pub cast_shadows: bool,
}

impl Default for PointLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            intensity: 100.0,
            range: 20.0,
            cast_shadows: false,
        }
    }
}

impl Component for PointLight {}

/// A spot light — cone-shaped light emanating from a position in a direction.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct SpotLight {
    /// Light color as linear RGB.
    pub color: Vec3,
    /// Light intensity (luminous power in lumens).
    pub intensity: f32,
    /// Maximum range of the light.
    pub range: f32,
    /// Inner cone angle in radians (full intensity within this cone).
    pub inner_cone_angle: f32,
    /// Outer cone angle in radians (light fades to zero between inner and outer).
    pub outer_cone_angle: f32,
    /// Whether this light casts shadows.
    pub cast_shadows: bool,
}

impl Default for SpotLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            intensity: 200.0,
            range: 30.0,
            inner_cone_angle: std::f32::consts::FRAC_PI_6,  // 30 degrees
            outer_cone_angle: std::f32::consts::FRAC_PI_4,  // 45 degrees
            cast_shadows: false,
        }
    }
}

impl Component for SpotLight {}

/// Ambient light contribution — a flat color added to all objects.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct AmbientLight {
    /// Ambient color as linear RGB.
    pub color: Vec3,
    /// Intensity multiplier.
    pub intensity: f32,
}

impl Default for AmbientLight {
    fn default() -> Self {
        Self {
            color: Vec3::ONE,
            intensity: 0.1,
        }
    }
}

impl Component for AmbientLight {}

/// Calculates point light attenuation using inverse-square falloff with range clamping.
pub fn point_light_attenuation(distance: f32, range: f32) -> f32 {
    if distance >= range {
        return 0.0;
    }
    let d2 = distance * distance;
    let r2 = range * range;
    // Smooth windowed inverse-square: (1 - (d/r)^2)^2 / (d^2 + 1)
    let factor = (1.0 - d2 / r2).max(0.0);
    factor * factor / (d2 + 1.0)
}

/// Calculates spot light angular attenuation.
pub fn spot_light_angular_attenuation(
    angle_cos: f32,
    inner_cone_cos: f32,
    outer_cone_cos: f32,
) -> f32 {
    if angle_cos <= outer_cone_cos {
        return 0.0;
    }
    if angle_cos >= inner_cone_cos {
        return 1.0;
    }
    let t = (angle_cos - outer_cone_cos) / (inner_cone_cos - outer_cone_cos);
    t * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_directional_light() {
        let light = DirectionalLight::default();
        assert_eq!(light.color, Vec3::ONE);
        assert!((light.intensity - 1.0).abs() < 1e-6);
        assert!(light.cast_shadows);
    }

    #[test]
    fn default_point_light() {
        let light = PointLight::default();
        assert_eq!(light.color, Vec3::ONE);
        assert!((light.range - 20.0).abs() < 1e-6);
        assert!(!light.cast_shadows);
    }

    #[test]
    fn default_spot_light() {
        let light = SpotLight::default();
        assert!(light.inner_cone_angle < light.outer_cone_angle);
        assert!(!light.cast_shadows);
    }

    #[test]
    fn point_light_attenuation_at_zero() {
        let atten = point_light_attenuation(0.0, 20.0);
        assert!((atten - 1.0).abs() < 1e-5);
    }

    #[test]
    fn point_light_attenuation_at_range() {
        let atten = point_light_attenuation(20.0, 20.0);
        assert!(atten.abs() < 1e-5);
    }

    #[test]
    fn point_light_attenuation_beyond_range() {
        let atten = point_light_attenuation(25.0, 20.0);
        assert_eq!(atten, 0.0);
    }

    #[test]
    fn spot_attenuation_inside_inner_cone() {
        // cos(0) = 1.0, inner_cone = cos(30deg) ≈ 0.866, outer_cone = cos(45deg) ≈ 0.707
        let atten = spot_light_angular_attenuation(1.0, 0.866, 0.707);
        assert!((atten - 1.0).abs() < 1e-5);
    }

    #[test]
    fn spot_attenuation_outside_outer_cone() {
        let atten = spot_light_angular_attenuation(0.5, 0.866, 0.707);
        assert_eq!(atten, 0.0);
    }

    #[test]
    fn light_serialization_roundtrip() {
        let light = PointLight {
            color: Vec3::new(1.0, 0.5, 0.2),
            intensity: 300.0,
            range: 50.0,
            cast_shadows: true,
        };
        let json = serde_json::to_string(&light).unwrap();
        let deserialized: PointLight = serde_json::from_str(&json).unwrap();
        assert_eq!(light, deserialized);
    }
}
