//! Render system — builds and submits GPU draw commands each frame.

use wgpu::util::DeviceExt;

use crate::camera::{Camera, Projection, projection_matrix, view_matrix};
use crate::gpu_mesh::GpuMeshStorage;
use crate::light::DirectionalLight;
use crate::mesh::MeshRenderer;
use crate::mesh::Vertex;
use crate::renderer::{RenderConfig, Renderer, RendererSettings};
use crate::scene_history::RendererSceneHistory;
use crate::shadows::{CascadedShadowMap, SHADOW_SHADER_SRC, ShadowConfig, ShadowPassUniforms};
use crate::trace_scene::{MeshSdfHandle, MeshSdfInstance, TraceScene};
use crate::viewport_renderer::{RendererViewportMode, RendererViewportOutput, ViewportRenderer};
use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_render_backend::GpuContext;
use glam::{Mat4, Vec3, Vec4};

/// Uniform data sent once per frame (camera + lighting).
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    light_color: [f32; 4],
    ambient: [f32; 4],
}

/// Uniform data sent per-object.
#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
    base_color: [f32; 4],
    /// x = metallic, y = roughness, z = unused, w = unused
    material_params: [f32; 4],
}

/// Holds the render pipeline and associated GPU resources.
pub struct RenderPipelineState {
    pub pipeline: wgpu::RenderPipeline,
    pub shadow_pipeline: Option<wgpu::RenderPipeline>,
    pub shadow_depth_pipeline: Option<wgpu::RenderPipeline>,
    pub frame_bind_group_layout: wgpu::BindGroupLayout,
    pub object_bind_group_layout: wgpu::BindGroupLayout,
    pub shadow_pass_bind_group_layout: Option<wgpu::BindGroupLayout>,
    pub frame_uniform_buffer: wgpu::Buffer,
}

/// Shader source embedded at compile time.
const SHADER_SRC: &str = include_str!("../../../assets/shaders/forward_pbr.wgsl");

fn render_config_for_surface(render_config: &RenderConfig, width: u32, height: u32) -> RenderConfig {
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
    scene.mesh_sdf_atlas.capacity = scene.mesh_sdf_atlas.capacity.max(mesh_instances.len() as u32);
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
                graph.pass_labels()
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

fn create_render_pipeline(
    device: &wgpu::Device,
    surface_format: wgpu::TextureFormat,
    frame_bind_group_layout: &wgpu::BindGroupLayout,
    object_bind_group_layout: &wgpu::BindGroupLayout,
    shadow_bind_group_layout: Option<&wgpu::BindGroupLayout>,
    fragment_entry: &str,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forward_pbr_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
    });

    let mut bind_group_layouts: Vec<&wgpu::BindGroupLayout> =
        vec![frame_bind_group_layout, object_bind_group_layout];
    if let Some(shadow_layout) = shadow_bind_group_layout {
        bind_group_layouts.push(shadow_layout);
    }

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forward_pbr_pipeline_layout"),
        bind_group_layouts: &bind_group_layouts,
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forward_pbr_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            buffers: &[Vertex::layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(fragment_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: surface_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        cache: None,
        multiview: None,
    })
}

fn create_shadow_depth_pipeline(
    device: &wgpu::Device,
    shadow_pass_bind_group_layout: &wgpu::BindGroupLayout,
    object_bind_group_layout: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow_depth_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADOW_SHADER_SRC.into()),
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow_depth_pipeline_layout"),
        bind_group_layouts: &[shadow_pass_bind_group_layout, object_bind_group_layout],
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow_depth_pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_shadow"),
            buffers: &[Vertex::layout()],
            compilation_options: Default::default(),
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            strip_index_format: None,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            polygon_mode: wgpu::PolygonMode::Fill,
            unclipped_depth: false,
            conservative: false,
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: 1,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        cache: None,
        multiview: None,
    })
}

