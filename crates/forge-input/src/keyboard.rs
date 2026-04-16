//! Keyboard key codes.

use serde::{Deserialize, Serialize};

/// Physical keyboard key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum KeyCode {
    // Letters
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,

    // Numbers (top row)
    Key0,
    Key1,
    Key2,
    Key3,
    Key4,
    Key5,
    Key6,
    Key7,
    Key8,
    Key9,

    // Function keys
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,

    // Modifiers
    ShiftLeft,
    ShiftRight,
    ControlLeft,
    ControlRight,
    AltLeft,
    AltRight,
    SuperLeft,
    SuperRight,

    // Navigation
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,

    // Whitespace / editing
    Space,
    Enter,
    Backspace,
    Tab,
    Escape,

    // Punctuation
    Comma,
    Period,
    Slash,
    Backslash,
    Semicolon,
    Apostrophe,
    BracketLeft,
    BracketRight,
    Minus,
    Equal,
    Grave,

    // Numpad
    Numpad0,
    Numpad1,
    Numpad2,
    Numpad3,
    Numpad4,
    Numpad5,
    Numpad6,
    Numpad7,
    Numpad8,
    Numpad9,
    NumpadAdd,
    NumpadSubtract,
    NumpadMultiply,
    NumpadDivide,
    NumpadEnter,
    NumpadDecimal,

    // Misc
    CapsLock,
    NumLock,
    ScrollLock,
    PrintScreen,
    Pause,
}

