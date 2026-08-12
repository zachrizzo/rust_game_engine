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
    runtime::{
        ChunkGenSnapshot, VoxelEditRequest, VoxelEditResult, VoxelRaycastHit, VoxelRuntimeState,
        VoxelSaveData, apply_voxel_edit, apply_voxel_edit_to_world, generate_chunk_from_snapshot,
        load_seed_and_edits, raycast_voxels, save_seed_and_edits,
    },
    settings::{VOXEL_WORLD_ENTITY_NAME, VoxelEditOp, VoxelWorldSettings},
    world::VoxelWorld,
};
