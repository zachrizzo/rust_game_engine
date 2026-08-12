//! Forge Engine — Playable Physics Demo
//!
//! A minimal but complete game loop demonstrating:
//! - Rapier3D physics (gravity, ground collision, rigid bodies)
//! - WASD + mouse-look first-person character controller
//! - Audio system initialization (graceful when no device)
//! - egui HUD: FPS counter, crosshair, player stats, world minimap
//!
//! ## Controls
//! - WASD        — Move
//! - Mouse       — Look (cursor locked by default)
//! - Space       — Jump
//! - Left Shift  — Sprint
//! - Left Ctrl   — Crouch
//! - Escape      — Toggle cursor lock / exit
//! - F5          — Toggle first-person / third-person camera label

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_wgpu::wgpu;
use forge_audio::AudioPlugin;
use forge_core::Time;
use forge_ecs::{Entity, World};
use forge_input::{InputMap, InputState, default_player_bindings};
use forge_input::state::RawInputEvent;
use forge_math::Transform;
use forge_physics::{
    CharacterController, Collider, ColliderShape, GameModeConfig, PhysicsActive, PhysicsWorld,
    RigidBody, RigidBodyType, Velocity, character_controller_system, ground_detection_system,
    physics_update_system,
};
use glam::Vec3;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowAttributes, WindowId};

// ── Constants ─────────────────────────────────────────────────────────────────

const WINDOW_TITLE: &str = "Forge Engine — Physics Demo";
const TARGET_FPS: f32 = 60.0;
const TARGET_FRAME_TIME: Duration = Duration::from_micros((1_000_000.0 / TARGET_FPS) as u64);

// World colours for the minimap / info panel
const GROUND_COLOR: egui::Color32 = egui::Color32::from_rgb(80, 160, 80);
const HOUSE_COLOR: egui::Color32 = egui::Color32::from_rgb(160, 120, 80);
const PLAYER_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 80, 80);
const MINIMAP_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(0, 0, 0, 180);
const HUD_BG: egui::Color32 = egui::Color32::from_rgba_premultiplied(0, 0, 0, 160);

// Minimap world-to-pixel scale: 1 unit = N pixels
const MINIMAP_SCALE: f32 = 4.0;
const MINIMAP_SIZE: f32 = 200.0;

// Sky colour (wgpu clear colour)
const SKY_R: f64 = 0.38;
const SKY_G: f64 = 0.60;
const SKY_B: f64 = 0.88;

// ── World layout ──────────────────────────────────────────────────────────────

/// Describes a house-sized box in the world.
struct HouseDesc {
    pos: Vec3,
    half: Vec3,
}

const HOUSES: &[HouseDesc] = &[
    HouseDesc {
        pos: Vec3::new(10.0, 2.0, 6.0),
        half: Vec3::new(2.5, 2.0, 2.5),
    },
    HouseDesc {
        pos: Vec3::new(-10.0, 2.5, 9.0),
        half: Vec3::new(3.0, 2.5, 2.5),
    },
    HouseDesc {
        pos: Vec3::new(14.0, 1.75, -7.0),
        half: Vec3::new(2.5, 1.75, 2.0),
    },
    HouseDesc {
        pos: Vec3::new(-7.0, 2.0, -13.0),
        half: Vec3::new(2.0, 2.0, 3.0),
    },
    HouseDesc {
        pos: Vec3::new(2.0, 2.25, -20.0),
        half: Vec3::new(3.5, 2.25, 2.5),
    },
];

// ── GPU state ─────────────────────────────────────────────────────────────────

struct Gpu {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
}

// ── Application ───────────────────────────────────────────────────────────────

struct App {
    // Window
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    // egui
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    // ECS world
    world: World,
    // Tracked entities
    player_entity: Option<Entity>,
    // Timing
    last_frame: Instant,
    next_redraw: Instant,
    fps_samples: std::collections::VecDeque<f32>,
    // Input accumulation
    mouse_delta: (f64, f64),
    cursor_locked: bool,
}

impl App {
    fn new() -> Self {
        let mut world = World::new();

        // Core resources
        world.insert_resource(Time::new());
        world.insert_resource(PhysicsWorld::with_default_gravity());
        world.insert_resource(PhysicsActive); // enable simulation immediately
        world.insert_resource(InputState::new());
        world.insert_resource(default_player_bindings());
        world.insert_resource(GameModeConfig::default());
        AudioPlugin.build(&mut world);

        Self {
            window: None,
            gpu: None,
            egui_ctx: egui::Context::default(),
            egui_state: None,
            egui_renderer: None,
            world,
            player_entity: None,
            last_frame: Instant::now(),
            next_redraw: Instant::now(),
            fps_samples: std::collections::VecDeque::with_capacity(120),
            mouse_delta: (0.0, 0.0),
            cursor_locked: true,
        }
    }

