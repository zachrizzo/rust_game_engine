//! Input state tracking with per-frame transition detection.

use std::hash::Hash;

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

    /// Set by UI systems when the current frame's input was handled by a HUD
    /// widget (e.g. a resource bar or minimap) and should NOT be interpreted
    /// as game input (no right-click-to-move, no box-select). Cleared by
    /// [`InputState::begin_frame`] so each frame starts fresh.
    viewport_consumed: bool,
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
            viewport_consumed: false,
        }
    }

    /// Call at the start of each frame to advance button states.
    ///
    /// `JustPressed` becomes `Pressed`, `JustReleased` becomes `Released`.
    /// Mouse/scroll deltas are reset to zero.
    pub fn begin_frame(&mut self) {
        Self::advance_button_states(&mut self.keys, &mut self.keys_changed);
        Self::advance_button_states(&mut self.mouse_buttons, &mut self.mouse_changed);
        Self::advance_button_states(&mut self.gamepad_buttons, &mut self.gamepad_changed);
        self.mouse_delta = (0.0, 0.0);
        self.scroll_delta = (0.0, 0.0);
        self.viewport_consumed = false;
    }

    /// Mark this frame's input as consumed by the HUD / editor UI.
    ///
    /// Game-level systems (box-select, right-click-to-move, camera pan)
    /// should check [`InputState::viewport_consumed`] before acting. Cleared
    /// each frame by [`InputState::begin_frame`].
    pub fn consume_viewport(&mut self) {
        self.viewport_consumed = true;
    }

    /// Whether a UI widget claimed input this frame. See [`consume_viewport`].
    pub fn viewport_consumed(&self) -> bool {
        self.viewport_consumed
    }

    /// Transition every currently-pressed key/button to `JustReleased`.
    ///
    /// Call this when the window loses focus, so keys the user was holding
    /// don't get stuck in `Pressed` state after they alt-tab away and release.
    /// Pending deltas are also zeroed — we no longer own input events while
    /// unfocused and whatever arrives after refocus should start from rest.
    pub fn release_all(&mut self) {
        Self::release_all_held(&mut self.keys, &mut self.keys_changed);
        Self::release_all_held(&mut self.mouse_buttons, &mut self.mouse_changed);
        Self::release_all_held(&mut self.gamepad_buttons, &mut self.gamepad_changed);

        self.mouse_delta = (0.0, 0.0);
        self.scroll_delta = (0.0, 0.0);
    }

    /// Transition every pressed entry in `states` to `JustReleased`.
    fn release_all_held<T>(states: &mut FxHashMap<T, ButtonState>, changed: &mut FxHashSet<T>)
    where
        T: Copy + Eq + Hash,
    {
        let held: Vec<T> = states
            .iter()
            .filter_map(|(k, s)| s.is_pressed().then_some(*k))
            .collect();
        for button in held {
            Self::release_button(states, changed, button);
        }
    }

    /// Process a single raw input event.
    pub fn process_event(&mut self, event: &RawInputEvent) {
        match *event {
            RawInputEvent::KeyPressed(key) => {
                Self::press_button(&mut self.keys, &mut self.keys_changed, key)
            }
            RawInputEvent::KeyReleased(key) => {
                Self::release_button(&mut self.keys, &mut self.keys_changed, key)
            }
            RawInputEvent::MousePressed(btn) => {
                Self::press_button(&mut self.mouse_buttons, &mut self.mouse_changed, btn)
            }
            RawInputEvent::MouseReleased(btn) => {
                Self::release_button(&mut self.mouse_buttons, &mut self.mouse_changed, btn)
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
                Self::press_button(&mut self.gamepad_buttons, &mut self.gamepad_changed, btn)
            }
            RawInputEvent::GamepadButtonReleased(btn) => {
                Self::release_button(&mut self.gamepad_buttons, &mut self.gamepad_changed, btn)
            }
            RawInputEvent::GamepadAxis(axis, value) => {
                self.gamepad_axes.insert(axis, value);
            }
        }
    }

    fn advance_button_states<T>(states: &mut FxHashMap<T, ButtonState>, changed: &mut FxHashSet<T>)
    where
        T: Copy + Eq + Hash,
    {
        for button in changed.drain() {
            if let Some(state) = states.get_mut(&button) {
                match *state {
                    ButtonState::JustPressed => *state = ButtonState::Pressed,
                    ButtonState::JustReleased => *state = ButtonState::Released,
                    ButtonState::Pressed | ButtonState::Released => {}
                }
            }
        }
    }

    fn press_button<T>(
        states: &mut FxHashMap<T, ButtonState>,
        changed: &mut FxHashSet<T>,
        button: T,
    ) where
        T: Copy + Eq + Hash,
    {
        if !Self::button_state_from_map(states, button).is_pressed() {
            states.insert(button, ButtonState::JustPressed);
            changed.insert(button);
        }
    }

    fn release_button<T>(
        states: &mut FxHashMap<T, ButtonState>,
        changed: &mut FxHashSet<T>,
        button: T,
    ) where
        T: Copy + Eq + Hash,
    {
        if Self::button_state_from_map(states, button).is_pressed() {
            states.insert(button, ButtonState::JustReleased);
            changed.insert(button);
        }
    }

    fn button_state_from_map<T>(states: &FxHashMap<T, ButtonState>, button: T) -> ButtonState
    where
        T: Copy + Eq + Hash,
    {
        states
            .get(&button)
            .copied()
            .unwrap_or(ButtonState::Released)
    }

    // ── Keyboard queries ──

    pub fn key_state(&self, key: KeyCode) -> ButtonState {
        Self::button_state_from_map(&self.keys, key)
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
        Self::button_state_from_map(&self.mouse_buttons, button)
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
        Self::button_state_from_map(&self.gamepad_buttons, button)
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
    fn test_viewport_consumed_resets_each_frame() {
        let mut input = InputState::new();
        assert!(!input.viewport_consumed());
        input.consume_viewport();
        assert!(input.viewport_consumed());
        input.begin_frame();
        assert!(!input.viewport_consumed());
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

    #[test]
    fn test_button_lifecycle_is_consistent_across_inputs() {
        let mut input = InputState::new();

        input.process_event(&RawInputEvent::KeyPressed(KeyCode::Space));
        input.process_event(&RawInputEvent::MousePressed(MouseButton::Left));
        input.process_event(&RawInputEvent::GamepadButtonPressed(GamepadButton::South));

        assert!(input.key_just_pressed(KeyCode::Space));
        assert!(input.mouse_just_pressed(MouseButton::Left));
        assert!(input.gamepad_just_pressed(GamepadButton::South));

        input.begin_frame();

        assert!(input.key_pressed(KeyCode::Space));
        assert!(input.mouse_pressed(MouseButton::Left));
        assert!(input.gamepad_pressed(GamepadButton::South));

        input.process_event(&RawInputEvent::KeyReleased(KeyCode::Space));
        input.process_event(&RawInputEvent::MouseReleased(MouseButton::Left));
        input.process_event(&RawInputEvent::GamepadButtonReleased(GamepadButton::South));

        assert!(input.key_just_released(KeyCode::Space));
        assert!(input.mouse_just_released(MouseButton::Left));
        assert!(input.gamepad_just_released(GamepadButton::South));

        input.begin_frame();

        assert_eq!(input.key_state(KeyCode::Space), ButtonState::Released);
        assert_eq!(input.mouse_state(MouseButton::Left), ButtonState::Released);
        assert_eq!(
            input.gamepad_state(GamepadButton::South),
            ButtonState::Released
        );
    }
}