fn create_object_bind_group(
    device: &wgpu::Device,
    object_bind_group_layout: &wgpu::BindGroupLayout,
    model: &Mat4,
    base_color: [f32; 4],
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let normal_matrix = model.inverse().transpose();
    let obj_uniforms = ObjectUniforms {
        model: model.to_cols_array_2d(),
        normal_matrix: normal_matrix.to_cols_array_2d(),
        base_color,
        material_params: [0.0, 0.5, 0.0, 0.0],
    };

    let obj_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("object_uniform_buffer"),
        contents: bytemuck::cast_slice(&[obj_uniforms]),
        usage: wgpu::BufferUsages::UNIFORM,
    });

    let obj_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("object_bind_group"),
        layout: object_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: obj_buffer.as_entire_binding(),
        }],
    });

    (obj_buffer, obj_bind_group)
}

/// Initialize the render pipeline, bind group layouts, and frame uniform buffer.
pub fn init_render_pipeline(
    device: &wgpu::Device,
    surface_format: wgpu::TextureFormat,
) -> RenderPipelineState {
    // Frame uniforms bind group layout (group 0).
    let frame_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame_bind_group_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

    // Object uniforms bind group layout (group 1).
    let object_bind_group_layout =
        device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("object_bind_group_layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

    let pipeline = create_render_pipeline(
        device,
        surface_format,
        &frame_bind_group_layout,
        &object_bind_group_layout,
        None,
        "fs_main",
    );

    let frame_uniforms = FrameUniforms {
        view_proj: Mat4::IDENTITY.to_cols_array_2d(),
        camera_pos: [0.0; 4],
        light_dir: [0.0, -1.0, 0.0, 0.0],
        light_color: [1.0, 1.0, 1.0, 1.0],
        ambient: [0.1, 0.1, 0.1, 1.0],
    };

    let frame_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("frame_uniform_buffer"),
        contents: bytemuck::cast_slice(&[frame_uniforms]),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    RenderPipelineState {
        pipeline,
        shadow_pipeline: None,
        shadow_depth_pipeline: None,
        frame_bind_group_layout,
        object_bind_group_layout,
        shadow_pass_bind_group_layout: None,
        frame_uniform_buffer,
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
    let render_config = sync_viewport_renderer(world, &render_config, &renderer_settings);
    let shadows_requested = render_config.shadows_enabled;

    if let Some(renderer) = world.resource_mut::<Renderer>() {
        renderer.begin_frame();
    }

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

    // Lazily init pipeline if not yet created.
    if !world.has_resource::<RenderPipelineState>() {
        let gpu_ctx = match world.resource::<GpuContext>() {
            Some(ctx) => ctx,
            None => return,
        };
        let device = gpu_ctx.device.clone();
        let surface_format = gpu_ctx.surface_format;
        let pipeline_state = init_render_pipeline(&device, surface_format);
        world.insert_resource(pipeline_state);
    }

    // Gather camera data.
    let (view_proj, camera_inv_vp, camera_pos, clear_color, camera_near, camera_far) = {
        let mut query = QueryState::<(&Camera, &Transform)>::new(world);
        let results = query.collect(world);
        let (cam, cam_transform) = match results.into_iter().find(|(c, _)| c.is_active) {
            Some(pair) => pair,
            None => return,
        };

        let gpu_ctx = world.resource::<GpuContext>().unwrap();
        let aspect = gpu_ctx.aspect_ratio();
        let view = view_matrix(cam_transform);
        let proj = projection_matrix(&cam.projection, aspect);
        let view_proj = proj * view;
        let (near, far) = match cam.projection {
            Projection::Perspective { near, far, .. } => (near, far),
            Projection::Orthographic { near, far, .. } => (near, far),
        };
        (
            view_proj,
            view_proj.inverse(),
            cam_transform.translation,
            cam.clear_color,
            near,
            far,
        )
    };

    // Gather directional light data.
    let (light_dir, light_color, light_dir_vec3, light_casts_shadows) = {
        let mut query = QueryState::<(&DirectionalLight, &Transform)>::new(world);
        let results = query.collect(world);
        match results.into_iter().next() {
            Some((light, light_transform)) => {
                let dir = light_transform.forward();
                (
                    Vec4::new(dir.x, dir.y, dir.z, 0.0),
                    Vec4::new(
                        light.color[0],
                        light.color[1],
                        light.color[2],
                        light.intensity,
                    ),
                    dir,
                    light.shadows,
                )
            }
            None => (
                Vec4::new(0.0, -1.0, -0.5, 0.0),
                Vec4::new(1.0, 1.0, 1.0, 1.0),
                Vec3::new(0.0, -1.0, -0.5),
                false,
            ),
        }
    };
    let shadows_active = shadows_requested && light_casts_shadows;

    // Write frame uniforms.
    let frame_uniforms = FrameUniforms {
        view_proj: view_proj.to_cols_array_2d(),
        camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
        light_dir: light_dir.into(),
        light_color: light_color.into(),
        ambient: [0.15, 0.15, 0.2, 1.0],
    };

    let (device, queue, surface_format) = {
        let gpu_ctx = match world.resource::<GpuContext>() {
            Some(ctx) => ctx,
            None => return,
        };
        (
            gpu_ctx.device.clone(),
            gpu_ctx.queue.clone(),
            gpu_ctx.surface_format,
        )
    };

    if shadows_active && !world.has_resource::<CascadedShadowMap>() {
        let shadow_config = world
            .resource::<ShadowConfig>()
            .cloned()
            .unwrap_or_default();
        let shadow_map = CascadedShadowMap::new(&device, &shadow_config);
        world.insert_resource(shadow_map);
    }

    if shadows_active {
        if let Some(shadow_map) = world.resource_mut::<CascadedShadowMap>() {
            shadow_map.update(
                &queue,
                camera_inv_vp,
                camera_near,
                camera_far,
                light_dir_vec3,
            );
        }
    }

    if shadows_active {
        let needs_shadow_pipeline = world
            .resource::<RenderPipelineState>()
            .is_some_and(|state| {
                state.shadow_pipeline.is_none()
                    || state.shadow_depth_pipeline.is_none()
                    || state.shadow_pass_bind_group_layout.is_none()
            });
        if needs_shadow_pipeline {
            if let Some(shadow_map) = world.resource::<CascadedShadowMap>() {
                let shadow_layout = shadow_map.bind_group_layout.clone();
                let (frame_layout, object_layout) = {
                    let state = world.resource::<RenderPipelineState>().unwrap();
                    (
                        state.frame_bind_group_layout.clone(),
                        state.object_bind_group_layout.clone(),
                    )
                };
                let shadow_pipeline = create_render_pipeline(
                    &device,
                    surface_format,
                    &frame_layout,
                    &object_layout,
                    Some(&shadow_layout),
                    "fs_main_shadowed",
                );
                let shadow_pass_bind_group_layout =
                    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                        label: Some("shadow_pass_bind_group_layout"),
                        entries: &[wgpu::BindGroupLayoutEntry {
                            binding: 0,
                            visibility: wgpu::ShaderStages::VERTEX,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        }],
                    });
                let shadow_depth_pipeline = create_shadow_depth_pipeline(
                    &device,
                    &shadow_pass_bind_group_layout,
                    &object_layout,
                );
                if let Some(state) = world.resource_mut::<RenderPipelineState>() {
                    state.shadow_pipeline = Some(shadow_pipeline);
                    state.shadow_depth_pipeline = Some(shadow_depth_pipeline);
                    state.shadow_pass_bind_group_layout = Some(shadow_pass_bind_group_layout);
                }
            }
        }
    }

    let pipeline_state = world.resource::<RenderPipelineState>().unwrap();
    queue.write_buffer(
        &pipeline_state.frame_uniform_buffer,
        0,
        bytemuck::cast_slice(&[frame_uniforms]),
    );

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

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("render_encoder"),
    });

    // Create frame bind group.
    let pipeline_state = world.resource::<RenderPipelineState>().unwrap();
    let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("frame_bind_group"),
        layout: &pipeline_state.frame_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: pipeline_state.frame_uniform_buffer.as_entire_binding(),
        }],
    });

    // Collect draw calls: (mesh_name, model_matrix, base_color).
    let mut draw_calls: Vec<(String, Mat4, [f32; 4])> = Vec::new();
    {
        let mut query = QueryState::<(&MeshRenderer, &Transform)>::new(world);
        query.for_each(world, |(mr, transform)| {
            let base_color = [0.8, 0.8, 0.8, 1.0]; // Default grey if no material
            draw_calls.push((mr.mesh.clone(), transform.to_matrix(), base_color));
        });
    }

    {
        let gpu_ctx = world.resource::<GpuContext>().unwrap();
        let pipeline_state = world.resource::<RenderPipelineState>().unwrap();
        let mesh_storage = world.resource::<GpuMeshStorage>().unwrap();
        let shadow_map = if shadows_active {
            world.resource::<CascadedShadowMap>()
        } else {
            None
        };
        let use_shadows = shadows_active
            && pipeline_state.shadow_pipeline.is_some()
            && pipeline_state.shadow_depth_pipeline.is_some()
            && pipeline_state.shadow_pass_bind_group_layout.is_some()
            && shadow_map.is_some();

        if use_shadows {
            let shadow_pipeline = pipeline_state.shadow_depth_pipeline.as_ref().unwrap();
            let shadow_pass_bind_group_layout = pipeline_state
                .shadow_pass_bind_group_layout
                .as_ref()
                .unwrap();
            let shadow_map = shadow_map.unwrap();

            for (cascade_index, cascade_view) in shadow_map.cascade_views.iter().enumerate() {
                let shadow_uniforms = ShadowPassUniforms {
                    light_view_proj: shadow_map.cascade_matrices[cascade_index].to_cols_array_2d(),
                };
                let shadow_pass_buffer =
                    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("shadow_pass_uniform_buffer"),
                        contents: bytemuck::cast_slice(&[shadow_uniforms]),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
                let shadow_pass_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("shadow_pass_bind_group"),
                    layout: shadow_pass_bind_group_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: shadow_pass_buffer.as_entire_binding(),
                    }],
                });

                let mut shadow_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow_depth_pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: cascade_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });

                shadow_pass.set_pipeline(shadow_pipeline);
                shadow_pass.set_bind_group(0, &shadow_pass_bind_group, &[]);

                for (mesh_name, model, base_color) in &draw_calls {
                    let gpu_mesh = match mesh_storage.meshes.get(mesh_name.as_str()) {
                        Some(m) => m,
                        None => continue,
                    };

                    let (_obj_buffer, obj_bind_group) = create_object_bind_group(
                        &device,
                        &pipeline_state.object_bind_group_layout,
                        model,
                        *base_color,
                    );
                    shadow_pass.set_bind_group(1, &obj_bind_group, &[]);
                    shadow_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
                    shadow_pass.set_index_buffer(
                        gpu_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    shadow_pass.draw_indexed(0..gpu_mesh.num_indices, 0, 0..1);
                }
            }
        }

        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forward_pbr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: clear_color[0] as f64,
                        g: clear_color[1] as f64,
                        b: clear_color[2] as f64,
                        a: clear_color[3] as f64,
                    }),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &gpu_ctx.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });

        let pipeline = if use_shadows {
            pipeline_state
                .shadow_pipeline
                .as_ref()
                .unwrap_or(&pipeline_state.pipeline)
        } else {
            &pipeline_state.pipeline
        };
        render_pass.set_pipeline(pipeline);
        render_pass.set_bind_group(0, &frame_bind_group, &[]);
        if use_shadows {
            if let Some(shadow_map) = shadow_map {
                render_pass.set_bind_group(2, &shadow_map.bind_group, &[]);
            }
        }

        for (mesh_name, model, base_color) in &draw_calls {
            let gpu_mesh = match mesh_storage.meshes.get(mesh_name.as_str()) {
                Some(m) => m,
                None => continue,
            };

            let (_obj_buffer, obj_bind_group) = create_object_bind_group(
                &device,
                &pipeline_state.object_bind_group_layout,
                model,
                *base_color,
            );

            render_pass.set_bind_group(1, &obj_bind_group, &[]);
            render_pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
            render_pass
                .set_index_buffer(gpu_mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            render_pass.draw_indexed(0..gpu_mesh.num_indices, 0, 0..1);
        }
    }

    queue.submit(std::iter::once(encoder.finish()));
    output.present();
}
