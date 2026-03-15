//! Forge Engine Editor binary entry point.
//!
//! Creates a windowed application with egui-based editor panels overlaying
//! a 3D viewport. Uses egui_wgpu's own wgpu re-export for egui rendering
//! to avoid version conflicts.

use std::sync::Arc;

use forge_ecs::World;
use forge_editor::EditorApp;

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowAttributes, WindowId};

// Use egui_wgpu's re-exported wgpu to avoid version mismatch.
use egui_wgpu::wgpu as ewgpu;

/// Holds all GPU state initialized via egui_wgpu's wgpu (v27).
struct EguiGpuContext {
    device: Arc<ewgpu::Device>,
    queue: Arc<ewgpu::Queue>,
    surface: ewgpu::Surface<'static>,
    surface_config: ewgpu::SurfaceConfiguration,
    surface_format: ewgpu::TextureFormat,
}

impl EguiGpuContext {
    fn from_window(window: Arc<Window>) -> Self {
        pollster::block_on(Self::from_window_async(window))
    }

    async fn from_window_async(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let instance = ewgpu::Instance::new(&ewgpu::InstanceDescriptor {
            backends: ewgpu::Backends::all(),
            ..Default::default()
        });

        let surface = instance.create_surface(window.clone()).unwrap();
        let adapter = instance
            .request_adapter(&ewgpu::RequestAdapterOptions {
                power_preference: ewgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .expect("Failed to find GPU adapter");

        tracing::info!("Editor GPU: {}", adapter.get_info().name);

        let (device, queue) = adapter
            .request_device(&ewgpu::DeviceDescriptor {
                label: Some("forge-editor-device"),
                required_features: ewgpu::Features::empty(),
                required_limits: ewgpu::Limits::default(),
                ..Default::default()
            })
            .await
            .expect("Failed to create device");

        let surface_caps = surface.get_capabilities(&adapter);
        let surface_format = surface_caps
            .formats
            .iter()
            .find(|f| f.is_srgb())
            .copied()
            .unwrap_or(surface_caps.formats[0]);

        let surface_config = ewgpu::SurfaceConfiguration {
            usage: ewgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: ewgpu::PresentMode::AutoVsync,
            alpha_mode: surface_caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &surface_config);

        Self {
            device: Arc::new(device),
            queue: Arc::new(queue),
            surface,
            surface_config,
            surface_format,
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.surface_config.width = width;
            self.surface_config.height = height;
            self.surface.configure(&self.device, &self.surface_config);
        }
    }
}

struct EditorAppHandler {
    window: Option<Arc<Window>>,
    gpu: Option<EguiGpuContext>,
    egui_ctx: egui::Context,
    egui_state: Option<egui_winit::State>,
    egui_renderer: Option<egui_wgpu::Renderer>,
    editor: EditorApp,
    world: World,
}

impl EditorAppHandler {
    fn new() -> Self {
        let mut world = World::new();
        EditorApp::new_scene(&mut world);

        Self {
            window: None,
            gpu: None,
            egui_ctx: egui::Context::default(),
            egui_state: None,
            egui_renderer: None,
            editor: EditorApp::new(),
            world,
        }
    }
}

impl ApplicationHandler for EditorAppHandler {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let attrs = WindowAttributes::default()
            .with_title("Forge Editor")
            .with_inner_size(winit::dpi::LogicalSize::new(1600, 900));

        let window = Arc::new(event_loop.create_window(attrs).expect("Failed to create window"));
        let gpu = EguiGpuContext::from_window(window.clone());

        // Initialize egui state.
        let egui_state = egui_winit::State::new(
            self.egui_ctx.clone(),
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            None,
            Some(2048),
        );

        // Initialize egui wgpu renderer.
        let egui_renderer = egui_wgpu::Renderer::new(
            &gpu.device,
            gpu.surface_format,
            egui_wgpu::RendererOptions::default(),
        );

        self.window = Some(window);
        self.gpu = Some(gpu);
        self.egui_state = Some(egui_state);
        self.egui_renderer = Some(egui_renderer);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.as_ref() else {
            return;
        };

        // Forward events to egui.
        if let Some(state) = self.egui_state.as_mut() {
            let response = state.on_window_event(window, &event);
            if response.consumed {
                return;
            }
        }

        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }

            WindowEvent::Resized(new_size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(new_size.width, new_size.height);
                }
            }

            WindowEvent::RedrawRequested => {
                self.render_frame();
            }

            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

impl EditorAppHandler {
    fn render_frame(&mut self) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        let Some(gpu) = self.gpu.as_ref() else { return };
        let Some(state) = self.egui_state.as_mut() else {
            return;
        };
        let Some(renderer) = self.egui_renderer.as_mut() else {
            return;
        };

        // Process deferred editor actions before rendering.
        self.editor.process_deferred(&mut self.world);

        // Begin egui frame.
        let raw_input = state.take_egui_input(window);
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            self.editor.ui(ctx, &mut self.world);
        });

        // Handle egui platform output (cursor, clipboard, etc.).
        state.handle_platform_output(window, full_output.platform_output);

        // Get surface texture.
        let surface_texture = match gpu.surface.get_current_texture() {
            Ok(tex) => tex,
            Err(ewgpu::SurfaceError::Outdated | ewgpu::SurfaceError::Lost) => {
                let size = window.inner_size();
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
                return;
            }
            Err(e) => {
                tracing::error!("Surface error: {:?}", e);
                return;
            }
        };

        let surface_view = surface_texture
            .texture
            .create_view(&ewgpu::TextureViewDescriptor::default());

        // Tessellate egui shapes.
        let pixels_per_point = self.egui_ctx.pixels_per_point();
        let clipped_primitives = self.egui_ctx.tessellate(
            full_output.shapes,
            pixels_per_point,
        );

        // Upload textures.
        for (id, delta) in &full_output.textures_delta.set {
            renderer.update_texture(&gpu.device, &gpu.queue, *id, delta);
        }

        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [
                gpu.surface_config.width,
                gpu.surface_config.height,
            ],
            pixels_per_point,
        };

        // Render egui.
        let mut encoder = gpu.device.create_command_encoder(
            &ewgpu::CommandEncoderDescriptor {
                label: Some("egui_encoder"),
            },
        );

        renderer.update_buffers(
            &gpu.device,
            &gpu.queue,
            &mut encoder,
            &clipped_primitives,
            &screen_descriptor,
        );

        {
            let render_pass = encoder.begin_render_pass(&ewgpu::RenderPassDescriptor {
                label: Some("egui_render_pass"),
                color_attachments: &[Some(ewgpu::RenderPassColorAttachment {
                    view: &surface_view,
                    resolve_target: None,
                    ops: ewgpu::Operations {
                        load: ewgpu::LoadOp::Clear(ewgpu::Color {
                            r: 0.1,
                            g: 0.1,
                            b: 0.1,
                            a: 1.0,
                        }),
                        store: ewgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            let mut render_pass = render_pass.forget_lifetime();

            renderer.render(&mut render_pass, &clipped_primitives, &screen_descriptor);
        }

        gpu.queue.submit(std::iter::once(encoder.finish()));
        surface_texture.present();

        // Free textures.
        for id in &full_output.textures_delta.free {
            renderer.free_texture(id);
        }
    }
}

fn main() {
    tracing_subscriber::fmt::init();
    tracing::info!("Forge Editor starting...");

    let event_loop = EventLoop::new().expect("Failed to create event loop");
    let mut app = EditorAppHandler::new();
    event_loop.run_app(&mut app).expect("Event loop error");
}
