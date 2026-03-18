//! Frame renderer — orchestrates shadow, HDR forward, and tonemap passes.
//!
//! This module extracts the core rendering pipeline from the editor into a
//! reusable struct that both the standalone renderer and the editor can share.

use wgpu::util::DeviceExt;

use crate::camera::{Camera, projection_matrix, view_matrix};
use crate::gpu_mesh::GpuMeshStorage;
use crate::light::DirectionalLight;
use crate::mesh::{MeshRenderer, Vertex};
use crate::shadows::{CascadedShadowMap, ShadowConfig, ShadowPassUniforms, SHADOW_SHADER_SRC};
use forge_ecs::{QueryState, World};
use forge_math::Transform;
use glam::{Mat4, Vec3};

// ---------------------------------------------------------------------------
// Shader sources
// ---------------------------------------------------------------------------

/// Forward PBR shader (the same one used by render_system.rs).
const FORWARD_PBR_SRC: &str = include_str!("../../../assets/shaders/forward_pbr.wgsl");

/// Fullscreen tonemap shader — HDR → sRGB.
const TONEMAP_SRC: &str = r#"
@group(0) @binding(0) var hdr_texture: texture_2d<f32>;
@group(0) @binding(1) var hdr_sampler: sampler;

struct TonemapParams {
    exposure: f32,
    gamma: f32,
    tone_op: u32,
    _pad: u32,
};
@group(0) @binding(2) var<uniform> params: TonemapParams;

fn aces_filmic(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3(0.0), vec3(1.0));
}

@vertex
fn vs_tonemap(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_tonemap(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(hdr_texture));
    var color = textureSample(hdr_texture, hdr_sampler, uv).rgb;

    color = color * params.exposure;

    if params.tone_op == 0u {
        color = aces_filmic(color);
    } else if params.tone_op == 1u {
        color = color / (color + vec3(1.0));
    }

    color = pow(color, vec3(1.0 / params.gamma));

    return vec4<f32>(color, 1.0);
}
"#;

/// TAA resolve shader — blends current frame with history using neighborhood clamping.
const TAA_SRC: &str = r#"
@group(0) @binding(0) var current_frame: texture_2d<f32>;
@group(0) @binding(1) var history_frame: texture_2d<f32>;
@group(0) @binding(2) var taa_sampler: sampler;

struct TaaParams {
    current_weight: f32,
    frame_index: u32,
    _pad0: u32,
    _pad1: u32,
};
@group(0) @binding(3) var<uniform> params: TaaParams;

fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        0.25 * c.r + 0.5 * c.g + 0.25 * c.b,
        0.5 * c.r - 0.5 * c.b,
        -0.25 * c.r + 0.5 * c.g - 0.25 * c.b
    );
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    return vec3(
        c.x + c.y - c.z,
        c.x + c.z,
        c.x - c.y - c.z
    );
}

@vertex
fn vs_taa(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_taa(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<f32>(textureDimensions(current_frame));
    let uv = pos.xy / dims;
    let texel = vec2<i32>(pos.xy);

    let current = textureLoad(current_frame, texel, 0).rgb;
    let history = textureSample(history_frame, taa_sampler, uv).rgb;

    var min_c = rgb_to_ycocg(current);
    var max_c = min_c;
    for (var dy: i32 = -1; dy <= 1; dy++) {
        for (var dx: i32 = -1; dx <= 1; dx++) {
            let s = textureLoad(current_frame, texel + vec2(dx, dy), 0).rgb;
            let ycocg = rgb_to_ycocg(s);
            min_c = min(min_c, ycocg);
            max_c = max(max_c, ycocg);
        }
    }

    let history_ycocg = rgb_to_ycocg(history);
    let clamped = ycocg_to_rgb(clamp(history_ycocg, min_c, max_c));
    let result = mix(clamped, current, params.current_weight);
    return vec4(result, 1.0);
}
"#;

/// Bloom extract + blur shader (shared entry points).
const BLOOM_SRC: &str = r#"
struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size_x: f32,
    texel_size_y: f32,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var src_samp: sampler;
@group(0) @binding(2) var<uniform> params: BloomParams;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

@fragment
fn fs_extract(in: VsOut) -> @location(0) vec4<f32> {
    let color = textureSample(src, src_samp, in.uv).rgb;
    let lum = luminance(color);
    let contribution = max(lum - params.threshold, 0.0);
    let bloom_color = color * (contribution / max(lum, 0.001));
    return vec4<f32>(bloom_color, 1.0);
}

@fragment
fn fs_blur(in: VsOut) -> @location(0) vec4<f32> {
    let tex_offset = vec2<f32>(params.texel_size_x, params.texel_size_y);
    var result = textureSample(src, src_samp, in.uv).rgb * 0.227;
    result += textureSample(src, src_samp, in.uv + tex_offset * 1.0).rgb * 0.194;
    result += textureSample(src, src_samp, in.uv - tex_offset * 1.0).rgb * 0.194;
    result += textureSample(src, src_samp, in.uv + tex_offset * 2.0).rgb * 0.122;
    result += textureSample(src, src_samp, in.uv - tex_offset * 2.0).rgb * 0.122;
    result += textureSample(src, src_samp, in.uv + tex_offset * 3.0).rgb * 0.054;
    result += textureSample(src, src_samp, in.uv - tex_offset * 3.0).rgb * 0.054;
    result += textureSample(src, src_samp, in.uv + tex_offset * 4.0).rgb * 0.016;
    result += textureSample(src, src_samp, in.uv - tex_offset * 4.0).rgb * 0.016;
    return vec4<f32>(result, 1.0);
}
"#;

/// Bloom composite shader — blends scene + bloom.
const BLOOM_COMPOSITE_SRC: &str = r#"
struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size_x: f32,
    texel_size_y: f32,
};

@group(0) @binding(0) var scene_tex: texture_2d<f32>;
@group(0) @binding(1) var scene_samp: sampler;
@group(0) @binding(2) var<uniform> params: BloomParams;
@group(0) @binding(3) var bloom_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VsOut {
    var out: VsOut;
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    out.position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return out;
}

@fragment
fn fs_composite(in: VsOut) -> @location(0) vec4<f32> {
    let scene = textureSample(scene_tex, scene_samp, in.uv).rgb;
    let bloom = textureSample(bloom_tex, scene_samp, in.uv).rgb;
    let result = scene + bloom * params.intensity;
    return vec4<f32>(result, 1.0);
}
"#;

