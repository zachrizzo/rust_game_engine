//! Hit-points component. Universal across FPS/RTS/sim.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Health {
    pub current: f32,
    pub max: f32,
}

impl Component for Health {}

impl Health {
    pub fn new(max: f32) -> Self {
        let max = sanitize_health_value(max);
        Self { current: max, max }
    }

    /// Apply `amount` damage. Negative values heal. Clamped to `[0, max]`.
    pub fn apply(&mut self, amount: f32) {
        self.max = sanitize_health_value(self.max);
        let current = sanitize_health_value(self.current).min(self.max);
        let amount = if amount.is_finite() { amount } else { 0.0 };
        self.current = (current - amount).clamp(0.0, self.max);
    }

    pub fn is_dead(&self) -> bool {
        self.current <= 0.0
    }

    pub fn fraction(&self) -> f32 {
        let max = sanitize_health_value(self.max);
        if max > 0.0 {
            (sanitize_health_value(self.current) / max).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

fn sanitize_health_value(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_damage_clamps_to_zero() {
        let mut h = Health::new(100.0);
        h.apply(150.0);
        assert_eq!(h.current, 0.0);
        assert!(h.is_dead());
    }

    #[test]
    fn heal_clamps_to_max() {
        let mut h = Health::new(100.0);
        h.apply(50.0);
        h.apply(-999.0);
        assert_eq!(h.current, 100.0);
    }

    #[test]
    fn fraction_in_unit_range() {
        let mut h = Health::new(80.0);
        h.apply(40.0);
        assert!((h.fraction() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn invalid_values_do_not_panic() {
        let mut h = Health {
            current: f32::NAN,
            max: -10.0,
        };
        h.apply(5.0);
        assert_eq!(h.current, 0.0);
        assert_eq!(h.max, 0.0);
        assert_eq!(h.fraction(), 0.0);
    }
}
