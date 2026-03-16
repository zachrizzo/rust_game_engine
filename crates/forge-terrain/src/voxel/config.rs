use serde::{Deserialize, Serialize};

/// Which meshing algorithm to use for voxel chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MeshingMode {
    Blocky,
    MarchingCubes,
}

impl Default for MeshingMode {
    fn default() -> Self {
        Self::Blocky
    }
}

/// Configuration for ore vein placement.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OreConfig {
    pub material_id: u16,
    pub min_depth: i32,
    pub max_depth: i32,
    pub vein_size: f32,
    pub frequency: f32,
    pub threshold: f32,
}

/// Configuration for a biome.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BiomeConfig {
    pub name: String,
    pub surface_material: u16,
    pub sub_surface_material: u16,
    pub tree_density: f32,
    pub min_height: f32,
    pub max_height: f32,
}

impl Default for BiomeConfig {
    fn default() -> Self {
        Self {
            name: "Plains".into(),
            surface_material: 3, // GRASS
            sub_surface_material: 2, // DIRT
            tree_density: 0.02,
            min_height: 0.3,
            max_height: 0.6,
        }
    }
}

/// Configuration for world generation.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorldGenConfig {
    pub seed: u64,
    pub sea_level: i32,
    pub base_height: i32,
    pub height_amplitude: i32,
    pub terrain_frequency: f32,
    pub terrain_octaves: u32,
    pub terrain_lacunarity: f32,
    pub terrain_persistence: f32,
    pub cave_frequency: f32,
    pub cave_threshold: f32,
    pub ores: Vec<OreConfig>,
    pub biomes: Vec<BiomeConfig>,
}

impl Default for WorldGenConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            sea_level: 32,
            base_height: 40,
            height_amplitude: 24,
            terrain_frequency: 0.01,
            terrain_octaves: 6,
            terrain_lacunarity: 2.0,
            terrain_persistence: 0.5,
            cave_frequency: 0.05,
            cave_threshold: 0.6,
            ores: vec![
                OreConfig {
                    material_id: 6, // IRON_ORE
                    min_depth: 5,
                    max_depth: 50,
                    vein_size: 0.08,
                    frequency: 0.1,
                    threshold: 0.7,
                },
                OreConfig {
                    material_id: 7, // GOLD_ORE
                    min_depth: 5,
                    max_depth: 30,
                    vein_size: 0.06,
                    frequency: 0.08,
                    threshold: 0.8,
                },
                OreConfig {
                    material_id: 8, // DIAMOND
                    min_depth: 2,
                    max_depth: 16,
                    vein_size: 0.04,
                    frequency: 0.06,
                    threshold: 0.9,
                },
            ],
            biomes: vec![BiomeConfig::default()],
        }
    }
}

/// Top-level configuration for the voxel world.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoxelWorldConfig {
    pub chunk_load_radius: u32,
    pub meshing_mode: MeshingMode,
    pub world_gen: WorldGenConfig,
    /// World-space size of each voxel. Default 1.0.
    /// Smaller values = more voxels = smoother marching cubes.
    /// 0.5 = double resolution, 0.25 = quadruple resolution.
    pub voxel_scale: f32,
}

impl Default for VoxelWorldConfig {
    fn default() -> Self {
        Self {
            chunk_load_radius: 4,
            meshing_mode: MeshingMode::Blocky,
            world_gen: WorldGenConfig::default(),
            voxel_scale: 1.0,
        }
    }
}
