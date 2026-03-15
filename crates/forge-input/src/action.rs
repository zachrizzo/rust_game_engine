//! InputAction — a named boolean action (e.g., "Jump", "Fire").

use serde::{Deserialize, Serialize};

use crate::state::ButtonState;

/// A named boolean input action.
///
/// An action aggregates one or more physical inputs. It is considered active
/// if **any** of its bound inputs are pressed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputAction {
    /// Human-readable action name (e.g., "Jump").
    name: String,
    /// Current aggregated state.
    #[serde(skip)]
    state: ButtonState,
}

impl InputAction {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            state: ButtonState::Released,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn state(&self) -> ButtonState {
        self.state
    }

    pub fn is_pressed(&self) -> bool {
        self.state.is_pressed()
    }

    pub fn is_just_pressed(&self) -> bool {
        self.state.is_just_pressed()
    }

    pub fn is_just_released(&self) -> bool {
        self.state.is_just_released()
    }

    /// Updates the action state from an aggregated boolean (any binding pressed?).
    pub(crate) fn update(&mut self, any_pressed: bool) {
        self.state = match (self.state.is_pressed(), any_pressed) {
            (false, true) => ButtonState::JustPressed,
            (true, true) => ButtonState::Pressed,
            (true, false) => ButtonState::JustReleased,
            (false, false) => ButtonState::Released,
        };
    }
}
