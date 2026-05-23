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

/// Build the shared viewport attachment spec list for the current HDR mode.
pub fn build_offscreen_texture_specs(hdr: RendererHdrFormat) -> Vec<OffscreenTextureSpec> {
    let hdr = hdr.to_texture_format();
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
        use crate::gpu_util::ATTACHMENT_USAGE;
        let w = width.max(1);
        let h = height.max(1);
        let (color_texture, color_view) = crate::gpu_util::create_texture_2d(
            device,
            "offscreen_color",
            w,
            h,
            wgpu::TextureFormat::Bgra8UnormSrgb,
            ATTACHMENT_USAGE,
        );
        let (depth_texture, depth_view) = crate::gpu_util::create_texture_2d(
            device,
            "offscreen_depth",
            w,
            h,
            wgpu::TextureFormat::Depth32Float,
            ATTACHMENT_USAGE,
        );
        Self {
            color_texture,
            color_view,
            depth_texture,
            depth_view,
            width: w,
            height: h,
        }
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        let w = width.max(1);
        let h = height.max(1);
        if w == self.width && h == self.height {
            return;
        }
        *self = Self::new(device, w, h);
    }

    pub fn color_view(&self) -> &wgpu::TextureView {
        &self.color_view
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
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
