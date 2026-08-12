//! Input record/replay primitives.
//!
//! [`InputReplay`] is a serialisable sequence of [`InputFrame`] values that can
//! be authored by hand (RON files), recorded at runtime, or generated
//! programmatically (e.g. by [`InputReplay::hold_key`]).
//!
//! [`InputReplayQueue`] is an ECS resource that, when present, drives
//! [`InputState`] from the queued replay instead of (or in addition to) real
//! hardware events. Advance it each frame with [`apply_input_replay_system`].

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{InputState, KeyCode, MouseButton, RawInputEvent};

// ─────────────────────────────────────────────────────────────────────────────
// KeyCode string parsing helper
// ─────────────────────────────────────────────────────────────────────────────

/// Parse a `KeyCode` from a string.
///
/// Accepts both the variant name (`"W"`, `"Space"`) and the Web-API-style
/// `"Key*"` / `"Digit*"` prefixes (`"KeyW"`, `"KeyA"`, `"Digit1"`) so that
/// replays authored with browser conventions work without modification.
pub fn parse_key_code(s: &str) -> Option<KeyCode> {
    // Strip common Web-API prefixes first.
    let s = if let Some(rest) = s.strip_prefix("Key") {
        rest
    } else if let Some(rest) = s.strip_prefix("Digit") {
        // "Digit1" → "1" → Key1
        // We'll handle the digit→variant mapping below.
        rest
    } else {
        s
    };

    match s {
        // Letters
        "A" | "a" => Some(KeyCode::A),
        "B" | "b" => Some(KeyCode::B),
        "C" | "c" => Some(KeyCode::C),
        "D" | "d" => Some(KeyCode::D),
        "E" | "e" => Some(KeyCode::E),
        "F" | "f" => Some(KeyCode::F),
        "G" | "g" => Some(KeyCode::G),
        "H" | "h" => Some(KeyCode::H),
        "I" | "i" => Some(KeyCode::I),
        "J" | "j" => Some(KeyCode::J),
        "K" | "k" => Some(KeyCode::K),
        "L" | "l" => Some(KeyCode::L),
        "M" | "m" => Some(KeyCode::M),
        "N" | "n" => Some(KeyCode::N),
        "O" | "o" => Some(KeyCode::O),
        "P" | "p" => Some(KeyCode::P),
        "Q" | "q" => Some(KeyCode::Q),
        "R" | "r" => Some(KeyCode::R),
        "S" | "s" => Some(KeyCode::S),
        "T" | "t" => Some(KeyCode::T),
        "U" | "u" => Some(KeyCode::U),
        "V" | "v" => Some(KeyCode::V),
        "W" | "w" => Some(KeyCode::W),
        "X" | "x" => Some(KeyCode::X),
        "Y" | "y" => Some(KeyCode::Y),
        "Z" | "z" => Some(KeyCode::Z),
        // Top-row numbers — accept bare digit or "Key1" stripped to "1"
        "0" | "Key0" => Some(KeyCode::Key0),
        "1" | "Key1" => Some(KeyCode::Key1),
        "2" | "Key2" => Some(KeyCode::Key2),
        "3" | "Key3" => Some(KeyCode::Key3),
        "4" | "Key4" => Some(KeyCode::Key4),
        "5" | "Key5" => Some(KeyCode::Key5),
        "6" | "Key6" => Some(KeyCode::Key6),
        "7" | "Key7" => Some(KeyCode::Key7),
        "8" | "Key8" => Some(KeyCode::Key8),
        "9" | "Key9" => Some(KeyCode::Key9),
        // Function keys
        "F1" => Some(KeyCode::F1),
        "F2" => Some(KeyCode::F2),
        "F3" => Some(KeyCode::F3),
        "F4" => Some(KeyCode::F4),
        "F5" => Some(KeyCode::F5),
        "F6" => Some(KeyCode::F6),
        "F7" => Some(KeyCode::F7),
        "F8" => Some(KeyCode::F8),
        "F9" => Some(KeyCode::F9),
        "F10" => Some(KeyCode::F10),
        "F11" => Some(KeyCode::F11),
        "F12" => Some(KeyCode::F12),
        // Modifiers
        "ShiftLeft" | "shift_left" => Some(KeyCode::ShiftLeft),
        "ShiftRight" | "shift_right" => Some(KeyCode::ShiftRight),
        // Bare modifier aliases → Left variant
        "Shift" | "shift" => Some(KeyCode::ShiftLeft),
        "ControlLeft" | "control_left" | "CtrlLeft" => Some(KeyCode::ControlLeft),
        "ControlRight" | "control_right" | "CtrlRight" => Some(KeyCode::ControlRight),
        "Ctrl" | "ctrl" | "Control" | "control" => Some(KeyCode::ControlLeft),
        "AltLeft" | "alt_left" => Some(KeyCode::AltLeft),
        "AltRight" | "alt_right" => Some(KeyCode::AltRight),
        "Alt" | "alt" => Some(KeyCode::AltLeft),
        "SuperLeft" | "super_left" => Some(KeyCode::SuperLeft),
        "SuperRight" | "super_right" => Some(KeyCode::SuperRight),
        "Super" | "super" | "Meta" | "meta" | "Cmd" | "cmd" => Some(KeyCode::SuperLeft),
        // Navigation
        "Up" | "ArrowUp" | "up" => Some(KeyCode::Up),
        "Down" | "ArrowDown" | "down" => Some(KeyCode::Down),
        "Left" | "ArrowLeft" | "left" => Some(KeyCode::Left),
        "Right" | "ArrowRight" | "right" => Some(KeyCode::Right),
        "Home" | "home" => Some(KeyCode::Home),
        "End" | "end" => Some(KeyCode::End),
        "PageUp" | "page_up" => Some(KeyCode::PageUp),
        "PageDown" | "page_down" => Some(KeyCode::PageDown),
        "Insert" | "insert" => Some(KeyCode::Insert),
        "Delete" | "delete" => Some(KeyCode::Delete),
        // Whitespace / editing
        "Space" | "space" => Some(KeyCode::Space),
        "NumpadEnter" | "numpad_enter" => Some(KeyCode::NumpadEnter),
        "Enter" | "enter" | "Return" => Some(KeyCode::Enter),
        "Backspace" | "backspace" => Some(KeyCode::Backspace),
        "Tab" | "tab" => Some(KeyCode::Tab),
        "Escape" | "escape" | "Esc" | "esc" => Some(KeyCode::Escape),
        // Punctuation
        "Comma" | "comma" => Some(KeyCode::Comma),
        "Period" | "period" => Some(KeyCode::Period),
        "Slash" | "slash" => Some(KeyCode::Slash),
        "Backslash" | "backslash" => Some(KeyCode::Backslash),
        "Semicolon" | "semicolon" => Some(KeyCode::Semicolon),
        "Apostrophe" | "apostrophe" => Some(KeyCode::Apostrophe),
        "BracketLeft" | "bracket_left" => Some(KeyCode::BracketLeft),
        "BracketRight" | "bracket_right" => Some(KeyCode::BracketRight),
        "Minus" | "minus" => Some(KeyCode::Minus),
        "Equal" | "equal" => Some(KeyCode::Equal),
        "Grave" | "grave" => Some(KeyCode::Grave),
        // Numpad
        "Numpad0" | "numpad0" => Some(KeyCode::Numpad0),
        "Numpad1" | "numpad1" => Some(KeyCode::Numpad1),
        "Numpad2" | "numpad2" => Some(KeyCode::Numpad2),
        "Numpad3" | "numpad3" => Some(KeyCode::Numpad3),
        "Numpad4" | "numpad4" => Some(KeyCode::Numpad4),
        "Numpad5" | "numpad5" => Some(KeyCode::Numpad5),
        "Numpad6" | "numpad6" => Some(KeyCode::Numpad6),
        "Numpad7" | "numpad7" => Some(KeyCode::Numpad7),
        "Numpad8" | "numpad8" => Some(KeyCode::Numpad8),
        "Numpad9" | "numpad9" => Some(KeyCode::Numpad9),
        "NumpadAdd" | "numpad_add" => Some(KeyCode::NumpadAdd),
        "NumpadSubtract" | "numpad_subtract" => Some(KeyCode::NumpadSubtract),
        "NumpadMultiply" | "numpad_multiply" => Some(KeyCode::NumpadMultiply),
        "NumpadDivide" | "numpad_divide" => Some(KeyCode::NumpadDivide),
        "NumpadDecimal" | "numpad_decimal" => Some(KeyCode::NumpadDecimal),
        // Misc
        "CapsLock" | "caps_lock" => Some(KeyCode::CapsLock),
        "NumLock" | "num_lock" => Some(KeyCode::NumLock),
        "ScrollLock" | "scroll_lock" => Some(KeyCode::ScrollLock),
        "PrintScreen" | "print_screen" => Some(KeyCode::PrintScreen),
        "Pause" | "pause" => Some(KeyCode::Pause),
        _ => None,
    }
}

