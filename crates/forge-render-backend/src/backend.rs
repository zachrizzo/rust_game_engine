//! Core render backend trait.

use crate::types::*;
use forge_core::{ForgeError, ForgeResult};

/// The core abstraction for GPU backends.
///
/// Implementations include wgpu (cross-platform) and potentially ash (Vulkan-specific).
pub trait RenderBackend: Send + Sync {
    /// Returns the name of this backend (e.g., "wgpu", "vulkan").
    fn name(&self) -> &str;

    /// Create a GPU texture from a descriptor.
    fn create_texture(&self, desc: &TextureDescriptor) -> ForgeResult<GpuTexture>;

    /// Create a GPU buffer from a descriptor.
    fn create_buffer(&self, desc: &BufferDescriptor) -> ForgeResult<GpuBuffer>;

    /// Create a render pipeline from a descriptor.
    fn create_render_pipeline(
        &self,
        desc: &RenderPipelineDescriptor,
    ) -> ForgeResult<GpuRenderPipeline>;

    /// Create a compute pipeline from a descriptor.
    fn create_compute_pipeline(
        &self,
        desc: &ComputePipelineDescriptor,
    ) -> ForgeResult<GpuComputePipeline>;

    /// Create a bind group from a descriptor.
    fn create_bind_group(&self, desc: &BindGroupDescriptor) -> ForgeResult<GpuBindGroup>;

    /// Submit recorded command buffers for execution.
    fn submit(&self, commands: Vec<CommandBuffer>);

    /// Returns true if the backend supports hardware ray tracing.
    fn supports_ray_tracing(&self) -> bool;

    /// Returns detailed hardware RT capabilities for this backend.
    fn ray_tracing_capabilities(&self) -> RayTracingCapabilities {
        if self.supports_ray_tracing() {
            RayTracingCapabilities {
                supported: true,
                max_recursion_depth: 1,
                max_geometries_per_blas: 0,
                prefers_hardware: true,
            }
        } else {
            RayTracingCapabilities::unsupported()
        }
    }

    /// Create an acceleration structure for hardware ray tracing.
    fn create_acceleration_structure(
        &self,
        _desc: &AccelerationStructureDescriptor,
    ) -> ForgeResult<GpuAccelerationStructure> {
        Err(ForgeError::Render(format!(
            "{} backend does not expose acceleration-structure creation yet",
            self.name()
        )))
    }

    /// Create a hardware RT pipeline.
    fn create_ray_tracing_pipeline(
        &self,
        _desc: &RayTracingPipelineDescriptor,
    ) -> ForgeResult<GpuRayTracingPipeline> {
        Err(ForgeError::Render(format!(
            "{} backend does not expose ray-tracing pipeline creation yet",
            self.name()
        )))
    }

    /// Record acceleration-structure builds into a backend-neutral RT command list.
    fn build_acceleration_structures(
        &self,
        _commands: &mut RayTracingCommandRecorder,
        _builds: &[AccelerationStructureBuildDesc],
    ) -> ForgeResult<()> {
        Err(ForgeError::Render(format!(
            "{} backend does not expose acceleration-structure builds yet",
            self.name()
        )))
    }

    /// Record a ray dispatch into a backend-neutral RT command list.
    fn dispatch_ray_tracing(
        &self,
        _commands: &mut RayTracingCommandRecorder,
        _dispatch: &RayTracingDispatchDesc,
    ) -> ForgeResult<()> {
        Err(ForgeError::Render(format!(
            "{} backend does not expose ray dispatch yet",
            self.name()
        )))
    }

    /// Create a command encoder for recording GPU commands.
    fn create_command_encoder(&self, label: &str) -> wgpu::CommandEncoder;

    /// Get a reference to the wgpu device (for interop with egui, etc.).
    fn device(&self) -> &wgpu::Device;

    /// Get a reference to the wgpu queue.
    fn queue(&self) -> &wgpu::Queue;
}
