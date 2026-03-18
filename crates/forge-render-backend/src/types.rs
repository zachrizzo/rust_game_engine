//! GPU resource types and descriptors.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

/// Opaque handle to a GPU texture.
#[derive(Debug, Clone)]
pub struct GpuTexture {
    pub id: u64,
    pub texture: Arc<wgpu::Texture>,
    pub view: Arc<wgpu::TextureView>,
    pub desc: TextureDescriptor,
}

/// Opaque handle to a GPU buffer.
#[derive(Debug, Clone)]
pub struct GpuBuffer {
    pub id: u64,
    pub buffer: Arc<wgpu::Buffer>,
    pub desc: BufferDescriptor,
}

/// Opaque handle to a render pipeline.
#[derive(Debug, Clone)]
pub struct GpuRenderPipeline {
    pub id: u64,
    pub pipeline: Arc<wgpu::RenderPipeline>,
}

/// Opaque handle to a compute pipeline.
#[derive(Debug, Clone)]
pub struct GpuComputePipeline {
    pub id: u64,
    pub pipeline: Arc<wgpu::ComputePipeline>,
}

/// Opaque handle to a bind group.
#[derive(Debug, Clone)]
pub struct GpuBindGroup {
    pub id: u64,
    pub bind_group: Arc<wgpu::BindGroup>,
}

/// Texture format (mirrors wgpu::TextureFormat for key formats).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextureFormat {
    Rgba8Unorm,
    Rgba8UnormSrgb,
    Bgra8Unorm,
    Bgra8UnormSrgb,
    Rgba16Float,
    Rgba32Float,
    Depth32Float,
    Depth24PlusStencil8,
    R8Unorm,
    Rg8Unorm,
    R16Float,
    Rg16Float,
    R32Float,
    Rg32Float,
    Rg11b10UFloat,
}

impl TextureFormat {
    /// Convert to the corresponding wgpu texture format.
    pub fn to_wgpu(self) -> wgpu::TextureFormat {
        match self {
            Self::Rgba8Unorm => wgpu::TextureFormat::Rgba8Unorm,
            Self::Rgba8UnormSrgb => wgpu::TextureFormat::Rgba8UnormSrgb,
            Self::Bgra8Unorm => wgpu::TextureFormat::Bgra8Unorm,
            Self::Bgra8UnormSrgb => wgpu::TextureFormat::Bgra8UnormSrgb,
            Self::Rgba16Float => wgpu::TextureFormat::Rgba16Float,
            Self::Rgba32Float => wgpu::TextureFormat::Rgba32Float,
            Self::Depth32Float => wgpu::TextureFormat::Depth32Float,
            Self::Depth24PlusStencil8 => wgpu::TextureFormat::Depth24PlusStencil8,
            Self::R8Unorm => wgpu::TextureFormat::R8Unorm,
            Self::Rg8Unorm => wgpu::TextureFormat::Rg8Unorm,
            Self::R16Float => wgpu::TextureFormat::R16Float,
            Self::Rg16Float => wgpu::TextureFormat::Rg16Float,
            Self::R32Float => wgpu::TextureFormat::R32Float,
            Self::Rg32Float => wgpu::TextureFormat::Rg32Float,
            Self::Rg11b10UFloat => wgpu::TextureFormat::Rg11b10Ufloat,
        }
    }

    /// Try to convert from a wgpu texture format.
    pub fn from_wgpu(format: wgpu::TextureFormat) -> Option<Self> {
        Some(match format {
            wgpu::TextureFormat::Rgba8Unorm => Self::Rgba8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb => Self::Rgba8UnormSrgb,
            wgpu::TextureFormat::Bgra8Unorm => Self::Bgra8Unorm,
            wgpu::TextureFormat::Bgra8UnormSrgb => Self::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba16Float => Self::Rgba16Float,
            wgpu::TextureFormat::Rgba32Float => Self::Rgba32Float,
            wgpu::TextureFormat::Depth32Float => Self::Depth32Float,
            wgpu::TextureFormat::Depth24PlusStencil8 => Self::Depth24PlusStencil8,
            wgpu::TextureFormat::R8Unorm => Self::R8Unorm,
            wgpu::TextureFormat::Rg8Unorm => Self::Rg8Unorm,
            wgpu::TextureFormat::R16Float => Self::R16Float,
            wgpu::TextureFormat::Rg16Float => Self::Rg16Float,
            wgpu::TextureFormat::R32Float => Self::R32Float,
            wgpu::TextureFormat::Rg32Float => Self::Rg32Float,
            wgpu::TextureFormat::Rg11b10Ufloat => Self::Rg11b10UFloat,
            _ => return None,
        })
    }

