//! Shared GPU resource creation helpers.
//!
//! Centralizes common wgpu boilerplate (texture creation, uniform buffers,
//! fullscreen pipelines, linear samplers) so that each render pass module
//! does not repeat the same descriptor construction.

// ---------------------------------------------------------------------------
// Common constants
// ---------------------------------------------------------------------------

/// Standard attachment usage: render target + texture binding.
///
/// Used by `HdrRenderTarget`, `OffscreenTarget`, and bloom ping-pong textures.
pub const ATTACHMENT_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);

/// Additive blend state: `src + dst` for color, keep destination alpha.
///
/// Used by SSR and SSGI composite passes to blend light contributions onto
/// the HDR color buffer.
pub const ADDITIVE_BLEND: wgpu::BlendState = wgpu::BlendState {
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

// ---------------------------------------------------------------------------
// Texture helpers
// ---------------------------------------------------------------------------

/// Create a standard 2D texture with a single mip level and return it
/// alongside its default view.
///
/// This covers the most common case in the renderer: a single-layer,
/// single-sample, single-mip 2D texture used as a render attachment and/or
/// texture binding.
pub fn create_texture_2d(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> (wgpu::Texture, wgpu::TextureView) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}

/// Create a uniform buffer with `UNIFORM | COPY_DST` usage.
///
/// The buffer is *not* mapped at creation; the caller should use
/// `queue.write_buffer` to fill it.
pub fn create_uniform_buffer(device: &wgpu::Device, label: &str, size: u64) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Create a bilinear filtering sampler with default address mode
/// (clamp-to-edge).
///
/// This is the sampler used by most fullscreen post-process passes.
pub fn create_linear_sampler(device: &wgpu::Device, label: &str) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// Create a 2D texture with `STORAGE_BINDING | TEXTURE_BINDING` usage.
///
/// This is the standard output texture for compute-based screen-space passes
/// (SSR, SSGI, SDF trace) that write via storage and are later sampled.
pub fn create_storage_texture_2d(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    create_texture_2d(
        device,
        label,
        width,
        height,
        format,
        wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
    )
}

// ---------------------------------------------------------------------------
// Bind group layout helpers
// ---------------------------------------------------------------------------

/// Create a bind group layout with a single uniform buffer entry.
///
/// Used for frame uniforms, object uniforms, and shadow pass uniforms where
/// the layout contains one `Uniform` buffer at binding 0.
pub fn create_single_uniform_bgl(
    device: &wgpu::Device,
    label: &str,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// Create a bind group layout with texture (binding 0) + sampler (binding 1) +
/// uniform buffer (binding 2), all at `FRAGMENT` visibility.
///
/// This is the most common post-process BGL shape, used by tonemap, bloom
/// extract/blur, and similar passes.
pub fn create_texture_sampler_uniform_bgl(
    device: &wgpu::Device,
    label: &str,
    filterable: bool,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable },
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
    })
}

/// Create a screen-space tracing compute bind group layout.
///
/// The common 6-entry layout shared by SSR and SSGI compute passes:
///   - binding 0: uniform params
///   - binding 1: depth/Hi-Z texture (non-filterable float)
///   - binding 2: normal+roughness texture (non-filterable float)
///   - binding 3: HDR color texture (filterable float)
///   - binding 4: output storage texture (Rgba16Float, write-only)
///   - binding 5: linear sampler
pub fn create_screen_trace_compute_bgl(
    device: &wgpu::Device,
    label: &str,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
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
    })
}

// ---------------------------------------------------------------------------
// Pipeline helpers
// ---------------------------------------------------------------------------

/// Compute the number of 8x8 workgroups needed to cover a texture of the given dimensions.
pub fn compute_workgroups_2d(width: u32, height: u32) -> (u32, u32) {
    (width.div_ceil(8), height.div_ceil(8))
}

/// Create a fullscreen triangle render pipeline with custom blend state.
///
/// This is the generalised version of [`create_fullscreen_pipeline`] that
/// accepts an explicit blend state.  Additive-blend composite passes (SSR,
/// SSGI) use this with [`ADDITIVE_BLEND`].
#[allow(clippy::too_many_arguments)]
pub fn create_fullscreen_pipeline_with_blend(
    device: &wgpu::Device,
    label: &str,
    shader: &wgpu::ShaderModule,
    vs_entry: &str,
    fs_entry: &str,
    output_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    bind_group_layouts: &[&wgpu::BindGroupLayout],
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("{label}_layout")),
        bind_group_layouts,
        push_constant_ranges: &[],
    });

    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vs_entry),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fs_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format: output_format,
                blend,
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
}

