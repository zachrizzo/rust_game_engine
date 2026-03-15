//! Render system — builds and submits GPU draw commands each frame.

use wgpu::util::DeviceExt;

use crate::camera::{Camera, projection_matrix, view_matrix};
use crate::gpu_mesh::GpuMeshStorage;
use crate::light::DirectionalLight;
use crate::mesh::MeshRenderer;
use crate::mesh::Vertex;
use forge_ecs::{QueryState, World};
use forge_math::Transform;
use forge_render_backend::GpuContext;
use glam::{Mat4, Vec4};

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
    pub frame_bind_group_layout: wgpu::BindGroupLayout,
    pub object_bind_group_layout: wgpu::BindGroupLayout,
    pub frame_uniform_buffer: wgpu::Buffer,
}

/// Shader source embedded at compile time.
const SHADER_SRC: &str = include_str!("../../../assets/shaders/forward_pbr.wgsl");

/// Initialize the render pipeline, bind group layouts, and frame uniform buffer.
pub fn init_render_pipeline(
    device: &wgpu::Device,
    surface_format: wgpu::TextureFormat,
) -> RenderPipelineState {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forward_pbr_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADER_SRC.into()),
    });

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

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forward_pbr_pipeline_layout"),
        bind_group_layouts: &[&frame_bind_group_layout, &object_bind_group_layout],
        immediate_size: 0,
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
            entry_point: Some("fs_main"),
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
        multiview_mask: None,
    });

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
        frame_bind_group_layout,
        object_bind_group_layout,
        frame_uniform_buffer,
    }
}

/// Main render system — called once per frame.
pub fn render_system(world: &mut World) {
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
    let (view_proj, camera_pos) = {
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
        (proj * view, cam_transform.translation)
    };

    // Gather directional light data.
    let (light_dir, light_color) = {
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
                )
            }
            None => (
                Vec4::new(0.0, -1.0, -0.5, 0.0),
                Vec4::new(1.0, 1.0, 1.0, 1.0),
            ),
        }
    };

    // Write frame uniforms.
    let frame_uniforms = FrameUniforms {
        view_proj: view_proj.to_cols_array_2d(),
        camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
        light_dir: light_dir.into(),
        light_color: light_color.into(),
        ambient: [0.15, 0.15, 0.2, 1.0],
    };

    let gpu_ctx = match world.resource::<GpuContext>() {
        Some(ctx) => ctx,
        None => return,
    };
    let queue = gpu_ctx.queue.clone();
    let device = gpu_ctx.device.clone();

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

        let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("forward_pbr_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color {
                        r: 0.02,
                        g: 0.02,
                        b: 0.05,
                        a: 1.0,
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
            multiview_mask: None,
        });

        render_pass.set_pipeline(&pipeline_state.pipeline);
        render_pass.set_bind_group(0, &frame_bind_group, &[]);

        for (mesh_name, model, base_color) in &draw_calls {
            let gpu_mesh = match mesh_storage.meshes.get(mesh_name.as_str()) {
                Some(m) => m,
                None => continue,
            };

            let normal_matrix = model.inverse().transpose();
            let obj_uniforms = ObjectUniforms {
                model: model.to_cols_array_2d(),
                normal_matrix: normal_matrix.to_cols_array_2d(),
                base_color: *base_color,
                material_params: [0.0, 0.5, 0.0, 0.0], // default: non-metallic, mid roughness
            };

            let obj_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("object_uniform_buffer"),
                contents: bytemuck::cast_slice(&[obj_uniforms]),
                usage: wgpu::BufferUsages::UNIFORM,
            });

            let obj_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("object_bind_group"),
                layout: &pipeline_state.object_bind_group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: obj_buffer.as_entire_binding(),
                }],
            });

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
