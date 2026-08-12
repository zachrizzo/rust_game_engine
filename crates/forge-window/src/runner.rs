//! WinitRunner — drives the application via winit's event loop.

use std::sync::Arc;

use forge_input::state::RawInputEvent;
use forge_input::{InputState, KeyCode as ForgeKeyCode, MouseButton as ForgeMouseButton};
use forge_ui::HudState;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, ElementState, MouseButton as WinitMouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode as WinitKeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowAttributes};

use crate::descriptor::WindowDescriptor;
use crate::events::{WindowCloseRequested, WindowFocused, WindowResized};
use crate::state::WindowState;

/// How often (in frames) to emit the HUD-state log line when the HUD mount is
/// enabled. At 60fps this fires once per second — frequent enough to observe
/// state changes in tests, infrequent enough to avoid flooding stderr.
const HUD_LOG_INTERVAL: u32 = 60;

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
/// // Or, with HUD log-line mounting enabled:
/// // app.run_with(WinitRunner.with_hud());
/// ```
///
/// # HUD support
///
/// Calling [`WinitRunner::with_hud`] returns a [`WinitRunnerWithHud`] that
/// emits a `tracing::info!` line every [`HUD_LOG_INTERVAL`] frames summarising
/// the contents of the [`HudState`] resource. This is an interim "headless"
/// mount until egui-wgpu can be wired into the renderer's present flow: a real
/// on-screen HUD requires coordinating with `forge-renderer` (surface
/// acquisition + command buffer encode happen there, not here). For a
/// fully-painted egui HUD today, see the `forge-editor-bin` crate's
/// `egui_winit::State` + `egui_wgpu::Renderer` setup.
pub struct WinitRunner;

impl WinitRunner {
    /// Returns a builder variant of the runner that emits a per-frame log line
    /// summarising the current [`HudState`] (interim stand-in until egui-wgpu
    /// HUD painting is wired through `forge-renderer`).
    ///
    /// ```ignore
    /// app.run_with(WinitRunner.with_hud());
    /// ```
    #[must_use]
    pub fn with_hud(self) -> WinitRunnerWithHud {
        WinitRunnerWithHud { hud: true }
    }
}

impl forge_app::Runner for WinitRunner {
    fn run(&mut self, app: forge_app::App) -> ! {
        let event_loop = EventLoop::new().expect("Failed to create winit event loop");
        let mut handler = WinitAppHandler {
            app,
            window: None,
            hud: false,
            frame_counter: 0,
            last_cursor_position: None,
            last_cursor_visible: None,
            use_cursor_delta_fallback: true,
            raw_mouse_motion_seen: false,
        };
        event_loop.run_app(&mut handler).expect("Event loop failed");
        std::process::exit(0);
    }
}

/// HUD-enabled variant of [`WinitRunner`].
///
/// Constructed via [`WinitRunner::with_hud`]. Behaves identically to
/// [`WinitRunner`] except that it logs a one-line summary of the current
/// [`HudState`] roughly once per second. See the [`WinitRunner`] docs for the
/// rationale behind the log-line stub vs. a full egui-wgpu integration.
#[derive(Debug, Default)]
pub struct WinitRunnerWithHud {
    /// Whether the per-frame HUD log line is enabled. Defaults to `true` when
    /// constructed via [`WinitRunner::with_hud`].
    pub hud: bool,
}

impl forge_app::Runner for WinitRunnerWithHud {
    fn run(&mut self, app: forge_app::App) -> ! {
        let event_loop = EventLoop::new().expect("Failed to create winit event loop");
        let mut handler = WinitAppHandler {
            app,
            window: None,
            hud: self.hud,
            frame_counter: 0,
            last_cursor_position: None,
            last_cursor_visible: None,
            use_cursor_delta_fallback: true,
            raw_mouse_motion_seen: false,
        };
        event_loop.run_app(&mut handler).expect("Event loop failed");
        std::process::exit(0);
    }
}

