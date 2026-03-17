//! GPU texture array types for PBR voxel materials.
//!
//! Provides [`GpuMaterialData`] (the per-material struct sent to the GPU)
//! and [`MaterialDesc`] (a CPU-side description used to build GPU resources).
//!
//! The actual GPU texture array creation lives in the editor binary
//! (`forge-editor-bin`) because it must use the same wgpu version as
//! `egui_wgpu`.  This module provides the shared data types.

/// Per-material data sent to the GPU as a storage buffer.
///
/// The shader indexes into `materials[material_id]` to get fallback
/// color, roughness, metallic, texture scale, and a bitmask indicating
/// which texture arrays contain real data for this material.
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
    /// Future: path to an albedo texture file.
    pub albedo_texture: Option<String>,
    /// Future: path to a normal texture file.
    pub normal_texture: Option<String>,
    /// Future: path to an ARM texture file.
    pub roughness_metallic_texture: Option<String>,
}

/// Build the [`GpuMaterialData`] array from material descriptions.
///
/// Returns `(gpu_materials, albedo_pixels, normal_pixels, arm_pixels)` where
/// each pixel vec has one `[u8; 4]` entry per material (1x1 solid-color
/// fallback).
pub fn build_material_data(
    materials: &[MaterialDesc],
) -> (Vec<GpuMaterialData>, Vec<[u8; 4]>, Vec<[u8; 4]>, Vec<[u8; 4]>) {
    let mut gpu_materials = Vec::with_capacity(materials.len());
    let mut albedo_pixels = Vec::with_capacity(materials.len());
    let mut normal_pixels = Vec::with_capacity(materials.len());
    let mut arm_pixels = Vec::with_capacity(materials.len());

    for mat in materials {
        // Albedo: sRGB color
        albedo_pixels.push([
            (mat.color[0].clamp(0.0, 1.0) * 255.0) as u8,
            (mat.color[1].clamp(0.0, 1.0) * 255.0) as u8,
            (mat.color[2].clamp(0.0, 1.0) * 255.0) as u8,
            255,
        ]);
        // Normal: flat normal pointing up in tangent space
        normal_pixels.push([128, 128, 255, 255]);
        // ARM: AO=1.0, Roughness, Metallic
        arm_pixels.push([
            255,
            (mat.roughness.clamp(0.0, 1.0) * 255.0) as u8,
            (mat.metallic.clamp(0.0, 1.0) * 255.0) as u8,
            255,
        ]);

        let mut has_textures: u32 = 0;
        if mat.albedo_texture.is_some() {
            has_textures |= 1;
        }
        if mat.normal_texture.is_some() {
            has_textures |= 2;
        }
        if mat.roughness_metallic_texture.is_some() {
            has_textures |= 4;
        }

        gpu_materials.push(GpuMaterialData {
            color: [mat.color[0], mat.color[1], mat.color[2], 1.0],
            metallic: mat.metallic,
            roughness: mat.roughness,
            texture_scale: mat.texture_scale,
            has_textures,
        });
    }

    (gpu_materials, albedo_pixels, normal_pixels, arm_pixels)
}
