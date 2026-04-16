//! Water rendering system with animated normals, fresnel, and depth-based coloring.

use serde::{Deserialize, Serialize};

use crate::common::{
    blend_color, clamp_non_negative, clamp_unit, exp_decay, Color3,
};

/// Configuration for the water surface rendering.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaterConfig {
    /// Water surface Y position in world space.
    pub height: f32,
    /// Shallow water color (default: teal).
    pub color_shallow: Color3,
    /// Deep water color (default: dark blue).
    pub color_deep: Color3,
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

impl WaterConfig {
    // DRY Fix #5: Depth-based color blending. WaterConfig stores shallow and
    // deep colors but previously had no method to blend them by depth. This
    // mirrors FogConfig::fog_factor — every config should expose methods for
    // its primary computation. Uses `exp_decay` (DRY Fix #3) and `blend_color`
    // (DRY Fix #6) to avoid reimplementing the pattern.
    /// Compute the water color at a given depth below the surface.
    ///
    /// At depth 0 the color is `color_shallow`; as depth increases the color
    /// approaches `color_deep` via exponential decay.
    pub fn depth_color(&self, depth: f32) -> Color3 {
        // Transition rate: deeper water converges to deep color faster when
        // foam_threshold is small (reuse the threshold as a depth scale).
        let rate = if self.foam_threshold > 0.0 {
            1.0 / self.foam_threshold
        } else {
            1.0
        };
        let factor = 1.0 - exp_decay(depth.max(0.0), rate);
        blend_color(&self.color_shallow, &self.color_deep, factor)
    }

    // DRY Fix #7: Fresnel factor computation. The module doc promises
    // "fresnel" but the struct had no method for it. Schlick's approximation
    // uses the same exponential/power pattern found in fog, keeping the crate
    // internally consistent.
    /// Compute Schlick's Fresnel approximation for a water surface.
    ///
    /// `cos_angle` is the cosine of the angle between the view direction and
    /// the surface normal (0.0 = grazing, 1.0 = head-on).
    ///
    /// Returns a value in `[0.0, 1.0]` indicating the reflection fraction.
    /// The water's `opacity` modulates the base reflectance.
    pub fn fresnel_factor(&self, cos_angle: f32) -> f32 {
        let cos = clamp_unit(cos_angle);
        // Schlick approximation: R = R0 + (1 - R0)(1 - cos)^5
        // Use opacity as the base reflectance (R0) — higher opacity = more
        // reflective water at head-on angles.
        let r0 = self.opacity * 0.1; // typical water ~0.02-0.08
        let fresnel = r0 + (1.0 - r0) * (1.0 - cos).powi(5);
        clamp_unit(fresnel)
    }

    // DRY Fix #8 (water portion): Validate/clamp fields to valid ranges.
    /// Clamp all fields to valid ranges in-place.
    pub fn validate(&mut self) {
        self.color_shallow = crate::common::clamp_color(&self.color_shallow);
        self.color_deep = crate::common::clamp_color(&self.color_deep);
        self.wave_speed = clamp_non_negative(self.wave_speed);
        self.wave_scale = clamp_non_negative(self.wave_scale);
        self.opacity = clamp_unit(self.opacity);
        self.foam_threshold = clamp_non_negative(self.foam_threshold);
    }
}

// DRY Fix #10: Use the atmosphere_component macro instead of hand-written
// Component + Default + new() boilerplate.
crate::atmosphere_component! {
    /// ECS component for a water surface entity.
    pub struct WaterComponent {
        config_type: WaterConfig,
    }
}

impl WaterComponent {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_config_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            WaterConfig {
                height: 5.0,
                color_shallow: [0.2, 0.5, 0.6],
                color_deep: [0.01, 0.03, 0.08],
                wave_speed: 0.05,
                wave_scale: 15.0,
                opacity: 0.9,
                foam_threshold: 0.3,
            },
            WaterConfig
        );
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
        assert_eq!(water.config.opacity, 0.8);
    }

    // DRY Fix #5 test: depth_color
    #[test]
    fn depth_color_shallow_at_zero() {
        let cfg = WaterConfig::default();
        let color = cfg.depth_color(0.0);
        assert_eq!(color, cfg.color_shallow);
    }

    #[test]
    fn depth_color_approaches_deep_at_large_depth() {
        let cfg = WaterConfig::default();
        let color = cfg.depth_color(100.0);
        // Should be very close to deep color
        for i in 0..3 {
            assert!(
                (color[i] - cfg.color_deep[i]).abs() < 0.01,
                "Channel {} should approach deep color: {} vs {}",
                i,
                color[i],
                cfg.color_deep[i]
            );
        }
    }

    // DRY Fix #7 test: fresnel_factor
    #[test]
    fn fresnel_head_on_is_low() {
        let cfg = WaterConfig::default();
        let f = cfg.fresnel_factor(1.0);
        // Head-on viewing angle should have low reflection
        assert!(f < 0.15, "Head-on fresnel should be low: {}", f);
    }

    #[test]
    fn fresnel_grazing_is_high() {
        let cfg = WaterConfig::default();
        let f = cfg.fresnel_factor(0.0);
        // Grazing angle should have high reflection
        assert!(f > 0.9, "Grazing fresnel should be high: {}", f);
    }

    #[test]
    fn fresnel_increases_toward_grazing() {
        let cfg = WaterConfig::default();
        let f_head_on = cfg.fresnel_factor(1.0);
        let f_mid = cfg.fresnel_factor(0.5);
        let f_grazing = cfg.fresnel_factor(0.0);
        assert!(f_grazing > f_mid, "Grazing > mid: {} > {}", f_grazing, f_mid);
        assert!(f_mid > f_head_on, "Mid > head-on: {} > {}", f_mid, f_head_on);
    }

    // DRY Fix #8 test: validate
    #[test]
    fn water_config_validate_clamps() {
        let mut cfg = WaterConfig {
            color_shallow: [-0.1, 0.5, 1.5],
            color_deep: [0.0, -0.2, 2.0],
            wave_speed: -1.0,
            wave_scale: -5.0,
            opacity: 1.5,
            foam_threshold: -0.1,
            ..Default::default()
        };
        cfg.validate();
        assert_eq!(cfg.color_shallow, [0.0, 0.5, 1.0]);
        assert_eq!(cfg.color_deep, [0.0, 0.0, 1.0]);
        assert_eq!(cfg.wave_speed, 0.0);
        assert_eq!(cfg.wave_scale, 0.0);
        assert_eq!(cfg.opacity, 1.0);
        assert_eq!(cfg.foam_threshold, 0.0);
    }

    // DRY Fix #10 test: WaterComponent via macro
    #[test]
    fn water_component_default_matches_config_default() {
        let comp = WaterComponent::default();
        assert_eq!(comp.config, WaterConfig::default());
    }
}