struct WinitAppHandler {
    app: forge_app::App,
    window: Option<Arc<Window>>,
    /// When true, [`log_hud_state`] is called once per [`HUD_LOG_INTERVAL`]
    /// frames during the redraw step.
    hud: bool,
    /// Frame counter used to gate the HUD log line.
    frame_counter: u32,
    /// Last absolute cursor position. Used as a fallback for platforms/window
    /// states where raw device mouse motion is unavailable.
    last_cursor_position: Option<(f64, f64)>,
    /// Last cursor mode applied to the OS window, so games can switch between
    /// menu cursor and captured FPS look without hammering winit every frame.
    last_cursor_visible: Option<bool>,
    /// Disabled once raw device motion is observed, so we do not keep applying
    /// both raw and cursor-derived deltas for the same mouse movement.
    use_cursor_delta_fallback: bool,
    /// True once any raw `DeviceEvent::MouseMotion` has arrived. On such
    /// platforms the fallback must never be re-armed, or the same physical
    /// motion would be applied twice (CursorMoved delta + raw delta).
    raw_mouse_motion_seen: bool,
}

/// Render the current `HudState` to a one-line tracing message.
///
/// This is the temporary stand-in for the full egui-wgpu HUD pipeline.
/// Real on-screen HUD painting requires hooking between command-buffer encode
/// and surface present, which lives in `forge-renderer`.
fn log_hud_state(state: &HudState) {
    use forge_ui::HudElement;

    let element_count = state.elements.len();
    let crosshair = state.crosshair.enabled;

    // Build a compact, one-line summary. Keep each element entry short so a
    // dozen HUD elements still fit on a normal terminal line.
    let mut parts: Vec<String> = Vec::with_capacity(element_count);
    for el in &state.elements {
        match el {
            HudElement::Text(t) => {
                let mut text = t.text.clone();
                if text.len() > 24 {
                    text.truncate(24);
                    text.push('…');
                }
                parts.push(format!("text[{}]={:?}", t.id, text));
            }
            HudElement::Bar(b) => {
                parts.push(format!("bar[{}]={}/{}", b.id, b.value, b.max));
            }
            HudElement::Image(i) => {
                parts.push(format!("img[{}]={}", i.id, i.asset));
            }
        }
    }

    tracing::info!(
        target: "forge_window::hud",
        elements = element_count,
        crosshair = crosshair,
        "HUD state ({}): [{}]",
        element_count,
        parts.join(", ")
    );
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

        apply_cursor_mode(&window, desc.cursor_visible);
        self.last_cursor_visible = Some(desc.cursor_visible);

        let state = WindowState::new(Arc::clone(&window));
        self.app.world_mut().insert_resource(state);
        // Publish the HiDPI scale so the renderer's HUD overlay can paint
        // logical-pixel coordinates correctly on retina displays.
        self.app
            .world_mut()
            .insert_resource(forge_ui::UiScale(window.scale_factor() as f32));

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
                // The cursor moves freely while we are unfocused; a delta
                // computed against the pre-blur position would snap the camera.
                self.last_cursor_position = None;
                // Releasing all held buttons on focus-lost prevents the classic
                // "hold W, alt-tab, release, return → W is still pressed" bug.
                // OS key-up events only reach us while we have focus.
                if !focused {
                    if let Some(input) = self.app.world_mut().resource_mut::<InputState>() {
                        input.release_all();
                    }
                } else {
                    let desc = self
                        .app
                        .world()
                        .resource::<WindowDescriptor>()
                        .cloned()
                        .unwrap_or_default();
                    if let Some(window) = &self.window {
                        apply_cursor_mode(window, desc.cursor_visible);
                        self.last_cursor_visible = Some(desc.cursor_visible);
                    }
                }
                self.app.world_mut().send_event(WindowFocused { focused });
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(state) = self.app.world_mut().resource_mut::<WindowState>() {
                    state.update_scale_factor(scale_factor);
                }
                self.app
                    .world_mut()
                    .insert_resource(forge_ui::UiScale(scale_factor as f32));
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let Some(input) = self.app.world_mut().resource_mut::<InputState>() {
                    if let Some(key) = map_physical_key(event.physical_key) {
                        let raw = match event.state {
                            ElementState::Pressed => RawInputEvent::KeyPressed(key),
                            ElementState::Released => RawInputEvent::KeyReleased(key),
                        };
                        input.process_event(&raw);
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                if let Some(input) = self.app.world_mut().resource_mut::<InputState>() {
                    if let Some(button) = map_mouse_button(button) {
                        let raw = match state {
                            ElementState::Pressed => RawInputEvent::MousePressed(button),
                            ElementState::Released => RawInputEvent::MouseReleased(button),
                        };
                        input.process_event(&raw);
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(input) = self.app.world_mut().resource_mut::<InputState>() {
                    input.process_event(&RawInputEvent::MouseMoved {
                        x: position.x,
                        y: position.y,
                    });
                    if self.use_cursor_delta_fallback
                        && let Some((last_x, last_y)) = self.last_cursor_position
                    {
                        let dx = position.x - last_x;
                        let dy = position.y - last_y;
                        if dx != 0.0 || dy != 0.0 {
                            input.process_event(&RawInputEvent::MouseDelta { dx, dy });
                        }
                    }
                }
                self.last_cursor_position = Some((position.x, position.y));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(input) = self.app.world_mut().resource_mut::<InputState>() {
                    let (dx, dy) = match delta {
                        MouseScrollDelta::LineDelta(x, y) => (x as f64, y as f64),
                        MouseScrollDelta::PixelDelta(pos) => (pos.x, pos.y),
                    };
                    input.process_event(&RawInputEvent::MouseScroll { dx, dy });
                }
            }
            WindowEvent::RedrawRequested => {
                self.app.update();
                if let Some(window) = &self.window {
                    let cursor_visible = self
                        .app
                        .world()
                        .resource::<WindowDescriptor>()
                        .map(|desc| desc.cursor_visible)
                        .unwrap_or(true);
                    if self.last_cursor_visible != Some(cursor_visible) {
                        apply_cursor_mode(window, cursor_visible);
                        self.last_cursor_visible = Some(cursor_visible);
                        // Re-arm the fallback only on platforms that have never
                        // delivered raw motion; elsewhere it would double-apply
                        // every move until the next raw event. Grabbing or
                        // releasing the cursor can also warp it, so the stored
                        // position is stale either way.
                        self.use_cursor_delta_fallback = !self.raw_mouse_motion_seen;
                        self.last_cursor_position = None;
                    }
                }

                // ── HUD log-line mount ──────────────────────────────────
                // Interim stand-in for a real egui-wgpu HUD: emit a compact
                // tracing line every HUD_LOG_INTERVAL frames summarising the
                // HudState resource. Painting actual pixels requires
                // coordination with forge-renderer's present flow and is left
                // for a follow-up. See `WinitRunner::with_hud` docs.
                if self.hud {
                    self.frame_counter = self.frame_counter.wrapping_add(1);
                    if self.frame_counter.is_multiple_of(HUD_LOG_INTERVAL)
                        && let Some(state) = self.app.world().resource::<HudState>()
                    {
                        log_hud_state(state);
                    }
                }

                if let Some(input) = self.app.world_mut().resource_mut::<InputState>() {
                    input.begin_frame();
                }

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

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event
            && let Some(input) = self.app.world_mut().resource_mut::<InputState>()
        {
            self.raw_mouse_motion_seen = true;
            self.use_cursor_delta_fallback = false;
            input.process_event(&RawInputEvent::MouseDelta {
                dx: delta.0,
                dy: delta.1,
            });
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Request a redraw to drive continuous rendering.
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

fn apply_cursor_mode(window: &Window, cursor_visible: bool) {
    window.set_cursor_visible(cursor_visible);
    if cursor_visible {
        if let Err(error) = window.set_cursor_grab(CursorGrabMode::None) {
            tracing::debug!(?error, "failed to release cursor grab");
        }
        return;
    }

    if window.set_cursor_grab(CursorGrabMode::Locked).is_err()
        && let Err(error) = window.set_cursor_grab(CursorGrabMode::Confined)
    {
        tracing::warn!(
            ?error,
            "failed to grab cursor for hidden-cursor game window"
        );
    }
}

fn map_physical_key(physical_key: PhysicalKey) -> Option<ForgeKeyCode> {
    match physical_key {
        PhysicalKey::Code(code) => map_key_code(code),
        PhysicalKey::Unidentified(_) => None,
    }
}

fn map_key_code(code: WinitKeyCode) -> Option<ForgeKeyCode> {
    Some(match code {
        WinitKeyCode::KeyA => ForgeKeyCode::A,
        WinitKeyCode::KeyB => ForgeKeyCode::B,
        WinitKeyCode::KeyC => ForgeKeyCode::C,
        WinitKeyCode::KeyD => ForgeKeyCode::D,
        WinitKeyCode::KeyE => ForgeKeyCode::E,
        WinitKeyCode::KeyF => ForgeKeyCode::F,
        WinitKeyCode::KeyG => ForgeKeyCode::G,
        WinitKeyCode::KeyH => ForgeKeyCode::H,
        WinitKeyCode::KeyI => ForgeKeyCode::I,
        WinitKeyCode::KeyJ => ForgeKeyCode::J,
        WinitKeyCode::KeyK => ForgeKeyCode::K,
        WinitKeyCode::KeyL => ForgeKeyCode::L,
        WinitKeyCode::KeyM => ForgeKeyCode::M,
        WinitKeyCode::KeyN => ForgeKeyCode::N,
        WinitKeyCode::KeyO => ForgeKeyCode::O,
        WinitKeyCode::KeyP => ForgeKeyCode::P,
        WinitKeyCode::KeyQ => ForgeKeyCode::Q,
        WinitKeyCode::KeyR => ForgeKeyCode::R,
        WinitKeyCode::KeyS => ForgeKeyCode::S,
        WinitKeyCode::KeyT => ForgeKeyCode::T,
        WinitKeyCode::KeyU => ForgeKeyCode::U,
        WinitKeyCode::KeyV => ForgeKeyCode::V,
        WinitKeyCode::KeyW => ForgeKeyCode::W,
        WinitKeyCode::KeyX => ForgeKeyCode::X,
        WinitKeyCode::KeyY => ForgeKeyCode::Y,
        WinitKeyCode::KeyZ => ForgeKeyCode::Z,
        WinitKeyCode::Digit0 => ForgeKeyCode::Key0,
        WinitKeyCode::Digit1 => ForgeKeyCode::Key1,
        WinitKeyCode::Digit2 => ForgeKeyCode::Key2,
        WinitKeyCode::Digit3 => ForgeKeyCode::Key3,
        WinitKeyCode::Digit4 => ForgeKeyCode::Key4,
        WinitKeyCode::Digit5 => ForgeKeyCode::Key5,
        WinitKeyCode::Digit6 => ForgeKeyCode::Key6,
        WinitKeyCode::Digit7 => ForgeKeyCode::Key7,
        WinitKeyCode::Digit8 => ForgeKeyCode::Key8,
        WinitKeyCode::Digit9 => ForgeKeyCode::Key9,
        WinitKeyCode::F1 => ForgeKeyCode::F1,
        WinitKeyCode::F2 => ForgeKeyCode::F2,
        WinitKeyCode::F3 => ForgeKeyCode::F3,
        WinitKeyCode::F4 => ForgeKeyCode::F4,
        WinitKeyCode::F5 => ForgeKeyCode::F5,
        WinitKeyCode::F6 => ForgeKeyCode::F6,
        WinitKeyCode::F7 => ForgeKeyCode::F7,
        WinitKeyCode::F8 => ForgeKeyCode::F8,
        WinitKeyCode::F9 => ForgeKeyCode::F9,
        WinitKeyCode::F10 => ForgeKeyCode::F10,
        WinitKeyCode::F11 => ForgeKeyCode::F11,
        WinitKeyCode::F12 => ForgeKeyCode::F12,
        WinitKeyCode::ShiftLeft => ForgeKeyCode::ShiftLeft,
        WinitKeyCode::ShiftRight => ForgeKeyCode::ShiftRight,
        WinitKeyCode::ControlLeft => ForgeKeyCode::ControlLeft,
        WinitKeyCode::ControlRight => ForgeKeyCode::ControlRight,
        WinitKeyCode::AltLeft => ForgeKeyCode::AltLeft,
        WinitKeyCode::AltRight => ForgeKeyCode::AltRight,
        WinitKeyCode::SuperLeft => ForgeKeyCode::SuperLeft,
        WinitKeyCode::SuperRight => ForgeKeyCode::SuperRight,
        WinitKeyCode::ArrowUp => ForgeKeyCode::Up,
        WinitKeyCode::ArrowDown => ForgeKeyCode::Down,
        WinitKeyCode::ArrowLeft => ForgeKeyCode::Left,
        WinitKeyCode::ArrowRight => ForgeKeyCode::Right,
        WinitKeyCode::Home => ForgeKeyCode::Home,
        WinitKeyCode::End => ForgeKeyCode::End,
        WinitKeyCode::PageUp => ForgeKeyCode::PageUp,
        WinitKeyCode::PageDown => ForgeKeyCode::PageDown,
        WinitKeyCode::Insert => ForgeKeyCode::Insert,
        WinitKeyCode::Delete => ForgeKeyCode::Delete,
        WinitKeyCode::Space => ForgeKeyCode::Space,
        WinitKeyCode::Enter => ForgeKeyCode::Enter,
        WinitKeyCode::Backspace => ForgeKeyCode::Backspace,
        WinitKeyCode::Tab => ForgeKeyCode::Tab,
        WinitKeyCode::Escape => ForgeKeyCode::Escape,
        WinitKeyCode::Comma => ForgeKeyCode::Comma,
        WinitKeyCode::Period => ForgeKeyCode::Period,
        WinitKeyCode::Slash => ForgeKeyCode::Slash,
        WinitKeyCode::Backslash => ForgeKeyCode::Backslash,
        WinitKeyCode::Semicolon => ForgeKeyCode::Semicolon,
        WinitKeyCode::Quote => ForgeKeyCode::Apostrophe,
        WinitKeyCode::BracketLeft => ForgeKeyCode::BracketLeft,
        WinitKeyCode::BracketRight => ForgeKeyCode::BracketRight,
        WinitKeyCode::Minus => ForgeKeyCode::Minus,
        WinitKeyCode::Equal => ForgeKeyCode::Equal,
        WinitKeyCode::Backquote => ForgeKeyCode::Grave,
        WinitKeyCode::Numpad0 => ForgeKeyCode::Numpad0,
        WinitKeyCode::Numpad1 => ForgeKeyCode::Numpad1,
        WinitKeyCode::Numpad2 => ForgeKeyCode::Numpad2,
        WinitKeyCode::Numpad3 => ForgeKeyCode::Numpad3,
        WinitKeyCode::Numpad4 => ForgeKeyCode::Numpad4,
        WinitKeyCode::Numpad5 => ForgeKeyCode::Numpad5,
        WinitKeyCode::Numpad6 => ForgeKeyCode::Numpad6,
        WinitKeyCode::Numpad7 => ForgeKeyCode::Numpad7,
        WinitKeyCode::Numpad8 => ForgeKeyCode::Numpad8,
        WinitKeyCode::Numpad9 => ForgeKeyCode::Numpad9,
        WinitKeyCode::NumpadAdd => ForgeKeyCode::NumpadAdd,
        WinitKeyCode::NumpadSubtract => ForgeKeyCode::NumpadSubtract,
        WinitKeyCode::NumpadMultiply => ForgeKeyCode::NumpadMultiply,
        WinitKeyCode::NumpadDivide => ForgeKeyCode::NumpadDivide,
        WinitKeyCode::NumpadEnter => ForgeKeyCode::NumpadEnter,
        WinitKeyCode::NumpadDecimal => ForgeKeyCode::NumpadDecimal,
        WinitKeyCode::CapsLock => ForgeKeyCode::CapsLock,
        WinitKeyCode::NumLock => ForgeKeyCode::NumLock,
        WinitKeyCode::ScrollLock => ForgeKeyCode::ScrollLock,
        WinitKeyCode::PrintScreen => ForgeKeyCode::PrintScreen,
        WinitKeyCode::Pause => ForgeKeyCode::Pause,
        WinitKeyCode::IntlBackslash => ForgeKeyCode::Backslash,
        _ => return None,
    })
}

fn map_mouse_button(button: WinitMouseButton) -> Option<ForgeMouseButton> {
    Some(match button {
        WinitMouseButton::Left => ForgeMouseButton::Left,
        WinitMouseButton::Right => ForgeMouseButton::Right,
        WinitMouseButton::Middle => ForgeMouseButton::Middle,
        WinitMouseButton::Back => ForgeMouseButton::Back,
        WinitMouseButton::Forward => ForgeMouseButton::Forward,
        WinitMouseButton::Other(id) => ForgeMouseButton::Other(id),
    })
}

/// Converts a winit `ElementState` to a bool (pressed = true).
#[inline]
pub fn element_state_pressed(state: ElementState) -> bool {
    state == ElementState::Pressed
}
