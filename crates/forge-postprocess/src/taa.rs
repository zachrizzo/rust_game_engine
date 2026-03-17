//! Temporal Anti-Aliasing (TAA) post-processing effect.
//!
//! TAA reduces specular shimmer, shadow flickering, and AO noise by blending
//! the current frame with previous frames using subpixel jittering and
//! neighborhood clamping.
//!
//! This is a simplified TAA implementation (no motion vectors):
//! 1. **Subpixel jitter** on the projection matrix via Halton sequence
//! 2. **Temporal blend** using exponential moving average
//! 3. **Neighborhood clamping** in YCoCg space to prevent ghosting

use serde::{Deserialize, Serialize};

/// Configuration for the TAA post-processing pass.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TaaConfig {
    /// Master switch for TAA.
    pub enabled: bool,
    /// Blend factor for the current frame (0.0-1.0).
    /// Lower values = more temporal smoothing but more ghosting.
    /// Higher values = less smoothing but sharper response.
    /// Typical range: 0.05 - 0.2.
    pub current_weight: f32,
}

impl Default for TaaConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            current_weight: 0.1,
        }
    }
}

/// Compute a subpixel jitter offset using a Halton sequence (base 2, 3).
///
/// Returns `[jitter_x, jitter_y]` in NDC space (i.e. the offset should be
/// applied directly to the projection matrix translation).
///
/// The jitter cycles through a low-discrepancy sequence so that successive
/// frames sample different subpixel positions, which TAA then integrates.
pub fn halton_jitter(frame_index: u32, width: f32, height: f32) -> [f32; 2] {
    // Use frame_index + 1 so that frame 0 doesn't produce (0,0)
    let x = halton(frame_index + 1, 2);
    let y = halton(frame_index + 1, 3);
    // Convert from [0,1] to [-0.5, 0.5] pixel offset, then to NDC
    [(x - 0.5) * 2.0 / width, (y - 0.5) * 2.0 / height]
}

/// Compute the n-th element of the Halton sequence for the given `base`.
fn halton(mut index: u32, base: u32) -> f32 {
    let mut f = 1.0f32;
    let mut r = 0.0f32;
    while index > 0 {
        f /= base as f32;
        r += f * (index % base) as f32;
        index /= base;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taa_config_default() {
        let cfg = TaaConfig::default();
        assert!(!cfg.enabled);
        assert!((cfg.current_weight - 0.1).abs() < f32::EPSILON);
    }

    #[test]
    fn taa_config_ron_roundtrip() {
        let cfg = TaaConfig {
            enabled: true,
            current_weight: 0.15,
        };
        let serialized = ron::to_string(&cfg).expect("serialize");
        let deserialized: TaaConfig = ron::from_str(&serialized).expect("deserialize");
        assert_eq!(cfg, deserialized);
    }

    #[test]
    fn halton_sequence_base2() {
        // Halton(1,2) = 0.5, Halton(2,2) = 0.25, Halton(3,2) = 0.75
        assert!((halton(1, 2) - 0.5).abs() < 1e-6);
        assert!((halton(2, 2) - 0.25).abs() < 1e-6);
        assert!((halton(3, 2) - 0.75).abs() < 1e-6);
    }

    #[test]
    fn halton_sequence_base3() {
        // Halton(1,3) = 1/3, Halton(2,3) = 2/3, Halton(3,3) = 1/9
        assert!((halton(1, 3) - 1.0 / 3.0).abs() < 1e-6);
        assert!((halton(2, 3) - 2.0 / 3.0).abs() < 1e-6);
        assert!((halton(3, 3) - 1.0 / 9.0).abs() < 1e-6);
    }

    #[test]
    fn halton_zero_returns_zero() {
        assert_eq!(halton(0, 2), 0.0);
        assert_eq!(halton(0, 3), 0.0);
    }

    #[test]
    fn halton_jitter_produces_ndc_offsets() {
        let jitter = halton_jitter(0, 1920.0, 1080.0);
        // Should be small NDC offsets (subpixel)
        assert!(jitter[0].abs() < 0.01);
        assert!(jitter[1].abs() < 0.01);
    }

    #[test]
    fn halton_jitter_varies_per_frame() {
        let j0 = halton_jitter(0, 1920.0, 1080.0);
        let j1 = halton_jitter(1, 1920.0, 1080.0);
        // Different frames should produce different jitter
        assert_ne!(j0, j1);
    }
}
