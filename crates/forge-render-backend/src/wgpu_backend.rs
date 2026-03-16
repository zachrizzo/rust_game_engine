//! wgpu-based render backend implementation.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::{debug, info};

use crate::backend::RenderBackend;
use crate::types::*;
use forge_core::{ForgeError, ForgeResult};

/// Counter for generating unique resource IDs.
static NEXT_RESOURCE_ID: AtomicU64 = AtomicU64::new(1);

fn next_id() -> u64 {
    NEXT_RESOURCE_ID.fetch_add(1, Ordering::Relaxed)
}

/// wgpu-based render backend.
///
/// This is the primary backend for Forge Engine, providing cross-platform
/// GPU access through wgpu (Vulkan, Metal, DX12, WebGPU).
pub struct WgpuBackend {
    pub instance: wgpu::Instance,
    pub adapter: Arc<wgpu::Adapter>,
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
}

impl std::fmt::Debug for WgpuBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WgpuBackend")
            .field("adapter", &self.adapter.get_info().name)
            .finish()
    }
}

impl WgpuBackend {
    /// Create a new wgpu backend, initializing the GPU device.
    ///
    /// This performs async GPU initialization: creates an instance, requests an adapter,
    /// and opens a device with the default feature set.
    pub async fn new() -> ForgeResult<Self> {
        Self::with_backends(wgpu::Backends::all()).await
    }

    /// Create a new wgpu backend with specific backend flags.
    pub async fn with_backends(backends: wgpu::Backends) -> ForgeResult<Self> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends,
            ..Default::default()
        });

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await
            .map_err(|e| ForgeError::Render(format!("No suitable GPU adapter found: {e}")))?;

        let adapter_info = adapter.get_info();
        info!(
            "GPU adapter: {} ({:?})",
            adapter_info.name, adapter_info.backend
        );

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("Forge Engine Device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
                trace: wgpu::Trace::Off,
                experimental_features: wgpu::ExperimentalFeatures::default(),
            })
            .await
            .map_err(|e| ForgeError::Render(format!("Failed to create device: {e}")))?;

        info!("wgpu device created successfully");

        Ok(Self {
            instance,
            adapter: Arc::new(adapter),
            device: Arc::new(device),
            queue: Arc::new(queue),
        })
    }

    /// Create a wgpu backend from an existing device and queue.
    ///
    /// Useful when the surface/device has already been created (e.g., by a windowing system).
    pub fn from_existing(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Self {
        Self {
            instance,
            adapter: Arc::new(adapter),
            device: Arc::new(device),
            queue: Arc::new(queue),
        }
    }
}

impl RenderBackend for WgpuBackend {
    fn name(&self) -> &str {
        "wgpu"
    }

    fn create_texture(&self, desc: &TextureDescriptor) -> ForgeResult<GpuTexture> {
        let wgpu_desc = wgpu::TextureDescriptor {
            label: Some(&desc.label),
            size: wgpu::Extent3d {
                width: desc.width,
                height: desc.height,
                depth_or_array_layers: desc.depth_or_array_layers,
            },
            mip_level_count: desc.mip_level_count,
            sample_count: desc.sample_count,
            dimension: infer_texture_dimension(desc),
            format: desc.format.to_wgpu(),
            usage: desc.usage.to_wgpu(),
            view_formats: &[],
        };

        let texture = self.device.create_texture(&wgpu_desc);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        debug!(
            "Created texture '{}' ({}x{})",
            desc.label, desc.width, desc.height
        );

        Ok(GpuTexture {
            id: next_id(),
            texture: Arc::new(texture),
            view: Arc::new(view),
            desc: desc.clone(),
        })
    }

    fn create_buffer(&self, desc: &BufferDescriptor) -> ForgeResult<GpuBuffer> {
        let wgpu_desc = wgpu::BufferDescriptor {
            label: Some(&desc.label),
            size: desc.size,
            usage: desc.usage.to_wgpu(),
            mapped_at_creation: desc.mapped_at_creation,
        };

        let buffer = self.device.create_buffer(&wgpu_desc);

        debug!("Created buffer '{}' ({} bytes)", desc.label, desc.size);

        Ok(GpuBuffer {
            id: next_id(),
            buffer: Arc::new(buffer),
            desc: desc.clone(),
        })
    }