/// Parse a [`MouseButton`] from a string.
pub fn parse_mouse_button(s: &str) -> Option<MouseButton> {
    match s.trim().to_ascii_lowercase().as_str() {
        "left" | "mouseleft" | "button0" | "0" => Some(MouseButton::Left),
        "right" | "mouseright" | "button1" | "1" => Some(MouseButton::Right),
        "middle" | "mousemiddle" | "button2" | "2" => Some(MouseButton::Middle),
        "back" | "button3" | "3" => Some(MouseButton::Back),
        "forward" | "button4" | "4" => Some(MouseButton::Forward),
        other => other
            .strip_prefix("other")
            .and_then(|value| value.parse::<u16>().ok())
            .map(MouseButton::Other),
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Data types
// ─────────────────────────────────────────────────────────────────────────────

/// One frame of input in a replay sequence.
///
/// `frame` is the absolute frame index at which this record is applied.
/// Multiple `InputFrame` entries may share the same `frame` number; all are
/// applied in order.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InputFrame {
    /// Absolute frame index at which this record is applied.
    #[serde(default)]
    pub frame: u32,
    /// Key codes (as strings) to press on this frame.
    #[serde(default)]
    pub keys_down: Vec<String>,
    /// Key codes (as strings) to release on this frame.
    #[serde(default)]
    pub keys_up: Vec<String>,
    /// Mouse buttons (as strings) to press on this frame.
    #[serde(default)]
    pub mouse_down: Vec<String>,
    /// Mouse buttons (as strings) to release on this frame.
    #[serde(default)]
    pub mouse_up: Vec<String>,
    /// Mouse X delta to inject on this frame.
    #[serde(default)]
    pub mouse_dx: f32,
    /// Mouse Y delta to inject on this frame.
    #[serde(default)]
    pub mouse_dy: f32,
}

/// A recorded or hand-authored input sequence.
///
/// Stored as RON on disk.  Build with [`InputReplay::hold_key`] or construct
/// [`InputFrame`] values manually.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InputReplay {
    /// Ordered list of frames.  Need not be sorted — [`apply_input_replay_system`]
    /// matches by `frame` index, not position.
    pub frames: Vec<InputFrame>,
}

