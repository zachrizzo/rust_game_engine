use super::Voxel;

pub const CHUNK_SIZE: usize = 16;

pub struct VoxelChunk {
    pub position: glam::IVec3,
    pub voxels: Box<[[[Voxel; CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE]>,
    pub mesh_dirty: bool,
}

impl VoxelChunk {
    pub fn new(position: glam::IVec3) -> Self {
        Self {
            position,
            voxels: Box::new([[[Voxel::air(); CHUNK_SIZE]; CHUNK_SIZE]; CHUNK_SIZE]),
            mesh_dirty: true,
        }
    }

    pub fn get_voxel(&self, x: usize, y: usize, z: usize) -> Voxel {
        if x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE {
            self.voxels[x][y][z]
        } else {
            Voxel::air()
        }
    }

    pub fn set_voxel(&mut self, x: usize, y: usize, z: usize, voxel: Voxel) {
        if x < CHUNK_SIZE && y < CHUNK_SIZE && z < CHUNK_SIZE {
            self.voxels[x][y][z] = voxel;
            self.mesh_dirty = true;
        }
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
}

#[repr(C)]
#[derive(Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct VoxelVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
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
}