/// Create a fullscreen triangle render pipeline.
///
/// Many post-process passes share the same structure: a fullscreen triangle
/// vertex shader (no vertex buffers), a fragment shader writing to a single
/// color target, no depth or culling.  This helper builds that pipeline,
/// parameterized only by the varying parts.
///
/// This delegates to [`create_fullscreen_pipeline_with_blend`] with
/// `Some(BlendState::REPLACE)`.
pub fn create_fullscreen_pipeline(
    device: &wgpu::Device,
    label: &str,
    shader: &wgpu::ShaderModule,
    vs_entry: &str,
    fs_entry: &str,
    output_format: wgpu::TextureFormat,
    bind_group_layouts: &[&wgpu::BindGroupLayout],
) -> wgpu::RenderPipeline {
    create_fullscreen_pipeline_with_blend(
        device,
        label,
        shader,
        vs_entry,
        fs_entry,
        output_format,
        Some(wgpu::BlendState::REPLACE),
        bind_group_layouts,
    )
}

/// Standard depth stencil state for Depth32Float with depth write and Less compare.
///
/// Used by the forward PBR pipeline for the opaque scene pass.
pub const DEPTH_STENCIL_LESS: wgpu::DepthStencilState = wgpu::DepthStencilState {
    format: wgpu::TextureFormat::Depth32Float,
    depth_write_enabled: true,
    depth_compare: wgpu::CompareFunction::Less,
    stencil: wgpu::StencilState {
        front: wgpu::StencilFaceState::IGNORE,
        back: wgpu::StencilFaceState::IGNORE,
        read_mask: 0,
        write_mask: 0,
    },
    bias: wgpu::DepthBiasState {
        constant: 0,
        slope_scale: 0.0,
        clamp: 0.0,
    },
};

/// Standard depth stencil state for Depth32Float with depth write and LessEqual compare.
///
/// Used by the shadow depth pass which renders to the shadow map.
pub const DEPTH_STENCIL_LESS_EQUAL: wgpu::DepthStencilState = wgpu::DepthStencilState {
    format: wgpu::TextureFormat::Depth32Float,
    depth_write_enabled: true,
    depth_compare: wgpu::CompareFunction::LessEqual,
    stencil: wgpu::StencilState {
        front: wgpu::StencilFaceState::IGNORE,
        back: wgpu::StencilFaceState::IGNORE,
        read_mask: 0,
        write_mask: 0,
    },
    bias: wgpu::DepthBiasState {
        constant: 0,
        slope_scale: 0.0,
        clamp: 0.0,
    },
};

/// Run a fullscreen triangle pass: set pipeline, bind group 0, and draw 3 vertices.
///
/// This encapsulates the most common post-process render pass pattern used by
/// tonemap, TAA resolve, bloom extract/blur/composite, SSR composite, and
/// SSGI composite passes.
pub fn run_fullscreen_pass<'a>(
    pass: &mut wgpu::RenderPass<'a>,
    pipeline: &'a wgpu::RenderPipeline,
    bind_group: &'a wgpu::BindGroup,
) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}

/// Begin a fullscreen render pass writing to a single color attachment with
/// the given load operation, then run a fullscreen triangle draw.
///
/// This combines the `begin_render_pass` + `run_fullscreen_pass` pattern that
/// most post-process passes follow.
pub fn fullscreen_color_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    color_view: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color_view,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
            depth_slice: None,
        })],
        depth_stencil_attachment: None,
        ..Default::default()
    });
    run_fullscreen_pass(&mut pass, pipeline, bind_group);
}

/// Create a bind group with entries matching the `texture + sampler + uniform`
/// layout produced by [`create_texture_sampler_uniform_bgl`].
///
/// Used by tonemap, bloom extract/blur, and other passes that follow this
/// common 3-entry bind group shape.
pub fn create_texture_sampler_uniform_bg(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    texture_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    uniform_buffer: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(texture_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: uniform_buffer.as_entire_binding(),
            },
        ],
    })
}

/// Create a compute pipeline from a single bind group layout.
///
/// This is the pattern used by SSR, SSGI, SDF trace, and depth downsample
/// compute passes that each have a single BGL.
pub fn create_compute_pipeline(
    device: &wgpu::Device,
    label: &str,
    shader: &wgpu::ShaderModule,
    entry_point: &str,
    bind_group_layout: &wgpu::BindGroupLayout,
) -> wgpu::ComputePipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("{label}_layout")),
        bind_group_layouts: &[bind_group_layout],
        push_constant_ranges: &[],
    });

    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        module: shader,
        entry_point: Some(entry_point),
        compilation_options: Default::default(),
        cache: None,
    })
}

