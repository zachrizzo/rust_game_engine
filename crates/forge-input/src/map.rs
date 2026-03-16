//! InputMap — maps action/axis names to physical input bindings.

use rustc_hash::FxHashMap;
use serde::{Deserialize, Deserializer, Serialize};

use crate::action::InputAction;
use crate::axis::InputAxis;
use crate::gamepad::{GamepadAxis, GamepadButton};
use crate::keyboard::KeyCode;
use crate::mouse::MouseButton;
use crate::state::InputState;

/// A physical input source that can be bound to an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ActionBinding {
    Key(KeyCode),
    Mouse(MouseButton),
    Gamepad(GamepadButton),
}

/// A physical input source that can be bound to an axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AxisBinding {
    /// A gamepad axis maps directly.
    GamepadAxis(GamepadAxis),
    /// Two keys form a 1D axis: negative key pushes towards -1, positive towards +1.
    Keys {
        negative: KeyCode,
        positive: KeyCode,
    },
}

/// Maps named actions and axes to physical input bindings.
///
/// Store this as a resource in the ECS world. Each frame, call
/// [`InputMap::update`] with the current [`InputState`] to refresh
/// action/axis values.
#[derive(Default, Serialize)]
pub struct InputMap {
    action_bindings: FxHashMap<String, Vec<ActionBinding>>,
    axis_bindings: FxHashMap<String, Vec<AxisBinding>>,
    #[serde(skip)]
    actions: FxHashMap<String, InputAction>,
    #[serde(skip)]
    axes: FxHashMap<String, InputAxis>,
}

impl InputMap {
    fn rebuild_runtime_state(&mut self) {
        self.actions.clear();
        self.axes.clear();

        for name in self.action_bindings.keys() {
            self.actions
                .insert(name.clone(), InputAction::new(name));
        }
        for name in self.axis_bindings.keys() {
            self.axes.insert(name.clone(), InputAxis::new(name));
        }
    }

    pub fn new() -> Self {
        Self::default()
    }

    // ── Binding registration ──

    /// Binds a physical input to a named action.
    pub fn bind_action(&mut self, action: &str, binding: ActionBinding) -> &mut Self {
        self.action_bindings
            .entry(action.to_string())
            .or_default()
            .push(binding);
        // Ensure the action state exists.
        self.actions
            .entry(action.to_string())
            .or_insert_with(|| InputAction::new(action));
        self
    }

    /// Binds a physical input to a named axis.
    pub fn bind_axis(&mut self, axis: &str, binding: AxisBinding) -> &mut Self {
        self.axis_bindings
            .entry(axis.to_string())
            .or_default()
            .push(binding);
        // Ensure the axis state exists.
        self.axes
            .entry(axis.to_string())
            .or_insert_with(|| InputAxis::new(axis));
        self
    }

    /// Convenience: bind a key to an action.
    pub fn bind_key_action(&mut self, action: &str, key: KeyCode) -> &mut Self {
        self.bind_action(action, ActionBinding::Key(key))
    }

    /// Convenience: bind two keys to an axis (negative/positive).
    pub fn bind_key_axis(&mut self, axis: &str, negative: KeyCode, positive: KeyCode) -> &mut Self {
        self.bind_axis(axis, AxisBinding::Keys { negative, positive })
    }

    // ── Update ──

    /// Updates all actions and axes from the current input state.
    pub fn update(&mut self, input: &InputState) {
        // Update actions.
        for (name, bindings) in &self.action_bindings {
            let any_pressed = bindings.iter().any(|b| match b {
                ActionBinding::Key(key) => input.key_pressed(*key),
                ActionBinding::Mouse(btn) => input.mouse_pressed(*btn),
                ActionBinding::Gamepad(btn) => input.gamepad_pressed(*btn),
            });
            if let Some(action) = self.actions.get_mut(name) {
                action.update(any_pressed);
            }
        }

        // Update axes.
        for (name, bindings) in &self.axis_bindings {
            let mut value = 0.0f32;
            for binding in bindings {
                match binding {
                    AxisBinding::GamepadAxis(axis) => {
                        value += input.gamepad_axis(*axis);
                    }
                    AxisBinding::Keys { negative, positive } => {
                        if input.key_pressed(*negative) {
                            value -= 1.0;
                        }
                        if input.key_pressed(*positive) {
                            value += 1.0;
                        }
                    }
                }
            }
            if let Some(axis) = self.axes.get_mut(name) {
                axis.set_value(value);
            }
        }
    }

    // ── Queries ──

    /// Gets the action state by name.
    pub fn action(&self, name: &str) -> Option<&InputAction> {
        self.actions.get(name)
    }

    /// Gets the axis value by name (with dead zone applied).
    pub fn axis(&self, name: &str) -> Option<&InputAxis> {
        self.axes.get(name)
    }

    /// Shorthand: is the named action currently pressed?
    pub fn action_pressed(&self, name: &str) -> bool {
        self.actions.get(name).is_some_and(|a| a.is_pressed())
    }

