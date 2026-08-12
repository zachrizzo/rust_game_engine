pub mod chunk;
pub mod config;
pub mod distance_field;
pub mod generation;
pub mod lod;
pub mod meshing_blocky;
pub mod meshing_marching_cubes;
pub mod physics;
pub mod runtime;
pub mod settings;
pub mod tree;
pub mod world;

pub use distance_field::{
    TerrainDistanceFieldBuilder, TerrainDistanceFieldChunk, TerrainDistanceFieldSample,
    TerrainDistanceFieldVolume,
};
pub use physics::{
    VoxelPhysicsConfig, VoxelPhysicsProperties, VoxelPhysicsState, default_physics_for,
};
pub use runtime::{
    ChunkGenSnapshot, VoxelEditRequest, VoxelEditResult, VoxelRaycastHit, VoxelRuntimeState,
    VoxelSaveData, apply_voxel_edit, apply_voxel_edit_to_world, generate_chunk_from_snapshot,
    load_seed_and_edits, raycast_voxels, save_seed_and_edits,
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Debug)]
pub struct VoxelMaterialId(pub u16);

impl VoxelMaterialId {
    pub const AIR: Self = Self(0);
    pub const STONE: Self = Self(1);
    pub const DIRT: Self = Self(2);
    pub const GRASS: Self = Self(3);
    pub const SAND: Self = Self(4);
    pub const WATER: Self = Self(5);
    pub const IRON_ORE: Self = Self(6);
    pub const GOLD_ORE: Self = Self(7);
    pub const DIAMOND: Self = Self(8);
    pub const WOOD: Self = Self(9);
    pub const LEAVES: Self = Self(10);
    pub const LAVA: Self = Self(11);
    pub const TALL_GRASS: Self = Self(12);
    pub const BUSH_LEAVES: Self = Self(13);
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct Voxel {
    pub material: VoxelMaterialId,
    pub density: f32,
}

impl Voxel {
    pub fn air() -> Self {
        Self {
            material: VoxelMaterialId::AIR,
            density: 0.0,
        }
    }

    pub fn solid(mat: VoxelMaterialId) -> Self {
        Self {
            material: mat,
            density: 1.0,
        }
    }

