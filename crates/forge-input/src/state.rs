//! Input state tracking with per-frame transition detection.

use rustc_hash::FxHashMap;
use rustc_hash::FxHashSet;

use crate::gamepad::{GamepadAxis, GamepadButton};
use crate::keyboard::KeyCode;
use crate::mouse::MouseButton;

/// The state of a button (key, mouse, or gamepad).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonState {
    /// Not pressed.
    #[default]
    Released,
    /// Pressed this frame (first frame of press).
    JustPressed,
    /// Held down (after the first frame).
    Pressed,
    /// Released this frame.
    JustReleased,
}

impl ButtonState {
    pub fn is_pressed(self) -> bool {
        matches!(self, ButtonState::JustPressed | ButtonState::Pressed)
    }

    pub fn is_just_pressed(self) -> bool {
        self == ButtonState::JustPressed
    }

    pub fn is_just_released(self) -> bool {
        self == ButtonState::JustReleased
    }
}

/// A raw input event, produced by the windowing system and consumed by [`InputState`].
#[derive(Debug, Clone)]
pub enum RawInputEvent {
    KeyPressed(KeyCode),
    KeyReleased(KeyCode),
    MousePressed(MouseButton),
    MouseReleased(MouseButton),
    MouseMoved { x: f64, y: f64 },
    MouseDelta { dx: f64, dy: f64 },
    MouseScroll { dx: f64, dy: f64 },
    GamepadButtonPressed(GamepadButton),
    GamepadButtonReleased(GamepadButton),
    GamepadAxis(GamepadAxis, f32),
}

/// Central input state, typically stored as a resource in the ECS world.
///
/// Call [`InputState::begin_frame`] at the start of each frame to advance
/// `JustPressed` -> `Pressed` and `JustReleased` -> `Released`.
/// Then feed events via [`InputState::process_event`].
#[derive(Clone)]
pub struct InputState {
    keys: FxHashMap<KeyCode, ButtonState>,
    mouse_buttons: FxHashMap<MouseButton, ButtonState>,
    gamepad_buttons: FxHashMap<GamepadButton, ButtonState>,
    gamepad_axes: FxHashMap<GamepadAxis, f32>,

    /// Current mouse position in logical coordinates.
    mouse_position: (f64, f64),
    /// Mouse delta this frame.
    mouse_delta: (f64, f64),
    /// Scroll delta this frame.
    scroll_delta: (f64, f64),

    /// Keys that transitioned this frame (for efficient begin_frame).
    keys_changed: FxHashSet<KeyCode>,
    mouse_changed: FxHashSet<MouseButton>,
    gamepad_changed: FxHashSet<GamepadButton>,
}

impl InputState {
    pub fn new() -> Self {
        Self {
            keys: FxHashMap::default(),
            mouse_buttons: FxHashMap::default(),
            gamepad_buttons: FxHashMap::default(),
            gamepad_axes: FxHashMap::default(),
            mouse_position: (0.0, 0.0),
            mouse_delta: (0.0, 0.0),
            scroll_delta: (0.0, 0.0),
            keys_changed: FxHashSet::default(),
            mouse_changed: FxHashSet::default(),
            gamepad_changed: FxHashSet::default(),
        }
    }

    /// Call at the start of each frame to advance button states.
    ///
    /// `JustPressed` becomes `Pressed`, `JustReleased` becomes `Released`.
    /// Mouse/scroll deltas are reset to zero.
    pub fn begin_frame(&mut self) {
        for key in self.keys_changed.drain() {
            if let Some(state) = self.keys.get_mut(&key) {
                match *state {
                    ButtonState::JustPressed => *state = ButtonState::Pressed,
                    ButtonState::JustReleased => *state = ButtonState::Released,
                    _ => {}
                }
            }
        }
        for btn in self.mouse_changed.drain() {
            if let Some(state) = self.mouse_buttons.get_mut(&btn) {
                match *state {
                    ButtonState::JustPressed => *state = ButtonState::Pressed,
                    ButtonState::JustReleased => *state = ButtonState::Released,
                    _ => {}
                }
            }
        }
        for btn in self.gamepad_changed.drain() {
            if let Some(state) = self.gamepad_buttons.get_mut(&btn) {
                match *state {
                    ButtonState::JustPressed => *state = ButtonState::Pressed,
                    ButtonState::JustReleased => *state = ButtonState::Released,
                    _ => {}
                }
            }
        }
        self.mouse_delta = (0.0, 0.0);
        self.scroll_delta = (0.0, 0.0);
    }