/// Create a screen-trace compute bind group matching the layout from
/// [`create_screen_trace_compute_bgl`].
///
/// Entries:
///   - binding 0: uniform params buffer
///   - binding 1: depth / Hi-Z texture view
///   - binding 2: normal+roughness texture view
///   - binding 3: HDR color texture view
///   - binding 4: output storage texture view
///   - binding 5: linear sampler
#[allow(clippy::too_many_arguments)]
pub fn create_screen_trace_compute_bg(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    params_buffer: &wgpu::Buffer,
    depth_view: &wgpu::TextureView,
    normal_roughness_view: &wgpu::TextureView,
    color_view: &wgpu::TextureView,
    output_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(normal_roughness_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(color_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(output_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// Resize a storage texture pass if dimensions changed.
///
/// Returns `true` if the texture was recreated, `false` if the size was unchanged.
/// This encapsulates the common resize-guard pattern used by SSR, SSGI, and
/// SDF trace passes that each own a single output storage texture.
#[allow(clippy::too_many_arguments)]
pub fn resize_storage_texture(
    device: &wgpu::Device,
    label: &str,
    current_width: &mut u32,
    current_height: &mut u32,
    tex: &mut wgpu::Texture,
    view: &mut wgpu::TextureView,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
) -> bool {
    let w = width.max(1);
    let h = height.max(1);
    if w == *current_width && h == *current_height {
        return false;
    }
    let (new_tex, new_view) = create_storage_texture_2d(device, label, w, h, format);
    *tex = new_tex;
    *view = new_view;
    *current_width = w;
    *current_height = h;
    true
}

// ---------------------------------------------------------------------------
// Clear & load-op constants
// ---------------------------------------------------------------------------

/// Standard clear-to-black load operation.
///
/// Used by most post-process passes, G-buffer secondary attachments, and depth
/// copy passes where the target should be zeroed before rendering.
pub const LOAD_CLEAR_BLACK: wgpu::LoadOp<wgpu::Color> = wgpu::LoadOp::Clear(wgpu::Color::BLACK);

// ---------------------------------------------------------------------------
// Multisample state constant
// ---------------------------------------------------------------------------

/// Standard single-sample multisample state (no MSAA).
///
/// Used by the forward PBR pipeline, shadow depth pipeline, and any other
/// pipeline that does not use multisampling.
pub const MULTISAMPLE_NONE: wgpu::MultisampleState = wgpu::MultisampleState {
    count: 1,
    mask: !0,
    alpha_to_coverage_enabled: false,
};

// ---------------------------------------------------------------------------
// Uniform buffer upload helpers
// ---------------------------------------------------------------------------

/// Write a `bytemuck::Pod` value into a buffer at offset 0.
///
/// This is the single-value counterpart to `queue.write_buffer` with
/// `bytemuck::bytes_of`, encapsulating the pattern used in every per-frame
/// parameter upload.
pub fn write_uniform<T: bytemuck::Pod>(queue: &wgpu::Queue, buffer: &wgpu::Buffer, value: &T) {
    queue.write_buffer(buffer, 0, bytemuck::bytes_of(value));
}

/// Create a uniform buffer initialized with the given `Pod` value.
///
/// The buffer has `UNIFORM | COPY_DST` usage, suitable for per-frame updates
/// via [`write_uniform`].
pub fn create_uniform_buffer_init<T: bytemuck::Pod>(
    device: &wgpu::Device,
    label: &str,
    value: &T,
) -> wgpu::Buffer {
    use wgpu::util::DeviceExt;
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytemuck::bytes_of(value),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    })
}

// ---------------------------------------------------------------------------
// Texture copy helper
// ---------------------------------------------------------------------------

/// Build a `TexelCopyTextureInfo` for mip 0, origin zero, all aspects.
///
/// This is the most common texture copy descriptor shape used by TAA history
/// copy and bloom scene copy passes.
pub fn texel_copy_mip0(texture: &wgpu::Texture) -> wgpu::TexelCopyTextureInfo<'_> {
    wgpu::TexelCopyTextureInfo {
        texture,
        mip_level: 0,
        origin: wgpu::Origin3d::ZERO,
        aspect: wgpu::TextureAspect::All,
    }
}

// ---------------------------------------------------------------------------
// Compute dispatch helper
// ---------------------------------------------------------------------------

/// Begin a labeled compute pass, bind a pipeline and bind group, then dispatch.
///
/// This encapsulates the `begin_compute_pass + set_pipeline + set_bind_group +
/// dispatch_workgroups` pattern used by SSR, SSGI, Hi-Z downsample, and SDF
/// trace passes.
pub fn dispatch_compute(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    bind_group: &wgpu::BindGroup,
    workgroups: (u32, u32, u32),
) {
    let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some(label),
        ..Default::default()
    });
    cpass.set_pipeline(pipeline);
    cpass.set_bind_group(0, bind_group, &[]);
    cpass.dispatch_workgroups(workgroups.0, workgroups.1, workgroups.2);
}

// ---------------------------------------------------------------------------
// Bind group layout entry helpers
// ---------------------------------------------------------------------------

/// Create a bind group layout with a filterable 2D texture (binding 0) and a
/// filtering sampler (binding 1), both at `FRAGMENT` visibility.
///
/// This is the layout used by SSGI composite and similar 2-entry composite
/// passes.
pub fn create_texture_sampler_bgl(
    device: &wgpu::Device,
    label: &str,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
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
    })
}

#[cfg(test)]
mod tests {
    // GPU tests require a wgpu device, so we just verify the module compiles.
    // Integration tests with a real device belong in the tests/ directory.

    #[test]
    fn module_compiles() {
        // Intentionally empty — the real test is that this module is used by
        // other modules without errors.
    }
}