// ---------------------------------------------------------------------------
// GPU uniform structs
// ---------------------------------------------------------------------------

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameUniforms {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    light_dir: [f32; 4],
    light_color: [f32; 4],
    ambient: [f32; 4],
    light_view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct ObjectUniforms {
    model: [[f32; 4]; 4],
    normal_matrix: [[f32; 4]; 4],
    base_color: [f32; 4],
    material_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct TonemapParams {
    exposure: f32,
    gamma: f32,
    tone_op: u32,
    _pad: u32,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct TaaParams {
    current_weight: f32,
    frame_index: u32,
    _pad0: u32,
    _pad1: u32,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct BloomParams {
    threshold: f32,
    intensity: f32,
    texel_size_x: f32,
    texel_size_y: f32,
}

// ---------------------------------------------------------------------------
// HDR render target
// ---------------------------------------------------------------------------

/// HDR colour + depth + G-buffer textures used as the intermediate render target.
pub struct HdrRenderTarget {
    pub color_tex: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    pub depth_tex: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
    /// Normal (RGB) + roughness (A) — Rgba16Float, location(1)
    pub normal_roughness_tex: wgpu::Texture,
    pub normal_roughness_view: wgpu::TextureView,
    /// Motion vectors (RG) — Rg16Float, location(2)
    pub motion_tex: wgpu::Texture,
    pub motion_view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl HdrRenderTarget {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);

        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr_color"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&Default::default());

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hdr_depth"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&Default::default());

        let normal_roughness_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gbuf_normal_roughness"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let normal_roughness_view = normal_roughness_tex.create_view(&Default::default());

        let motion_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gbuf_motion_vectors"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let motion_view = motion_tex.create_view(&Default::default());

        Self {
            color_tex,
            color_view,
            depth_tex,
            depth_view,
            normal_roughness_tex,
            normal_roughness_view,
            motion_tex,
            motion_view,
            width: w,
            height: h,
        }
    }

    /// Recreate textures if the size changed. Returns `true` if recreated.
    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) -> bool {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return false;
        }
        *self = Self::new(device, w, h);
        true
    }
}

// ---------------------------------------------------------------------------
// Tonemap pass
// ---------------------------------------------------------------------------

/// GPU resources for the fullscreen HDR → LDR tonemap resolve.
struct TonemapPass {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params_buffer: wgpu::Buffer,
}

impl TonemapPass {
    fn new(device: &wgpu::Device, output_format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tonemap_shader"),
            source: wgpu::ShaderSource::Wgsl(TONEMAP_SRC.into()),
        });

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("tonemap_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });

        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("tonemap_pl"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tonemap_pipe"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_tonemap"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_tonemap"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: output_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tonemap_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tonemap_params"),
            size: std::mem::size_of::<TonemapParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        Self {
            pipeline,
            bind_group_layout,
            sampler,
            params_buffer,
        }
    }

    fn make_bind_group(
        &self,
        device: &wgpu::Device,
        hdr_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tonemap_bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(hdr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.params_buffer.as_entire_binding(),
                },
            ],
        })
    }
}

// ---------------------------------------------------------------------------
// TAA pass
// ---------------------------------------------------------------------------

/// GPU resources for temporal anti-aliasing resolve.
struct TaaPass {
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params_buffer: wgpu::Buffer,
    // Double-buffered history
    history_tex: wgpu::Texture,
    history_view: wgpu::TextureView,
    output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,
    frame_index: u32,
    width: u32,
    height: u32,
}

impl TaaPass {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("taa_shader"),
            source: wgpu::ShaderSource::Wgsl(TAA_SRC.into()),
        });

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("taa_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });

        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("taa_pl"),
                bind_group_layouts: &[&bind_group_layout],
                push_constant_ranges: &[],
            });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("taa_pipe"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_taa"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_taa"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            cache: None,
            multiview: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("taa_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("taa_params"),
            size: std::mem::size_of::<TaaParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (history_tex, history_view, output_tex, output_view) =
            Self::make_rts(device, width, height);

        Self {
            pipeline,
            bind_group_layout,
            sampler,
            params_buffer,
            history_tex,
            history_view,
            output_tex,
            output_view,
            frame_index: 0,
            width,
            height,
        }
    }

    fn make_rts(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        let make = |label| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let (ht, hv) = make("taa_history");
        let (ot, ov) = make("taa_output");
        (ht, hv, ot, ov)
    }

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        let (ht, hv, ot, ov) = Self::make_rts(device, w, h);
        self.history_tex = ht;
        self.history_view = hv;
        self.output_tex = ot;
        self.output_view = ov;
        self.width = w;
        self.height = h;
        self.frame_index = 0;
    }
}

// ---------------------------------------------------------------------------
// Bloom pass
// ---------------------------------------------------------------------------

/// GPU resources for the bloom post-process (extract + blur + composite).
struct BloomPass {
    extract_pipeline: wgpu::RenderPipeline,
    blur_pipeline: wgpu::RenderPipeline,
    composite_pipeline: wgpu::RenderPipeline,
    bloom_bgl: wgpu::BindGroupLayout,
    composite_bgl: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params_buffer: wgpu::Buffer,
    // Ping-pong bloom textures (half resolution)
    tex_a: wgpu::Texture,
    view_a: wgpu::TextureView,
    tex_b: wgpu::Texture,
    view_b: wgpu::TextureView,
    // Copy of scene for composite (can't read+write same texture)
    scene_copy_tex: wgpu::Texture,
    scene_copy_view: wgpu::TextureView,
    width: u32,
    height: u32,
}

impl BloomPass {
    fn new(
        device: &wgpu::Device,
        output_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let bloom_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_shader"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_SRC.into()),
        });
        let composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom_composite_shader"),
            source: wgpu::ShaderSource::Wgsl(BLOOM_COMPOSITE_SRC.into()),
        });

        let bloom_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom_composite_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        // Extract + blur share a pipeline layout
        let bloom_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom_pl"),
            bind_group_layouts: &[&bloom_bgl],
            push_constant_ranges: &[],
        });

        let make_pipe = |label, entry, layout: &wgpu::PipelineLayout, module: &wgpu::ShaderModule, fmt| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some("vs"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: fmt,
                        blend: Some(wgpu::BlendState::REPLACE),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                cache: None,
                multiview: None,
            })
        };

        let bloom_fmt = wgpu::TextureFormat::Bgra8UnormSrgb; // same as output
        let extract_pipeline = make_pipe(
            "bloom_extract",
            "fs_extract",
            &bloom_pl,
            &bloom_shader,
            bloom_fmt,
        );
        let blur_pipeline = make_pipe(
            "bloom_blur",
            "fs_blur",
            &bloom_pl,
            &bloom_shader,
            bloom_fmt,
        );

        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom_composite_pl"),
            bind_group_layouts: &[&composite_bgl],
            push_constant_ranges: &[],
        });
        let composite_pipeline = make_pipe(
            "bloom_composite",
            "fs_composite",
            &composite_pl,
            &composite_shader,
            output_format,
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bloom_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bloom_params"),
            size: std::mem::size_of::<BloomParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let (tex_a, view_a, tex_b, view_b, scene_copy_tex, scene_copy_view) =
            Self::make_rts(device, width, height, output_format);

        Self {
            extract_pipeline,
            blur_pipeline,
            composite_pipeline,
            bloom_bgl,
            composite_bgl,
            sampler,
            params_buffer,
            tex_a,
            view_a,
            tex_b,
            view_b,
            scene_copy_tex,
            scene_copy_view,
            width,
            height,
        }
    }

    fn make_rts(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) -> (
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
        wgpu::Texture,
        wgpu::TextureView,
    ) {
        let bw = (width / 2).max(1);
        let bh = (height / 2).max(1);
        let make_bloom = |label| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: bw,
                    height: bh,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8UnormSrgb,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = t.create_view(&Default::default());
            (t, v)
        };
        let (ta, va) = make_bloom("bloom_a");
        let (tb, vb) = make_bloom("bloom_b");

        let w = width.max(1);
        let h = height.max(1);
        let scene_copy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("scene_copy"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: output_format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let scene_copy_view = scene_copy_tex.create_view(&Default::default());

        (ta, va, tb, vb, scene_copy_tex, scene_copy_view)
    }

    fn resize(
        &mut self,
        device: &wgpu::Device,
        width: u32,
        height: u32,
        output_format: wgpu::TextureFormat,
    ) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        let (ta, va, tb, vb, sc, scv) = Self::make_rts(device, w, h, output_format);
        self.tex_a = ta;
        self.view_a = va;
        self.tex_b = tb;
        self.view_b = vb;
        self.scene_copy_tex = sc;
        self.scene_copy_view = scv;
        self.width = w;
        self.height = h;
    }
}

