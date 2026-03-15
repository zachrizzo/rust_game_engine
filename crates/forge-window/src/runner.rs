//! WinitRunner — drives the application via winit's event loop.

use std::sync::Arc;

use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowAttributes};

use crate::descriptor::WindowDescriptor;
use crate::events::{WindowCloseRequested, WindowFocused, WindowResized};
use crate::state::WindowState;

/// A runner that drives an [`forge_app::App`] through winit's event loop.
///
/// # Usage
///
/// ```ignore
/// use forge_app::App;
/// use forge_window::{WinitRunner, WindowDescriptor};
///
/// let mut app = App::new();
/// app.insert_resource(WindowDescriptor::new().with_title("My Game"));
/// app.run_with(WinitRunner);
/// ```
pub struct WinitRunner;

impl forge_app::Runner for WinitRunner {
    fn run(&mut self, app: forge_app::App) -> ! {
        let event_loop = EventLoop::new().expect("Failed to create winit event loop");
        let mut handler = WinitAppHandler { app, window: None };
        event_loop.run_app(&mut handler).expect("Event loop failed");
        std::process::exit(0);
    }
}

struct WinitAppHandler {
    app: forge_app::App,
    window: Option<Arc<Window>>,
}

impl ApplicationHandler for WinitAppHandler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        // Read window descriptor from the world, or use defaults.
        let desc = self
            .app
            .world()
            .resource::<WindowDescriptor>()
            .cloned()
            .unwrap_or_default();

        let attrs = WindowAttributes::default()
            .with_title(&desc.title)
            .with_inner_size(winit::dpi::LogicalSize::new(desc.width, desc.height))
            .with_resizable(desc.resizable)
            .with_decorations(desc.decorations);

        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create window"),
        );

        window.set_cursor_visible(desc.cursor_visible);

        let state = WindowState::new(Arc::clone(&window));
        self.app.world_mut().insert_resource(state);

        // Register window events.
        self.app.world_mut().add_event::<WindowResized>();
        self.app.world_mut().add_event::<WindowCloseRequested>();
        self.app.world_mut().add_event::<WindowFocused>();

        // Create GPU context from the window and insert as a world resource.
        let gpu = forge_render_backend::GpuContext::from_window(Arc::clone(&window));
        self.app.world_mut().insert_resource(gpu);

        self.window = Some(window);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                self.app.world_mut().send_event(WindowCloseRequested);
                self.app.request_exit();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(state) = self.app.world_mut().resource_mut::<WindowState>() {
                    state.update_size(size.width, size.height);
                }
                if let Some(gpu) = self
                    .app
                    .world_mut()
                    .resource_mut::<forge_render_backend::GpuContext>()
                {
                    gpu.resize(size.width, size.height);
                }
                self.app.world_mut().send_event(WindowResized {
                    width: size.width,
                    height: size.height,
                });
            }
            WindowEvent::Focused(focused) => {
                self.app.world_mut().send_event(WindowFocused { focused });
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(state) = self.app.world_mut().resource_mut::<WindowState>() {
                    state.update_scale_factor(scale_factor);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // Convert winit key events to forge input events if InputState is available.
                let _ = (event.physical_key, event.state);
                // Input integration is handled by the input plugin — we just note the pattern here.
                // The window crate exposes raw winit events; the input plugin translates them.
                let _ = event;
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let _ = (state, button);
            }
            WindowEvent::CursorMoved { position, .. } => {
                let _ = position;
            }
            WindowEvent::RedrawRequested => {
                self.app.update();

                if self.app.should_exit() {
                    event_loop.exit();
                }

                // Request another frame.
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Request a redraw to drive continuous rendering.
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

/// Converts a winit `ElementState` to a bool (pressed = true).
#[inline]
pub fn element_state_pressed(state: ElementState) -> bool {
    state == ElementState::Pressed
}
