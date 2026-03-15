//! Render graph resource types and handles.

use forge_render_backend::{BufferUsages, TextureFormat, TextureUsages};

/// An opaque handle to a render graph resource (texture or buffer).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceHandle(pub(crate) u32);

impl ResourceHandle {
    /// Returns the raw index of this handle.
    pub fn index(self) -> u32 {
        self.0
    }
}

/// How a pass accesses a resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceAccess {
    Read,
    Write,
    ReadWrite,
}

/// Description for a transient texture created by the render graph.
#[derive(Debug, Clone)]
pub struct TextureDesc {
    pub label: String,
    pub width: u32,
    pub height: u32,
    pub depth_or_array_layers: u32,
    pub mip_level_count: u32,
    pub sample_count: u32,
    pub format: TextureFormat,
    pub usage: TextureUsages,
}

impl Default for TextureDesc {
    fn default() -> Self {
        Self {
            label: String::new(),
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
            mip_level_count: 1,
            sample_count: 1,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        }
    }
}

/// Description for a transient buffer created by the render graph.
#[derive(Debug, Clone)]
pub struct BufferDesc {
    pub label: String,
    pub size: u64,
    pub usage: BufferUsages,
}

impl Default for BufferDesc {
    fn default() -> Self {
        Self {
            label: String::new(),
            size: 0,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        }
    }
}

/// Internal resource data for the render graph.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub(crate) enum ResourceData {
    ImportedTexture { label: String },
    ImportedBuffer { label: String },
    TransientTexture(TextureDesc),
    TransientBuffer(BufferDesc),
}

impl ResourceData {
    #[allow(dead_code)]
    pub(crate) fn label(&self) -> &str {
        match self {
            Self::ImportedTexture { label } | Self::ImportedBuffer { label } => label,
            Self::TransientTexture(desc) => &desc.label,
            Self::TransientBuffer(desc) => &desc.label,
        }
    }
}
