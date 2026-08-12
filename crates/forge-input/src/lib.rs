//! Forge Engine input system.
//!
//! Provides a unified input abstraction with:
//! - **KeyCode** / **MouseButton** / **GamepadButton** enumerations
//! - **ButtonState** tracking: just_pressed, pressed, just_released
//! - **InputState** resource holding the current state of all buttons and axes
//! - **InputAction** (bool) and **InputAxis** (f32) for action mapping
//! - **InputMap** resource mapping action names to physical inputs

pub mod action;
pub mod axis;
pub mod defaults;
pub mod gamepad;
pub mod keyboard;
pub mod map;
pub mod mouse;
pub mod replay;
pub mod state;

pub use action::InputAction;
pub use axis::InputAxis;
pub use defaults::default_player_bindings;
pub use gamepad::{GamepadAxis, GamepadButton};
pub use keyboard::KeyCode;
pub use map::{ActionBinding, AxisBinding, InputMap};
pub use mouse::MouseButton;
pub use replay::{
    InputFrame, InputReplay, InputReplayQueue, apply_input_replay_system, parse_key_code,
};
pub use state::{ButtonState, InputState, RawInputEvent};