// ---------------------------------------------------------------------------
// Hi-Z depth mip chain
// ---------------------------------------------------------------------------

/// Shader that copies a depth texture to R32Float mip 0.
const DEPTH_COPY_SRC: &str = r#"
@group(0) @binding(0) var depth_tex: texture_depth_2d;
@group(0) @binding(1) var depth_samp: sampler;

@vertex
fn vs_depth_copy(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_depth_copy(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(depth_tex));
    let d = textureSample(depth_tex, depth_samp, uv);
    return vec4<f32>(d, 0.0, 0.0, 1.0);
}
"#;

/// Compute shader source for hierarchical depth downsampling.
const DEPTH_DOWNSAMPLE_SRC: &str =
    include_str!("../../../assets/shaders/postprocess/depth_downsample.wgsl");

/// Hi-Z pyramid: R32Float texture with mip chain for accelerated ray marching.
pub struct HiZPass {
    /// R32Float texture with full mip chain.
    pub hiz_texture: wgpu::Texture,
    /// One view per mip level.
    pub mip_views: Vec<wgpu::TextureView>,
    /// Render pipeline to copy Depth32Float → R32Float mip 0.
    depth_copy_pipeline: wgpu::RenderPipeline,
    depth_copy_bgl: wgpu::BindGroupLayout,
    depth_copy_sampler: wgpu::Sampler,
    /// Compute pipeline for mip downsampling.
    downsample_pipeline: wgpu::ComputePipeline,
    downsample_bgl: wgpu::BindGroupLayout,
    params_buffer: wgpu::Buffer,
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct DownsampleParams {
    input_size: [f32; 2],
    _pad: [f32; 2],
}

impl HiZPass {
    fn mip_count_for(w: u32, h: u32) -> u32 {
        let max_dim = w.max(h);
        (max_dim as f32).log2().floor() as u32 + 1
    }

    fn create_hiz_texture(
        device: &wgpu::Device,
        w: u32,
        h: u32,
        mip_count: u32,
    ) -> (wgpu::Texture, Vec<wgpu::TextureView>) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("hiz_texture"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: mip_count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::STORAGE_BINDING,
            view_formats: &[],
        });

        let views: Vec<wgpu::TextureView> = (0..mip_count)
            .map(|mip| {
                tex.create_view(&wgpu::TextureViewDescriptor {
                    label: Some(&format!("hiz_mip_{mip}")),
                    base_mip_level: mip,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();

        (tex, views)
    }

    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        let mip_count = Self::mip_count_for(w, h);
        let (hiz_texture, mip_views) = Self::create_hiz_texture(device, w, h, mip_count);

        // Depth copy pipeline: Depth32Float → R32Float mip 0
        let depth_copy_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("depth_copy_shader"),
            source: wgpu::ShaderSource::Wgsl(DEPTH_COPY_SRC.into()),
        });

        let depth_copy_bgl =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("depth_copy_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            });

        let depth_copy_pl =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("depth_copy_pl"),
                bind_group_layouts: &[&depth_copy_bgl],
                push_constant_ranges: &[],
            });

        let depth_copy_pipeline =
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("depth_copy_pipe"),
                layout: Some(&depth_copy_pl),
                vertex: wgpu::VertexState {
                    module: &depth_copy_shader,
                    entry_point: Some("vs_depth_copy"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &depth_copy_shader,
                    entry_point: Some("fs_depth_copy"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::R32Float,
                        blend: None,
                        write_mask: wgpu::ColorWrites::RED,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                cache: None,
                multiview: None,
            });

        let depth_copy_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("depth_copy_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });

        // Compute downsample pipeline
        let downsample_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("depth_downsample_shader"),
            source: wgpu::ShaderSource::Wgsl(DEPTH_DOWNSAMPLE_SRC.into()),
        });

        let downsample_bgl =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("depth_downsample_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: false },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::StorageTexture {
                            access: wgpu::StorageTextureAccess::WriteOnly,
                            format: wgpu::TextureFormat::R32Float,
                            view_dimension: wgpu::TextureViewDimension::D2,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::COMPUTE,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });

        let downsample_pl =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("depth_downsample_pl"),
                bind_group_layouts: &[&downsample_bgl],
                push_constant_ranges: &[],
            });

        let downsample_pipeline =
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some("depth_downsample_pipe"),
                layout: Some(&downsample_pl),
                module: &downsample_shader,
                entry_point: Some("depth_downsample"),
                compilation_options: Default::default(),
                cache: None,
            });

        let params_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("downsample_params"),
            contents: bytemuck::bytes_of(&DownsampleParams {
                input_size: [w as f32, h as f32],
                _pad: [0.0; 2],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            hiz_texture,
            mip_views,
            depth_copy_pipeline,
            depth_copy_bgl,
            depth_copy_sampler,
            downsample_pipeline,
            downsample_bgl,
            params_buffer,
            width: w,
            height: h,
            mip_count,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        let mip_count = Self::mip_count_for(w, h);
        let (tex, views) = Self::create_hiz_texture(device, w, h, mip_count);
        self.hiz_texture = tex;
        self.mip_views = views;
        self.width = w;
        self.height = h;
        self.mip_count = mip_count;
    }

    /// Generate the full Hi-Z mip chain from the given depth texture view.
    pub fn generate(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        depth_view: &wgpu::TextureView,
    ) {
        // Step 1: Copy depth → mip 0 via fullscreen render pass
        {
            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("depth_copy_bg"),
                layout: &self.depth_copy_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(depth_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.depth_copy_sampler),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("depth_copy_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.mip_views[0],
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.depth_copy_pipeline);
            pass.set_bind_group(0, &bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Step 2: Downsample each mip level via compute
        if self.mip_count < 2 {
            return;
        }

        let mut input_w = self.width;
        let mut input_h = self.height;

        for mip in 1..self.mip_count {
            let params = DownsampleParams {
                input_size: [input_w as f32, input_h as f32],
                _pad: [0.0; 2],
            };
            queue.write_buffer(&self.params_buffer, 0, bytemuck::bytes_of(&params));

            let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("hiz_downsample_bg_mip{mip}")),
                layout: &self.downsample_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(
                            &self.mip_views[(mip - 1) as usize],
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(
                            &self.mip_views[mip as usize],
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.params_buffer.as_entire_binding(),
                    },
                ],
            });

            let output_w = (input_w / 2).max(1);
            let output_h = (input_h / 2).max(1);
            let workgroups_x = (output_w + 7) / 8;
            let workgroups_y = (output_h + 7) / 8;

            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(&format!("hiz_downsample_mip{mip}")),
                ..Default::default()
            });
            cpass.set_pipeline(&self.downsample_pipeline);
            cpass.set_bind_group(0, &bg, &[]);
            cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);

            input_w = output_w;
            input_h = output_h;
        }
    }
}

