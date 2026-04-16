//! GPU texture array types for PBR voxel materials.
//!
//! The actual GPU texture array creation lives in the editor binary because it
//! must share the exact `wgpu` version used by `egui_wgpu`. This module owns
//! the shared CPU-side descriptions and the packed GPU material layout.

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

const TEXTURE_MASK_BITS: u32 = 0xFF;
const SURFACE_FLAG_SHIFT: u32 = 8;

/// CPU-side material flags used by the shared renderer.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(transparent)]
pub struct MaterialSurfaceFlags(u32);

impl MaterialSurfaceFlags {
    pub const CONTRIBUTES_GI: Self = Self(1 << 0);
    pub const RECEIVES_GI: Self = Self(1 << 1);
    pub const RECEIVES_REFLECTIONS: Self = Self(1 << 2);
    pub const EMISSIVE: Self = Self(1 << 3);

    pub const fn empty() -> Self {
        Self(0)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn from_packed_word(word: u32) -> Self {
        Self(word >> SURFACE_FLAG_SHIFT)
    }

    pub const fn pack_into_word(self, texture_mask: u32) -> u32 {
        (texture_mask & TEXTURE_MASK_BITS) | (self.bits() << SURFACE_FLAG_SHIFT)
    }
}

impl Default for MaterialSurfaceFlags {
    fn default() -> Self {
        Self::CONTRIBUTES_GI | Self::RECEIVES_GI | Self::RECEIVES_REFLECTIONS
    }
}

impl std::ops::BitOr for MaterialSurfaceFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl std::ops::BitOrAssign for MaterialSurfaceFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

/// Per-material data sent to the GPU as a storage buffer.
///
/// Size: 48 bytes (multiple of 16 for GPU alignment).
#[repr(C)]
#[derive(
    Copy, Clone, Debug, Serialize, Deserialize, PartialEq, bytemuck::Pod, bytemuck::Zeroable,
)]
pub struct GpuMaterialData {
    /// Fallback albedo RGB. `color.a` stores emissive R.
    pub color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub texture_scale: f32,
    /// Low 8 bits = texture mask, upper bits = [`MaterialSurfaceFlags`].
    pub has_textures: u32,
    pub detail_fade_start: f32,
    pub detail_fade_end: f32,
    /// Emissive G/B channels.
    pub _pad: [f32; 2],
}

impl GpuMaterialData {
    pub fn texture_mask(&self) -> u32 {
        self.has_textures & TEXTURE_MASK_BITS
    }

    pub fn surface_flags(&self) -> MaterialSurfaceFlags {
        MaterialSurfaceFlags::from_packed_word(self.has_textures)
    }

    pub fn emissive(&self) -> [f32; 3] {
        [self.color[3], self._pad[0], self._pad[1]]
    }

    fn from_material_desc(mat: &MaterialDesc, texture_mask: u32) -> Self {
        let emissive = [
            mat.emissive_color[0] * mat.emissive_intensity,
            mat.emissive_color[1] * mat.emissive_intensity,
            mat.emissive_color[2] * mat.emissive_intensity,
        ];

        let mut flags = mat.material_flags;
        if emissive.iter().any(|channel| channel.abs() > f32::EPSILON) {
            flags |= MaterialSurfaceFlags::EMISSIVE;
        }

        Self {
            color: [mat.color[0], mat.color[1], mat.color[2], emissive[0]],
            metallic: mat.metallic,
            roughness: mat.roughness,
            texture_scale: mat.texture_scale,
            has_textures: flags.pack_into_word(texture_mask),
            detail_fade_start: mat.detail_fade_start,
            detail_fade_end: mat.detail_fade_end,
            _pad: [emissive[1], emissive[2]],
        }
    }
}

/// Minimal subset of material fields needed to build GPU resources.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaterialDesc {
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive_color: [f32; 3],
    pub emissive_intensity: f32,
    pub texture_scale: f32,
    pub albedo_texture: Option<String>,
    pub normal_texture: Option<String>,
    pub roughness_metallic_texture: Option<String>,
    pub detail_fade_start: f32,
    pub detail_fade_end: f32,
    pub material_flags: MaterialSurfaceFlags,
}

/// Generate a solid-color RGBA pixel buffer at the given resolution.
fn fill_solid(r: u8, g: u8, b: u8, a: u8, resolution: u32) -> Vec<u8> {
    let pixel_count = (resolution * resolution) as usize;
    let mut data = Vec::with_capacity(pixel_count * 4);
    for _ in 0..pixel_count {
        data.extend_from_slice(&[r, g, b, a]);
    }
    data
}

/// Try to load and resize an image into raw RGBA bytes.
fn load_and_resize(path: &str, resolution: u32) -> Option<Vec<u8>> {
    let img = match image::open(path) {
        Ok(img) => {
            info!("Loaded texture: {path}");
            img.to_rgba8()
        }
        Err(error) => {
            warn!("Failed to load texture '{path}': {error}");
            return None;
        }
    };

    let resized = image::imageops::resize(
        &img,
        resolution,
        resolution,
        image::imageops::FilterType::Lanczos3,
    );

    Some(resized.into_raw())
}

