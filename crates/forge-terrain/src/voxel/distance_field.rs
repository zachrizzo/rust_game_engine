use glam::IVec3;
use serde::{Deserialize, Serialize};

use super::chunk::VoxelChunk;
use super::world::VoxelWorld;
use super::VoxelMaterialId;

fn ivec3_to_array(value: IVec3) -> [i32; 3] {
    [value.x, value.y, value.z]
}

fn normalize_or_default(value: [f32; 3], fallback: [f32; 3]) -> [f32; 3] {
    let length_sq = value[0] * value[0] + value[1] * value[1] + value[2] * value[2];
    if length_sq > 0.0 {
        let inv_len = length_sq.sqrt().recip();
        [value[0] * inv_len, value[1] * inv_len, value[2] * inv_len]
    } else {
        fallback
    }
}

fn clamp01(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

/// One dense terrain sample derived from voxel density data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TerrainDistanceFieldSample {
    pub density: f32,
    pub signed_distance: f32,
    pub normal: [f32; 3],
    pub material_id: VoxelMaterialId,
    pub emissive: bool,
    pub surface_weight: f32,
}

/// Dense distance-field payload for one voxel chunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TerrainDistanceFieldChunk {
    pub chunk_position: [i32; 3],
    pub resolution: u32,
    pub voxel_scale: f32,
    pub world_origin: [f32; 3],
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub surface_band_width: f32,
    pub occupied_voxel_count: u32,
    pub surface_voxel_count: u32,
    pub emissive_voxel_count: u32,
    pub samples: Vec<TerrainDistanceFieldSample>,
}

impl TerrainDistanceFieldChunk {
    pub fn is_empty(&self) -> bool {
        self.occupied_voxel_count == 0
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }
}

/// Serializable terrain distance-field volume suitable for trace-scene upload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct TerrainDistanceFieldVolume {
    pub chunk_world_span: f32,
    pub chunk_resolution: u32,
    pub clipmap_levels: u32,
    pub voxel_scale: f32,
    pub surface_band_width: f32,
    pub revision: u64,
    pub chunks: Vec<TerrainDistanceFieldChunk>,
}

impl TerrainDistanceFieldVolume {
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    pub fn chunk_positions(&self) -> Vec<[i32; 3]> {
        self.chunks
            .iter()
            .map(|chunk| chunk.chunk_position)
            .collect()
    }

    /// Convert the terrain volume into the renderer's compact trace-scene record.
    pub fn to_trace_scene_record(&self, handle: u32) -> forge_renderer::TerrainDistanceField {
        forge_renderer::TerrainDistanceField {
            handle: forge_renderer::TerrainDistanceFieldHandle(handle),
            chunk_resolution: self.chunk_resolution,
            clipmap_levels: self.clipmap_levels,
            chunk_positions: self.chunk_positions(),
        }
    }
}

/// Builder for dense terrain distance fields derived from voxel density data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerrainDistanceFieldBuilder {
    /// Density threshold treated as the center of the signed-distance band.
    pub surface_threshold: f32,
    /// World-space half-width of the signed-distance band.
    pub surface_band_width: f32,
    /// Density below this is considered empty for chunk pruning.
    pub empty_density_threshold: f32,
    /// Optional override for the number of clipmap levels advertised upstream.
    pub clipmap_levels: u32,
    /// Keep empty chunks in the output instead of pruning them.
    pub include_empty_chunks: bool,
    /// Monotonic revision stamp for cache invalidation / history bookkeeping.
    pub revision: u64,
}

impl Default for TerrainDistanceFieldBuilder {
    fn default() -> Self {
        Self {
            surface_threshold: 0.5,
            surface_band_width: 1.0,
            empty_density_threshold: 0.01,
            clipmap_levels: 0,
            include_empty_chunks: false,
            revision: 0,
        }
    }
}

impl TerrainDistanceFieldBuilder {
    pub fn build_world(&self, world: &VoxelWorld) -> TerrainDistanceFieldVolume {
        let chunk_resolution = world.config.chunk_resolution().max(1) as u32;
        let voxel_scale = world.config.effective_voxel_scale();
        let clipmap_levels = self
            .clipmap_levels
            .max(world.config.lod.levels.len() as u32);
        let surface_band_width = self.surface_band_width.max(voxel_scale);

        let mut chunk_positions: Vec<IVec3> = world.chunks.keys().copied().collect();
        chunk_positions.sort_by_key(|position| (position.x, position.y, position.z));

        let mut chunks = Vec::with_capacity(chunk_positions.len());
        for chunk_position in chunk_positions {
            if let Some(chunk) = world.chunks.get(&chunk_position) {
                if let Some(distance_chunk) = self.build_chunk(world, chunk_position, chunk) {
                    chunks.push(distance_chunk);
                }
            }
        }

        TerrainDistanceFieldVolume {
            chunk_world_span: world.config.chunk_world_span(),
            chunk_resolution,
            clipmap_levels,
            voxel_scale,
            surface_band_width,
            revision: self.revision,
            chunks,
        }
    }