// ---------------------------------------------------------------------------
// Screen-Space Reflections (SSR) pass
// ---------------------------------------------------------------------------

/// SSR compute shader source.
const SSR_COMPUTE_SRC: &str =
    include_str!("../../../assets/shaders/postprocess/ssr.wgsl");

/// Fullscreen SSR composite shader — outputs SSR contribution for additive blending.
const SSR_COMPOSITE_SRC: &str = r#"
@group(0) @binding(0) var ssr_tex: texture_2d<f32>;
@group(0) @binding(1) var nr_tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

@vertex
fn vs_ssr_composite(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_ssr_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(ssr_tex));
    let ssr = textureSample(ssr_tex, samp, uv);
    let nr = textureSample(nr_tex, samp, uv);

    let roughness = nr.w;

    // Approximate Fresnel: F0 = 0.04 for dielectrics
    let NdotV = max(1.0 - roughness, 0.04);
    let fresnel = 0.04 + (1.0 - 0.04) * pow(1.0 - NdotV, 5.0);

    let reflection = ssr.rgb * ssr.a * fresnel;
    return vec4<f32>(reflection, 0.0);
}
"#;

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct SsrParams {
    inv_proj: [[f32; 4]; 4],
    proj: [[f32; 4]; 4],
    resolution: [f32; 2],
    max_steps: u32,
    max_distance: f32,
    thickness: f32,
    stride: f32,
    roughness_threshold: f32,
    _pad: f32,
}

/// GPU resources for the SSR compute + composite pass.
struct SsrPass {
    compute_pipeline: wgpu::ComputePipeline,
    compute_bgl: wgpu::BindGroupLayout,
    composite_pipeline: wgpu::RenderPipeline,
    composite_bgl: wgpu::BindGroupLayout,
    params_buffer: wgpu::Buffer,
    /// SSR output texture (Rgba16Float, same size as scene).
    output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    width: u32,
    height: u32,
}

impl SsrPass {
    fn create_output(
        device: &wgpu::Device,
        w: u32,
        h: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ssr_output"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    }

    fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);

        // Compute pipeline
        let compute_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssr_compute_shader"),
            source: wgpu::ShaderSource::Wgsl(SSR_COMPUTE_SRC.into()),
        });

        let compute_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssr_compute_bgl"),
            entries: &[
                // binding 0: SSR params uniform
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 1: Hi-Z depth texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 2: Normal+roughness texture
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 3: HDR color texture
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 4: SSR output (storage texture)
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // binding 5: linear sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let compute_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssr_compute_pl"),
            bind_group_layouts: &[&compute_bgl],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("ssr_compute_pipe"),
            layout: Some(&compute_pl),
            module: &compute_shader,
            entry_point: Some("ssr_trace"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Composite pipeline
        let composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssr_composite_shader"),
            source: wgpu::ShaderSource::Wgsl(SSR_COMPOSITE_SRC.into()),
        });

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssr_composite_bgl"),
            entries: &[
                // binding 0: SSR output texture
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 1: Normal+roughness texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 2: sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssr_composite_pl"),
            bind_group_layouts: &[&composite_bgl],
            push_constant_ranges: &[],
        });

        // Additive blend: src + dst (SSR contribution added on top of scene)
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };

        let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssr_composite_pipe"),
            layout: Some(&composite_pl),
            vertex: wgpu::VertexState {
                module: &composite_shader,
                entry_point: Some("vs_ssr_composite"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &composite_shader,
                entry_point: Some("fs_ssr_composite"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(additive_blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            cache: None,
            multiview: None,
        });

        let params_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ssr_params"),
            contents: bytemuck::bytes_of(&SsrParams {
                inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
                proj: Mat4::IDENTITY.to_cols_array_2d(),
                resolution: [w as f32, h as f32],
                max_steps: 64,
                max_distance: 100.0,
                thickness: 0.1,
                stride: 2.0,
                roughness_threshold: 0.5,
                _pad: 0.0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let (output_tex, output_view) = Self::create_output(device, w, h);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ssr_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            compute_pipeline,
            compute_bgl,
            composite_pipeline,
            composite_bgl,
            params_buffer,
            output_tex,
            output_view,
            sampler,
            width: w,
            height: h,
        }
    }

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        let (tex, view) = Self::create_output(device, w, h);
        self.output_tex = tex;
        self.output_view = view;
        self.width = w;
        self.height = h;
    }
}

// ---------------------------------------------------------------------------
// Screen-Space Diffuse GI (SSGI) pass
// ---------------------------------------------------------------------------

/// SSGI compute shader source.
const SSGI_COMPUTE_SRC: &str =
    include_str!("../../../assets/shaders/postprocess/ssgi.wgsl");