    pub fn is_air(&self) -> bool {
        self.material == VoxelMaterialId::AIR || self.density <= 0.0
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
pub struct VoxelMaterial {
    pub id: VoxelMaterialId,
    pub name: String,
    pub color: [f32; 3],
    pub hardness: f32,
    pub rarity: f32,
    pub emissive: bool,
    pub transparent: bool,
    // PBR texture fields
    #[serde(default)]
    pub albedo_texture: Option<String>,
    #[serde(default)]
    pub normal_texture: Option<String>,
    #[serde(default)]
    pub roughness_metallic_texture: Option<String>,
    #[serde(default = "default_texture_scale")]
    pub texture_scale: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_detail_fade_start")]
    pub detail_fade_start: f32,
    #[serde(default = "default_detail_fade_end")]
    pub detail_fade_end: f32,
}

fn default_texture_scale() -> f32 {
    1.0
}
fn default_roughness() -> f32 {
    0.8
}
fn default_detail_fade_start() -> f32 {
    32.0
}
fn default_detail_fade_end() -> f32 {
    64.0
}

impl VoxelMaterial {
    /// Create a new material with sensible PBR defaults.
    /// Only the material-specific fields (id, name, color, hardness, rarity,
    /// emissive, transparent, roughness, metallic) need to be specified via
    /// struct update syntax; all texture paths and fade distances use defaults.
    #[allow(clippy::too_many_arguments)]
    fn with_defaults(
        id: VoxelMaterialId,
        name: &str,
        color: [f32; 3],
        hardness: f32,
        rarity: f32,
        emissive: bool,
        transparent: bool,
        roughness: f32,
        metallic: f32,
    ) -> Self {
        Self {
            id,
            name: name.into(),
            color,
            hardness,
            rarity,
            emissive,
            transparent,
            albedo_texture: None,
            normal_texture: None,
            roughness_metallic_texture: None,
            texture_scale: default_texture_scale(),
            roughness,
            metallic,
            detail_fade_start: default_detail_fade_start(),
            detail_fade_end: default_detail_fade_end(),
        }
    }
}

/// Look up a material's color by ID, returning magenta as the fallback for
/// unknown/out-of-range material indices.
pub fn material_color(materials: &[VoxelMaterial], id: VoxelMaterialId) -> [f32; 3] {
    materials
        .get(id.0 as usize)
        .map(|m| m.color)
        .unwrap_or([1.0, 0.0, 1.0])
}

/// Compute the world-space base voxel coordinates for a chunk, accounting for
/// LOD downsampling where `original_chunk_resolution` may differ from the
/// chunk's current runtime resolution.
pub fn chunk_voxel_base(
    position: glam::IVec3,
    original_chunk_resolution: usize,
) -> (i32, i32, i32) {
    let ocs = original_chunk_resolution as i32;
    (position.x * ocs, position.y * ocs, position.z * ocs)
}

/// Minimum voxel scale to avoid division by zero.
pub const MIN_VOXEL_SCALE: f32 = 1e-4;

/// Clamp a `f32` to the `[0, 1]` range (re-exported from `forge_math`).
pub use forge_math::interpolation::clamp01;

/// Normalize a 3-component vector, returning `fallback` when the input has
/// zero (or near-zero) length (re-exported from `forge_math`).
pub use forge_math::normalize_array3_or as normalize_vec3_or;

/// Clamp a voxel scale to a safe minimum, preventing division by zero.
#[inline]
pub fn safe_voxel_scale(voxel_scale: f32) -> f32 {
    voxel_scale.max(MIN_VOXEL_SCALE)
}

/// Convert a chunk grid position to a world-space voxel position using
/// integer floor division and remainder. Returns `(chunk_index, local_index)`.
#[inline]
pub fn world_to_chunk_local(coord: i32, chunk_size: i32) -> (i32, usize) {
    let chunk = coord.div_euclid(chunk_size);
    let local = coord.rem_euclid(chunk_size) as usize;
    (chunk, local)
}

/// Normalize an `[f32; 4]` weight array in-place so that the elements sum to 1.0.
/// If all weights are zero, assigns full weight to `fallback_layer`.
#[inline]
pub fn normalize_weights(weights: &mut [f32; 4], fallback_layer: usize) {
    let total: f32 = weights.iter().sum();
    if total > 0.0 {
        for w in weights.iter_mut() {
            *w /= total;
        }
    } else if fallback_layer < 4 {
        weights[fallback_layer] = 1.0;
    }
}

pub fn default_materials() -> Vec<VoxelMaterial> {
    vec![
        //                          id                          name          color                    hard  rare  emis  trans rough metal
        VoxelMaterial::with_defaults(
            VoxelMaterialId::AIR,
            "Air",
            [0.0; 3],
            0.0,
            0.0,
            false,
            true,
            0.0,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::STONE,
            "Stone",
            [0.5, 0.5, 0.5],
            5.0,
            0.0,
            false,
            false,
            0.7,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::DIRT,
            "Dirt",
            [0.45, 0.3, 0.15],
            1.5,
            0.0,
            false,
            false,
            0.95,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::GRASS,
            "Grass",
            [0.2, 0.6, 0.15],
            1.0,
            0.0,
            false,
            false,
            0.9,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::SAND,
            "Sand",
            [0.85, 0.75, 0.5],
            0.5,
            0.0,
            false,
            false,
            0.85,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::WATER,
            "Water",
            [0.1, 0.3, 0.8],
            0.0,
            0.0,
            false,
            true,
            0.1,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::IRON_ORE,
            "Iron Ore",
            [0.6, 0.45, 0.35],
            6.0,
            0.3,
            false,
            false,
            0.6,
            0.15,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::GOLD_ORE,
            "Gold Ore",
            [0.9, 0.75, 0.2],
            4.0,
            0.7,
            false,
            false,
            0.5,
            0.2,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::DIAMOND,
            "Diamond",
            [0.5, 0.9, 0.95],
            10.0,
            0.95,
            true,
            false,
            0.15,
            0.3,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::WOOD,
            "Wood",
            [0.55, 0.35, 0.15],
            2.0,
            0.0,
            false,
            false,
            0.8,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::LEAVES,
            "Leaves",
            [0.15, 0.5, 0.1],
            0.3,
            0.0,
            false,
            true,
            0.9,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::LAVA,
            "Lava",
            [1.0, 0.3, 0.0],
            0.0,
            0.0,
            true,
            false,
            0.4,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::TALL_GRASS,
            "Tall Grass",
            [0.3, 0.75, 0.22],
            0.1,
            0.0,
            false,
            true,
            0.95,
            0.0,
        ),
        VoxelMaterial::with_defaults(
            VoxelMaterialId::BUSH_LEAVES,
            "Bush Leaves",
            [0.18, 0.47, 0.14],
            0.25,
            0.0,
            false,
            true,
            0.92,
            0.0,
        ),
    ]
}
