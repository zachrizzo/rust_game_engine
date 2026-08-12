use super::Voxel;
use serde::{Deserialize, Serialize};

/// Legacy/default chunk resolution used by older call sites.
pub const CHUNK_SIZE: usize = 16;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoxelChunk {
    pub position: glam::IVec3,
    pub voxels: Vec<Voxel>,
    pub resolution: usize,
    pub mesh_dirty: bool,
}

impl VoxelChunk {
    /// Construct a chunk at the default resolution (`CHUNK_SIZE`).
    pub fn new(position: glam::IVec3) -> Self {
        Self::with_resolution(position, CHUNK_SIZE)
    }

    /// Construct a chunk with runtime-configurable resolution.
    pub fn with_resolution(position: glam::IVec3, resolution: usize) -> Self {
        let resolution = resolution.max(1);
        let voxel_count = resolution * resolution * resolution;
        Self {
            position,
            voxels: vec![Voxel::air(); voxel_count],
            resolution,
            mesh_dirty: true,
        }
    }

    pub fn resolution(&self) -> usize {
        self.resolution
    }

    #[inline]
    fn index(&self, x: usize, y: usize, z: usize) -> Option<usize> {
        if x < self.resolution && y < self.resolution && z < self.resolution {
            Some((x * self.resolution + y) * self.resolution + z)
        } else {
            None
        }
    }

    pub fn get_voxel(&self, x: usize, y: usize, z: usize) -> Voxel {
        self.index(x, y, z)
            .map(|idx| self.voxels[idx])
            .unwrap_or_else(Voxel::air)
    }

    pub fn set_voxel(&mut self, x: usize, y: usize, z: usize, voxel: Voxel) {
        if let Some(idx) = self.index(x, y, z) {
            self.voxels[idx] = voxel;
            self.mesh_dirty = true;
        }
    }

    /// Create a lower-resolution version of this chunk by sampling density
    /// in blocks of `factor x factor x factor` voxels.
    pub fn downsample(&self, factor: usize) -> VoxelChunk {
        let factor = factor.max(1);
        let new_res = (self.resolution() / factor).max(2);
        let mut downsampled = VoxelChunk::with_resolution(self.position, new_res);

        for dx in 0..new_res {
            for dy in 0..new_res {
                for dz in 0..new_res {
                    // Sample the center of each block
                    let sx = (dx * factor + factor / 2).min(self.resolution() - 1);
                    let sy = (dy * factor + factor / 2).min(self.resolution() - 1);
                    let sz = (dz * factor + factor / 2).min(self.resolution() - 1);
                    let voxel = self.get_voxel(sx, sy, sz);
                    downsampled.set_voxel(dx, dy, dz, voxel);
                }
            }
        }
        downsampled
    }
}

pub struct ChunkMesh {
    pub vertices: Vec<VoxelVertex>,
    pub indices: Vec<u32>,
}

impl ChunkMesh {
    pub fn new() -> Self {
        Self {
            vertices: Vec::new(),
            indices: Vec::new(),
        }
    }

    /// Push a quad (two triangles) from 4 vertices already appended to
    /// `self.vertices`. Call this right after pushing 4 vertices so that
    /// `base_idx` equals `self.vertices.len() - 4` cast to u32.
    ///
    /// Winding: `[base, base+1, base+2]` and `[base, base+2, base+3]`.
    #[inline]
    pub fn push_quad_indices(&mut self, base_idx: u32) {
        self.indices.push(base_idx);
        self.indices.push(base_idx + 1);
        self.indices.push(base_idx + 2);
        self.indices.push(base_idx);
        self.indices.push(base_idx + 2);
        self.indices.push(base_idx + 3);
    }

    /// Push a single triangle from 3 vertices already appended.
    #[inline]
    pub fn push_tri_indices(&mut self, base_idx: u32) {
        self.indices.push(base_idx);
        self.indices.push(base_idx + 1);
        self.indices.push(base_idx + 2);
    }
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VoxelVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
    pub material_id: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::{Voxel, VoxelMaterialId};

    #[test]
    fn test_chunk_new_is_all_air() {
        let chunk = VoxelChunk::new(glam::IVec3::ZERO);
        for x in 0..CHUNK_SIZE {
            for y in 0..CHUNK_SIZE {
                for z in 0..CHUNK_SIZE {
                    assert!(chunk.get_voxel(x, y, z).is_air());
                }
            }
        }
    }

    #[test]
    fn test_chunk_get_set_voxel() {
        let mut chunk = VoxelChunk::new(glam::IVec3::ZERO);
        let stone = Voxel::solid(VoxelMaterialId::STONE);
        chunk.set_voxel(5, 10, 3, stone);
        let v = chunk.get_voxel(5, 10, 3);
        assert_eq!(v.material, VoxelMaterialId::STONE);
        assert_eq!(v.density, 1.0);
    }

    #[test]
    fn test_chunk_out_of_bounds_returns_air() {
        let chunk = VoxelChunk::new(glam::IVec3::ZERO);
        assert!(chunk.get_voxel(CHUNK_SIZE, 0, 0).is_air());
        assert!(chunk.get_voxel(0, CHUNK_SIZE, 0).is_air());
        assert!(chunk.get_voxel(0, 0, CHUNK_SIZE).is_air());
    }

    #[test]
    fn test_set_voxel_marks_dirty() {
        let mut chunk = VoxelChunk::new(glam::IVec3::ZERO);
        chunk.mesh_dirty = false;
        chunk.set_voxel(0, 0, 0, Voxel::solid(VoxelMaterialId::DIRT));
        assert!(chunk.mesh_dirty);
    }

    #[test]
    fn test_chunk_runtime_resolution() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 8);
        assert_eq!(chunk.resolution(), 8);

        let dirt = Voxel::solid(VoxelMaterialId::DIRT);
        chunk.set_voxel(7, 7, 7, dirt);
        assert_eq!(chunk.get_voxel(7, 7, 7).material, VoxelMaterialId::DIRT);
        assert!(chunk.get_voxel(8, 7, 7).is_air());
    }

    #[test]
    fn test_downsample_by_two_halves_resolution() {
        let chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 16);
        let downsampled = chunk.downsample(2);
        assert_eq!(downsampled.resolution(), 8);
    }

    #[test]
    fn test_downsample_preserves_center_voxel() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 16);
        // Set a stone voxel at (5, 5, 5)
        let stone = Voxel::solid(VoxelMaterialId::STONE);
        chunk.set_voxel(5, 5, 5, stone);

        let downsampled = chunk.downsample(2);
        // With factor=2, downsampled voxel (2,2,2) samples from (2*2+1, 2*2+1, 2*2+1) = (5,5,5)
        let v = downsampled.get_voxel(2, 2, 2);
        assert_eq!(v.material, VoxelMaterialId::STONE);
        assert_eq!(v.density, 1.0);
    }

    #[test]
    fn test_downsample_factor_one_keeps_resolution() {
        let chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 16);
        let downsampled = chunk.downsample(1);
        assert_eq!(downsampled.resolution(), 16);
    }

    #[test]
    fn test_downsample_minimum_resolution_is_two() {
        let chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 4);
        // factor 8 would give 4/8=0 but we clamp to 2
        let downsampled = chunk.downsample(8);
        assert_eq!(downsampled.resolution(), 2);
    }
}