/// Fullscreen SSGI composite shader — outputs diffuse indirect for additive blending.
const SSGI_COMPOSITE_SRC: &str = r#"
@group(0) @binding(0) var ssgi_tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@vertex
fn vs_ssgi_composite(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((vi << 1u) & 2u), f32(vi & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_ssgi_composite(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy / vec2<f32>(textureDimensions(ssgi_tex));
    let gi = textureSample(ssgi_tex, samp, uv).rgb;
    return vec4<f32>(gi, 0.0);
}
"#;

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct SsgiParams {
    inv_proj: [[f32; 4]; 4],
    proj: [[f32; 4]; 4],
    resolution: [f32; 2],
    max_steps: u32,
    max_distance: f32,
    thickness: f32,
    num_directions: u32,
    intensity: f32,
    frame_index: u32,
}

/// GPU resources for the SSGI compute + composite pass.
struct SsgiPass {
    compute_pipeline: wgpu::ComputePipeline,
    compute_bgl: wgpu::BindGroupLayout,
    composite_pipeline: wgpu::RenderPipeline,
    composite_bgl: wgpu::BindGroupLayout,
    params_buffer: wgpu::Buffer,
    output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    frame_index: u32,
    width: u32,
    height: u32,
}

impl SsgiPass {
    fn create_output(
        device: &wgpu::Device,
        w: u32,
        h: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ssgi_output"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    }

    fn new(device: &wgpu::Device, color_format: wgpu::TextureFormat, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);

        let compute_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssgi_compute_shader"),
            source: wgpu::ShaderSource::Wgsl(SSGI_COMPUTE_SRC.into()),
        });

        let compute_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssgi_compute_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let compute_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssgi_compute_pl"),
            bind_group_layouts: &[&compute_bgl],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("ssgi_compute_pipe"),
            layout: Some(&compute_pl),
            module: &compute_shader,
            entry_point: Some("ssgi_trace"),
            compilation_options: Default::default(),
            cache: None,
        });

        // Composite pipeline (additive blend)
        let composite_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ssgi_composite_shader"),
            source: wgpu::ShaderSource::Wgsl(SSGI_COMPOSITE_SRC.into()),
        });

        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ssgi_composite_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ssgi_composite_pl"),
            bind_group_layouts: &[&composite_bgl],
            push_constant_ranges: &[],
        });

        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };

        let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ssgi_composite_pipe"),
            layout: Some(&composite_pl),
            vertex: wgpu::VertexState {
                module: &composite_shader,
                entry_point: Some("vs_ssgi_composite"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &composite_shader,
                entry_point: Some("fs_ssgi_composite"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(additive_blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            cache: None,
            multiview: None,
        });

        let params_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ssgi_params"),
            contents: bytemuck::bytes_of(&SsgiParams {
                inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
                proj: Mat4::IDENTITY.to_cols_array_2d(),
                resolution: [w as f32, h as f32],
                max_steps: 16,
                max_distance: 10.0,
                thickness: 0.3,
                num_directions: 4,
                intensity: 1.0,
                frame_index: 0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let (output_tex, output_view) = Self::create_output(device, w, h);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ssgi_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            compute_pipeline,
            compute_bgl,
            composite_pipeline,
            composite_bgl,
            params_buffer,
            output_tex,
            output_view,
            sampler,
            frame_index: 0,
            width: w,
            height: h,
        }
    }

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        let (tex, view) = Self::create_output(device, w, h);
        self.output_tex = tex;
        self.output_view = view;
        self.width = w;
        self.height = h;
    }
}

// ---------------------------------------------------------------------------
// Software SDF ray tracing pass
// ---------------------------------------------------------------------------

/// SDF trace compute shader source.
const SDF_TRACE_SRC: &str =
    include_str!("../../../assets/shaders/postprocess/sdf_trace.wgsl");

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct SdfTraceParams {
    camera_pos: [f32; 4],
    ray_dir_tl: [f32; 4],
    ray_dir_tr: [f32; 4],
    ray_dir_bl: [f32; 4],
    ray_dir_br: [f32; 4],
    resolution: [f32; 2],
    max_steps: u32,
    max_distance: f32,
    num_instances: u32,
    num_cards: u32,
    sdf_atlas_res: u32,
    _pad: u32,
}

/// GPU resources for software SDF ray tracing.
///
/// The compute pipeline and bind group layout are ready; actual dispatch occurs
/// when the trace scene provides populated SDF atlas and instance data.
#[allow(dead_code)]
struct SdfTracePass {
    compute_pipeline: wgpu::ComputePipeline,
    compute_bgl: wgpu::BindGroupLayout,
    params_buffer: wgpu::Buffer,
    /// Output radiance texture (Rgba16Float).
    output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    width: u32,
    height: u32,
}

impl SdfTracePass {
    fn create_output(
        device: &wgpu::Device,
        w: u32,
        h: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sdf_trace_output"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&Default::default());
        (tex, view)
    }

    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let w = width.max(1);
        let h = height.max(1);

        let compute_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sdf_trace_shader"),
            source: wgpu::ShaderSource::Wgsl(SDF_TRACE_SRC.into()),
        });

        let compute_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sdf_trace_bgl"),
            entries: &[
                // binding 0: trace params
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 1: SDF atlas 3D texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 2: SDF instance buffer
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 3: surface cache atlas
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                // binding 4: surface card data
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // binding 5: output radiance
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                // binding 6: linear sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let compute_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sdf_trace_pl"),
            bind_group_layouts: &[&compute_bgl],
            push_constant_ranges: &[],
        });

        let compute_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("sdf_trace_pipe"),
            layout: Some(&compute_pl),
            module: &compute_shader,
            entry_point: Some("sdf_trace_main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let params_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sdf_trace_params"),
            contents: bytemuck::bytes_of(&SdfTraceParams {
                camera_pos: [0.0; 4],
                ray_dir_tl: [0.0; 4],
                ray_dir_tr: [0.0; 4],
                ray_dir_bl: [0.0; 4],
                ray_dir_br: [0.0; 4],
                resolution: [w as f32, h as f32],
                max_steps: 64,
                max_distance: 200.0,
                num_instances: 0,
                num_cards: 0,
                sdf_atlas_res: 1,
                _pad: 0,
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let (output_tex, output_view) = Self::create_output(device, w, h);

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sdf_trace_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Self {
            compute_pipeline,
            compute_bgl,
            params_buffer,
            output_tex,
            output_view,
            sampler,
            width: w,
            height: h,
        }
    }

    fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        let (tex, view) = Self::create_output(device, w, h);
        self.output_tex = tex;
        self.output_view = view;
        self.width = w;
        self.height = h;
    }
}

// ---------------------------------------------------------------------------
// FrameRenderer
// ---------------------------------------------------------------------------

/// The shared frame renderer that executes:
/// shadow → HDR forward → TAA → tonemap → bloom.
///
/// Consumers (editor, standalone) create one of these and call
/// [`FrameRenderer::render_frame`] each frame, passing a command encoder
/// and the final output texture view (surface or offscreen).
pub struct FrameRenderer {
    // Forward PBR
    forward_pipeline: wgpu::RenderPipeline,
    forward_shadow_pipeline: Option<wgpu::RenderPipeline>,
    shadow_depth_pipeline: Option<wgpu::RenderPipeline>,
    frame_bind_group_layout: wgpu::BindGroupLayout,
    object_bind_group_layout: wgpu::BindGroupLayout,
    shadow_pass_bind_group_layout: Option<wgpu::BindGroupLayout>,
    frame_uniform_buffer: wgpu::Buffer,

    // HDR intermediate
    hdr_rt: HdrRenderTarget,

    // Tonemap
    tonemap: TonemapPass,

    // TAA
    taa: TaaPass,

    // Bloom
    bloom: BloomPass,

    // Hi-Z depth mip chain
    hiz: HiZPass,

    // Screen-space reflections
    ssr: SsrPass,

    // Screen-space diffuse GI
    ssgi: SsgiPass,

    // Software SDF ray tracing
    sdf_trace: SdfTracePass,

    // Shadow map (optional, created on demand)
    shadow_map: Option<CascadedShadowMap>,

    // Output format
    output_format: wgpu::TextureFormat,

    // Previous frame's view_proj for motion vector computation
    prev_view_proj: Mat4,
}

