//! Image-Based Lighting (IBL) support.
//!
//! Provides CPU-side generation of a BRDF integration look-up table (split-sum
//! approximation) and configuration for the IBL pipeline.  Placeholder cubemaps
//! (irradiance + prefiltered specular) are created on the GPU side in the
//! editor binary; this module only owns the portable, GPU-agnostic pieces.

use crate::common::{
    DEFAULT_ENABLED, DEFAULT_INTENSITY, PostProcessEffect, Quality, QualityPreset, ValidateConfig,
    clamp_f32, postprocess_config,
};

postprocess_config! {
    /// Runtime configuration for the IBL contribution.
    pub struct IblConfig {
        /// Master switch — when `false` the shader falls back to flat ambient.
        pub enabled: bool,
        /// Multiplier applied to both diffuse and specular IBL terms.
        pub intensity: f32,
    }
}

impl Default for IblConfig {
    fn default() -> Self {
        Self {
            enabled: DEFAULT_ENABLED,
            intensity: DEFAULT_INTENSITY,
        }
    }
}

// Fix 8: Shared trait implementation.
impl PostProcessEffect for IblConfig {
    fn is_enabled(&self) -> bool {
        self.enabled
    }

    fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    fn effect_name(&self) -> &'static str {
        "IBL"
    }
}

// Fix 9: Quality presets — IBL quality is not resolution-dependent, but
// intensity can be tuned.
impl QualityPreset for IblConfig {
    fn from_quality(quality: Quality) -> Self {
        match quality {
            Quality::Low => Self {
                enabled: false,
                intensity: DEFAULT_INTENSITY,
            },
            Quality::Medium | Quality::High | Quality::Ultra => Self {
                enabled: true,
                intensity: DEFAULT_INTENSITY,
            },
        }
    }
}

// Fix 10: Validate/clamp fields.
impl ValidateConfig for IblConfig {
    fn validated(self) -> Self {
        Self {
            intensity: clamp_f32(self.intensity, 0.0, 10.0),
            ..self
        }
    }
}

/// CPU-side BRDF LUT generation (split-sum approximation).
///
/// Returns a `Vec<[f32; 2]>` of size `resolution * resolution`.
/// - `R` = scale factor for `F0`
/// - `G` = bias factor for Fresnel integration
///
/// Row `y` corresponds to roughness, column `x` to NdotV.
pub fn generate_brdf_lut(resolution: u32) -> Vec<[f32; 2]> {
    let mut data = Vec::with_capacity((resolution * resolution) as usize);
    for y in 0..resolution {
        let roughness = (y as f32 + 0.5) / resolution as f32;
        for x in 0..resolution {
            let n_dot_v = (x as f32 + 0.5) / resolution as f32;
            let (scale, bias) = integrate_brdf(n_dot_v.max(0.001), roughness.max(0.04));
            data.push([scale, bias]);
        }
    }
    data
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn integrate_brdf(n_dot_v: f32, roughness: f32) -> (f32, f32) {
    // View vector in tangent space (N = Z-up)
    let v = glam::Vec3::new((1.0 - n_dot_v * n_dot_v).sqrt(), 0.0, n_dot_v);
    let n = glam::Vec3::Z;

    let mut scale = 0.0f32;
    let mut bias = 0.0f32;
    let sample_count = 256u32;

    for i in 0..sample_count {
        let xi = hammersley(i, sample_count);
        let h = importance_sample_ggx(xi, roughness, n);
        let l = (2.0 * v.dot(h) * h - v).normalize();

        let n_dot_l = l.z.max(0.0);
        let n_dot_h = h.z.max(0.0);
        let v_dot_h = v.dot(h).max(0.0);

        if n_dot_l > 0.0 {
            let g = geometry_smith(n_dot_v, n_dot_l, roughness);
            let g_vis = (g * v_dot_h) / (n_dot_h * n_dot_v).max(0.001);
            let fc = (1.0 - v_dot_h).powf(5.0);
            scale += g_vis * (1.0 - fc);
            bias += g_vis * fc;
        }
    }

    (scale / sample_count as f32, bias / sample_count as f32)
}

/// Van der Corput / Hammersley low-discrepancy sequence.
fn hammersley(i: u32, n: u32) -> glam::Vec2 {
    let mut bits = i;
    bits = bits.rotate_right(16);
    bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
    bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
    bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
    bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
    glam::Vec2::new(
        i as f32 / n as f32,
        bits as f32 * 2.328_306_4e-10, // 1 / 0x100000000
    )
}

/// Importance-sample the GGX NDF in tangent space.
fn importance_sample_ggx(xi: glam::Vec2, roughness: f32, n: glam::Vec3) -> glam::Vec3 {
    let a = roughness * roughness;
    let phi = 2.0 * std::f32::consts::PI * xi.x;
    let cos_theta = ((1.0 - xi.y) / (1.0 + (a * a - 1.0) * xi.y)).sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).sqrt();

    // Half-vector in tangent space
    let h = glam::Vec3::new(phi.cos() * sin_theta, phi.sin() * sin_theta, cos_theta);

    // Build TBN basis from N
    let up = if n.z.abs() < 0.999 {
        glam::Vec3::Z
    } else {
        glam::Vec3::X
    };
    let tangent = up.cross(n).normalize();
    let bitangent = n.cross(tangent);

    (tangent * h.x + bitangent * h.y + n * h.z).normalize()
}

/// Smith geometry term (GGX, IBL variant — uses k = a^2 / 2).
fn geometry_smith(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness;
    let k = (r * r) / 2.0;
    let ggx_v = n_dot_v / (n_dot_v * (1.0 - k) + k);
    let ggx_l = n_dot_l / (n_dot_l * (1.0 - k) + k);
    ggx_v * ggx_l
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brdf_lut_dimensions() {
        let lut = generate_brdf_lut(64);
        assert_eq!(lut.len(), 64 * 64);
    }

    #[test]
    fn brdf_lut_values_in_range() {
        let lut = generate_brdf_lut(32);
        for [s, b] in &lut {
            assert!(s.is_finite(), "scale must be finite");
            assert!(b.is_finite(), "bias must be finite");
            assert!(*s >= 0.0 && *s < 2.0, "scale out of range: {s}");
            assert!(*b >= 0.0 && *b < 2.0, "bias out of range: {b}");
        }
    }

    #[test]
    fn ibl_config_default() {
        let cfg = IblConfig::default();
        assert!(!cfg.enabled);
        assert!((cfg.intensity - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn ibl_config_ron_roundtrip() {
        use crate::test_utils::assert_ron_roundtrip;
        assert_ron_roundtrip!(
            IblConfig {
                enabled: true,
                intensity: 0.75,
            },
            IblConfig
        );
    }

    #[test]
    fn ibl_effect_trait() {
        let mut cfg = IblConfig::default();
        assert!(!cfg.is_enabled());
        assert_eq!(cfg.effect_name(), "IBL");
        cfg.set_enabled(true);
        assert!(cfg.is_enabled());
    }

    #[test]
    fn ibl_quality_presets() {
        let low = IblConfig::from_quality(Quality::Low);
        let high = IblConfig::from_quality(Quality::High);
        assert!(!low.enabled);
        assert!(high.enabled);
    }

    #[test]
    fn ibl_validate_clamps() {
        let cfg = IblConfig {
            enabled: true,
            intensity: -5.0,
        }
        .validated();
        assert_eq!(cfg.intensity, 0.0);
    }
}
