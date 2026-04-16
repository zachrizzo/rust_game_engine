use serde::{Deserialize, Serialize};

use super::lod::VoxelLodConfig;
use super::tree::TreeConfig;

/// Physical world-space span of a chunk edge (meters/units).
pub const CHUNK_WORLD_SPAN: f32 = 16.0;
/// Lower bound for runtime chunk resolution.
pub const MIN_CHUNK_RESOLUTION: usize = 2;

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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OreConfig {
    pub material_id: u16,
    pub min_depth: i32,
    pub max_depth: i32,
    pub vein_size: f32,
    pub frequency: f32,
    pub threshold: f32,
}

impl Default for OreConfig {
    fn default() -> Self {
        Self {
            material_id: 1,
            min_depth: 0,
            max_depth: 32,
            vein_size: 0.05,
            frequency: 0.1,
            threshold: 0.7,
        }
    }
}

/// Configuration for a biome.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BiomeConfig {
    pub name: String,
    pub surface_material: u16,
    pub sub_surface_material: u16,
    pub tree_density: f32,
    pub min_height: f32,
    pub max_height: f32,
    #[serde(default)]
    pub tree_config: Option<TreeConfig>,
}

impl Default for BiomeConfig {
    fn default() -> Self {
        Self {
            name: "Plains".into(),
            surface_material: 3,     // GRASS
            sub_surface_material: 2, // DIRT
            tree_density: 0.02,
            min_height: 0.3,
            max_height: 0.6,
            tree_config: Some(TreeConfig::default()),
        }
    }
}

/// Configuration for world generation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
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
    /// Surface blend width multiplier. Higher = smoother terrain surface.
    /// 0.0 = sharp (blend 1 voxel), 1.0 = very smooth (blend 10 voxels).
    pub smoothness: f32,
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
            smoothness: 0.5,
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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoxelWorldConfig {
    pub chunk_load_radius: u32,
    pub meshing_mode: MeshingMode,
    pub world_gen: WorldGenConfig,
    /// World-space size of each voxel. Default 1.0.
    /// Smaller values = more voxels = smoother marching cubes.
    /// 0.5 = double resolution, 0.25 = quadruple resolution.
    pub voxel_scale: f32,
    /// Level-of-detail configuration for distance-based chunk resolution.
    #[serde(default)]
    pub lod: VoxelLodConfig,
}

impl VoxelWorldConfig {
    /// Fixed world-space span per chunk edge.
    pub fn chunk_world_span(&self) -> f32 {
        CHUNK_WORLD_SPAN
    }

    /// Runtime voxel resolution per chunk edge.
    pub fn chunk_resolution(&self) -> usize {
        compute_chunk_resolution(self.voxel_scale)
    }

    /// Actual voxel size used at runtime after snapping to integer chunk resolution.
    pub fn effective_voxel_scale(&self) -> f32 {
        compute_effective_voxel_scale(self.voxel_scale)
    }

    /// Number of vertical chunk layers needed to cover the terrain height.
    pub fn vertical_chunk_count(&self) -> usize {
        vertical_chunk_count(
            self.world_gen.base_height,
            self.world_gen.height_amplitude,
            self.world_gen.sea_level,
            CHUNK_WORLD_SPAN,
        )
    }
}

/// Compute runtime chunk resolution from a voxel scale and the fixed chunk world span.
///
/// This is the single source of truth for the resolution calculation used by both
/// `VoxelWorldConfig` and `VoxelWorldSettings`.
pub fn compute_chunk_resolution(voxel_scale: f32) -> usize {
    let safe_scale = if voxel_scale.is_finite() && voxel_scale > 0.0 {
        voxel_scale
    } else {
        1.0
    };
    let raw = (CHUNK_WORLD_SPAN / safe_scale).round();
    raw.max(MIN_CHUNK_RESOLUTION as f32) as usize
}

/// Compute effective voxel scale from the resolution derived by [`compute_chunk_resolution`].
pub fn compute_effective_voxel_scale(voxel_scale: f32) -> f32 {
    CHUNK_WORLD_SPAN / compute_chunk_resolution(voxel_scale) as f32
}

/// Compute the number of vertical chunk layers needed to cover the terrain
/// height plus headroom, given world-gen parameters and chunk world span.
pub fn vertical_chunk_count(base_height: i32, height_amplitude: i32, sea_level: i32, chunk_world_span: f32) -> usize {
    let terrain_top = (base_height + height_amplitude).max(sea_level) as f32;
    let headroom = 14.0;
    ((terrain_top + headroom) / chunk_world_span)
        .ceil()
        .max(1.0) as usize
}

impl Default for VoxelWorldConfig {
    fn default() -> Self {
        Self {
            chunk_load_radius: 4,
            meshing_mode: MeshingMode::Blocky,
            world_gen: WorldGenConfig::default(),
            voxel_scale: 1.0,
            lod: VoxelLodConfig::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_resolution_and_scale() {
        let cfg = VoxelWorldConfig::default();
        assert_eq!(cfg.chunk_resolution(), 16);
        assert!((cfg.effective_voxel_scale() - 1.0).abs() < 1e-6);
    }

    #[test]
    fn test_small_voxel_scale_increases_resolution() {
        let cfg = VoxelWorldConfig {
            voxel_scale: 0.25,
            ..Default::default()
        };
        assert_eq!(cfg.chunk_resolution(), 64);
        assert!((cfg.effective_voxel_scale() - 0.25).abs() < 1e-6);
    }

    #[test]
    fn test_resolution_has_floor_and_invalid_scale_fallback() {
        let cfg_zero = VoxelWorldConfig {
            voxel_scale: 0.0,
            ..Default::default()
        };
        assert_eq!(cfg_zero.chunk_resolution(), 16);

        let cfg_nan = VoxelWorldConfig {
            voxel_scale: f32::NAN,
            ..Default::default()
        };
        assert_eq!(cfg_nan.chunk_resolution(), 16);

        let cfg_large = VoxelWorldConfig {
            voxel_scale: 999.0,
            ..Default::default()
        };
        assert_eq!(cfg_large.chunk_resolution(), MIN_CHUNK_RESOLUTION);
    }
}
