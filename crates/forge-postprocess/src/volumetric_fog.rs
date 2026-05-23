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

use crate::common::{
    DEFAULT_ENABLED, DEFAULT_HALF_RES, DEFAULT_MAX_DISTANCE, PostProcessEffect, Quality,
    QualityPreset, ValidateConfig, clamp_f32, clamp_u32, postprocess_config,
};

postprocess_config! {
    /// Configuration for the volumetric fog / god rays post-processing pass.
    ///
    /// The effect is implemented as a compute shader that ray-marches through the
    /// scene volume, accumulating inscattered light and transmittance. The result
    /// is composited over the HDR scene buffer:
    /// `final_color = scene_color * transmittance + inscattered_light`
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
}

impl Default for VolumetricFogConfig {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_ENABLED,
            density: 0.02,
            height_falloff: 0.1,
            scattering: 0.5,
            phase_g: 0.7,
            step_count: 64,
            max_distance: DEFAULT_MAX_DISTANCE,
            fog_color: [0.7, 0.75, 0.8],
            half_res: DEFAULT_HALF_RES,
        }
    }
}

// Fix 8: Shared trait implementation.
impl PostProcessEffect for VolumetricFogConfig {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    fn effect_name(&self) -> &'static str {
        "VolumetricFog"
    }
}

// Fix 9: Quality presets.
impl QualityPreset for VolumetricFogConfig {
    fn from_quality(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self {
                enabled: true,
                step_count: 32,
                max_distance: 100.0,
                half_res: true,
                ..Self::default()
            },
            Quality::Medium => Self {
                enabled: true,
                ..Self::default()
            },
            Quality::High => Self {
                enabled: true,
                step_count: 96,
                max_distance: 300.0,
                half_res: false,
                ..Self::default()
            },
            Quality::Ultra => Self {
                enabled: true,
                step_count: 128,
                max_distance: 500.0,
                half_res: false,
                ..Self::default()
            },
        }
    }
}

// Fix 10: Validate/clamp fields.
impl ValidateConfig for VolumetricFogConfig {
    fn validated(self) -> Self {
        Self {
            density: clamp_f32(self.density, 0.0, 10.0),
            height_falloff: clamp_f32(self.height_falloff, 0.0, 10.0),
            scattering: clamp_f32(self.scattering, 0.0, 2.0),
            phase_g: clamp_f32(self.phase_g, -1.0, 1.0),
            step_count: clamp_u32(self.step_count, 1, 512),
            max_distance: clamp_f32(self.max_distance, 1.0, 2000.0),
            fog_color: [
                clamp_f32(self.fog_color[0], 0.0, 1.0),
                clamp_f32(self.fog_color[1], 0.0, 1.0),
                clamp_f32(self.fog_color[2], 0.0, 1.0),
            ],
            ..self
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
        assert!((cfg.max_distance - DEFAULT_MAX_DISTANCE).abs() < f32::EPSILON);
        assert!((cfg.fog_color[0] - 0.7).abs() < f32::EPSILON);
        assert!((cfg.fog_color[1] - 0.75).abs() < f32::EPSILON);
        assert!((cfg.fog_color[2] - 0.8).abs() < f32::EPSILON);
        assert!(cfg.half_res);
    }

    #[test]
    fn volumetric_fog_config_ron_roundtrip() {
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            VolumetricFogConfig {
                enabled: true,
                density: 0.05,
                height_falloff: 0.2,
                scattering: 0.8,
                phase_g: 0.3,
                step_count: 128,
                max_distance: 500.0,
                fog_color: [1.0, 0.9, 0.7],
                half_res: false,
            },
            VolumetricFogConfig
        );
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
        let ron_str = "()";
        let cfg: VolumetricFogConfig = ron::from_str(ron_str).expect("deserialize empty");
        assert_eq!(cfg, VolumetricFogConfig::default());
    }

    #[test]
    fn volumetric_fog_effect_trait() {
        let mut cfg = VolumetricFogConfig::default();
        assert!(!cfg.is_enabled());
        assert_eq!(cfg.effect_name(), "VolumetricFog");
        cfg.set_enabled(true);
        assert!(cfg.is_enabled());
    }

    #[test]
    fn volumetric_fog_quality_presets() {
        let low = VolumetricFogConfig::from_quality(Quality::Low);
        let ultra = VolumetricFogConfig::from_quality(Quality::Ultra);
        assert!(low.step_count < ultra.step_count);
        assert!(low.max_distance < ultra.max_distance);
    }

    #[test]
    fn volumetric_fog_validate_clamps() {
        let cfg = VolumetricFogConfig {
            density: -1.0,
            phase_g: 5.0,
            step_count: 0,
            max_distance: 0.0,
            fog_color: [-1.0, 2.0, 0.5],
            ..VolumetricFogConfig::default()
        }
        .validated();
        assert_eq!(cfg.density, 0.0);
        assert_eq!(cfg.phase_g, 1.0);
        assert_eq!(cfg.step_count, 1);
        assert_eq!(cfg.max_distance, 1.0);
        assert_eq!(cfg.fog_color, [0.0, 1.0, 0.5]);
    }
}