    fn create_render_pipeline(
        &self,
        desc: &RenderPipelineDescriptor,
    ) -> ForgeResult<GpuRenderPipeline> {
        let shader_module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&desc.label),
                source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(&desc.shader_source)),
            });

        let color_targets: Vec<Option<wgpu::ColorTargetState>> = desc
            .color_target_formats
            .iter()
            .map(|fmt| {
                Some(wgpu::ColorTargetState {
                    format: fmt.to_wgpu(),
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })
            })
            .collect();

        let vertex_buffer_layouts: Vec<wgpu::VertexBufferLayout<'_>> = desc
            .vertex_buffer_layouts
            .iter()
            .map(|layout| {
                wgpu::VertexBufferLayout {
                    array_stride: layout.array_stride,
                    step_mode: match layout.step_mode {
                        VertexStepMode::Vertex => wgpu::VertexStepMode::Vertex,
                        VertexStepMode::Instance => wgpu::VertexStepMode::Instance,
                    },
                    // We leak the attributes here because wgpu requires a 'static lifetime.
                    // In practice, pipelines are created once and live for the program duration.
                    attributes: Box::leak(
                        layout
                            .attributes
                            .iter()
                            .map(|attr| wgpu::VertexAttribute {
                                format: attr.format.to_wgpu(),
                                offset: attr.offset,
                                shader_location: attr.shader_location,
                            })
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    ),
                }
            })
            .collect();

        let depth_stencil = desc.depth_format.map(|fmt| wgpu::DepthStencilState {
            format: fmt.to_wgpu(),
            depth_write_enabled: desc.depth_write_enabled,
            depth_compare: desc.depth_compare.to_wgpu(),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        });

        let pipeline = self
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&desc.label),
                layout: None, // Auto layout
                vertex: wgpu::VertexState {
                    module: &shader_module,
                    entry_point: Some(&desc.vertex_entry),
                    buffers: &vertex_buffer_layouts,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                },
                primitive: wgpu::PrimitiveState {
                    topology: desc.primitive_topology.to_wgpu(),
                    strip_index_format: None,
                    front_face: wgpu::FrontFace::Ccw,
                    cull_mode: desc.cull_mode.map(|c| c.to_wgpu()),
                    polygon_mode: wgpu::PolygonMode::Fill,
                    unclipped_depth: false,
                    conservative: false,
                },
                depth_stencil,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader_module,
                    entry_point: Some(&desc.fragment_entry),
                    targets: &color_targets,
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                }),
                multiview_mask: None,
                cache: None,
            });

        debug!("Created render pipeline '{}'", desc.label);

        Ok(GpuRenderPipeline {
            id: next_id(),
            pipeline: Arc::new(pipeline),
        })
    }

    fn create_compute_pipeline(
        &self,
        desc: &ComputePipelineDescriptor,
    ) -> ForgeResult<GpuComputePipeline> {
        let shader_module = self
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&desc.label),
                source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(&desc.shader_source)),
            });

        let pipeline = self
            .device
            .create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(&desc.label),
                layout: None,
                module: &shader_module,
                entry_point: Some(&desc.entry_point),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                cache: None,
            });

        debug!("Created compute pipeline '{}'", desc.label);

        Ok(GpuComputePipeline {
            id: next_id(),
            pipeline: Arc::new(pipeline),
        })
    }

    fn create_bind_group(&self, desc: &BindGroupDescriptor) -> ForgeResult<GpuBindGroup> {
        // For now, bind groups require the pipeline layout to be known.
        // This is a simplified version that will be expanded when we have
        // a proper pipeline/layout management system.
        let _ = desc;
        Err(ForgeError::Render(
            "Bind group creation requires a pipeline layout reference — use pipeline-aware creation".to_string(),
        ))
    }

    fn submit(&self, commands: Vec<CommandBuffer>) {
        let wgpu_commands: Vec<wgpu::CommandBuffer> =
            commands.into_iter().map(|c| c.inner).collect();
        self.queue.submit(wgpu_commands);
    }

    fn supports_ray_tracing(&self) -> bool {
        // wgpu does not currently expose ray tracing features
        false
    }

    fn create_command_encoder(&self, label: &str) -> wgpu::CommandEncoder {
        self.device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) })
    }

    fn device(&self) -> &wgpu::Device {
        &self.device
    }

    fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
}

fn infer_texture_dimension(desc: &TextureDescriptor) -> wgpu::TextureDimension {
    if desc.height == 1 && desc.depth_or_array_layers == 1 {
        wgpu::TextureDimension::D1
    } else {
        wgpu::TextureDimension::D2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_dimension_for_1d() {
        let desc = TextureDescriptor {
            width: 256,
            height: 1,
            depth_or_array_layers: 1,
            ..Default::default()
        };
        assert_eq!(infer_texture_dimension(&desc), wgpu::TextureDimension::D1);
    }

    #[test]
    fn infer_dimension_for_1d_array() {
        let desc = TextureDescriptor {
            width: 256,
            height: 1,
            depth_or_array_layers: 4,
            ..Default::default()
        };
        assert_eq!(infer_texture_dimension(&desc), wgpu::TextureDimension::D2);
    }

    #[test]
    fn infer_dimension_for_2d_or_array() {
        let desc = TextureDescriptor {
            width: 256,
            height: 128,
            depth_or_array_layers: 6,
            ..Default::default()
        };
        assert_eq!(infer_texture_dimension(&desc), wgpu::TextureDimension::D2);
    }
}
