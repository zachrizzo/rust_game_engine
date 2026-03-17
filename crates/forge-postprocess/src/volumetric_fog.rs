//! Volumetric fog / god rays post-processing effect.
//!
//! Ray-marched volumetric scattering with shadow-aware light accumulation.
//! The compute shader marches rays from the camera through the scene,
//! accumulating inscattered light and transmittance at each step.
//!
//! Features:
//! - Exponential height-based fog density
//! - Henyey-Greenstein phase function for directional god rays
//! - Shadow map sampling for light occlusion
//! - Temporal jitter for smoother results
//! - Optional half-resolution rendering for performance

use serde::{Deserialize, Serialize};

/// Configuration for the volumetric fog / god rays post-processing pass.
///
/// The effect is implemented as a compute shader that ray-marches through the
/// scene volume, accumulating inscattered light and transmittance. The result
/// is composited over the HDR scene buffer:
/// `final_color = scene_color * transmittance + inscattered_light`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumetricFogConfig {
    /// Master switch for volumetric fog.
    pub enabled: bool,
    /// Fog density multiplier.
    pub density: f32,
    /// Height falloff exponent (higher = fog concentrated lower).
    pub height_falloff: f32,
    /// Scattering coefficient (how much light scatters into the view ray).
    pub scattering: f32,
    /// Henyey-Greenstein phase function asymmetry parameter.
    /// 0.0 = isotropic, positive = forward scattering, negative = back scattering.
    /// Default 0.7 gives bright god rays.
    pub phase_g: f32,
    /// Number of ray march steps (more = better quality, slower).
    pub step_count: u32,
    /// Maximum ray march distance from camera.
    pub max_distance: f32,
    /// Fog base color (when not lit by direct light).
    pub fog_color: [f32; 3],
    /// Run at half resolution for performance.
    pub half_res: bool,
}

impl Default for VolumetricFogConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            density: 0.02,
            height_falloff: 0.1,
            scattering: 0.5,
            phase_g: 0.7,
            step_count: 64,
            max_distance: 200.0,
            fog_color: [0.7, 0.75, 0.8],
            half_res: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumetric_fog_config_default() {
        let cfg = VolumetricFogConfig::default();
        assert!(!cfg.enabled);
        assert!((cfg.density - 0.02).abs() < f32::EPSILON);
        assert!((cfg.height_falloff - 0.1).abs() < f32::EPSILON);
        assert!((cfg.scattering - 0.5).abs() < f32::EPSILON);
        assert!((cfg.phase_g - 0.7).abs() < f32::EPSILON);
        assert_eq!(cfg.step_count, 64);
        assert!((cfg.max_distance - 200.0).abs() < f32::EPSILON);
        assert!((cfg.fog_color[0] - 0.7).abs() < f32::EPSILON);
        assert!((cfg.fog_color[1] - 0.75).abs() < f32::EPSILON);
        assert!((cfg.fog_color[2] - 0.8).abs() < f32::EPSILON);
        assert!(cfg.half_res);
    }

    #[test]
    fn volumetric_fog_config_ron_roundtrip() {
        let cfg = VolumetricFogConfig {
            enabled: true,
            density: 0.05,
            height_falloff: 0.2,
            scattering: 0.8,
            phase_g: 0.3,
            step_count: 128,
            max_distance: 500.0,
            fog_color: [1.0, 0.9, 0.7],
            half_res: false,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: VolumetricFogConfig =
            ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }

    #[test]
    fn volumetric_fog_config_all_fields() {
        let cfg = VolumetricFogConfig {
            enabled: true,
            density: 0.1,
            height_falloff: 0.5,
            scattering: 1.0,
            phase_g: -0.3,
            step_count: 32,
            max_distance: 100.0,
            fog_color: [0.0, 0.0, 0.0],
            half_res: true,
        };
        assert!(cfg.enabled);
        assert!((cfg.density - 0.1).abs() < f32::EPSILON);
        assert!((cfg.height_falloff - 0.5).abs() < f32::EPSILON);
        assert!((cfg.scattering - 1.0).abs() < f32::EPSILON);
        assert!((cfg.phase_g - (-0.3)).abs() < f32::EPSILON);
        assert_eq!(cfg.step_count, 32);
        assert!((cfg.max_distance - 100.0).abs() < f32::EPSILON);
        assert_eq!(cfg.fog_color, [0.0, 0.0, 0.0]);
        assert!(cfg.half_res);
    }

    #[test]
    fn volumetric_fog_config_deserialize_defaults() {
        // Deserializing an empty struct should produce the default config.
        let ron_str = "()";
        let cfg: VolumetricFogConfig = ron::from_str(ron_str).expect("deserialize empty");
        assert_eq!(cfg, VolumetricFogConfig::default());
    }
}
