//! Default input bindings for standard player controls.

use crate::keyboard::KeyCode;
use crate::map::InputMap;

/// Create a default [`InputMap`] with standard FPS player bindings.
///
/// ## Axes
/// | Name          | Negative | Positive |
/// |---------------|----------|----------|
/// | `MoveForward` | S        | W        |
/// | `MoveRight`   | A        | D        |
///
/// ## Actions
/// | Name           | Key          |
/// |----------------|--------------|
/// | `Jump`         | Space        |
/// | `Sprint`       | ShiftLeft    |
/// | `Crouch`       | ControlLeft  |
/// | `ToggleCamera` | F5           |
/// | `Interact`     | E            |
pub fn default_player_bindings() -> InputMap {
    let mut map = InputMap::new();

    // Movement axes (W/S for forward/back, A/D for strafe)
    map.bind_key_axis("MoveForward", KeyCode::S, KeyCode::W); // negative=S, positive=W
    map.bind_key_axis("MoveRight", KeyCode::A, KeyCode::D); // negative=A, positive=D

    // Actions
    map.bind_key_action("Jump", KeyCode::Space);
    map.bind_key_action("Sprint", KeyCode::ShiftLeft);
    map.bind_key_action("Crouch", KeyCode::ControlLeft);
    map.bind_key_action("ToggleCamera", KeyCode::F5);
    map.bind_key_action("Interact", KeyCode::E);

    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_bindings_has_expected_axes() {
        let map = default_player_bindings();

        // Both movement axes should be present.
        assert!(
            map.axis("MoveForward").is_some(),
            "MoveForward axis should be bound"
        );
        assert!(
            map.axis("MoveRight").is_some(),
            "MoveRight axis should be bound"
        );
    }

    #[test]
    fn default_bindings_has_expected_actions() {
        let map = default_player_bindings();

        for name in &["Jump", "Sprint", "Crouch", "ToggleCamera", "Interact"] {
            assert!(
                map.action(name).is_some(),
                "action '{name}' should be bound"
            );
        }
    }

    #[test]
    fn default_bindings_axes_respond_to_keys() {
        use crate::state::{InputState, RawInputEvent};

        let mut map = default_player_bindings();
        let mut input = InputState::new();

        // Press W => MoveForward should be +1.0 (positive direction).
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::W));
        map.update(&input);
        assert_eq!(map.axis_value("MoveForward"), 1.0);

        // Press S too => cancel out to 0.
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::S));
        map.update(&input);
        assert_eq!(map.axis_value("MoveForward"), 0.0);

        // Release W, only S held => -1.0.
        input.process_event(&RawInputEvent::KeyReleased(KeyCode::W));
        map.update(&input);
        assert_eq!(map.axis_value("MoveForward"), -1.0);
    }

    #[test]
    fn default_bindings_actions_respond_to_keys() {
        use crate::state::{InputState, RawInputEvent};

        let mut map = default_player_bindings();
        let mut input = InputState::new();

        // Jump not pressed initially.
        map.update(&input);
        assert!(!map.action_pressed("Jump"));

        // Press Space => Jump.
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::Space));
        map.update(&input);
        assert!(map.action_pressed("Jump"));
        assert!(map.action_just_pressed("Jump"));

        // Sprint via ShiftLeft.
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::ShiftLeft));
        map.update(&input);
        assert!(map.action_pressed("Sprint"));
    }
}