impl FrameRenderer {
    /// Create a new frame renderer.
    pub fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Self {
        let frame_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("frame_bgl"),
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

        let object_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("object_bgl"),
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

        // Forward PBR pipeline (renders into HDR Rgba16Float)
        let forward_pipeline = create_forward_pipeline(
            device,
            wgpu::TextureFormat::Rgba16Float,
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
            light_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            prev_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
        };

        let frame_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("frame_ub"),
            contents: bytemuck::cast_slice(&[frame_uniforms]),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let hdr_rt = HdrRenderTarget::new(device, width, height);
        let tonemap = TonemapPass::new(device, surface_format);
        let taa = TaaPass::new(device, width, height);
        let bloom = BloomPass::new(device, surface_format, width, height);
        let hiz = HiZPass::new(device, width, height);
        let ssr = SsrPass::new(device, wgpu::TextureFormat::Rgba16Float, width, height);
        let ssgi = SsgiPass::new(device, wgpu::TextureFormat::Rgba16Float, width, height);
        let sdf_trace = SdfTracePass::new(device, width, height);

        Self {
            forward_pipeline,
            forward_shadow_pipeline: None,
            shadow_depth_pipeline: None,
            frame_bind_group_layout,
            object_bind_group_layout,
            shadow_pass_bind_group_layout: None,
            frame_uniform_buffer,
            hdr_rt,
            tonemap,
            taa,
            bloom,
            hiz,
            ssr,
            ssgi,
            sdf_trace,
            shadow_map: None,
            output_format: surface_format,
            prev_view_proj: Mat4::IDENTITY,
        }
    }

