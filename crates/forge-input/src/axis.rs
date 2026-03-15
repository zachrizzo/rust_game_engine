//! InputAxis — a named f32 axis (e.g., "MoveX", "LookY").

use serde::{Deserialize, Serialize};

/// A named floating-point input axis.
///
/// An axis aggregates one or more physical inputs into a single f32 value,
/// typically in the range [-1.0, 1.0].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputAxis {
    /// Human-readable axis name (e.g., "MoveX").
    name: String,
    /// Current value.
    #[serde(skip)]
    value: f32,
    /// Dead zone threshold — axis values with absolute value below this are treated as 0.
    dead_zone: f32,
}

impl InputAxis {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            value: 0.0,
            dead_zone: 0.1,
        }
    }

    pub fn with_dead_zone(mut self, dead_zone: f32) -> Self {
        self.dead_zone = dead_zone.abs();
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Current axis value, with dead zone applied.
    pub fn value(&self) -> f32 {
        if self.value.abs() < self.dead_zone {
            0.0
        } else {
            self.value
        }
    }

    /// Raw value without dead zone.
    pub fn raw_value(&self) -> f32 {
        self.value
    }

    pub fn dead_zone(&self) -> f32 {
        self.dead_zone
    }

    pub fn set_dead_zone(&mut self, dead_zone: f32) {
        self.dead_zone = dead_zone.abs();
    }

    /// Sets the raw axis value. Called by the input map during update.
    pub(crate) fn set_value(&mut self, value: f32) {
        self.value = value.clamp(-1.0, 1.0);
    }
}