    /// Process a single raw input event.
    pub fn process_event(&mut self, event: &RawInputEvent) {
        match *event {
            RawInputEvent::KeyPressed(key) => {
                let current = self
                    .keys
                    .get(&key)
                    .copied()
                    .unwrap_or(ButtonState::Released);
                if !current.is_pressed() {
                    self.keys.insert(key, ButtonState::JustPressed);
                    self.keys_changed.insert(key);
                }
            }
            RawInputEvent::KeyReleased(key) => {
                let current = self
                    .keys
                    .get(&key)
                    .copied()
                    .unwrap_or(ButtonState::Released);
                if current.is_pressed() {
                    self.keys.insert(key, ButtonState::JustReleased);
                    self.keys_changed.insert(key);
                }
            }
            RawInputEvent::MousePressed(btn) => {
                let current = self
                    .mouse_buttons
                    .get(&btn)
                    .copied()
                    .unwrap_or(ButtonState::Released);
                if !current.is_pressed() {
                    self.mouse_buttons.insert(btn, ButtonState::JustPressed);
                    self.mouse_changed.insert(btn);
                }
            }
            RawInputEvent::MouseReleased(btn) => {
                let current = self
                    .mouse_buttons
                    .get(&btn)
                    .copied()
                    .unwrap_or(ButtonState::Released);
                if current.is_pressed() {
                    self.mouse_buttons.insert(btn, ButtonState::JustReleased);
                    self.mouse_changed.insert(btn);
                }
            }
            RawInputEvent::MouseMoved { x, y } => {
                self.mouse_position = (x, y);
            }
            RawInputEvent::MouseDelta { dx, dy } => {
                self.mouse_delta.0 += dx;
                self.mouse_delta.1 += dy;
            }
            RawInputEvent::MouseScroll { dx, dy } => {
                self.scroll_delta.0 += dx;
                self.scroll_delta.1 += dy;
            }
            RawInputEvent::GamepadButtonPressed(btn) => {
                let current = self
                    .gamepad_buttons
                    .get(&btn)
                    .copied()
                    .unwrap_or(ButtonState::Released);
                if !current.is_pressed() {
                    self.gamepad_buttons.insert(btn, ButtonState::JustPressed);
                    self.gamepad_changed.insert(btn);
                }
            }
            RawInputEvent::GamepadButtonReleased(btn) => {
                let current = self
                    .gamepad_buttons
                    .get(&btn)
                    .copied()
                    .unwrap_or(ButtonState::Released);
                if current.is_pressed() {
                    self.gamepad_buttons.insert(btn, ButtonState::JustReleased);
                    self.gamepad_changed.insert(btn);
                }
            }
            RawInputEvent::GamepadAxis(axis, value) => {
                self.gamepad_axes.insert(axis, value);
            }
        }
    }

    // ── Keyboard queries ──

    pub fn key_state(&self, key: KeyCode) -> ButtonState {
        self.keys
            .get(&key)
            .copied()
            .unwrap_or(ButtonState::Released)
    }

    pub fn key_pressed(&self, key: KeyCode) -> bool {
        self.key_state(key).is_pressed()
    }

    pub fn key_just_pressed(&self, key: KeyCode) -> bool {
        self.key_state(key).is_just_pressed()
    }

    pub fn key_just_released(&self, key: KeyCode) -> bool {
        self.key_state(key).is_just_released()
    }

    // ── Mouse queries ──

    pub fn mouse_state(&self, button: MouseButton) -> ButtonState {
        self.mouse_buttons
            .get(&button)
            .copied()
            .unwrap_or(ButtonState::Released)
    }

