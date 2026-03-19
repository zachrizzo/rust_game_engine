//! Shared viewport attachment layout and texture ownership.

use forge_render_backend::{TextureFormat, TextureUsages};
use serde::{Deserialize, Serialize};

use crate::renderer::RendererHdrFormat;

/// Logical attachments owned by a shared viewport renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OffscreenTextureKind {
    Color,
    Depth,
    GBufferAlbedo,
    GBufferNormalRoughness,
    GBufferMaterial,
    MotionVectors,
    Lighting,
    Reflections,
    History,
}

/// Serializable attachment description for tooling and runtime setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OffscreenTextureSpec {
    pub kind: OffscreenTextureKind,
    pub label: String,
    pub format: TextureFormat,
    pub usage: TextureUsages,
}

fn hdr_format(format: RendererHdrFormat) -> TextureFormat {
    match format {
        RendererHdrFormat::Rgba16Float => TextureFormat::Rgba16Float,
        RendererHdrFormat::Rgba32Float => TextureFormat::Rgba32Float,
    }
}

/// Build the shared viewport attachment spec list for the current HDR mode.
pub fn build_offscreen_texture_specs(hdr: RendererHdrFormat) -> Vec<OffscreenTextureSpec> {
    let hdr = hdr_format(hdr);
    vec![
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::Color,
            label: "offscreen_color".to_string(),
            format: TextureFormat::Bgra8UnormSrgb,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::Depth,
            label: "offscreen_depth".to_string(),
            format: TextureFormat::Depth32Float,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::GBufferAlbedo,
            label: "gbuffer_albedo".to_string(),
            format: hdr,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::GBufferNormalRoughness,
            label: "gbuffer_normal_roughness".to_string(),
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::GBufferMaterial,
            label: "gbuffer_material".to_string(),
            format: TextureFormat::Rg16Float,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::MotionVectors,
            label: "motion_vectors".to_string(),
            format: TextureFormat::Rg16Float,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::Lighting,
            label: "lighting".to_string(),
            format: hdr,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::Reflections,
            label: "reflections".to_string(),
            format: hdr,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
        OffscreenTextureSpec {
            kind: OffscreenTextureKind::History,
            label: "history".to_string(),
            format: hdr,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING,
        },
    ]
}

/// Offscreen render target for editor/runtime viewport rendering.
pub struct OffscreenTarget {
    pub color_texture: wgpu::Texture,
    pub color_view: wgpu::TextureView,
    pub depth_texture: wgpu::Texture,
    pub depth_view: wgpu::TextureView,
    pub width: u32,
    pub height: u32,
}

impl OffscreenTarget {
    pub fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let (color_texture, color_view) = Self::create_color(device, width, height);
        let (depth_texture, depth_view) = Self::create_depth(device, width, height);
        Self {
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            width: width.max(1),
            height: height.max(1),
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if width == self.width && height == self.height {
            return;
        }
        let (color_texture, color_view) = Self::create_color(device, width, height);
        let (depth_texture, depth_view) = Self::create_depth(device, width, height);
        self.color_texture = color_texture;
        self.color_view = color_view;
        self.depth_texture = depth_texture;
        self.depth_view = depth_view;
        self.width = width;
        self.height = height;
    }

    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn create_color(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen_color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Bgra8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    }

    fn create_depth(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen_depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        (texture, view)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offscreen_specs_include_deferred_and_history_targets() {
        let specs = build_offscreen_texture_specs(RendererHdrFormat::Rgba16Float);
        assert_eq!(specs[0].kind, OffscreenTextureKind::Color);
        assert!(
            specs
                .iter()
                .any(|spec| spec.kind == OffscreenTextureKind::MotionVectors)
        );
        assert!(
            specs
                .iter()
                .any(|spec| spec.kind == OffscreenTextureKind::Reflections)
        );
        assert!(
            specs
                .iter()
                .any(|spec| spec.kind == OffscreenTextureKind::History)
        );
    }

    #[test]
    fn offscreen_spec_serde_roundtrip() {
        let spec = OffscreenTextureSpec {
            kind: OffscreenTextureKind::Lighting,
            label: "lighting".to_string(),
            format: TextureFormat::Rgba16Float,
            usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        };
        let json = serde_json::to_string(&spec).expect("serialize");
        let restored: OffscreenTextureSpec = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(spec, restored);
    }
}