    /// Returns true if this is a depth or depth-stencil format.
    pub fn is_depth(self) -> bool {
        matches!(self, Self::Depth32Float | Self::Depth24PlusStencil8)
    }
}

/// Bitflags for texture usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TextureUsages(u32);

impl TextureUsages {
    pub const COPY_SRC: Self = Self(wgpu::TextureUsages::COPY_SRC.bits());
    pub const COPY_DST: Self = Self(wgpu::TextureUsages::COPY_DST.bits());
    pub const TEXTURE_BINDING: Self = Self(wgpu::TextureUsages::TEXTURE_BINDING.bits());
    pub const STORAGE_BINDING: Self = Self(wgpu::TextureUsages::STORAGE_BINDING.bits());
    pub const RENDER_ATTACHMENT: Self = Self(wgpu::TextureUsages::RENDER_ATTACHMENT.bits());

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub fn to_wgpu(self) -> wgpu::TextureUsages {
        wgpu::TextureUsages::from_bits_truncate(self.0)
    }
}

impl std::ops::BitOr for TextureUsages {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for TextureUsages {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Bitflags for buffer usage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BufferUsages(u32);

impl BufferUsages {
    pub const MAP_READ: Self = Self(wgpu::BufferUsages::MAP_READ.bits());
    pub const MAP_WRITE: Self = Self(wgpu::BufferUsages::MAP_WRITE.bits());
    pub const COPY_SRC: Self = Self(wgpu::BufferUsages::COPY_SRC.bits());
    pub const COPY_DST: Self = Self(wgpu::BufferUsages::COPY_DST.bits());
    pub const INDEX: Self = Self(wgpu::BufferUsages::INDEX.bits());
    pub const VERTEX: Self = Self(wgpu::BufferUsages::VERTEX.bits());
    pub const UNIFORM: Self = Self(wgpu::BufferUsages::UNIFORM.bits());
    pub const STORAGE: Self = Self(wgpu::BufferUsages::STORAGE.bits());
    pub const INDIRECT: Self = Self(wgpu::BufferUsages::INDIRECT.bits());

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub fn to_wgpu(self) -> wgpu::BufferUsages {
        wgpu::BufferUsages::from_bits_truncate(self.0)
    }
}

impl std::ops::BitOr for BufferUsages {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for BufferUsages {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Descriptor for creating a texture.
#[derive(Debug, Clone)]
pub struct TextureDescriptor {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub depth_or_array_layers: u32,
    pub mip_level_count: u32,
    pub sample_count: u32,
    pub format: TextureFormat,
    pub usage: TextureUsages,
}

impl Default for TextureDescriptor {
    fn default() -> Self {
        Self {
            label: String::new(),
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
            mip_level_count: 1,
            sample_count: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING,
        }
    }
}

/// Descriptor for creating a buffer.
#[derive(Debug, Clone)]
pub struct BufferDescriptor {
    pub label: String,
    pub size: u64,
    pub usage: BufferUsages,
    pub mapped_at_creation: bool,
}

impl Default for BufferDescriptor {
    fn default() -> Self {
        Self {
            label: String::new(),
            size: 0,
            usage: BufferUsages::UNIFORM,
            mapped_at_creation: false,
        }
    }
}

/// Vertex buffer layout for a render pipeline.
#[derive(Debug, Clone)]
pub struct VertexBufferLayout {
    pub array_stride: u64,
    pub step_mode: VertexStepMode,
    pub attributes: Vec<VertexAttribute>,
}

/// Vertex step mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexStepMode {
    Vertex,
    Instance,
}

/// Vertex attribute descriptor.
#[derive(Debug, Clone, Copy)]
pub struct VertexAttribute {
    pub format: VertexFormat,
    pub offset: u64,
    pub shader_location: u32,
}

/// Vertex attribute format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexFormat {
    Float32,
    Float32x2,
    Float32x3,
    Float32x4,
    Uint32,
    Uint32x2,
    Uint32x3,
    Uint32x4,
    Sint32,
    Sint32x2,
    Sint32x3,
    Sint32x4,
}

impl VertexFormat {
    pub fn to_wgpu(self) -> wgpu::VertexFormat {
        match self {
            Self::Float32 => wgpu::VertexFormat::Float32,
            Self::Float32x2 => wgpu::VertexFormat::Float32x2,
            Self::Float32x3 => wgpu::VertexFormat::Float32x3,
            Self::Float32x4 => wgpu::VertexFormat::Float32x4,
            Self::Uint32 => wgpu::VertexFormat::Uint32,
            Self::Uint32x2 => wgpu::VertexFormat::Uint32x2,
            Self::Uint32x3 => wgpu::VertexFormat::Uint32x3,
            Self::Uint32x4 => wgpu::VertexFormat::Uint32x4,
            Self::Sint32 => wgpu::VertexFormat::Sint32,
            Self::Sint32x2 => wgpu::VertexFormat::Sint32x2,
            Self::Sint32x3 => wgpu::VertexFormat::Sint32x3,
            Self::Sint32x4 => wgpu::VertexFormat::Sint32x4,
        }
    }
}

/// Descriptor for creating a render pipeline.
#[derive(Debug, Clone)]
pub struct RenderPipelineDescriptor {
    pub label: String,
    pub shader_source: String,
    pub vertex_entry: String,
    pub fragment_entry: String,
    pub vertex_buffer_layouts: Vec<VertexBufferLayout>,
    pub color_target_formats: Vec<TextureFormat>,
    pub depth_format: Option<TextureFormat>,
    pub primitive_topology: PrimitiveTopology,
    pub cull_mode: Option<CullMode>,
    pub depth_write_enabled: bool,
    pub depth_compare: CompareFunction,
}

impl Default for RenderPipelineDescriptor {
    fn default() -> Self {
        Self {
            label: String::new(),
            shader_source: String::new(),
            vertex_entry: "vs_main".to_string(),
            fragment_entry: "fs_main".to_string(),
            vertex_buffer_layouts: Vec::new(),
            color_target_formats: vec![TextureFormat::Bgra8UnormSrgb],
            depth_format: Some(TextureFormat::Depth32Float),
            primitive_topology: PrimitiveTopology::TriangleList,
            cull_mode: Some(CullMode::Back),
            depth_write_enabled: true,
            depth_compare: CompareFunction::Less,
        }
    }
}

/// Primitive topology.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimitiveTopology {
    PointList,
    LineList,
    LineStrip,
    TriangleList,
    TriangleStrip,
}

impl PrimitiveTopology {
    pub fn to_wgpu(self) -> wgpu::PrimitiveTopology {
        match self {
            Self::PointList => wgpu::PrimitiveTopology::PointList,
            Self::LineList => wgpu::PrimitiveTopology::LineList,
            Self::LineStrip => wgpu::PrimitiveTopology::LineStrip,
            Self::TriangleList => wgpu::PrimitiveTopology::TriangleList,
            Self::TriangleStrip => wgpu::PrimitiveTopology::TriangleStrip,
        }
    }
}

/// Triangle cull mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CullMode {
    Front,
    Back,
}