impl InputReplay {
    /// Load a replay from a RON file.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let content = std::fs::read_to_string(path.as_ref()).map_err(|e| {
            format!(
                "Failed to read replay file '{}': {e}",
                path.as_ref().display()
            )
        })?;
        ron::from_str::<Self>(&content).map_err(|e| format!("Failed to parse replay RON: {e}"))
    }

    /// Save this replay to a RON file (pretty-printed).
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let content = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| format!("Failed to serialise replay: {e}"))?;
        std::fs::write(path.as_ref(), content).map_err(|e| {
            format!(
                "Failed to write replay file '{}': {e}",
                path.as_ref().display()
            )
        })
    }

    /// Builder: hold a single key for `hold_frames` frames with no mouse input.
    ///
    /// Produces exactly two [`InputFrame`] entries:
    /// - frame 0 — key down
    /// - frame `hold_frames` — key up
    pub fn hold_key(code: &str, hold_frames: u32) -> Self {
        let frames_vec = vec![
            InputFrame {
                frame: 0,
                keys_down: vec![code.to_string()],
                ..Default::default()
            },
            InputFrame {
                frame: hold_frames,
                keys_up: vec![code.to_string()],
                ..Default::default()
            },
        ];
        Self { frames: frames_vec }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// ECS resource
// ─────────────────────────────────────────────────────────────────────────────

/// ECS resource that, when inserted into the world, drives [`InputState`] from
/// a queued replay instead of (or in addition to) real hardware events.
///
/// Insert this resource before the input-processing stage, then call
/// [`apply_input_replay_system`] each frame to advance it.
#[derive(Debug, Clone, Default)]
pub struct InputReplayQueue {
    /// The replay to play back.
    pub replay: InputReplay,
    /// The frame counter that advances each tick.
    pub current_frame: u32,
}

// ─────────────────────────────────────────────────────────────────────────────
// System function
// ─────────────────────────────────────────────────────────────────────────────

/// Apply any [`InputFrame`] entries whose `frame` index matches
/// `queue.current_frame`, then increment `current_frame`.
///
/// Call this once per game tick, after `InputState::begin_frame` and before
/// game-logic systems query `InputState`.
///
/// Wiring into the engine's update loop is left to consumers; this crate just
/// exports the primitive.
pub fn apply_input_replay_system(queue: &mut InputReplayQueue, state: &mut InputState) {
    let cf = queue.current_frame;
    for input_frame in queue.replay.frames.iter().filter(|f| f.frame == cf) {
        for key_name in &input_frame.keys_down {
            if let Some(key) = parse_key_code(key_name) {
                state.process_event(&RawInputEvent::KeyPressed(key));
            }
        }
        for key_name in &input_frame.keys_up {
            if let Some(key) = parse_key_code(key_name) {
                state.process_event(&RawInputEvent::KeyReleased(key));
            }
        }
        for button_name in &input_frame.mouse_down {
            if let Some(button) = parse_mouse_button(button_name) {
                state.process_event(&RawInputEvent::MousePressed(button));
            }
        }
        for button_name in &input_frame.mouse_up {
            if let Some(button) = parse_mouse_button(button_name) {
                state.process_event(&RawInputEvent::MouseReleased(button));
            }
        }
        if input_frame.mouse_dx != 0.0 || input_frame.mouse_dy != 0.0 {
            state.process_event(&RawInputEvent::MouseDelta {
                dx: input_frame.mouse_dx as f64,
                dy: input_frame.mouse_dy as f64,
            });
        }
    }
    queue.current_frame += 1;
}

// ─────────────────────────────────────────────────────────────────────────────
// Tests
// ─────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hold_key_produces_two_frames() {
        let replay = InputReplay::hold_key("KeyW", 60);
        assert_eq!(replay.frames.len(), 2);
        assert_eq!(replay.frames[0].frame, 0);
        assert_eq!(replay.frames[0].keys_down, vec!["KeyW".to_string()]);
        assert!(replay.frames[0].keys_up.is_empty());
        assert_eq!(replay.frames[1].frame, 60);
        assert_eq!(replay.frames[1].keys_up, vec!["KeyW".to_string()]);
        assert!(replay.frames[1].keys_down.is_empty());
    }

    #[test]
    fn apply_system_dispatches_events_on_correct_tick() {
        let replay = InputReplay::hold_key("W", 3);
        let mut queue = InputReplayQueue {
            replay,
            current_frame: 0,
        };
        let mut state = InputState::new();

        // Frame 0 → key pressed
        apply_input_replay_system(&mut queue, &mut state);
        assert!(
            state.key_just_pressed(KeyCode::W),
            "W should be just-pressed on frame 0"
        );
        assert_eq!(queue.current_frame, 1);

        // Frame 1 → still held, no new events
        state.begin_frame();
        apply_input_replay_system(&mut queue, &mut state);
        assert!(
            state.key_pressed(KeyCode::W),
            "W should remain pressed on frame 1"
        );
        assert!(!state.key_just_pressed(KeyCode::W));
        assert_eq!(queue.current_frame, 2);

        // Frame 2 → still held
        state.begin_frame();
        apply_input_replay_system(&mut queue, &mut state);
        assert!(
            state.key_pressed(KeyCode::W),
            "W should remain pressed on frame 2"
        );
        assert_eq!(queue.current_frame, 3);

        // Frame 3 → key released
        state.begin_frame();
        apply_input_replay_system(&mut queue, &mut state);
        assert!(
            state.key_just_released(KeyCode::W),
            "W should be just-released on frame 3"
        );
        assert_eq!(queue.current_frame, 4);
    }

    #[test]
    fn apply_system_advances_current_frame() {
        let replay = InputReplay::default();
        let mut queue = InputReplayQueue {
            replay,
            current_frame: 0,
        };
        let mut state = InputState::new();
        apply_input_replay_system(&mut queue, &mut state);
        assert_eq!(queue.current_frame, 1);
        apply_input_replay_system(&mut queue, &mut state);
        assert_eq!(queue.current_frame, 2);
    }

    #[test]
    fn parse_mouse_button_accepts_common_names() {
        assert_eq!(parse_mouse_button("Left"), Some(MouseButton::Left));
        assert_eq!(parse_mouse_button("button1"), Some(MouseButton::Right));
        assert_eq!(parse_mouse_button("Other8"), Some(MouseButton::Other(8)));
    }

    #[test]
    fn apply_system_dispatches_mouse_buttons() {
        let replay = InputReplay {
            frames: vec![
                InputFrame {
                    frame: 0,
                    mouse_down: vec!["Left".to_string()],
                    ..Default::default()
                },
                InputFrame {
                    frame: 1,
                    mouse_up: vec!["Left".to_string()],
                    ..Default::default()
                },
            ],
        };
        let mut queue = InputReplayQueue {
            replay,
            current_frame: 0,
        };
        let mut state = InputState::new();
        apply_input_replay_system(&mut queue, &mut state);
        assert!(state.mouse_just_pressed(MouseButton::Left));
        state.begin_frame();
        apply_input_replay_system(&mut queue, &mut state);
        assert!(state.mouse_just_released(MouseButton::Left));
    }

    #[test]
    fn ron_round_trip() {
        let original = InputReplay {
            frames: vec![
                InputFrame {
                    frame: 0,
                    keys_down: vec!["W".to_string()],
                    keys_up: vec![],
                    mouse_dx: 0.0,
                    mouse_dy: 0.0,
                    ..Default::default()
                },
                InputFrame {
                    frame: 30,
                    keys_down: vec![],
                    keys_up: vec!["W".to_string()],
                    mouse_dx: 1.5,
                    mouse_dy: -0.5,
                    ..Default::default()
                },
            ],
        };

        let dir = std::env::temp_dir();
        let path = dir.join("forge_input_replay_test.ron");
        original.save(&path).expect("save should succeed");
        let loaded = InputReplay::load(&path).expect("load should succeed");

        assert_eq!(loaded.frames.len(), original.frames.len());
        assert_eq!(loaded.frames[0].frame, 0);
        assert_eq!(loaded.frames[0].keys_down, vec!["W".to_string()]);
        assert_eq!(loaded.frames[1].frame, 30);
        assert_eq!(loaded.frames[1].keys_up, vec!["W".to_string()]);
        assert!((loaded.frames[1].mouse_dx - 1.5).abs() < f32::EPSILON);
        assert!((loaded.frames[1].mouse_dy - (-0.5)).abs() < f32::EPSILON);

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn parse_key_code_accepts_keyw_prefix() {
        assert_eq!(parse_key_code("KeyW"), Some(KeyCode::W));
        assert_eq!(parse_key_code("KeyA"), Some(KeyCode::A));
        assert_eq!(parse_key_code("KeyS"), Some(KeyCode::S));
        assert_eq!(parse_key_code("KeyD"), Some(KeyCode::D));
    }

    #[test]
    fn parse_key_code_accepts_bare_variant() {
        assert_eq!(parse_key_code("W"), Some(KeyCode::W));
        assert_eq!(parse_key_code("Space"), Some(KeyCode::Space));
        assert_eq!(parse_key_code("Escape"), Some(KeyCode::Escape));
    }

    #[test]
    fn parse_key_code_returns_none_for_unknown() {
        assert_eq!(parse_key_code("NotAKey"), None);
    }

    #[test]
    fn parse_bare_modifiers() {
        assert_eq!(parse_key_code("Shift"), Some(KeyCode::ShiftLeft));
        assert_eq!(parse_key_code("Ctrl"), Some(KeyCode::ControlLeft));
        assert_eq!(parse_key_code("Alt"), Some(KeyCode::AltLeft));
        assert_eq!(parse_key_code("Super"), Some(KeyCode::SuperLeft));
        assert_eq!(parse_key_code("Meta"), Some(KeyCode::SuperLeft));
        assert_eq!(parse_key_code("Cmd"), Some(KeyCode::SuperLeft));
    }

    #[test]
    fn parse_numpad_enter() {
        assert_eq!(parse_key_code("NumpadEnter"), Some(KeyCode::NumpadEnter));
        // Regular Enter still works
        assert_eq!(parse_key_code("Enter"), Some(KeyCode::Enter));
        assert_eq!(parse_key_code("Return"), Some(KeyCode::Enter));
    }

    #[test]
    fn mouse_delta_injected() {
        let replay = InputReplay {
            frames: vec![InputFrame {
                frame: 0,
                keys_down: vec![],
                keys_up: vec![],
                mouse_dx: 10.0,
                mouse_dy: -5.0,
                ..Default::default()
            }],
        };
        let mut queue = InputReplayQueue {
            replay,
            current_frame: 0,
        };
        let mut state = InputState::new();
        apply_input_replay_system(&mut queue, &mut state);
        let (dx, dy) = state.mouse_delta();
        assert!((dx - 10.0).abs() < 1e-4);
        assert!((dy - (-5.0)).abs() < 1e-4);
    }
}