    pub fn build_chunk(
        &self,
        world: &VoxelWorld,
        chunk_position: IVec3,
        chunk: &VoxelChunk,
    ) -> Option<TerrainDistanceFieldChunk> {
        let chunk_resolution = world.config.chunk_resolution().max(1);
        let voxel_scale = world.config.effective_voxel_scale();
        let chunk_world_span = world.config.chunk_world_span();
        let surface_band_width = self.surface_band_width.max(voxel_scale);
        let chunk_world_origin = [
            chunk_position.x as f32 * chunk_world_span,
            chunk_position.y as f32 * chunk_world_span,
            chunk_position.z as f32 * chunk_world_span,
        ];
        let bounds_min = chunk_world_origin;
        let bounds_max = [
            chunk_world_origin[0] + chunk_world_span,
            chunk_world_origin[1] + chunk_world_span,
            chunk_world_origin[2] + chunk_world_span,
        ];

        let voxel_origin = IVec3::new(
            chunk_position.x * chunk_resolution as i32,
            chunk_position.y * chunk_resolution as i32,
            chunk_position.z * chunk_resolution as i32,
        );

        let mut samples =
            Vec::with_capacity(chunk_resolution * chunk_resolution * chunk_resolution);
        let mut occupied_voxel_count = 0u32;
        let mut surface_voxel_count = 0u32;
        let mut emissive_voxel_count = 0u32;

        for x in 0..chunk_resolution {
            for y in 0..chunk_resolution {
                for z in 0..chunk_resolution {
                    let local_voxel = chunk.get_voxel(x, y, z);
                    let density = clamp01(local_voxel.density);
                    let material_id = local_voxel.material;
                    let emissive = world
                        .materials
                        .get(material_id.0 as usize)
                        .map(|material| material.emissive)
                        .unwrap_or(false);

                    if density > self.empty_density_threshold {
                        occupied_voxel_count += 1;
                    }
                    if emissive {
                        emissive_voxel_count += 1;
                    }

                    let world_voxel = voxel_origin + IVec3::new(x as i32, y as i32, z as i32);
                    let density_x0 = self.sample_density(world, world_voxel + IVec3::new(-1, 0, 0));
                    let density_x1 = self.sample_density(world, world_voxel + IVec3::new(1, 0, 0));
                    let density_y0 = self.sample_density(world, world_voxel + IVec3::new(0, -1, 0));
                    let density_y1 = self.sample_density(world, world_voxel + IVec3::new(0, 1, 0));
                    let density_z0 = self.sample_density(world, world_voxel + IVec3::new(0, 0, -1));
                    let density_z1 = self.sample_density(world, world_voxel + IVec3::new(0, 0, 1));

                    let gradient = [
                        density_x1 - density_x0,
                        density_y1 - density_y0,
                        density_z1 - density_z0,
                    ];
                    let normal = normalize_or_default(
                        [-gradient[0], -gradient[1], -gradient[2]],
                        [0.0, 1.0, 0.0],
                    );
                    let signed_distance =
                        (density - self.surface_threshold) * (surface_band_width * 2.0);
                    let surface_weight =
                        (1.0 - (density - self.surface_threshold).abs() * 2.0).clamp(0.0, 1.0);

                    if surface_weight > 0.0 {
                        surface_voxel_count += 1;
                    }

                    samples.push(TerrainDistanceFieldSample {
                        density,
                        signed_distance,
                        normal,
                        material_id,
                        emissive,
                        surface_weight,
                    });
                }
            }
        }

        if !self.include_empty_chunks && occupied_voxel_count == 0 {
            return None;
        }

        Some(TerrainDistanceFieldChunk {
            chunk_position: ivec3_to_array(chunk.position),
            resolution: chunk_resolution as u32,
            voxel_scale,
            world_origin: chunk_world_origin,
            bounds_min,
            bounds_max,
            surface_band_width,
            occupied_voxel_count,
            surface_voxel_count,
            emissive_voxel_count,
            samples,
        })
    }

    fn sample_density(&self, world: &VoxelWorld, world_voxel: IVec3) -> f32 {
        world
            .get_voxel(world_voxel.x, world_voxel.y, world_voxel.z)
            .density
            .clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::{
        world::VoxelWorld, Voxel, VoxelMaterialId, VoxelWorldConfig, VoxelWorldSettings,
    };

    fn build_test_world() -> VoxelWorld {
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

    #[test]
    fn builder_produces_chunk_samples_from_density() {
        let world = build_test_world();
        let builder = TerrainDistanceFieldBuilder::default();
        let volume = builder.build_world(&world);

        assert_eq!(volume.chunk_count(), 1);
        assert_eq!(
            volume.chunk_resolution,
            world.config.chunk_resolution() as u32
        );
        assert_eq!(volume.clipmap_levels, world.config.lod.levels.len() as u32);

        let chunk = &volume.chunks[0];
        assert_eq!(chunk.chunk_position, [0, 0, 0]);
        assert_eq!(chunk.sample_count(), world.config.chunk_resolution().pow(3));
        assert!(chunk.occupied_voxel_count > 0);
        assert!(chunk.emissive_voxel_count > 0);

        let emissive_sample = chunk
            .samples
            .iter()
            .find(|sample| sample.material_id == VoxelMaterialId::LAVA)
            .expect("expected lava sample");
        assert!(emissive_sample.emissive);
        assert!(emissive_sample.signed_distance.is_finite());
        assert_eq!(emissive_sample.normal.len(), 3);
    }

    #[test]
    fn volume_converts_to_renderer_trace_scene_record() {
        let world = build_test_world();
        let builder = TerrainDistanceFieldBuilder::default();
        let volume = builder.build_world(&world);
        let record = volume.to_trace_scene_record(17);

        assert_eq!(record.handle.0, 17);
        assert_eq!(record.chunk_resolution, volume.chunk_resolution);
        assert_eq!(record.clipmap_levels, volume.clipmap_levels);
        assert_eq!(record.chunk_positions, vec![[0, 0, 0]]);
    }
}
