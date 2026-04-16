use forge_ecs::Component;
use serde::{Deserialize, Serialize};

use super::config::{MeshingMode, VoxelWorldConfig, WorldGenConfig};
use super::lod::VoxelLodConfig;
use super::physics::VoxelPhysicsConfig;
use super::{VoxelMaterial, default_materials};

pub const VOXEL_WORLD_ENTITY_NAME: &str = "Voxel World";

/// Persisted non-destructive edit operations applied after procedural generation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum VoxelEditOp {
    SetVoxel {
        pos: [i32; 3],
        material: String,
        density: f32,
    },
    FillRegion {
        min: [i32; 3],
        max: [i32; 3],
        material: String,
        density: f32,
    },
    SculptSphere {
        center: [f32; 3],
        radius: f32,
        material: String,
        density: f32,
    },
}

/// Authoring source-of-truth for voxel world generation and edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoxelWorldSettings {
    pub meshing_mode: MeshingMode,
    pub chunk_load_radius: u32,
    pub voxel_size: f32,
    pub smoothness: f32,
    pub world_gen: WorldGenConfig,
    pub materials: Vec<VoxelMaterial>,
    pub edits: Vec<VoxelEditOp>,
    #[serde(default)]
    pub physics: VoxelPhysicsConfig,
}

impl Component for VoxelWorldSettings {}

impl Default for VoxelWorldSettings {
    fn default() -> Self {
        let config = VoxelWorldConfig::default();
        Self {
            meshing_mode: config.meshing_mode,
            chunk_load_radius: config.chunk_load_radius,
            voxel_size: config.voxel_scale,
            smoothness: 0.5,
            world_gen: config.world_gen,
            materials: default_materials(),
            edits: Vec::new(),
            physics: VoxelPhysicsConfig::default(),
        }
    }
}

impl VoxelWorldSettings {
    /// Runtime chunk sample resolution derived from fixed chunk span and requested voxel size.
    pub fn chunk_resolution(&self) -> usize {
        super::config::compute_chunk_resolution(self.voxel_size)
    }

    /// Snapped world-space size of one voxel sample for the derived chunk resolution.
    pub fn effective_voxel_scale(&self) -> f32 {
        super::config::compute_effective_voxel_scale(self.voxel_size)
    }

    /// Convert authoring settings to runtime generation config.
    pub fn as_world_config(&self) -> VoxelWorldConfig {
        let mut world_gen = self.world_gen.clone();
        world_gen.smoothness = self.smoothness;
        VoxelWorldConfig {
            chunk_load_radius: self.chunk_load_radius,
            meshing_mode: self.meshing_mode,
            world_gen,
            voxel_scale: self.effective_voxel_scale(),
            lod: VoxelLodConfig::default(),
        }
    }

    pub fn vertical_chunk_count(&self) -> usize {
        self.as_world_config().vertical_chunk_count()
    }

    pub fn estimated_chunk_count(&self) -> usize {
        let diameter = self.chunk_load_radius as usize * 2 + 1;
        diameter * diameter * self.vertical_chunk_count()
    }
}