    /// Spawn all game-world entities into the ECS.
    fn setup_world(&mut self) {
        // ── Ground ────────────────────────────────────────────────────────
        self.world.spawn((
            Transform {
                translation: Vec3::new(0.0, -0.5, 0.0),
                ..Default::default()
            },
            RigidBody {
                body_type: RigidBodyType::Fixed,
                ..Default::default()
            },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: Vec3::new(50.0, 0.5, 50.0),
                },
                friction: 0.8,
                ..Default::default()
            },
        ));

        // ── Houses ────────────────────────────────────────────────────────
        for house in HOUSES {
            self.world.spawn((
                Transform {
                    translation: house.pos,
                    ..Default::default()
                },
                RigidBody {
                    body_type: RigidBodyType::Fixed,
                    ..Default::default()
                },
                Collider {
                    shape: ColliderShape::Box {
                        half_extents: house.half,
                    },
                    friction: 0.6,
                    ..Default::default()
                },
            ));
        }

        // ── Player ────────────────────────────────────────────────────────
        let player = self.world.spawn((
            Transform {
                translation: Vec3::new(0.0, 2.0, 0.0),
                ..Default::default()
            },
            RigidBody {
                body_type: RigidBodyType::KinematicVelocityBased,
                mass: 70.0,
                linear_damping: 0.5,
                ..Default::default()
            },
            Collider {
                shape: ColliderShape::Capsule {
                    half_height: 0.9,
                    radius: 0.4,
                },
                friction: 0.0,
                ..Default::default()
            },
            Velocity::default(),
            CharacterController {
                move_speed: 7.0,
                sprint_multiplier: 1.8,
                jump_force: 9.0,
                is_grounded: false,
                ..Default::default()
            },
        ));
        self.player_entity = Some(player);
    }

    /// One game tick: update time, input, physics, character controller.
    fn update(&mut self, dt: f32) {
        // Update Time resource
        if let Some(time) = self.world.resource_mut::<Time>() {
            time.update();
        }

        // Feed mouse delta into InputState
        if self.cursor_locked {
            if let Some(input) = self.world.resource_mut::<InputState>() {
                input.process_event(&RawInputEvent::MouseDelta {
                    dx: self.mouse_delta.0,
                    dy: self.mouse_delta.1,
                });
            }
        }

        // Update InputMap from current InputState
        let mut map = self
            .world
            .resource_mut::<InputMap>()
            .map(|m| std::mem::replace(m, InputMap::new()));
        if let Some(mut map) = map.take() {
            if let Some(input) = self.world.resource::<InputState>() {
                map.update(input);
            }
            self.world.insert_resource(map);
        }

        // Character controller + physics
        ground_detection_system(&mut self.world);
        character_controller_system(&mut self.world);
        physics_update_system(&mut self.world);

        // Advance input state (JustPressed → Pressed, etc.)
        if let Some(input) = self.world.resource_mut::<InputState>() {
            input.begin_frame();
        }

        // Reset mouse delta after consuming it
        self.mouse_delta = (0.0, 0.0);

        // Track FPS
        if dt > 0.0 {
            self.fps_samples.push_back(1.0 / dt);
            if self.fps_samples.len() > 60 {
                self.fps_samples.pop_front();
            }
        }
    }

    fn average_fps(&self) -> f32 {
        if self.fps_samples.is_empty() {
            return 0.0;
        }
        self.fps_samples.iter().sum::<f32>() / self.fps_samples.len() as f32
    }

    fn player_transform(&self) -> Option<Transform> {
        let entity = self.player_entity?;
        self.world.get::<Transform>(entity).copied()
    }

    fn player_velocity(&self) -> Vec3 {
        let Some(entity) = self.player_entity else {
            return Vec3::ZERO;
        };
        self.world
            .get::<Velocity>(entity)
            .map(|v| v.linear)
            .unwrap_or(Vec3::ZERO)
    }

    fn player_is_grounded(&self) -> bool {
        let Some(entity) = self.player_entity else {
            return false;
        };
        self.world
            .get::<CharacterController>(entity)
            .map(|c| c.is_grounded)
            .unwrap_or(false)
    }

    /// Render one frame: clear + egui HUD.
    fn render(&mut self) {
        // Collect game state before taking mutable borrows.
        let fps = self.average_fps();
        let player_pos = self.player_transform().map(|t| t.translation).unwrap_or(Vec3::ZERO);
        let player_vel = self.player_velocity();
        let is_grounded = self.player_is_grounded();
        let cursor_locked = self.cursor_locked;

        let (Some(gpu), Some(egui_state), Some(egui_renderer), Some(window)) = (
            self.gpu.as_mut(),
            self.egui_state.as_mut(),
            self.egui_renderer.as_mut(),
            self.window.as_ref(),
        ) else {
            return;
        };

        let surface_texture = match gpu.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Timeout) => return,
            Err(e) => {
                tracing::warn!("Surface error: {e:?}");
                return;
            }
        };

        let view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());

        // ── egui frame ────────────────────────────────────────────────────
        let raw_input = egui_state.take_egui_input(window);

        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            draw_hud(ctx, fps, player_pos, player_vel, is_grounded, cursor_locked);
        });

        // Handle egui platform output (cursor changes etc.)
        egui_state.handle_platform_output(window, full_output.platform_output);

        // ── GPU rendering ─────────────────────────────────────────────────
        let ppp = self.egui_ctx.pixels_per_point();
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [gpu.surface_config.width, gpu.surface_config.height],
            pixels_per_point: ppp,
        };

        let primitives = self
            .egui_ctx
            .tessellate(full_output.shapes, ppp);

        let mut encoder =
            gpu.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("demo_frame"),
                });

        // Upload egui textures
        for (id, delta) in &full_output.textures_delta.set {
            egui_renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
        }
        egui_renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &primitives,
            &screen_descriptor,
        );

        {
            let rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("demo_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: SKY_R,
                            g: SKY_G,
                            b: SKY_B,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                ..Default::default()
            });
            let mut rp = rp.forget_lifetime();
            egui_renderer.render(&mut rp, &primitives, &screen_descriptor);
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
        surface_texture.present();

        // Free freed egui textures
        for id in &full_output.textures_delta.free {
            egui_renderer.free_texture(id);
        }
    }

    fn set_cursor_locked(&self, locked: bool) {
        let Some(w) = self.window.as_ref() else {
            return;
        };
        if locked {
            let _ = w
                .set_cursor_grab(CursorGrabMode::Confined)
                .or_else(|_| w.set_cursor_grab(CursorGrabMode::Locked));
            w.set_cursor_visible(false);
        } else {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            w.set_cursor_visible(true);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let window = Arc::new(
            el.create_window(
                WindowAttributes::default()
                    .with_title(WINDOW_TITLE)
                    .with_inner_size(winit::dpi::LogicalSize::new(1280u32, 720u32)),
            )
            .expect("create window"),
        );

        // ── wgpu setup ────────────────────────────────────────────────────
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let surface = instance.create_surface(window.clone()).expect("create surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        }))
        .expect("request adapter");

        tracing::info!("GPU: {}", adapter.get_info().name);

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("demo"),
                ..Default::default()
            },
        ))
        .expect("request device");
        let device = Arc::new(device);
        let queue = Arc::new(queue);

        let caps = surface.get_capabilities(&adapter);
        let fmt = caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap_or(caps.formats[0]);

        let sz = window.inner_size();
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: fmt,
            width: sz.width.max(1),
            height: sz.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        // ── egui setup ────────────────────────────────────────────────────
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(2048),
        );
        let egui_renderer = egui_wgpu::Renderer::new(&device, fmt, egui_wgpu::RendererOptions::default());

        self.gpu = Some(Gpu {
            device,
            queue,
            surface,
            surface_config,
        });
        self.egui_state = Some(egui_state);
        self.egui_renderer = Some(egui_renderer);

        // Setup game world entities
        self.setup_world();

        // Lock cursor initially
        self.cursor_locked = true;
        self.set_cursor_locked(true);

        self.last_frame = Instant::now();
        self.next_redraw = Instant::now();
        window.request_redraw();
        self.window = Some(window);
    }

    fn device_event(
        &mut self,
        _el: &ActiveEventLoop,
        _device_id: winit::event::DeviceId,
        event: DeviceEvent,
    ) {
        // Accumulate raw mouse motion (works even when cursor is locked/confined).
        if let DeviceEvent::MouseMotion { delta } = event {
            self.mouse_delta.0 += delta.0;
            self.mouse_delta.1 += delta.1;
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _wid: WindowId, ev: WindowEvent) {
        let Some(window) = self.window.as_ref() else {
            return;
        };

        // Forward to egui first (so UI gets events)
        if let Some(state) = self.egui_state.as_mut() {
            let response = state.on_window_event(window, &ev);
            if response.consumed {
                // egui consumed this event; don't forward to game input.
                // But still handle CloseRequested, Resized, RedrawRequested.
                match &ev {
                    WindowEvent::CloseRequested => el.exit(),
                    WindowEvent::Resized(s) => {
                        if let Some(gpu) = self.gpu.as_mut() {
                            gpu.surface_config.width = s.width.max(1);
                            gpu.surface_config.height = s.height.max(1);
                            gpu.surface.configure(&gpu.device, &gpu.surface_config);
                        }
                    }
                    WindowEvent::RedrawRequested => {
                        let now = Instant::now();
                        let dt = (now - self.last_frame).as_secs_f32().min(0.1);
                        self.last_frame = now;
                        self.update(dt);
                        self.render();
                    }
                    _ => {}
                }
                return;
            }
        }

        // ── Game input events ─────────────────────────────────────────────
        match &ev {
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    // Escape: toggle cursor lock (or exit if unlocked)
                    if code == winit::keyboard::KeyCode::Escape
                        && event.state == ElementState::Pressed
                    {
                        if self.cursor_locked {
                            self.cursor_locked = false;
                            self.set_cursor_locked(false);
                        } else {
                            el.exit();
                        }
                        return;
                    }
                    // Re-lock on any key press when not locked
                    if !self.cursor_locked && event.state == ElementState::Pressed {
                        self.cursor_locked = true;
                        self.set_cursor_locked(true);
                    }
                    // Forward to forge-input
                    if let Some(fk) = winit_to_forge_key(code) {
                        let raw = match event.state {
                            ElementState::Pressed => RawInputEvent::KeyPressed(fk),
                            ElementState::Released => RawInputEvent::KeyReleased(fk),
                        };
                        if let Some(input) = self.world.resource_mut::<InputState>() {
                            input.process_event(&raw);
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                // Click to re-lock cursor
                if !self.cursor_locked && *state == ElementState::Pressed {
                    self.cursor_locked = true;
                    self.set_cursor_locked(true);
                }
                let btn = match button {
                    winit::event::MouseButton::Left => forge_input::MouseButton::Left,
                    winit::event::MouseButton::Right => forge_input::MouseButton::Right,
                    winit::event::MouseButton::Middle => forge_input::MouseButton::Middle,
                    winit::event::MouseButton::Back => forge_input::MouseButton::Back,
                    winit::event::MouseButton::Forward => forge_input::MouseButton::Forward,
                    winit::event::MouseButton::Other(id) => forge_input::MouseButton::Other(*id),
                };
                let raw = match state {
                    ElementState::Pressed => RawInputEvent::MousePressed(btn),
                    ElementState::Released => RawInputEvent::MouseReleased(btn),
                };
                if let Some(input) = self.world.resource_mut::<InputState>() {
                    input.process_event(&raw);
                }
            }
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.surface_config.width = s.width.max(1);
                    gpu.surface_config.height = s.height.max(1);
                    gpu.surface.configure(&gpu.device, &gpu.surface_config);
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_frame).as_secs_f32().min(0.1);
                self.last_frame = now;
                self.update(dt);
                self.render();
                self.next_redraw = Instant::now() + TARGET_FRAME_TIME;
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.next_redraw {
            if let Some(w) = self.window.as_ref() {
                w.request_redraw();
            }
        }
        el.set_control_flow(ControlFlow::WaitUntil(self.next_redraw));
    }
}

// ── egui HUD ──────────────────────────────────────────────────────────────────

fn draw_hud(
    ctx: &egui::Context,
    fps: f32,
    player_pos: Vec3,
    player_vel: Vec3,
    is_grounded: bool,
    cursor_locked: bool,
) {
    // ── FPS / Stats overlay (top-left) ────────────────────────────────────
    egui::Area::new(egui::Id::new("hud_stats"))
        .fixed_pos(egui::pos2(10.0, 10.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(HUD_BG)
                .inner_margin(egui::Margin::same(8))
                .corner_radius(egui::CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("FPS: {fps:.0}"))
                            .color(egui::Color32::YELLOW)
                            .monospace(),
                    );
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "Pos  X:{:6.1} Y:{:5.2} Z:{:6.1}",
                            player_pos.x, player_pos.y, player_pos.z
                        ))
                        .monospace()
                        .size(12.0),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Vel  X:{:5.1} Y:{:5.1} Z:{:5.1}",
                            player_vel.x, player_vel.y, player_vel.z
                        ))
                        .monospace()
                        .size(12.0),
                    );
                    let grounded_str = if is_grounded { "Grounded" } else { "Airborne" };
                    let grounded_color = if is_grounded {
                        egui::Color32::GREEN
                    } else {
                        egui::Color32::ORANGE
                    };
                    ui.label(
                        egui::RichText::new(grounded_str)
                            .color(grounded_color)
                            .monospace()
                            .size(12.0),
                    );
                });
        });

    // ── Controls reminder (top-right) ────────────────────────────────────
    egui::Area::new(egui::Id::new("hud_controls"))
        .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-10.0, 10.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(HUD_BG)
                .inner_margin(egui::Margin::same(8))
                .corner_radius(egui::CornerRadius::same(6))
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("WASD — Move")
                            .monospace()
                            .size(11.0),
                    );
                    ui.label(egui::RichText::new("Mouse — Look").monospace().size(11.0));
                    ui.label(egui::RichText::new("Space — Jump").monospace().size(11.0));
                    ui.label(
                        egui::RichText::new("Shift — Sprint")
                            .monospace()
                            .size(11.0),
                    );
                    ui.separator();
                    let lock_hint = if cursor_locked {
                        "ESC — Unlock cursor"
                    } else {
                        "Click — Lock cursor"
                    };
                    ui.label(
                        egui::RichText::new(lock_hint)
                            .color(egui::Color32::LIGHT_GRAY)
                            .monospace()
                            .size(11.0),
                    );
                });
        });

    // ── Crosshair (centre of screen) ─────────────────────────────────────
    if cursor_locked {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("crosshair"),
        ));
        let centre = ctx.viewport_rect().center();
        let len = 8.0_f32;
        let gap = 3.0_f32;
        let stroke = egui::Stroke::new(1.5, egui::Color32::WHITE);
        // Horizontal bar
        painter.line_segment(
            [
                egui::pos2(centre.x - len - gap, centre.y),
                egui::pos2(centre.x - gap, centre.y),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(centre.x + gap, centre.y),
                egui::pos2(centre.x + len + gap, centre.y),
            ],
            stroke,
        );
        // Vertical bar
        painter.line_segment(
            [
                egui::pos2(centre.x, centre.y - len - gap),
                egui::pos2(centre.x, centre.y - gap),
            ],
            stroke,
        );
        painter.line_segment(
            [
                egui::pos2(centre.x, centre.y + gap),
                egui::pos2(centre.x, centre.y + len + gap),
            ],
            stroke,
        );
        // Centre dot
        painter.circle_filled(centre, 1.5, egui::Color32::WHITE);
    }

    // ── World minimap (bottom-right) ──────────────────────────────────────
    egui::Area::new(egui::Id::new("minimap"))
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10.0, -10.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            let (response, painter) = ui.allocate_painter(
                egui::vec2(MINIMAP_SIZE, MINIMAP_SIZE),
                egui::Sense::hover(),
            );
            let rect = response.rect;
            let centre = rect.center();

            // Background
            painter.rect_filled(rect, egui::CornerRadius::same(6), MINIMAP_BG);

            let world_to_screen =
                |wx: f32, wz: f32| -> egui::Pos2 {
                    egui::pos2(
                        centre.x + (wx - player_pos.x) * MINIMAP_SCALE,
                        centre.y + (wz - player_pos.z) * MINIMAP_SCALE,
                    )
                };

            // Draw ground (50×50 world units centred at origin)
            {
                let tl = world_to_screen(-50.0, -50.0);
                let br = world_to_screen(50.0, 50.0);
                let r = egui::Rect::from_min_max(tl, br);
                if rect.intersects(r) {
                    painter.rect_filled(r, egui::CornerRadius::ZERO, GROUND_COLOR.gamma_multiply(0.5));
                }
            }

            // Draw houses
            for house in HOUSES {
                let tl = world_to_screen(house.pos.x - house.half.x, house.pos.z - house.half.z);
                let br = world_to_screen(house.pos.x + house.half.x, house.pos.z + house.half.z);
                let hr = egui::Rect::from_min_max(tl, br);
                if rect.intersects(hr) {
                    let clipped = hr.intersect(rect);
                    painter.rect_filled(clipped, egui::CornerRadius::same(1), HOUSE_COLOR);
                }
            }

            // Player (always at centre)
            painter.circle_filled(centre, 4.0, PLAYER_COLOR);
            // Direction indicator (pointing "north" on map)
            let dir_end = egui::pos2(centre.x + 6.0, centre.y - 8.0);
            painter.line_segment([centre, dir_end], egui::Stroke::new(1.5, PLAYER_COLOR));

            // Border
            painter.rect_stroke(
                rect,
                egui::CornerRadius::same(6),
                egui::Stroke::new(1.0, egui::Color32::GRAY),
                egui::StrokeKind::Inside,
            );

            // Label
            ui.add_space(2.0);
            ui.label(
                egui::RichText::new("MINIMAP (Top-Down)")
                    .size(9.0)
                    .color(egui::Color32::LIGHT_GRAY),
            );
        });

    // ── Demo note (bottom-left) ───────────────────────────────────────────
    egui::Area::new(egui::Id::new("demo_note"))
        .anchor(egui::Align2::LEFT_BOTTOM, egui::vec2(10.0, -10.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new("Forge Engine — Physics Demo  |  ESC = unlock cursor, click to lock")
                    .color(egui::Color32::from_rgba_unmultiplied(255, 255, 255, 180))
                    .size(11.0),
            );
        });
}

