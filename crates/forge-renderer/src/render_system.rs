//! Render system — builds and submits GPU draw commands each frame.
//!
//! The system gathers ECS data (camera, lights, transforms) then delegates
//! the actual GPU passes (shadow → HDR forward → tonemap) to [`FrameRenderer`].

use crate::frame_renderer::FrameRenderer;
use crate::mesh::MeshRenderer;
use crate::renderer::{RenderConfig, Renderer, RendererSettings};
use crate::scene_history::RendererSceneHistory;
use crate::trace_scene::{MeshSdfHandle, MeshSdfInstance, TraceScene};
use crate::viewport_renderer::{RendererViewportMode, RendererViewportOutput, ViewportRenderer};
use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_render_backend::GpuContext;
use forge_ui::HudState;

/// Holds the render pipeline and associated GPU resources.
///
/// This is kept as an ECS resource so that other systems can query pipeline
/// state.  The actual rendering is now handled by [`FrameRenderer`].
pub struct RenderPipelineState {
    pub frame_renderer: FrameRenderer,
}

/// Minimal egui-wgpu mount for game HUD resources.
///
/// The editor owns its own full egui integration. Runtime games only need a
/// non-interactive overlay pass that paints [`HudState`] after the 3D frame.
pub struct HudOverlayState {
    ctx: egui::Context,
    renderer: egui_wgpu::Renderer,
}

impl HudOverlayState {
    fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        Self {
            ctx: egui::Context::default(),
            renderer: egui_wgpu::Renderer::new(
                device,
                surface_format,
                egui_wgpu::RendererOptions::default(),
            ),
        }
    }
}

fn render_config_for_surface(
    render_config: &RenderConfig,
    width: u32,
    height: u32,
) -> RenderConfig {
    let mut config = render_config.clone();
    config.width = width.max(1);
    config.height = height.max(1);
    config
}

fn rebuild_trace_scene(world: &World, previous: Option<&TraceScene>) -> TraceScene {
    let mut query = QueryState::<(Entity, &MeshRenderer, &Transform)>::new(world);
    let mut entries: Vec<(Entity, &MeshRenderer, &Transform)> = query.collect(world);
    entries.sort_by_key(|(entity, _, _)| *entity);

    let mesh_instances: Vec<MeshSdfInstance> = entries
        .into_iter()
        .enumerate()
        .map(|(index, (entity, _mesh_renderer, transform))| {
            let half_extent = transform.scale * 0.5;
            MeshSdfInstance {
                entity_id: entity.to_bits(),
                handle: MeshSdfHandle(index as u32),
                transform: transform.to_matrix().to_cols_array_2d(),
                bounds_min: [
                    transform.translation.x - half_extent.x,
                    transform.translation.y - half_extent.y,
                    transform.translation.z - half_extent.z,
                ],
                bounds_max: [
                    transform.translation.x + half_extent.x,
                    transform.translation.y + half_extent.y,
                    transform.translation.z + half_extent.z,
                ],
            }
        })
        .collect();

    let mut scene = previous.cloned().unwrap_or_default();
    scene.mesh_sdf_atlas.capacity = scene
        .mesh_sdf_atlas
        .capacity
        .max(mesh_instances.len() as u32);
    scene.mesh_instances = mesh_instances;
    scene
}

fn sync_viewport_renderer(
    world: &mut World,
    render_config: &RenderConfig,
    renderer_settings: &RendererSettings,
) -> RenderConfig {
    let Some((device, width, height)) = world.resource::<GpuContext>().map(|gpu| {
        (
            gpu.device.clone(),
            gpu.surface_config.width.max(1),
            gpu.surface_config.height.max(1),
        )
    }) else {
        return render_config.clone();
    };

    let surface_config = render_config_for_surface(render_config, width, height);

    if !world.has_resource::<ViewportRenderer>() {
        world.insert_resource(ViewportRenderer::new(
            &device,
            RendererViewportMode::SurfaceBacked,
            width,
            height,
        ));
    }

    let (output, pass_labels) = {
        let viewport = world
            .resource_mut::<ViewportRenderer>()
            .expect("viewport renderer resource");
        viewport.resize(&device, width, height);
        let pass_labels = viewport
            .compile_frame_graph(&surface_config, renderer_settings)
            .ok()
            .map(|graph| {
                graph
                    .pass_labels()
                    .into_iter()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
            });
        (viewport.output(), pass_labels)
    };

    world.insert_resource(output);
    if let Some(pass_labels) = pass_labels {
        if let Some(renderer) = world.resource_mut::<Renderer>() {
            renderer.record_frame_graph(pass_labels);
        }
    } else {
        world.insert_resource(RendererViewportOutput::SurfaceBacked { width, height });
    }

    surface_config
}

