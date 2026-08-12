//! WindowDescriptor — configuration resource for the primary window.

use serde::{Deserialize, Serialize};

/// Presentation / vsync mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresentMode {
    /// No vsync — as fast as possible.
    Immediate,
    /// Double-buffered vsync (wait for vblank).
    Fifo,
    /// Mailbox (triple-buffered, low latency vsync).
    Mailbox,
}

impl Default for PresentMode {
    fn default() -> Self {
        Self::Fifo
    }
}

/// Window mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowMode {
    Windowed,
    Fullscreen,
    BorderlessFullscreen,
}

impl Default for WindowMode {
    fn default() -> Self {
        Self::Windowed
    }
}

/// Configuration for the primary application window.
///
/// Insert this as a resource before running the app to control window creation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowDescriptor {
    /// Window title.
    pub title: String,
    /// Initial width in logical pixels.
    pub width: u32,
    /// Initial height in logical pixels.
    pub height: u32,
    /// Whether the window is resizable.
    pub resizable: bool,
    /// Whether to enable decorations (title bar, borders).
    pub decorations: bool,
    /// Whether the cursor is visible.
    pub cursor_visible: bool,
    /// Whether the cursor is grabbed/locked (for FPS mouse look).
    pub cursor_locked: bool,
    /// Presentation mode (vsync).
    pub present_mode: PresentMode,
    /// Window mode (windowed / fullscreen).
    pub mode: WindowMode,
}

impl Default for WindowDescriptor {
    fn default() -> Self {
        Self {
            title: "Forge Engine".to_string(),
            width: 1280,
            height: 720,
            resizable: true,
            decorations: true,
            cursor_visible: true,
            cursor_locked: false,
            present_mode: PresentMode::default(),
            mode: WindowMode::default(),
        }
    }
}

impl WindowDescriptor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    pub fn with_resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    pub fn with_present_mode(mut self, mode: PresentMode) -> Self {
        self.present_mode = mode;
        self
    }

    pub fn with_mode(mut self, mode: WindowMode) -> Self {
        self.mode = mode;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_descriptor() {
        let desc = WindowDescriptor::default();
        assert_eq!(desc.title, "Forge Engine");
        assert_eq!(desc.width, 1280);
        assert_eq!(desc.height, 720);
        assert!(desc.resizable);
    }

    #[test]
    fn test_builder_pattern() {
        let desc = WindowDescriptor::new()
            .with_title("My Game")
            .with_size(1920, 1080)
            .with_resizable(false)
            .with_present_mode(PresentMode::Immediate);

        assert_eq!(desc.title, "My Game");
        assert_eq!(desc.width, 1920);
        assert_eq!(desc.height, 1080);
        assert!(!desc.resizable);
        assert_eq!(desc.present_mode, PresentMode::Immediate);
    }
}
