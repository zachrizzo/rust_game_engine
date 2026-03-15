//! Core render backend trait.

use crate::types::*;
use forge_core::ForgeResult;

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

    /// Create a command encoder for recording GPU commands.
    fn create_command_encoder(&self, label: &str) -> wgpu::CommandEncoder;

    /// Get a reference to the wgpu device (for interop with egui, etc.).
    fn device(&self) -> &wgpu::Device;

    /// Get a reference to the wgpu queue.
    fn queue(&self) -> &wgpu::Queue;
}
