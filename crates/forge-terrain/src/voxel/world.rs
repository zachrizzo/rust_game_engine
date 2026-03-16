use std::collections::HashMap;

use super::chunk::{ChunkMesh, VoxelChunk, CHUNK_SIZE};
use super::config::{MeshingMode, VoxelWorldConfig};
use super::generation::generate_chunk;
use super::{default_materials, Voxel, VoxelMaterial};

pub struct VoxelWorld {
    pub chunks: HashMap<glam::IVec3, VoxelChunk>,
    pub config: VoxelWorldConfig,
    pub materials: Vec<VoxelMaterial>,
}

impl VoxelWorld {
    pub fn new(config: VoxelWorldConfig) -> Self {
        Self {
            chunks: HashMap::new(),
            config,
            materials: default_materials(),
        }
    }

    fn world_to_chunk(coord: i32) -> (i32, usize) {
        let cs = CHUNK_SIZE as i32;
        let chunk = coord.div_euclid(cs);
        let local = coord.rem_euclid(cs) as usize;
        (chunk, local)
    }

    pub fn get_voxel(&self, world_x: i32, world_y: i32, world_z: i32) -> Voxel {
        let (cx, lx) = Self::world_to_chunk(world_x);
        let (cy, ly) = Self::world_to_chunk(world_y);
        let (cz, lz) = Self::world_to_chunk(world_z);
        let chunk_pos = glam::IVec3::new(cx, cy, cz);

        match self.chunks.get(&chunk_pos) {
            Some(chunk) => chunk.get_voxel(lx, ly, lz),
            None => Voxel::air(),
        }
    }

    pub fn set_voxel(&mut self, world_x: i32, world_y: i32, world_z: i32, voxel: Voxel) {
        let (cx, lx) = Self::world_to_chunk(world_x);
        let (cy, ly) = Self::world_to_chunk(world_y);
        let (cz, lz) = Self::world_to_chunk(world_z);
        let chunk_pos = glam::IVec3::new(cx, cy, cz);

        let chunk = self
            .chunks
            .entry(chunk_pos)
            .or_insert_with(|| VoxelChunk::new(chunk_pos));
        chunk.set_voxel(lx, ly, lz, voxel);
    }

    pub fn generate_terrain(&mut self) {
        let vs = self.config.voxel_scale;
        // Auto-adjust radius: with smaller voxels we need more chunks to cover
        // the same world-space area
        let effective_radius = (self.config.chunk_load_radius as f32 / vs).ceil() as i32;
        // Also increase Y range proportionally so the full terrain height fits
        let y_chunks = (4.0 / vs).ceil() as i32;
        let gen_config = self.config.world_gen.clone();

        for cx in -effective_radius..=effective_radius {
            for cy in 0..y_chunks {
                for cz in -effective_radius..=effective_radius {
                    let pos = glam::IVec3::new(cx, cy, cz);
                    if !self.chunks.contains_key(&pos) {
                        let chunk = generate_chunk(pos, &gen_config, vs);
                        self.chunks.insert(pos, chunk);
                    }
                }
            }
        }
    }

    pub fn mesh_chunk(&self, chunk_pos: &glam::IVec3) -> Option<ChunkMesh> {
        let chunk = self.chunks.get(chunk_pos)?;
        let vs = self.config.voxel_scale;
        let mesh = match self.config.meshing_mode {
            MeshingMode::Blocky => {
                // Use neighbor-aware meshing to eliminate seams at chunk boundaries
                super::meshing_blocky::mesh_chunk_blocky_with_neighbors(
                    chunk,
                    &self.materials,
                    |wx, wy, wz| self.get_voxel(wx, wy, wz),
                    vs,
                )
            }
            MeshingMode::MarchingCubes => {
                super::meshing_marching_cubes::mesh_chunk_marching_cubes(chunk, &self.materials, vs)
            }
        };

        Some(mesh)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::config::{MeshingMode, VoxelWorldConfig};
    use crate::voxel::{Voxel, VoxelMaterialId};

    #[test]
    fn test_world_set_get_voxel() {
        let mut world = VoxelWorld::new(VoxelWorldConfig::default());
        let stone = Voxel::solid(VoxelMaterialId::STONE);
        world.set_voxel(10, 20, 30, stone);
        let v = world.get_voxel(10, 20, 30);
        assert_eq!(v.material, VoxelMaterialId::STONE);
    }

    #[test]
    fn test_world_negative_coords() {
        let mut world = VoxelWorld::new(VoxelWorldConfig::default());
        let dirt = Voxel::solid(VoxelMaterialId::DIRT);
        world.set_voxel(-5, -10, -3, dirt);
        let v = world.get_voxel(-5, -10, -3);
        assert_eq!(v.material, VoxelMaterialId::DIRT);
    }

    #[test]
    fn test_world_unloaded_chunk_returns_air() {
        let world = VoxelWorld::new(VoxelWorldConfig::default());
        assert!(world.get_voxel(999, 999, 999).is_air());
    }

    #[test]
    fn test_generate_terrain_creates_chunks() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 1,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();
        assert!(!world.chunks.is_empty());
    }

    #[test]
    fn test_generated_terrain_has_grass_surface() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 2,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        // Scan multiple columns to find at least one grass surface voxel.
        // Some columns may be caves at the surface, so check many.
        let mut found_grass = false;
        'outer: for x in -16..16 {
            for z in -16..16 {
                for y in (0..64).rev() {
                    let v = world.get_voxel(x, y, z);
                    if !v.is_air() {
                        if v.material == VoxelMaterialId::GRASS {
                            found_grass = true;
                            break 'outer;
                        }
                        break;
                    }
                }
            }
        }
        assert!(found_grass, "At least one surface voxel should be grass");
    }

    #[test]
    fn test_mesh_chunk_blocky_has_vertices() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 0,
            meshing_mode: MeshingMode::Blocky,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        let mut meshed = false;
        for pos in world.chunks.keys() {
            if let Some(mesh) = world.mesh_chunk(pos) {
                if !mesh.vertices.is_empty() {
                    meshed = true;
                    assert!(!mesh.indices.is_empty());
                    break;
                }
            }
        }
        assert!(meshed, "At least one chunk should produce a non-empty blocky mesh");
    }

    #[test]
    fn test_mesh_chunk_marching_cubes_has_vertices() {
        let config = VoxelWorldConfig {
            chunk_load_radius: 0,
            meshing_mode: MeshingMode::MarchingCubes,
            ..Default::default()
        };
        let mut world = VoxelWorld::new(config);
        world.generate_terrain();

        let mut meshed = false;
        for pos in world.chunks.keys() {
            if let Some(mesh) = world.mesh_chunk(pos) {
                if !mesh.vertices.is_empty() {
                    meshed = true;
                    assert!(!mesh.indices.is_empty());
                    break;
                }
            }
        }
        assert!(meshed, "At least one chunk should produce a non-empty marching cubes mesh");
    }
}
