//! Shared test utilities for the terrain crate.

use glam::IVec3;

use crate::voxel::chunk::VoxelChunk;
use crate::voxel::config::VoxelWorldConfig;
use crate::voxel::settings::VoxelWorldSettings;
use crate::voxel::world::VoxelWorld;
use crate::voxel::{Voxel, VoxelMaterialId};

/// Create a minimal `VoxelWorld` with a single chunk at the origin containing
/// one LAVA voxel at (1,1,1). Useful for distance-field and meshing tests
/// that need a small, deterministic world.
pub(crate) fn build_single_chunk_world() -> VoxelWorld {
    let mut settings = VoxelWorldSettings::default();
    settings.chunk_load_radius = 0;
    settings.voxel_size = 1.0;
    settings.world_gen.seed = 1;
    let mut world = VoxelWorld::from_settings(&settings);
    world.chunks.clear();
    world.config = VoxelWorldConfig {
        chunk_load_radius: 0,
        ..settings.as_world_config()
    };
    let mut chunk = VoxelChunk::with_resolution(IVec3::ZERO, world.config.chunk_resolution());
    chunk.set_voxel(1, 1, 1, Voxel::solid(VoxelMaterialId::LAVA));
    world.chunks.insert(IVec3::ZERO, chunk);
    world
}