impl CullMode {
    pub fn to_wgpu(self) -> wgpu::Face {
        match self {
            Self::Front => wgpu::Face::Front,
            Self::Back => wgpu::Face::Back,
        }
    }
}

/// Depth comparison function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareFunction {
    Never,
    Less,
    Equal,
    LessEqual,
    Greater,
    NotEqual,
    GreaterEqual,
    Always,
}

impl CompareFunction {
    pub fn to_wgpu(self) -> wgpu::CompareFunction {
        match self {
            Self::Never => wgpu::CompareFunction::Never,
            Self::Less => wgpu::CompareFunction::Less,
            Self::Equal => wgpu::CompareFunction::Equal,
            Self::LessEqual => wgpu::CompareFunction::LessEqual,
            Self::Greater => wgpu::CompareFunction::Greater,
            Self::NotEqual => wgpu::CompareFunction::NotEqual,
            Self::GreaterEqual => wgpu::CompareFunction::GreaterEqual,
            Self::Always => wgpu::CompareFunction::Always,
        }
    }
}

/// Descriptor for creating a compute pipeline.
#[derive(Debug, Clone)]
pub struct ComputePipelineDescriptor {
    pub label: String,
    pub shader_source: String,
    pub entry_point: String,
}

impl Default for ComputePipelineDescriptor {
    fn default() -> Self {
        Self {
            label: String::new(),
            shader_source: String::new(),
            entry_point: "cs_main".to_string(),
        }
    }
}

/// Bind group entry for creating bind groups.
#[derive(Debug, Clone)]
pub enum BindGroupEntry {
    Buffer {
        buffer_id: u64,
        offset: u64,
        size: Option<u64>,
    },
    Texture {
        texture_id: u64,
    },
    Sampler {
        sampler_id: u64,
    },
}

/// Descriptor for creating a bind group.
#[derive(Debug, Clone)]
pub struct BindGroupDescriptor {
    pub label: String,
    pub layout_index: u32,
    pub entries: Vec<BindGroupEntry>,
}

/// Bind group layout entry.
#[derive(Debug, Clone)]
pub struct BindGroupLayoutEntry {
    pub binding: u32,
    pub visibility: ShaderStages,
    pub ty: BindingType,
}

