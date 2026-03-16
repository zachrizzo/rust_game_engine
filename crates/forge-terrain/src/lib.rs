//! Forge Engine terrain system.
//!
//! Provides heightmap-based terrain with splatmap texturing and procedural generation.

pub mod heightmap;
pub mod procedural;
pub mod splatmap;
pub mod voxel;

pub use voxel::{
    Voxel, VoxelMaterial, VoxelMaterialId,
    chunk::{ChunkMesh, VoxelChunk, VoxelVertex, CHUNK_SIZE},
    config::{MeshingMode, VoxelWorldConfig, WorldGenConfig},
    world::VoxelWorld,
};
