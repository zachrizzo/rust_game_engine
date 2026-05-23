//! Keyboard key codes.

use serde::{Deserialize, Serialize};

/// Defines `KeyCode`, its `ALL` slice, and its `script_name` lookup from a single
/// table so the variant list, iteration order, and script-friendly names stay in sync.
macro_rules! define_key_codes {
    ($( $variant:ident => $name:literal ),+ $(,)?) => {
        /// Physical keyboard key.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum KeyCode {
            $( $variant, )+
        }

        impl KeyCode {
            /// All `KeyCode` variants in definition order.
            ///
            /// Useful for exhaustive iteration (e.g. building the script key snapshot).
            pub const ALL: &'static [KeyCode] = &[ $( KeyCode::$variant, )+ ];

            /// Returns the lowercase script-friendly name for this key.
            ///
            /// This is the canonical name used by `is_key_pressed()` in Rhai scripts.
            pub fn script_name(self) -> &'static str {
                match self {
                    $( KeyCode::$variant => $name, )+
                }
            }
        }
    };
}

define_key_codes! {
    // Letters
    A => "a", B => "b", C => "c", D => "d", E => "e", F => "f", G => "g", H => "h",
    I => "i", J => "j", K => "k", L => "l", M => "m", N => "n", O => "o", P => "p",
    Q => "q", R => "r", S => "s", T => "t", U => "u", V => "v", W => "w", X => "x",
    Y => "y", Z => "z",

    // Numbers (top row)
    Key0 => "0", Key1 => "1", Key2 => "2", Key3 => "3", Key4 => "4",
    Key5 => "5", Key6 => "6", Key7 => "7", Key8 => "8", Key9 => "9",

    // Function keys
    F1 => "f1", F2 => "f2", F3 => "f3", F4 => "f4", F5 => "f5", F6 => "f6",
    F7 => "f7", F8 => "f8", F9 => "f9", F10 => "f10", F11 => "f11", F12 => "f12",

    // Modifiers
    ShiftLeft => "shift_left",
    ShiftRight => "shift_right",
    ControlLeft => "control_left",
    ControlRight => "control_right",
    AltLeft => "alt_left",
    AltRight => "alt_right",
    SuperLeft => "super_left",
    SuperRight => "super_right",

    // Navigation
    Up => "up",
    Down => "down",
    Left => "left",
    Right => "right",
    Home => "home",
    End => "end",
    PageUp => "page_up",
    PageDown => "page_down",
    Insert => "insert",
    Delete => "delete",

    // Whitespace / editing
    Space => "space",
    Enter => "enter",
    Backspace => "backspace",
    Tab => "tab",
    Escape => "escape",

    // Punctuation
    Comma => "comma",
    Period => "period",
    Slash => "slash",
    Backslash => "backslash",
    Semicolon => "semicolon",
    Apostrophe => "apostrophe",
    BracketLeft => "bracket_left",
    BracketRight => "bracket_right",
    Minus => "minus",
    Equal => "equal",
    Grave => "grave",

    // Numpad
    Numpad0 => "numpad0",
    Numpad1 => "numpad1",
    Numpad2 => "numpad2",
    Numpad3 => "numpad3",
    Numpad4 => "numpad4",
    Numpad5 => "numpad5",
    Numpad6 => "numpad6",
    Numpad7 => "numpad7",
    Numpad8 => "numpad8",
    Numpad9 => "numpad9",
    NumpadAdd => "numpad_add",
    NumpadSubtract => "numpad_subtract",
    NumpadMultiply => "numpad_multiply",
    NumpadDivide => "numpad_divide",
    NumpadEnter => "numpad_enter",
    NumpadDecimal => "numpad_decimal",

    // Misc
    CapsLock => "caps_lock",
    NumLock => "num_lock",
    ScrollLock => "scroll_lock",
    PrintScreen => "print_screen",
    Pause => "pause",
}