/// Shader stage visibility flags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShaderStages(u32);

impl ShaderStages {
    pub const VERTEX: Self = Self(wgpu::ShaderStages::VERTEX.bits());
    pub const FRAGMENT: Self = Self(wgpu::ShaderStages::FRAGMENT.bits());
    pub const COMPUTE: Self = Self(wgpu::ShaderStages::COMPUTE.bits());
    pub const VERTEX_FRAGMENT: Self =
        Self(wgpu::ShaderStages::VERTEX.bits() | wgpu::ShaderStages::FRAGMENT.bits());

    pub fn to_wgpu(self) -> wgpu::ShaderStages {
        wgpu::ShaderStages::from_bits_truncate(self.0)
    }
}

impl std::ops::BitOr for ShaderStages {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

/// Binding type for bind group layout entries.
#[derive(Debug, Clone)]
pub enum BindingType {
    UniformBuffer,
    StorageBuffer { read_only: bool },
    Texture,
    StorageTexture,
    Sampler,
}

/// Bind group layout descriptor.
#[derive(Debug, Clone)]
pub struct BindGroupLayoutDescriptor {
    pub label: String,
    pub entries: Vec<BindGroupLayoutEntry>,
}

/// A texture obtained from the surface for the current frame.
#[derive(Debug)]
pub struct SurfaceTexture {
    pub texture: wgpu::SurfaceTexture,
    pub view: wgpu::TextureView,
}

/// A recorded command buffer ready for submission.
#[derive(Debug)]
pub struct CommandBuffer {
    pub inner: wgpu::CommandBuffer,
}

/// Reported hardware ray-tracing support for a backend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RayTracingCapabilities {
    pub supported: bool,
    pub max_recursion_depth: u32,
    pub max_geometries_per_blas: u32,
    pub prefers_hardware: bool,
}

impl RayTracingCapabilities {
    pub const fn unsupported() -> Self {
        Self {
            supported: false,
            max_recursion_depth: 0,
            max_geometries_per_blas: 0,
            prefers_hardware: false,
        }
    }
}

/// Native ray-tracing acceleration-structure level.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccelerationStructureLevel {
    Bottom,
    Top,
}

/// Geometry kind used by a BLAS build.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RayTracingGeometryKind {
    Triangles,
    Aabbs,
}

/// One geometry contribution for a BLAS build.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccelerationStructureGeometryDesc {
    pub geometry_kind: RayTracingGeometryKind,
    pub vertex_buffer_id: u64,
    pub index_buffer_id: Option<u64>,
    pub primitive_count: u32,
}

/// Backend-neutral acceleration-structure descriptor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccelerationStructureDescriptor {
    pub label: String,
    pub level: AccelerationStructureLevel,
    pub geometries: Vec<AccelerationStructureGeometryDesc>,
    pub instance_count: u32,
}

/// Opaque handle to a backend acceleration structure.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GpuAccelerationStructure {
    pub id: u64,
    pub desc: AccelerationStructureDescriptor,
}

/// Build/update mode for acceleration structures.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccelerationStructureBuildMode {
    Build,
    Refit,
}

/// One acceleration-structure build request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccelerationStructureBuildDesc {
    pub target_id: u64,
    pub mode: AccelerationStructureBuildMode,
    pub scratch_buffer_id: Option<u64>,
}

/// Backend-neutral ray-tracing pipeline descriptor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RayTracingPipelineDescriptor {
    pub label: String,
    pub ray_generation_entry: String,
    pub miss_entry: String,
    pub closest_hit_entry: String,
    pub max_recursion_depth: u32,
}

/// Opaque handle to a backend ray-tracing pipeline.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GpuRayTracingPipeline {
    pub id: u64,
    pub desc: RayTracingPipelineDescriptor,
}

/// Backend-neutral RT dispatch request.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RayTracingDispatchDesc {
    pub pipeline_id: u64,
    pub scene_id: u64,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
}

/// Logical command recorder for backend RT work scheduling.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RayTracingCommandRecorder {
    pub label: String,
    pub build_count: usize,
    pub dispatch_count: usize,
}

/// Load operation for a render pass attachment.
#[derive(Debug, Clone, Copy)]
pub enum LoadOp {
    Clear([f32; 4]),
    ClearDepth(f32),
    Load,
}

/// Store operation for a render pass attachment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreOp {
    Store,
    Discard,
}

/// Pipeline stage for barrier insertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PipelineStage {
    VertexInput,
    VertexShader,
    FragmentShader,
    EarlyDepth,
    LateDepth,
    ColorOutput,
    ComputeShader,
    Transfer,
    AllGraphics,
    AllCommands,
}
