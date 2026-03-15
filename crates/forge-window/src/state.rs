//! WindowState — runtime state of the primary window.

use std::sync::Arc;

/// Runtime state of the application window.
///
/// Created during window initialization and stored as a resource.
pub struct WindowState {
    /// The winit window handle (Arc for sharing with the renderer).
    window: Arc<winit::window::Window>,
    /// Current inner width in physical pixels.
    physical_width: u32,
    /// Current inner height in physical pixels.
    physical_height: u32,
    /// Current scale factor (HiDPI).
    scale_factor: f64,
}

impl WindowState {
    pub fn new(window: Arc<winit::window::Window>) -> Self {
        let size = window.inner_size();
        let scale = window.scale_factor();
        Self {
            window,
            physical_width: size.width,
            physical_height: size.height,
            scale_factor: scale,
        }
    }

    /// Returns the winit window handle.
    pub fn window(&self) -> &winit::window::Window {
        &self.window
    }

    /// Returns the Arc to the window (for sharing with the renderer).
    pub fn window_arc(&self) -> Arc<winit::window::Window> {
        Arc::clone(&self.window)
    }

    /// Current physical width.
    pub fn physical_width(&self) -> u32 {
        self.physical_width
    }

    /// Current physical height.
    pub fn physical_height(&self) -> u32 {
        self.physical_height
    }

    /// Current logical width (physical / scale_factor).
    pub fn logical_width(&self) -> f64 {
        self.physical_width as f64 / self.scale_factor
    }

    /// Current logical height (physical / scale_factor).
    pub fn logical_height(&self) -> f64 {
        self.physical_height as f64 / self.scale_factor
    }

    /// HiDPI scale factor.
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    /// Updates the cached size (called when the window is resized).
    pub fn update_size(&mut self, physical_width: u32, physical_height: u32) {
        self.physical_width = physical_width;
        self.physical_height = physical_height;
    }

    /// Updates the cached scale factor.
    pub fn update_scale_factor(&mut self, scale_factor: f64) {
        self.scale_factor = scale_factor;
    }
}
