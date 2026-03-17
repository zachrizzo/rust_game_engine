//! GPU texture array types for PBR voxel materials.
//!
//! Provides [`GpuMaterialData`] (the per-material struct sent to the GPU)
//! and [`MaterialDesc`] (a CPU-side description used to build GPU resources).
//!
//! The actual GPU texture array creation lives in the editor binary
//! (`forge-editor-bin`) because it must use the same wgpu version as
//! `egui_wgpu`.  This module provides the shared data types.

use tracing::{info, warn};

/// Per-material data sent to the GPU as a storage buffer.
///
/// The shader indexes into `materials[material_id]` to get fallback
/// color, roughness, metallic, texture scale, and a bitmask indicating
/// which texture arrays contain real data for this material.
///
/// Size: 48 bytes (multiple of 16 for GPU alignment).
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuMaterialData {
    /// Fallback albedo RGBA (used when `has_textures` bit 0 is unset).
    pub color: [f32; 4],
    /// PBR metallic factor.
    pub metallic: f32,
    /// PBR roughness factor.
    pub roughness: f32,
    /// UV scale for triplanar / tiling.
    pub texture_scale: f32,
    /// Bitmask: bit0 = albedo, bit1 = normal, bit2 = arm.
    pub has_textures: u32,
    /// Distance from camera where detail textures start fading.
    pub detail_fade_start: f32,
    /// Distance from camera where detail textures are fully faded out.
    pub detail_fade_end: f32,
    /// Padding to reach 48 bytes (multiple of 16).
    pub _pad: [f32; 2],
}

/// Minimal subset of `VoxelMaterial` fields needed to build GPU resources.
///
/// This avoids a hard dependency on `forge-terrain` from code that creates
/// the GPU texture arrays.
pub struct MaterialDesc {
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub texture_scale: f32,
    /// Path to an albedo texture file.
    pub albedo_texture: Option<String>,
    /// Path to a normal texture file.
    pub normal_texture: Option<String>,
    /// Path to an ARM texture file.
    pub roughness_metallic_texture: Option<String>,
    /// Distance from camera where detail textures start fading.
    pub detail_fade_start: f32,
    /// Distance from camera where detail textures are fully faded out.
    pub detail_fade_end: f32,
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

/// Try to load an image from `path`, resize it to `resolution x resolution`,
/// and return the raw RGBA bytes.  Returns `None` if the file does not exist
/// or cannot be decoded.
fn load_and_resize(path: &str, resolution: u32) -> Option<Vec<u8>> {
    let img = match image::open(path) {
        Ok(img) => {
            info!("Loaded texture: {path}");
            img.to_rgba8()
        }
        Err(e) => {
            warn!("Failed to load texture '{path}': {e}");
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

/// Build the [`GpuMaterialData`] array from material descriptions.
///
/// Returns `(gpu_materials, albedo_layers, normal_layers, arm_layers)` where
/// each layer vec has one `Vec<u8>` entry per material containing
/// `texture_resolution * texture_resolution * 4` bytes of RGBA pixel data.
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
    let mut albedo_layers: Vec<Vec<u8>> = Vec::with_capacity(materials.len());
    let mut normal_layers: Vec<Vec<u8>> = Vec::with_capacity(materials.len());
    let mut arm_layers: Vec<Vec<u8>> = Vec::with_capacity(materials.len());

    for mat in materials {
        let mut has_textures: u32 = 0;

        // --- Albedo ---
        let albedo = mat
            .albedo_texture
            .as_deref()
            .and_then(|p| load_and_resize(p, texture_resolution));

        if albedo.is_some() {
            has_textures |= 1;
        }

        albedo_layers.push(albedo.unwrap_or_else(|| {
            fill_solid(
                (mat.color[0].clamp(0.0, 1.0) * 255.0) as u8,
                (mat.color[1].clamp(0.0, 1.0) * 255.0) as u8,
                (mat.color[2].clamp(0.0, 1.0) * 255.0) as u8,
                255,
                texture_resolution,
            )
        }));

        // --- Normal ---
        let normal = mat
            .normal_texture
            .as_deref()
            .and_then(|p| load_and_resize(p, texture_resolution));

        if normal.is_some() {
            has_textures |= 2;
        }

        normal_layers.push(
            normal.unwrap_or_else(|| fill_solid(128, 128, 255, 255, texture_resolution)),
        );

        // --- ARM (AO / Roughness / Metallic) ---
        let arm = mat
            .roughness_metallic_texture
            .as_deref()
            .and_then(|p| load_and_resize(p, texture_resolution));

        if arm.is_some() {
            has_textures |= 4;
        }

        arm_layers.push(arm.unwrap_or_else(|| {
            fill_solid(
                255,
                (mat.roughness.clamp(0.0, 1.0) * 255.0) as u8,
                (mat.metallic.clamp(0.0, 1.0) * 255.0) as u8,
                255,
                texture_resolution,
            )
        }));

        // --- GPU material struct ---
        gpu_materials.push(GpuMaterialData {
            color: [mat.color[0], mat.color[1], mat.color[2], 1.0],
            metallic: mat.metallic,
            roughness: mat.roughness,
            texture_scale: mat.texture_scale,
            has_textures,
            detail_fade_start: mat.detail_fade_start,
            detail_fade_end: mat.detail_fade_end,
            _pad: [0.0; 2],
        });
    }

    (gpu_materials, albedo_layers, normal_layers, arm_layers)
}