// ── Key mapping ───────────────────────────────────────────────────────────────

fn winit_to_forge_key(code: winit::keyboard::KeyCode) -> Option<forge_input::KeyCode> {
    use forge_input::KeyCode as FK;
    use winit::keyboard::KeyCode as WK;
    match code {
        WK::KeyA => Some(FK::A),
        WK::KeyB => Some(FK::B),
        WK::KeyC => Some(FK::C),
        WK::KeyD => Some(FK::D),
        WK::KeyE => Some(FK::E),
        WK::KeyF => Some(FK::F),
        WK::KeyG => Some(FK::G),
        WK::KeyH => Some(FK::H),
        WK::KeyI => Some(FK::I),
        WK::KeyJ => Some(FK::J),
        WK::KeyK => Some(FK::K),
        WK::KeyL => Some(FK::L),
        WK::KeyM => Some(FK::M),
        WK::KeyN => Some(FK::N),
        WK::KeyO => Some(FK::O),
        WK::KeyP => Some(FK::P),
        WK::KeyQ => Some(FK::Q),
        WK::KeyR => Some(FK::R),
        WK::KeyS => Some(FK::S),
        WK::KeyT => Some(FK::T),
        WK::KeyU => Some(FK::U),
        WK::KeyV => Some(FK::V),
        WK::KeyW => Some(FK::W),
        WK::KeyX => Some(FK::X),
        WK::KeyY => Some(FK::Y),
        WK::KeyZ => Some(FK::Z),
        WK::Space => Some(FK::Space),
        WK::Enter => Some(FK::Enter),
        WK::Backspace => Some(FK::Backspace),
        WK::Tab => Some(FK::Tab),
        WK::Escape => Some(FK::Escape),
        WK::ShiftLeft => Some(FK::ShiftLeft),
        WK::ShiftRight => Some(FK::ShiftRight),
        WK::ControlLeft => Some(FK::ControlLeft),
        WK::ControlRight => Some(FK::ControlRight),
        WK::AltLeft => Some(FK::AltLeft),
        WK::AltRight => Some(FK::AltRight),
        WK::ArrowUp => Some(FK::Up),
        WK::ArrowDown => Some(FK::Down),
        WK::ArrowLeft => Some(FK::Left),
        WK::ArrowRight => Some(FK::Right),
        WK::F1 => Some(FK::F1),
        WK::F2 => Some(FK::F2),
        WK::F3 => Some(FK::F3),
        WK::F4 => Some(FK::F4),
        WK::F5 => Some(FK::F5),
        WK::F6 => Some(FK::F6),
        WK::F7 => Some(FK::F7),
        WK::F8 => Some(FK::F8),
        WK::F9 => Some(FK::F9),
        WK::F10 => Some(FK::F10),
        WK::F11 => Some(FK::F11),
        WK::F12 => Some(FK::F12),
        _ => None,
    }
}

// ── Entry point ───────────────────────────────────────────────────────────────

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Forge Engine — Physics Demo starting");

    let event_loop = EventLoop::new().expect("create event loop");
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = App::new();
    event_loop.run_app(&mut app).expect("run event loop");
}