    pub fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.mouse_state(button).is_pressed()
    }

    pub fn mouse_just_pressed(&self, button: MouseButton) -> bool {
        self.mouse_state(button).is_just_pressed()
    }

    pub fn mouse_just_released(&self, button: MouseButton) -> bool {
        self.mouse_state(button).is_just_released()
    }

    pub fn mouse_position(&self) -> (f64, f64) {
        self.mouse_position
    }

    pub fn mouse_delta(&self) -> (f64, f64) {
        self.mouse_delta
    }

    pub fn scroll_delta(&self) -> (f64, f64) {
        self.scroll_delta
    }

    // ── Gamepad queries ──

    pub fn gamepad_state(&self, button: GamepadButton) -> ButtonState {
        self.gamepad_buttons
            .get(&button)
            .copied()
            .unwrap_or(ButtonState::Released)
    }

    pub fn gamepad_pressed(&self, button: GamepadButton) -> bool {
        self.gamepad_state(button).is_pressed()
    }

    pub fn gamepad_just_pressed(&self, button: GamepadButton) -> bool {
        self.gamepad_state(button).is_just_pressed()
    }

    pub fn gamepad_just_released(&self, button: GamepadButton) -> bool {
        self.gamepad_state(button).is_just_released()
    }

    pub fn gamepad_axis(&self, axis: GamepadAxis) -> f32 {
        self.gamepad_axes.get(&axis).copied().unwrap_or(0.0)
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_key_transitions() {
        let mut input = InputState::new();

        // Frame 1: press W
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::W));
        assert!(input.key_just_pressed(KeyCode::W));
        assert!(input.key_pressed(KeyCode::W));

        // Frame 2: still held
        input.begin_frame();
        assert!(!input.key_just_pressed(KeyCode::W));
        assert!(input.key_pressed(KeyCode::W));

        // Frame 3: release W
        input.process_event(&RawInputEvent::KeyReleased(KeyCode::W));
        assert!(input.key_just_released(KeyCode::W));
        assert!(!input.key_pressed(KeyCode::W));

        // Frame 4: fully released
        input.begin_frame();
        assert!(!input.key_just_released(KeyCode::W));
        assert!(!input.key_pressed(KeyCode::W));
    }

    #[test]
    fn test_mouse_button() {
        let mut input = InputState::new();
        input.process_event(&RawInputEvent::MousePressed(MouseButton::Left));
        assert!(input.mouse_just_pressed(MouseButton::Left));

        input.begin_frame();
        assert!(input.mouse_pressed(MouseButton::Left));
        assert!(!input.mouse_just_pressed(MouseButton::Left));
    }

    #[test]
    fn test_mouse_delta_resets() {
        let mut input = InputState::new();
        input.process_event(&RawInputEvent::MouseDelta { dx: 5.0, dy: 3.0 });
        input.process_event(&RawInputEvent::MouseDelta { dx: 2.0, dy: 1.0 });
        assert_eq!(input.mouse_delta(), (7.0, 4.0));

        input.begin_frame();
        assert_eq!(input.mouse_delta(), (0.0, 0.0));
    }

    #[test]
    fn test_gamepad_axis() {
        let mut input = InputState::new();
        assert_eq!(input.gamepad_axis(GamepadAxis::LeftStickX), 0.0);

        input.process_event(&RawInputEvent::GamepadAxis(GamepadAxis::LeftStickX, 0.75));
        assert_eq!(input.gamepad_axis(GamepadAxis::LeftStickX), 0.75);
    }

    #[test]
    fn test_no_double_press() {
        let mut input = InputState::new();
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::A));
        assert!(input.key_just_pressed(KeyCode::A));

        // Processing another press event while already pressed should not change state.
        input.begin_frame();
        input.process_event(&RawInputEvent::KeyPressed(KeyCode::A));
        assert!(!input.key_just_pressed(KeyCode::A));
        assert!(input.key_pressed(KeyCode::A));
    }
}