    /// Resize internal render targets. Call when the viewport size changes.
    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        self.hdr_rt.resize(device, width, height);
        self.taa.resize(device, width, height);
        self.bloom.resize(device, width, height, self.output_format);
        self.hiz.resize(device, width, height);
        self.ssr.resize(device, width, height);
        self.ssgi.resize(device, width, height);
        self.sdf_trace.resize(device, width, height);
    }

    /// Access the HDR render target (for consumers that need to add extra passes).
    pub fn hdr_target(&self) -> &HdrRenderTarget {
        &self.hdr_rt
    }

    /// Access the Hi-Z depth mip chain (for SSR, SSGI, etc.).
    pub fn hiz_pass(&self) -> &HiZPass {
        &self.hiz
    }

    /// Access the SDF trace output (for radiance cache and reflection consumers).
    pub fn sdf_trace_output(&self) -> &wgpu::TextureView {
        &self.sdf_trace.output_view
    }

    /// Render a full frame: shadow depth → HDR forward → tonemap resolve.
    ///
    /// `output_view` is the final LDR destination (surface texture view).
    pub fn render_frame(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        output_view: &wgpu::TextureView,
        output_texture: &wgpu::Texture,
        world: &World,
    ) {
        // ---------------------------------------------------------------
        // Gather camera
        // ---------------------------------------------------------------
        let (view_proj, camera_pos, clear_color, proj_matrix) = {
            let mut query = QueryState::<(&Camera, &Transform)>::new(world);
            let results = query.collect(world);
            let (cam, cam_t) = match results.into_iter().find(|(c, _)| c.is_active) {
                Some(pair) => pair,
                None => return,
            };
            let aspect = self.hdr_rt.width as f32 / self.hdr_rt.height.max(1) as f32;
            let view = view_matrix(cam_t);
            let proj = projection_matrix(&cam.projection, aspect);
            (proj * view, cam_t.translation, cam.clear_color, proj)
        };

        // ---------------------------------------------------------------
        // Gather directional light
        // ---------------------------------------------------------------
        let (light_dir, light_color, light_dir_vec3, light_casts_shadows) = {
            let mut query = QueryState::<(&DirectionalLight, &Transform)>::new(world);
            let results = query.collect(world);
            match results.into_iter().next() {
                Some((light, lt)) => {
                    let dir = lt.forward();
                    (
                        [dir.x, dir.y, dir.z, 0.0],
                        [light.color[0], light.color[1], light.color[2], light.intensity],
                        dir,
                        light.shadows,
                    )
                }
                None => (
                    [0.0f32, -1.0, -0.5, 0.0],
                    [1.0f32, 1.0, 1.0, 1.0],
                    Vec3::new(0.0, -1.0, -0.5),
                    false,
                ),
            }
        };

        // ---------------------------------------------------------------
        // Write frame uniforms
        // ---------------------------------------------------------------
        let light_view_proj_mat = self
            .shadow_map
            .as_ref()
            .and_then(|sm| sm.cascade_matrices.first().copied())
            .unwrap_or(Mat4::IDENTITY);

        let frame_uniforms = FrameUniforms {
            view_proj: view_proj.to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
            light_dir,
            light_color,
            ambient: [0.15, 0.15, 0.2, 1.0],
            light_view_proj: light_view_proj_mat.to_cols_array_2d(),
            prev_view_proj: self.prev_view_proj.to_cols_array_2d(),
        };
        queue.write_buffer(
            &self.frame_uniform_buffer,
            0,
            bytemuck::cast_slice(&[frame_uniforms]),
        );

        // Store current view_proj for next frame's motion vectors
        self.prev_view_proj = view_proj;

        // ---------------------------------------------------------------
        // Shadow map setup
        // ---------------------------------------------------------------
        let shadows_active = light_casts_shadows;
        if shadows_active && self.shadow_map.is_none() {
            let shadow_config = ShadowConfig::default();
            let sm = CascadedShadowMap::new(device, &shadow_config);

            // Create shadow pipelines
            let shadow_pass_bgl =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("shadow_pass_bgl"),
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
                device,
                &shadow_pass_bgl,
                &self.object_bind_group_layout,
            );
            let forward_shadow_pipeline = create_forward_pipeline(
                device,
                wgpu::TextureFormat::Rgba16Float,
                &self.frame_bind_group_layout,
                &self.object_bind_group_layout,
                Some(&sm.bind_group_layout),
                "fs_main",
            );

            self.shadow_map = Some(sm);
            self.shadow_depth_pipeline = Some(shadow_depth_pipeline);
            self.shadow_pass_bind_group_layout = Some(shadow_pass_bgl);
            self.forward_shadow_pipeline = Some(forward_shadow_pipeline);
        }

        let use_shadows = shadows_active && self.shadow_map.is_some();

        if use_shadows {
            if let Some(sm) = &mut self.shadow_map {
                let camera_inv_vp = view_proj.inverse();
                let (near, far) = (0.1, 100.0); // TODO: extract from camera
                sm.update(queue, camera_inv_vp, near, far, light_dir_vec3);
            }
        }

        // ---------------------------------------------------------------
        // Collect draw calls from ECS
        // ---------------------------------------------------------------
        let mut draw_calls: Vec<(String, Mat4, [f32; 4])> = Vec::new();
        {
            let mut query = QueryState::<(&MeshRenderer, &Transform)>::new(world);
            query.for_each(world, |(mr, transform)| {
                draw_calls.push((mr.mesh.clone(), transform.to_matrix(), [0.8, 0.8, 0.8, 1.0]));
            });
        }

        let mesh_storage = world.resource::<GpuMeshStorage>();
        if mesh_storage.is_none() {
            return;
        }
        let mesh_storage = mesh_storage.unwrap();

        // Frame bind group
        let frame_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame_bg"),
            layout: &self.frame_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: self.frame_uniform_buffer.as_entire_binding(),
            }],
        });

        // ---------------------------------------------------------------
        // Pass 1: Shadow depth
        // ---------------------------------------------------------------
        if use_shadows {
            let shadow_pipeline = self.shadow_depth_pipeline.as_ref().unwrap();
            let shadow_bgl = self.shadow_pass_bind_group_layout.as_ref().unwrap();
            let sm = self.shadow_map.as_ref().unwrap();

            for (cascade_index, cascade_view) in sm.cascade_views.iter().enumerate() {
                let shadow_uniforms = ShadowPassUniforms {
                    light_view_proj: sm.cascade_matrices[cascade_index].to_cols_array_2d(),
                };
                let shadow_ub = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("shadow_pass_ub"),
                    contents: bytemuck::cast_slice(&[shadow_uniforms]),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("shadow_pass_bg"),
                    layout: shadow_bgl,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: shadow_ub.as_entire_binding(),
                    }],
                });

                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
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
                pass.set_pipeline(shadow_pipeline);
                pass.set_bind_group(0, &shadow_bg, &[]);

                for (mesh_name, model, base_color) in &draw_calls {
                    let gpu_mesh = match mesh_storage.meshes.get(mesh_name.as_str()) {
                        Some(m) => m,
                        None => continue,
                    };
                    let (_buf, obj_bg) = make_object_bind_group(
                        device,
                        &self.object_bind_group_layout,
                        model,
                        *base_color,
                    );
                    pass.set_bind_group(1, &obj_bg, &[]);
                    pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
                    pass.set_index_buffer(
                        gpu_mesh.index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    pass.draw_indexed(0..gpu_mesh.num_indices, 0, 0..1);
                }
            }
        }

        // ---------------------------------------------------------------
        // Pass 2: HDR Forward PBR
        // ---------------------------------------------------------------
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("hdr_forward_pass"),
                color_attachments: &[
                    // location(0): HDR color
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.hdr_rt.color_view,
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
                    }),
                    // location(1): normal + roughness
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.hdr_rt.normal_roughness_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                    // location(2): motion vectors
                    Some(wgpu::RenderPassColorAttachment {
                        view: &self.hdr_rt.motion_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.hdr_rt.depth_view,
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
                self.forward_shadow_pipeline
                    .as_ref()
                    .unwrap_or(&self.forward_pipeline)
            } else {
                &self.forward_pipeline
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, &frame_bg, &[]);
            if use_shadows {
                if let Some(sm) = &self.shadow_map {
                    pass.set_bind_group(2, &sm.bind_group, &[]);
                }
            }

            for (mesh_name, model, base_color) in &draw_calls {
                let gpu_mesh = match mesh_storage.meshes.get(mesh_name.as_str()) {
                    Some(m) => m,
                    None => continue,
                };
                let (_buf, obj_bg) = make_object_bind_group(
                    device,
                    &self.object_bind_group_layout,
                    model,
                    *base_color,
                );
                pass.set_bind_group(1, &obj_bg, &[]);
                pass.set_vertex_buffer(0, gpu_mesh.vertex_buffer.slice(..));
                pass.set_index_buffer(
                    gpu_mesh.index_buffer.slice(..),
                    wgpu::IndexFormat::Uint32,
                );
                pass.draw_indexed(0..gpu_mesh.num_indices, 0, 0..1);
            }
        }

        // ---------------------------------------------------------------
        // Pass 2.5: Hi-Z depth mip chain
        // ---------------------------------------------------------------
        self.hiz
            .generate(device, queue, encoder, &self.hdr_rt.depth_view);

        // ---------------------------------------------------------------
        // Pass 2.6: SSR compute trace + composite
        // ---------------------------------------------------------------
        {
            // Update SSR params
            let ssr_params = SsrParams {
                inv_proj: proj_matrix.inverse().to_cols_array_2d(),
                proj: proj_matrix.to_cols_array_2d(),
                resolution: [self.hdr_rt.width as f32, self.hdr_rt.height as f32],
                max_steps: 64,
                max_distance: 100.0,
                thickness: 0.1,
                stride: 2.0,
                roughness_threshold: 0.5,
                _pad: 0.0,
            };
            queue.write_buffer(&self.ssr.params_buffer, 0, bytemuck::bytes_of(&ssr_params));

            // SSR compute dispatch
            let ssr_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssr_compute_bg"),
                layout: &self.ssr.compute_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.ssr.params_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.hiz.mip_views[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            &self.hdr_rt.normal_roughness_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.hdr_rt.color_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&self.ssr.output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&self.ssr.sampler),
                    },
                ],
            });

            let wg_x = (self.hdr_rt.width + 7) / 8;
            let wg_y = (self.hdr_rt.height + 7) / 8;
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("ssr_trace"),
                ..Default::default()
            });
            cpass.set_pipeline(&self.ssr.compute_pipeline);
            cpass.set_bind_group(0, &ssr_bg, &[]);
            cpass.dispatch_workgroups(wg_x, wg_y, 1);
        }

        // SSR composite (additive blend onto HDR color)
        {
            let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssr_composite_bg"),
                layout: &self.ssr.composite_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.ssr.output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(
                            &self.hdr_rt.normal_roughness_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.ssr.sampler),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssr_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr_rt.color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.ssr.composite_pipeline);
            pass.set_bind_group(0, &composite_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // ---------------------------------------------------------------
        // Pass 2.8: SSGI compute trace + composite
        // ---------------------------------------------------------------
        {
            let ssgi_params = SsgiParams {
                inv_proj: proj_matrix.inverse().to_cols_array_2d(),
                proj: proj_matrix.to_cols_array_2d(),
                resolution: [self.hdr_rt.width as f32, self.hdr_rt.height as f32],
                max_steps: 16,
                max_distance: 10.0,
                thickness: 0.3,
                num_directions: 4,
                intensity: 1.0,
                frame_index: self.ssgi.frame_index,
            };
            queue.write_buffer(
                &self.ssgi.params_buffer,
                0,
                bytemuck::bytes_of(&ssgi_params),
            );
            self.ssgi.frame_index = self.ssgi.frame_index.wrapping_add(1);

            let ssgi_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssgi_compute_bg"),
                layout: &self.ssgi.compute_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.ssgi.params_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.hiz.mip_views[0]),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::TextureView(
                            &self.hdr_rt.normal_roughness_view,
                        ),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.hdr_rt.color_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&self.ssgi.output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::Sampler(&self.ssgi.sampler),
                    },
                ],
            });

            let wg_x = (self.hdr_rt.width + 7) / 8;
            let wg_y = (self.hdr_rt.height + 7) / 8;
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("ssgi_trace"),
                ..Default::default()
            });
            cpass.set_pipeline(&self.ssgi.compute_pipeline);
            cpass.set_bind_group(0, &ssgi_bg, &[]);
            cpass.dispatch_workgroups(wg_x, wg_y, 1);
        }

        // SSGI composite (additive blend onto HDR color)
        {
            let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ssgi_composite_bg"),
                layout: &self.ssgi.composite_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.ssgi.output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.ssgi.sampler),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("ssgi_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr_rt.color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.ssgi.composite_pipeline);
            pass.set_bind_group(0, &composite_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // ---------------------------------------------------------------
        // Pass 3: TAA resolve (HDR → taa_output, blending with history)
        // ---------------------------------------------------------------
        {
            let taa_params = TaaParams {
                current_weight: 0.1,
                frame_index: self.taa.frame_index,
                _pad0: 0,
                _pad1: 0,
            };
            queue.write_buffer(
                &self.taa.params_buffer,
                0,
                bytemuck::bytes_of(&taa_params),
            );

            let taa_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("taa_bg"),
                layout: &self.taa.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.hdr_rt.color_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.taa.history_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.taa.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: self.taa.params_buffer.as_entire_binding(),
                    },
                ],
            });

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("taa_resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.taa.output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.taa.pipeline);
            pass.set_bind_group(0, &taa_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Copy TAA output to history for next frame
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.taa.output_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &self.taa.history_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: self.taa.width,
                height: self.taa.height,
                depth_or_array_layers: 1,
            },
        );
        self.taa.frame_index = (self.taa.frame_index + 1) % 256;

        // ---------------------------------------------------------------
        // Pass 4: Tonemap resolve (TAA output HDR → LDR output)
        // ---------------------------------------------------------------
        {
            let params = TonemapParams {
                exposure: 1.0,
                gamma: 2.2,
                tone_op: 0, // ACES filmic
                _pad: 0,
            };
            queue.write_buffer(
                &self.tonemap.params_buffer,
                0,
                bytemuck::bytes_of(&params),
            );

            let tonemap_bg = self
                .tonemap
                .make_bind_group(device, &self.taa.output_view);

            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tonemap_resolve"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.tonemap.pipeline);
            pass.set_bind_group(0, &tonemap_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // ---------------------------------------------------------------
        // Pass 5-7: Bloom (extract → blur H → blur V → composite)
        // ---------------------------------------------------------------
        let bloom_w = (self.bloom.width / 2).max(1);
        let bloom_h = (self.bloom.height / 2).max(1);

        // Extract bright pixels
        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 0.0,
                texel_size_y: 0.0,
            };
            queue.write_buffer(&self.bloom.params_buffer, 0, bytemuck::bytes_of(&bp));

            let extract_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_extract_bg"),
                layout: &self.bloom.bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(output_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom.params_buffer.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_extract"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bloom.view_a,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom.extract_pipeline);
            pass.set_bind_group(0, &extract_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Horizontal blur (bloom_a → bloom_b)
        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 1.0 / bloom_w as f32,
                texel_size_y: 0.0,
            };
            queue.write_buffer(&self.bloom.params_buffer, 0, bytemuck::bytes_of(&bp));

            let blur_h_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_blur_h_bg"),
                layout: &self.bloom.bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.bloom.view_a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom.params_buffer.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_blur_h"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bloom.view_b,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom.blur_pipeline);
            pass.set_bind_group(0, &blur_h_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Vertical blur (bloom_b → bloom_a)
        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 0.0,
                texel_size_y: 1.0 / bloom_h as f32,
            };
            queue.write_buffer(&self.bloom.params_buffer, 0, bytemuck::bytes_of(&bp));

            let blur_v_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_blur_v_bg"),
                layout: &self.bloom.bloom_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.bloom.view_b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom.params_buffer.as_entire_binding(),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_blur_v"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.bloom.view_a,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom.blur_pipeline);
            pass.set_bind_group(0, &blur_v_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Composite: copy scene to scene_copy, then blend scene + bloom → output
        encoder.copy_texture_to_texture(
            wgpu::TexelCopyTextureInfo {
                texture: output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyTextureInfo {
                texture: &self.bloom.scene_copy_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::Extent3d {
                width: self.bloom.width,
                height: self.bloom.height,
                depth_or_array_layers: 1,
            },
        );

        {
            let bp = BloomParams {
                threshold: 0.8,
                intensity: 0.3,
                texel_size_x: 0.0,
                texel_size_y: 0.0,
            };
            queue.write_buffer(&self.bloom.params_buffer, 0, bytemuck::bytes_of(&bp));

            let composite_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bloom_composite_bg"),
                layout: &self.bloom.composite_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&self.bloom.scene_copy_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.bloom.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: self.bloom.params_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&self.bloom.view_a),
                    },
                ],
            });
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom_composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            pass.set_pipeline(&self.bloom.composite_pipeline);
            pass.set_bind_group(0, &composite_bg, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

// ---------------------------------------------------------------------------
// Pipeline creation helpers
// ---------------------------------------------------------------------------

fn create_forward_pipeline(
    device: &wgpu::Device,
    color_format: wgpu::TextureFormat,
    frame_bgl: &wgpu::BindGroupLayout,
    object_bgl: &wgpu::BindGroupLayout,
    shadow_bgl: Option<&wgpu::BindGroupLayout>,
    fragment_entry: &str,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("forward_pbr_shader"),
        source: wgpu::ShaderSource::Wgsl(FORWARD_PBR_SRC.into()),
    });

    let mut layouts: Vec<&wgpu::BindGroupLayout> = vec![frame_bgl, object_bgl];
    if let Some(sl) = shadow_bgl {
        layouts.push(sl);
    }

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("forward_pbr_pl"),
        bind_group_layouts: &layouts,
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("forward_pbr_pipe"),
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
            targets: &[
                // location(0): HDR color (Rgba16Float)
                Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                // location(1): normal (RGB) + roughness (A) (Rgba16Float)
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                // location(2): motion vectors (Rg16Float)
                Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rg16Float,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
            ],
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
    shadow_pass_bgl: &wgpu::BindGroupLayout,
    object_bgl: &wgpu::BindGroupLayout,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow_depth_shader"),
        source: wgpu::ShaderSource::Wgsl(SHADOW_SHADER_SRC.into()),
    });

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow_depth_pl"),
        bind_group_layouts: &[shadow_pass_bgl, object_bgl],
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow_depth_pipe"),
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

fn make_object_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    model: &Mat4,
    base_color: [f32; 4],
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let normal_matrix = model.inverse().transpose();
    let obj = ObjectUniforms {
        model: model.to_cols_array_2d(),
        normal_matrix: normal_matrix.to_cols_array_2d(),
        base_color,
        material_params: [0.0, 0.5, 0.0, 0.0],
    };
    let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("object_ub"),
        contents: bytemuck::cast_slice(&[obj]),
        usage: wgpu::BufferUsages::UNIFORM,
    });
    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("object_bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buf.as_entire_binding(),
        }],
    });
    (buf, bg)
}