    /// Shorthand: was the named action just pressed this frame?
    pub fn action_just_pressed(&self, name: &str) -> bool {
        self.actions.get(name).is_some_and(|a| a.is_just_pressed())
    }

    /// Shorthand: was the named action just released this frame?
    pub fn action_just_released(&self, name: &str) -> bool {
        self.actions.get(name).is_some_and(|a| a.is_just_released())
    }

    /// Shorthand: get the axis value (0.0 if not found or within dead zone).
    pub fn axis_value(&self, name: &str) -> f32 {
        self.axes.get(name).map(|a| a.value()).unwrap_or(0.0)
    }
}

impl<'de> Deserialize<'de> for InputMap {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct InputMapData {
            action_bindings: FxHashMap<String, Vec<ActionBinding>>,
            axis_bindings: FxHashMap<String, Vec<AxisBinding>>,
        }

        let data = InputMapData::deserialize(deserializer)?;
        let mut map = InputMap {
            action_bindings: data.action_bindings,
            axis_bindings: data.axis_bindings,
            actions: FxHashMap::default(),
            axes: FxHashMap::default(),
        };
        map.rebuild_runtime_state();
        Ok(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_action_binding() {
        let mut map = InputMap::new();
        map.bind_key_action("Jump", KeyCode::Space);

        let mut input = InputState::new();

        // Not pressed.
        map.update(&input);
        assert!(!map.action_pressed("Jump"));
        assert!(!map.action_just_pressed("Jump"));

        // Press Space.
        input.process_event(&crate::state::RawInputEvent::KeyPressed(KeyCode::Space));
        map.update(&input);
        assert!(map.action_pressed("Jump"));
        assert!(map.action_just_pressed("Jump"));

        // Next frame — still pressed.
        input.begin_frame();
        map.update(&input);
        assert!(map.action_pressed("Jump"));
        assert!(!map.action_just_pressed("Jump"));

        // Release.
        input.process_event(&crate::state::RawInputEvent::KeyReleased(KeyCode::Space));
        map.update(&input);
        assert!(!map.action_pressed("Jump"));
        assert!(map.action_just_released("Jump"));
    }

    #[test]
    fn test_axis_binding() {
        let mut map = InputMap::new();
        map.bind_key_axis("MoveX", KeyCode::A, KeyCode::D);

        let mut input = InputState::new();

        // Nothing pressed.
        map.update(&input);
        assert_eq!(map.axis_value("MoveX"), 0.0);

        // Press D (positive).
        input.process_event(&crate::state::RawInputEvent::KeyPressed(KeyCode::D));
        map.update(&input);
        assert_eq!(map.axis_value("MoveX"), 1.0);

        // Press A too (both pressed = cancel out).
        input.process_event(&crate::state::RawInputEvent::KeyPressed(KeyCode::A));
        map.update(&input);
        assert_eq!(map.axis_value("MoveX"), 0.0);

        // Release D.
        input.process_event(&crate::state::RawInputEvent::KeyReleased(KeyCode::D));
        map.update(&input);
        assert_eq!(map.axis_value("MoveX"), -1.0);
    }

    #[test]
    fn test_multiple_bindings_per_action() {
        let mut map = InputMap::new();
        map.bind_key_action("Jump", KeyCode::Space);
        map.bind_action("Jump", ActionBinding::Gamepad(GamepadButton::South));

        let mut input = InputState::new();

        // Press gamepad button.
        input.process_event(&crate::state::RawInputEvent::GamepadButtonPressed(
            GamepadButton::South,
        ));
        map.update(&input);
        assert!(map.action_pressed("Jump"));
    }

    #[test]
    fn test_gamepad_axis_binding() {
        let mut map = InputMap::new();
        map.bind_axis(
            "LookX",
            AxisBinding::GamepadAxis(crate::gamepad::GamepadAxis::RightStickX),
        );

        let mut input = InputState::new();
        input.process_event(&crate::state::RawInputEvent::GamepadAxis(
            crate::gamepad::GamepadAxis::RightStickX,
            0.5,
        ));
        map.update(&input);
        assert_eq!(map.axis_value("LookX"), 0.5);
    }

    #[test]
    fn test_deserialize_rebuilds_runtime_state() {
        let mut map = InputMap::new();
        map.bind_key_action("Jump", KeyCode::Space);
        map.bind_key_axis("MoveX", KeyCode::A, KeyCode::D);

        let ron_str = ron::to_string(&map).unwrap();
        let mut loaded: InputMap = ron::from_str(&ron_str).unwrap();

        let mut input = InputState::new();
        input.process_event(&crate::state::RawInputEvent::KeyPressed(KeyCode::Space));
        loaded.update(&input);
        assert!(loaded.action_pressed("Jump"));

        input.process_event(&crate::state::RawInputEvent::KeyPressed(KeyCode::D));
        loaded.update(&input);
        assert_eq!(loaded.axis_value("MoveX"), 1.0);
    }
}
