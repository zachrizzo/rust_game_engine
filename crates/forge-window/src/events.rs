//! Window events sent to the ECS event system.

/// Emitted when the window is resized.
#[derive(Debug, Clone)]
pub struct WindowResized {
    pub width: u32,
    pub height: u32,
}

/// Emitted when the window close button is pressed.
#[derive(Debug, Clone)]
pub struct WindowCloseRequested;

/// Emitted when the window gains or loses focus.
#[derive(Debug, Clone)]
pub struct WindowFocused {
    pub focused: bool,
}
