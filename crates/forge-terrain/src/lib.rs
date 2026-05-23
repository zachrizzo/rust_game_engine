//! Forge Engine terrain system.
//!
//! Provides heightmap-based terrain with splatmap texturing and procedural generation.

pub mod ground_sampler;
pub mod heightmap;
pub mod noise;
pub mod procedural;
pub mod splatmap;
pub mod voxel;

#[cfg(test)]
pub(crate) mod test_utils;

pub use voxel::{
    Voxel, VoxelMaterial, VoxelMaterialId,
    chunk::{CHUNK_SIZE, ChunkMesh, VoxelChunk, VoxelVertex},
    config::{MeshingMode, VoxelWorldConfig, WorldGenConfig},
    distance_field::{
        TerrainDistanceFieldBuilder, TerrainDistanceFieldChunk, TerrainDistanceFieldSample,
        TerrainDistanceFieldVolume,
    },
    settings::{VOXEL_WORLD_ENTITY_NAME, VoxelEditOp, VoxelWorldSettings},
    world::VoxelWorld,
};