impl KeyCode {
    /// All `KeyCode` variants in definition order.
    ///
    /// Useful for exhaustive iteration (e.g. building the script key snapshot).
    pub const ALL: &'static [KeyCode] = &[
        // Letters
        KeyCode::A, KeyCode::B, KeyCode::C, KeyCode::D, KeyCode::E,
        KeyCode::F, KeyCode::G, KeyCode::H, KeyCode::I, KeyCode::J,
        KeyCode::K, KeyCode::L, KeyCode::M, KeyCode::N, KeyCode::O,
        KeyCode::P, KeyCode::Q, KeyCode::R, KeyCode::S, KeyCode::T,
        KeyCode::U, KeyCode::V, KeyCode::W, KeyCode::X, KeyCode::Y,
        KeyCode::Z,
        // Numbers
        KeyCode::Key0, KeyCode::Key1, KeyCode::Key2, KeyCode::Key3, KeyCode::Key4,
        KeyCode::Key5, KeyCode::Key6, KeyCode::Key7, KeyCode::Key8, KeyCode::Key9,
        // Function keys
        KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6,
        KeyCode::F7, KeyCode::F8, KeyCode::F9, KeyCode::F10, KeyCode::F11, KeyCode::F12,
        // Modifiers
        KeyCode::ShiftLeft, KeyCode::ShiftRight, KeyCode::ControlLeft, KeyCode::ControlRight,
        KeyCode::AltLeft, KeyCode::AltRight, KeyCode::SuperLeft, KeyCode::SuperRight,
        // Navigation
        KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right,
        KeyCode::Home, KeyCode::End, KeyCode::PageUp, KeyCode::PageDown,
        KeyCode::Insert, KeyCode::Delete,
        // Whitespace / editing
        KeyCode::Space, KeyCode::Enter, KeyCode::Backspace, KeyCode::Tab, KeyCode::Escape,
        // Punctuation
        KeyCode::Comma, KeyCode::Period, KeyCode::Slash, KeyCode::Backslash,
        KeyCode::Semicolon, KeyCode::Apostrophe, KeyCode::BracketLeft, KeyCode::BracketRight,
        KeyCode::Minus, KeyCode::Equal, KeyCode::Grave,
        // Numpad
        KeyCode::Numpad0, KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3,
        KeyCode::Numpad4, KeyCode::Numpad5, KeyCode::Numpad6, KeyCode::Numpad7,
        KeyCode::Numpad8, KeyCode::Numpad9,
        KeyCode::NumpadAdd, KeyCode::NumpadSubtract, KeyCode::NumpadMultiply,
        KeyCode::NumpadDivide, KeyCode::NumpadEnter, KeyCode::NumpadDecimal,
        // Misc
        KeyCode::CapsLock, KeyCode::NumLock, KeyCode::ScrollLock,
        KeyCode::PrintScreen, KeyCode::Pause,
    ];

    /// Returns the lowercase script-friendly name for this key.
    ///
    /// This is the canonical name used by `is_key_pressed()` in Rhai scripts.
    pub fn script_name(self) -> &'static str {
        match self {
            KeyCode::A => "a", KeyCode::B => "b", KeyCode::C => "c",
            KeyCode::D => "d", KeyCode::E => "e", KeyCode::F => "f",
            KeyCode::G => "g", KeyCode::H => "h", KeyCode::I => "i",
            KeyCode::J => "j", KeyCode::K => "k", KeyCode::L => "l",
            KeyCode::M => "m", KeyCode::N => "n", KeyCode::O => "o",
            KeyCode::P => "p", KeyCode::Q => "q", KeyCode::R => "r",
            KeyCode::S => "s", KeyCode::T => "t", KeyCode::U => "u",
            KeyCode::V => "v", KeyCode::W => "w", KeyCode::X => "x",
            KeyCode::Y => "y", KeyCode::Z => "z",
            KeyCode::Key0 => "0", KeyCode::Key1 => "1", KeyCode::Key2 => "2",
            KeyCode::Key3 => "3", KeyCode::Key4 => "4", KeyCode::Key5 => "5",
            KeyCode::Key6 => "6", KeyCode::Key7 => "7", KeyCode::Key8 => "8",
            KeyCode::Key9 => "9",
            KeyCode::F1 => "f1", KeyCode::F2 => "f2", KeyCode::F3 => "f3",
            KeyCode::F4 => "f4", KeyCode::F5 => "f5", KeyCode::F6 => "f6",
            KeyCode::F7 => "f7", KeyCode::F8 => "f8", KeyCode::F9 => "f9",
            KeyCode::F10 => "f10", KeyCode::F11 => "f11", KeyCode::F12 => "f12",
            KeyCode::ShiftLeft => "shift_left", KeyCode::ShiftRight => "shift_right",
            KeyCode::ControlLeft => "control_left", KeyCode::ControlRight => "control_right",
            KeyCode::AltLeft => "alt_left", KeyCode::AltRight => "alt_right",
            KeyCode::SuperLeft => "super_left", KeyCode::SuperRight => "super_right",
            KeyCode::Up => "up", KeyCode::Down => "down",
            KeyCode::Left => "left", KeyCode::Right => "right",
            KeyCode::Home => "home", KeyCode::End => "end",
            KeyCode::PageUp => "page_up", KeyCode::PageDown => "page_down",
            KeyCode::Insert => "insert", KeyCode::Delete => "delete",
            KeyCode::Space => "space", KeyCode::Enter => "enter",
            KeyCode::Backspace => "backspace", KeyCode::Tab => "tab",
            KeyCode::Escape => "escape",
            KeyCode::Comma => "comma", KeyCode::Period => "period",
            KeyCode::Slash => "slash", KeyCode::Backslash => "backslash",
            KeyCode::Semicolon => "semicolon", KeyCode::Apostrophe => "apostrophe",
            KeyCode::BracketLeft => "bracket_left", KeyCode::BracketRight => "bracket_right",
            KeyCode::Minus => "minus", KeyCode::Equal => "equal", KeyCode::Grave => "grave",
            KeyCode::Numpad0 => "numpad0", KeyCode::Numpad1 => "numpad1",
            KeyCode::Numpad2 => "numpad2", KeyCode::Numpad3 => "numpad3",
            KeyCode::Numpad4 => "numpad4", KeyCode::Numpad5 => "numpad5",
            KeyCode::Numpad6 => "numpad6", KeyCode::Numpad7 => "numpad7",
            KeyCode::Numpad8 => "numpad8", KeyCode::Numpad9 => "numpad9",
            KeyCode::NumpadAdd => "numpad_add", KeyCode::NumpadSubtract => "numpad_subtract",
            KeyCode::NumpadMultiply => "numpad_multiply",
            KeyCode::NumpadDivide => "numpad_divide",
            KeyCode::NumpadEnter => "numpad_enter", KeyCode::NumpadDecimal => "numpad_decimal",
            KeyCode::CapsLock => "caps_lock", KeyCode::NumLock => "num_lock",
            KeyCode::ScrollLock => "scroll_lock",
            KeyCode::PrintScreen => "print_screen", KeyCode::Pause => "pause",
        }
    }
}