fn render_hud_overlay(
    world: &mut World,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
    output_view: &wgpu::TextureView,
    surface_format: wgpu::TextureFormat,
    width: u32,
    height: u32,
) {
    let Some(hud) = world.resource::<HudState>().cloned() else {
        return;
    };
    if hud.elements.is_empty() && !hud.crosshair.enabled {
        return;
    }

    // HUD coordinates are authored in logical pixels; the window runner
    // publishes the OS scale factor as `UiScale` (1.0 when headless/absent).
    let pixels_per_point = world
        .resource::<forge_ui::UiScale>()
        .map(|s| s.0)
        .unwrap_or(1.0)
        .max(0.1);

    if !world.has_resource::<HudOverlayState>() {
        world.insert_resource(HudOverlayState::new(device, surface_format));
    }
    let Some(overlay) = world.resource_mut::<HudOverlayState>() else {
        return;
    };

    let mut raw_input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(
                width as f32 / pixels_per_point,
                height as f32 / pixels_per_point,
            ),
        )),
        ..Default::default()
    };
    raw_input
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(pixels_per_point);
    let full_output = overlay.ctx.run(raw_input, |ctx| {
        forge_ui::render_hud(ctx, &hud);
    });
    let primitives = overlay.ctx.tessellate(full_output.shapes, pixels_per_point);
    if primitives.is_empty() && full_output.textures_delta.set.is_empty() {
        return;
    }

    for (id, delta) in &full_output.textures_delta.set {
        overlay.renderer.update_texture(device, queue, *id, delta);
    }

    let screen_descriptor = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [width, height],
        pixels_per_point,
    };
    overlay
        .renderer
        .update_buffers(device, queue, encoder, &primitives, &screen_descriptor);

    {
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("hud_overlay_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: output_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            ..Default::default()
        });
        let mut pass = pass.forget_lifetime();
        overlay
            .renderer
            .render(&mut pass, &primitives, &screen_descriptor);
    }

    for id in &full_output.textures_delta.free {
        overlay.renderer.free_texture(id);
    }
}

/// Main render system — called once per frame.
pub fn render_system(world: &mut World) {
    let render_config = world
        .resource::<RenderConfig>()
        .cloned()
        .unwrap_or_default();
    let renderer_settings = world
        .resource::<RendererSettings>()
        .cloned()
        .unwrap_or_default();
    let _render_config = sync_viewport_renderer(world, &render_config, &renderer_settings);

    if let Some(renderer) = world.resource_mut::<Renderer>() {
        renderer.begin_frame();
    }

    // Snapshot transforms for scene history.
    let transform_snapshot = {
        let mut query = QueryState::<(Entity, &Transform)>::new(world);
        query
            .collect(world)
            .into_iter()
            .map(|(entity, transform)| (entity, transform.to_matrix()))
            .collect::<Vec<_>>()
    };
    let frame_index = world
        .resource::<Renderer>()
        .map(|renderer| renderer.frame_count())
        .unwrap_or(0);
    if let Some(history) = world.resource_mut::<RendererSceneHistory>() {
        history.capture_snapshot(transform_snapshot, frame_index);
    }
    let trace_scene = {
        let previous = world.resource::<TraceScene>();
        rebuild_trace_scene(world, previous)
    };
    world.insert_resource(trace_scene);

    // Lazily init FrameRenderer if not yet created.
    if !world.has_resource::<RenderPipelineState>() {
        let Some(gpu_ctx) = world.resource::<GpuContext>() else {
            return;
        };
        let device = gpu_ctx.device.clone();
        let surface_format = gpu_ctx.surface_format;
        let width = gpu_ctx.surface_config.width.max(1);
        let height = gpu_ctx.surface_config.height.max(1);
        let frame_renderer = FrameRenderer::new(&device, surface_format, width, height);
        world.insert_resource(RenderPipelineState { frame_renderer });
    }

    // Resize if needed.
    {
        let Some(gpu_ctx) = world.resource::<GpuContext>() else {
            return;
        };
        let w = gpu_ctx.surface_config.width.max(1);
        let h = gpu_ctx.surface_config.height.max(1);
        let device = gpu_ctx.device.clone();
        if let Some(state) = world.resource_mut::<RenderPipelineState>() {
            state.frame_renderer.resize(&device, w, h);
        }
    }

    // Get surface texture.
    let output = {
        let gpu_ctx = world.resource::<GpuContext>().unwrap();
        match gpu_ctx.get_current_texture() {
            Ok(tex) => tex,
            Err(wgpu::SurfaceError::Lost) => {
                let gpu_ctx = world.resource_mut::<GpuContext>().unwrap();
                let (w, h) = (gpu_ctx.surface_config.width, gpu_ctx.surface_config.height);
                gpu_ctx.resize(w, h);
                return;
            }
            Err(wgpu::SurfaceError::OutOfMemory) => {
                tracing::error!("GPU out of memory");
                return;
            }
            Err(e) => {
                tracing::warn!("Surface error: {e:?}");
                return;
            }
        }
    };

    let color_view = output
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());

    let (device, queue) = {
        let gpu_ctx = world.resource::<GpuContext>().unwrap();
        (gpu_ctx.device.clone(), gpu_ctx.queue.clone())
    };
    let (surface_format, width, height) = {
        let gpu_ctx = world.resource::<GpuContext>().unwrap();
        (
            gpu_ctx.surface_format,
            gpu_ctx.surface_config.width.max(1),
            gpu_ctx.surface_config.height.max(1),
        )
    };

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("render_encoder"),
    });

    // Take FrameRenderer out of world to avoid borrow conflict.
    let Some(mut pipeline_state) = world.remove_resource::<RenderPipelineState>() else {
        return;
    };
    pipeline_state.frame_renderer.render_frame(
        &device,
        &queue,
        &mut encoder,
        &color_view,
        &output.texture,
        world,
    );
    render_hud_overlay(
        world,
        &device,
        &queue,
        &mut encoder,
        &color_view,
        surface_format,
        width,
        height,
    );
    world.insert_resource(pipeline_state);

    queue.submit(std::iter::once(encoder.finish()));
    output.present();
}
