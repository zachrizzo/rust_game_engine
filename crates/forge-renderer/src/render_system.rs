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

/// Holds the render pipeline and associated GPU resources.
///
/// This is kept as an ECS resource so that other systems can query pipeline
/// state.  The actual rendering is now handled by [`FrameRenderer`].
pub struct RenderPipelineState {
    pub frame_renderer: FrameRenderer,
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
        let gpu_ctx = match world.resource::<GpuContext>() {
            Some(ctx) => ctx,
            None => return,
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
        let gpu_ctx = match world.resource::<GpuContext>() {
            Some(ctx) => ctx,
            None => return,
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

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("render_encoder"),
    });

    // Take FrameRenderer out of world to avoid borrow conflict.
    let mut pipeline_state = match world.remove_resource::<RenderPipelineState>() {
        Some(s) => s,
        None => return,
    };
    pipeline_state.frame_renderer.render_frame(
        &device,
        &queue,
        &mut encoder,
        &color_view,
        &output.texture,
        world,
    );
    world.insert_resource(pipeline_state);

    queue.submit(std::iter::once(encoder.finish()));
    output.present();
}
