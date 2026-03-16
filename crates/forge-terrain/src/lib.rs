//! Forge Engine terrain system.
//!
//! Provides heightmap-based terrain with splatmap texturing and procedural generation.

pub mod heightmap;
pub mod procedural;
pub mod splatmap;
pub mod voxel;

pub use voxel::{
    Voxel, VoxelMaterial, VoxelMaterialId,
    chunk::{CHUNK_SIZE, ChunkMesh, VoxelChunk, VoxelVertex},
    config::{MeshingMode, VoxelWorldConfig, WorldGenConfig},
    settings::{VOXEL_WORLD_ENTITY_NAME, VoxelEditOp, VoxelWorldSettings},
    world::VoxelWorld,
};