/// Try to load a texture from an optional path, falling back to a solid-color
/// fill. If the texture loads successfully, sets the corresponding bit in
/// `texture_mask`.
fn load_texture_or_fallback(
    texture_path: Option<&str>,
    fallback: Vec<u8>,
    texture_resolution: u32,
    mask_bit: u32,
    texture_mask: &mut u32,
) -> Vec<u8> {
    let loaded = texture_path.and_then(|path| load_and_resize(path, texture_resolution));
    if loaded.is_some() {
        *texture_mask |= mask_bit;
    }
    loaded.unwrap_or(fallback)
}

/// Build the packed GPU material data and texture layers.
pub fn build_material_data(
    materials: &[MaterialDesc],
    texture_resolution: u32,
) -> (
    Vec<GpuMaterialData>,
    Vec<Vec<u8>>,
    Vec<Vec<u8>>,
    Vec<Vec<u8>>,
) {
    let mut gpu_materials = Vec::with_capacity(materials.len());
    let mut albedo_layers = Vec::with_capacity(materials.len());
    let mut normal_layers = Vec::with_capacity(materials.len());
    let mut arm_layers = Vec::with_capacity(materials.len());

    for mat in materials {
        let mut texture_mask = 0u32;

        albedo_layers.push(load_texture_or_fallback(
            mat.albedo_texture.as_deref(),
            fill_solid(
                (mat.color[0].clamp(0.0, 1.0) * 255.0) as u8,
                (mat.color[1].clamp(0.0, 1.0) * 255.0) as u8,
                (mat.color[2].clamp(0.0, 1.0) * 255.0) as u8,
                255,
                texture_resolution,
            ),
            texture_resolution,
            1,
            &mut texture_mask,
        ));

        normal_layers.push(load_texture_or_fallback(
            mat.normal_texture.as_deref(),
            fill_solid(128, 128, 255, 255, texture_resolution),
            texture_resolution,
            2,
            &mut texture_mask,
        ));

        arm_layers.push(load_texture_or_fallback(
            mat.roughness_metallic_texture.as_deref(),
            fill_solid(
                255,
                (mat.roughness.clamp(0.0, 1.0) * 255.0) as u8,
                (mat.metallic.clamp(0.0, 1.0) * 255.0) as u8,
                255,
                texture_resolution,
            ),
            texture_resolution,
            4,
            &mut texture_mask,
        ));

        gpu_materials.push(GpuMaterialData::from_material_desc(mat, texture_mask));
    }

    (gpu_materials, albedo_layers, normal_layers, arm_layers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_material_packs_emissive_and_flags() {
        let material = MaterialDesc {
            color: [0.25, 0.5, 0.75],
            roughness: 0.6,
            metallic: 0.1,
            emissive_color: [1.0, 0.5, 0.25],
            emissive_intensity: 2.0,
            texture_scale: 1.0,
            albedo_texture: None,
            normal_texture: None,
            roughness_metallic_texture: None,
            detail_fade_start: 32.0,
            detail_fade_end: 64.0,
            material_flags: MaterialSurfaceFlags::CONTRIBUTES_GI
                | MaterialSurfaceFlags::RECEIVES_REFLECTIONS,
        };

        let (gpu, _, _, _) = build_material_data(&[material], 4);
        assert_eq!(gpu.len(), 1);
        assert_eq!(gpu[0].texture_mask(), 0);
        assert!(
            gpu[0]
                .surface_flags()
                .contains(MaterialSurfaceFlags::CONTRIBUTES_GI)
        );
        assert!(
            gpu[0]
                .surface_flags()
                .contains(MaterialSurfaceFlags::RECEIVES_REFLECTIONS)
        );
        assert!(
            gpu[0]
                .surface_flags()
                .contains(MaterialSurfaceFlags::EMISSIVE)
        );
        assert_eq!(gpu[0].emissive(), [2.0, 1.0, 0.5]);
    }

    #[test]
    fn material_desc_serde_roundtrip() {
        let material = MaterialDesc {
            color: [0.2, 0.4, 0.6],
            roughness: 0.8,
            metallic: 0.2,
            emissive_color: [0.0, 1.0, 0.0],
            emissive_intensity: 3.0,
            texture_scale: 2.0,
            albedo_texture: Some("foo.png".into()),
            normal_texture: None,
            roughness_metallic_texture: Some("arm.png".into()),
            detail_fade_start: 10.0,
            detail_fade_end: 20.0,
            material_flags: MaterialSurfaceFlags::default(),
        };

        let json = serde_json::to_string(&material).expect("serialize");
        let restored: MaterialDesc = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(material, restored);
    }
}
