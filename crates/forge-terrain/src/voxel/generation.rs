use super::chunk::VoxelChunk;
use super::config::{BiomeConfig, OreConfig, WorldGenConfig};
use super::tree::{self, TreeConfig};
use super::{Voxel, VoxelMaterialId, clamp01, safe_voxel_scale};
use crate::noise::{build_perm_table, fbm2d, perlin3d, simple_hash};
use std::cmp::Ordering;

/// Fixed world-space chunk span for voxel terrain generation (meters).
pub const DEFAULT_CHUNK_WORLD_SPAN: f32 = 16.0;
const MIN_RESOLUTION: usize = 2;
const SURFACE_BLEND_WIDTH_BASE: f32 = 6.0;

/// Normalized chunk parameters — clamps resolution and voxel scale once so
/// every call site does not need to repeat the same guards.
struct ChunkParams {
    resolution: usize,
    voxel_scale: f32,
}

impl ChunkParams {
    #[inline]
    fn new(chunk_resolution: usize, effective_voxel_scale: f32) -> Self {
        Self {
            resolution: chunk_resolution.max(MIN_RESOLUTION),
            voxel_scale: safe_voxel_scale(effective_voxel_scale),
        }
    }

    /// Destructure into `(resolution, voxel_scale)` to avoid repeating
    /// field access at every call site.
    #[inline]
    fn into_parts(self) -> (usize, f32) {
        (self.resolution, self.voxel_scale)
    }
}
const SURFACE_GRASS_BAND_WORLD: f32 = 0.5;
const SURFACE_DIRT_BAND_WORLD: f32 = 4.5;
const TREE_CELL_WORLD: f32 = 1.0;
const TREE_MARGIN_WORLD: f32 = 2.0;

#[inline]
fn world_units_to_voxels(distance_world: f32, voxel_scale: f32) -> i32 {
    ((distance_world / safe_voxel_scale(voxel_scale)).ceil() as i32).max(1)
}

#[inline]
fn is_in_bounds_i32(v: i32, max: usize) -> bool {
    v >= 0 && (v as usize) < max
}

#[inline]
pub(crate) fn local_to_world(origin: f32, local: usize, voxel_scale: f32) -> f32 {
    origin + local as f32 * voxel_scale
}

/// Compute the XZ world-space coordinates for a column from local indices.
/// Eliminates the repeated `local_to_world` pair for the horizontal axes.
#[inline]
fn column_world_xz(origin: glam::Vec3, lx: usize, lz: usize, voxel_scale: f32) -> (f32, f32) {
    (
        local_to_world(origin.x, lx, voxel_scale),
        local_to_world(origin.z, lz, voxel_scale),
    )
}

#[inline]
fn world_to_local_index(
    world: f32,
    origin: f32,
    voxel_scale: f32,
    resolution: usize,
) -> Option<usize> {
    let local = ((world - origin) / safe_voxel_scale(voxel_scale)).floor() as i32;
    if is_in_bounds_i32(local, resolution) {
        Some(local as usize)
    } else {
        None
    }
}

/// Convert a world-space coordinate to a local voxel index, clamped to
/// `[0, resolution - 1]`. Used by tree stamping and similar systems that
/// need to intersect an AABB with the chunk grid.
#[inline]
pub(crate) fn world_to_local_clamped(
    world: f32,
    origin: f32,
    voxel_scale: f32,
    resolution: usize,
) -> usize {
    let local = ((world - origin) / voxel_scale).floor() as i64;
    local.clamp(0, resolution as i64 - 1) as usize
}

#[inline]
fn sample_surface_height_factor(
    config: &WorldGenConfig,
    perm: &[u8; 512],
    world_x: f32,
    world_z: f32,
) -> f32 {
    clamp01(fbm2d(
        perm,
        world_x,
        world_z,
        config.terrain_octaves,
        config.terrain_frequency,
        config.terrain_lacunarity,
        config.terrain_persistence,
    ))
}

#[inline]
fn surface_height_world_from_factor(config: &WorldGenConfig, height_factor: f32) -> f32 {
    config.base_height as f32 + height_factor * config.height_amplitude as f32
}

#[inline]
fn sample_surface_height_world(
    config: &WorldGenConfig,
    perm: &[u8; 512],
    world_x: f32,
    world_z: f32,
) -> f32 {
    surface_height_world_from_factor(
        config,
        sample_surface_height_factor(config, perm, world_x, world_z),
    )
}

#[inline]
fn sample_surface_profile(
    config: &WorldGenConfig,
    perm: &[u8; 512],
    world_x: f32,
    world_z: f32,
    voxel_scale: f32,
) -> (f32, f32, f32) {
    let height_factor = sample_surface_height_factor(config, perm, world_x, world_z);
    let surface_y = surface_height_world_from_factor(config, height_factor);

    let eps = voxel_scale.max(0.1);
    let h_px = sample_surface_height_world(config, perm, world_x + eps, world_z);
    let h_pz = sample_surface_height_world(config, perm, world_x, world_z + eps);
    let dh_dx = (h_px - surface_y) / eps;
    let dh_dz = (h_pz - surface_y) / eps;

    let normal_len = (1.0 + dh_dx * dh_dx + dh_dz * dh_dz).sqrt();
    let slope = 1.0 / normal_len;
    (height_factor, surface_y, slope)
}

#[inline]
fn sample_density_from_surface(
    surface_y: f32,
    slope: f32,
    world_y: f32,
    blend_width: f32,
) -> (f32, f32) {
    let vertical_dist = surface_y - world_y;
    // True signed distance = vertical distance projected onto surface normal.
    // This makes the iso-surface perpendicular to the actual terrain surface,
    // eliminating horizontal shelf artifacts on cliffs.
    let signed_dist = vertical_dist * slope;

    let density = (signed_dist / blend_width + 0.5).clamp(0.0, 1.0);
    (density, vertical_dist)
}

/// Slope threshold below which grass is replaced by dirt/stone.
const SLOPE_GRASS_THRESHOLD: f32 = 0.6;

#[inline]
fn biome_height_range(biome: &BiomeConfig) -> (f32, f32) {
    let min = biome.min_height.clamp(0.0, 1.0);
    let max = biome.max_height.clamp(0.0, 1.0);
    if min <= max { (min, max) } else { (max, min) }
}

#[inline]
fn biome_distance_to_height(biome: &BiomeConfig, height_factor: f32) -> f32 {
    let (min, max) = biome_height_range(biome);
    if height_factor < min {
        min - height_factor
    } else if height_factor > max {
        height_factor - max
    } else {
        0.0
    }
}

fn select_biome(config: &WorldGenConfig, height_factor: f32) -> Option<&BiomeConfig> {
    config
        .biomes
        .iter()
        .find(|biome| {
            let (min, max) = biome_height_range(biome);
            height_factor >= min && height_factor <= max
        })
        .or_else(|| {
            config.biomes.iter().min_by(|a, b| {
                biome_distance_to_height(a, height_factor)
                    .partial_cmp(&biome_distance_to_height(b, height_factor))
                    .unwrap_or(Ordering::Equal)
            })
        })
}

/// Extract the surface and sub-surface material IDs from an optional biome,
/// falling back to grass/dirt when no biome is provided.
#[inline]
fn biome_materials(biome: Option<&BiomeConfig>) -> (VoxelMaterialId, VoxelMaterialId) {
    match biome {
        Some(b) => (
            VoxelMaterialId(b.surface_material),
            VoxelMaterialId(b.sub_surface_material),
        ),
        None => (VoxelMaterialId::GRASS, VoxelMaterialId::DIRT),
    }
}

#[inline]
fn classify_surface_material(
    dist_to_surface_world: f32,
    slope: f32,
    biome: Option<&BiomeConfig>,
) -> VoxelMaterialId {
    let (surface_material, sub_surface_material) = biome_materials(biome);

    if dist_to_surface_world < SURFACE_GRASS_BAND_WORLD && slope > SLOPE_GRASS_THRESHOLD {
        surface_material
    } else if dist_to_surface_world < SURFACE_DIRT_BAND_WORLD {
        sub_surface_material
    } else {
        VoxelMaterialId::STONE
    }
}

/// Compute blend width from the smoothness parameter.
/// smoothness 0.0 → blend 1.0 (sharp), smoothness 1.0 → blend 12.0 (very smooth).
#[inline]
fn blend_width_from_smoothness(smoothness: f32) -> f32 {
    let s = smoothness.clamp(0.0, 1.0);
    1.0 + s * (SURFACE_BLEND_WIDTH_BASE * 2.0 - 1.0)
}

/// Sample 3D Perlin noise with a uniform frequency applied to all axes.
/// Replaces the repeated `perlin3d(perm, x*f, y*f, z*f)` pattern used in
/// cave carving and ore vein generation.
#[inline]
fn perlin3d_scaled(
    perm: &[u8; 512],
    world_x: f32,
    world_y: f32,
    world_z: f32,
    frequency: f32,
) -> f32 {
    perlin3d(
        perm,
        world_x * frequency,
        world_y * frequency,
        world_z * frequency,
    )
}

/// Compute depth-based bonus for ore placement. Ore is more common deeper
/// within its valid depth range.
#[inline]
fn ore_depth_bonus(ore: &OreConfig, world_y: f32) -> f32 {
    let depth_range = (ore.max_depth - ore.min_depth).max(1) as f32;
    let normalized_depth = (world_y - ore.min_depth as f32) / depth_range;
    (1.0 - normalized_depth) * 0.05
}

/// Returns world-space origin (meters) for a chunk index.
pub fn chunk_world_origin(position: glam::IVec3) -> glam::Vec3 {
    glam::Vec3::new(
        position.x as f32 * DEFAULT_CHUNK_WORLD_SPAN,
        position.y as f32 * DEFAULT_CHUNK_WORLD_SPAN,
        position.z as f32 * DEFAULT_CHUNK_WORLD_SPAN,
    )
}

/// Backward-compatible generation entrypoint. We derive an effective resolution and
/// world-space voxel scale from the requested voxel size and fixed chunk span.
pub fn generate_chunk(
    position: glam::IVec3,
    config: &WorldGenConfig,
    voxel_scale: f32,
) -> VoxelChunk {
    let chunk_resolution = (DEFAULT_CHUNK_WORLD_SPAN / safe_voxel_scale(voxel_scale))
        .round()
        .max(2.0) as usize;
    let effective_voxel_scale = DEFAULT_CHUNK_WORLD_SPAN / chunk_resolution as f32;
    generate_chunk_with_resolution(position, config, chunk_resolution, effective_voxel_scale)
}

/// World-space invariant generation for a chunk with explicit runtime resolution and voxel scale.
pub fn generate_chunk_with_resolution(
    position: glam::IVec3,
    config: &WorldGenConfig,
    chunk_resolution: usize,
    effective_voxel_scale: f32,
) -> VoxelChunk {
    let (resolution, voxel_scale) =
        ChunkParams::new(chunk_resolution, effective_voxel_scale).into_parts();

    let mut chunk = VoxelChunk::with_resolution(position, resolution);
    let perm = build_perm_table(config.seed);
    let origin = chunk_world_origin(position);

    // Pass 1: terrain shape using true signed-distance density field.
    let blend_width = blend_width_from_smoothness(config.smoothness);
    for lx in 0..resolution {
        for lz in 0..resolution {
            let (world_x, world_z) = column_world_xz(origin, lx, lz, voxel_scale);
            let (height_factor, surface_y, slope) =
                sample_surface_profile(config, &perm, world_x, world_z, voxel_scale);
            let biome = select_biome(config, height_factor);

            for ly in 0..resolution {
                let world_y = local_to_world(origin.y, ly, voxel_scale);
                let (density, vertical_dist) =
                    sample_density_from_surface(surface_y, slope, world_y, blend_width);
                if density <= 0.01 {
                    continue;
                }

                chunk.set_voxel(
                    lx,
                    ly,
                    lz,
                    Voxel {
                        material: classify_surface_material(vertical_dist, slope, biome),
                        density,
                    },
                );
            }
        }
    }

    // Pass 1.5: Ensure bedrock floor at Y=0 — solid stone layer that nothing
    // can carve through. This guarantees the bottom of the world is always flat.
    let bedrock_thickness = 2.0; // world units
    for lx in 0..resolution {
        for ly in 0..resolution {
            for lz in 0..resolution {
                let world_y = local_to_world(origin.y, ly, voxel_scale);
                if world_y < bedrock_thickness && world_y >= 0.0 {
                    let existing = chunk.get_voxel(lx, ly, lz);
                    if existing.is_air() {
                        chunk.set_voxel(
                            lx,
                            ly,
                            lz,
                            Voxel {
                                material: VoxelMaterialId::STONE,
                                density: 1.0,
                            },
                        );
                    }
                }
            }
        }
    }

    // Pass 2: caves using world-space 3D noise.
    // Bedrock layer (Y < bedrock_thickness) is protected from cave carving.
    let cave_perm = build_perm_table(config.seed.wrapping_add(1));
    for lx in 0..resolution {
        for ly in 0..resolution {
            for lz in 0..resolution {
                if chunk.get_voxel(lx, ly, lz).is_air() {
                    continue;
                }

                let world_y = local_to_world(origin.y, ly, voxel_scale);

                // Don't carve caves through the bedrock floor.
                if world_y < bedrock_thickness {
                    continue;
                }

                let (world_x, world_z) = column_world_xz(origin, lx, lz, voxel_scale);
                let cave_val =
                    perlin3d_scaled(&cave_perm, world_x, world_y, world_z, config.cave_frequency);
                if cave_val > config.cave_threshold {
                    chunk.set_voxel(lx, ly, lz, Voxel::air());
                }
            }
        }
    }

    // Pass 3: ore veins using two-octave noise with vein_size and depth weighting.
    for ore in &config.ores {
        let ore_perm = build_perm_table(config.seed.wrapping_add(100 + ore.material_id as u64));
        let detail_perm = build_perm_table(config.seed.wrapping_add(200 + ore.material_id as u64));
        let ore_mat = VoxelMaterialId(ore.material_id);

        for lx in 0..resolution {
            for ly in 0..resolution {
                let world_y = local_to_world(origin.y, ly, voxel_scale);
                if world_y < ore.min_depth as f32 || world_y > ore.max_depth as f32 {
                    continue;
                }

                for lz in 0..resolution {
                    let current = chunk.get_voxel(lx, ly, lz);
                    if current.material != VoxelMaterialId::STONE {
                        continue;
                    }

                    let (world_x, world_z) = column_world_xz(origin, lx, lz, voxel_scale);

                    // Primary noise for vein shape
                    let primary =
                        perlin3d_scaled(&ore_perm, world_x, world_y, world_z, ore.frequency);
                    // Detail noise using vein_size for tighter clustering
                    let detail_freq = ore.frequency / ore.vein_size.max(0.01);
                    let detail =
                        perlin3d_scaled(&detail_perm, world_x, world_y, world_z, detail_freq);
                    let ore_val = primary * 0.7 + detail * 0.3;

                    let depth_bonus = ore_depth_bonus(ore, world_y);

                    if ore_val + depth_bonus > ore.threshold {
                        let existing = chunk.get_voxel(lx, ly, lz);
                        chunk.set_voxel(
                            lx,
                            ly,
                            lz,
                            Voxel {
                                material: ore_mat,
                                density: existing.density,
                            },
                        );
                    }
                }
            }
        }
    }

    // Pass 4: trees placed on world-space cells using botanical tree generation.
    if !config.biomes.is_empty() {
        let default_tree_config = TreeConfig::default();
        let margin = world_units_to_voxels(TREE_MARGIN_WORLD, voxel_scale) as usize;
        if resolution > margin.saturating_mul(2) {
            for lx in margin..(resolution - margin) {
                for lz in margin..(resolution - margin) {
                    let (world_x, world_z) = column_world_xz(origin, lx, lz, voxel_scale);
                    let (height_factor, surface_y_world, _) =
                        sample_surface_profile(config, &perm, world_x, world_z, voxel_scale);
                    let Some(biome) = select_biome(config, height_factor) else {
                        continue;
                    };
                    let tree_config = biome.tree_config.as_ref().unwrap_or(&default_tree_config);

                    let cell_x = (world_x / TREE_CELL_WORLD).floor() as i32;
                    let cell_z = (world_z / TREE_CELL_WORLD).floor() as i32;
                    let hash = simple_hash(config.seed, cell_x, cell_z);
                    let tree_chance = (hash % 1000) as f32 / 1000.0;
                    if tree_chance >= biome.tree_density {
                        continue;
                    }

                    let Some(local_surface_y) =
                        world_to_local_index(surface_y_world, origin.y, voxel_scale, resolution)
                    else {
                        continue;
                    };

                    // Ground validation: skip if surface voxel is air (e.g. cave below).
                    if chunk.get_voxel(lx, local_surface_y, lz).is_air() {
                        continue;
                    }

                    // Generate tree blueprint using the botanical tree system.
                    let origin_world = glam::Vec3::new(world_x, surface_y_world, world_z);
                    let blueprint = tree::generate_tree(tree_config, origin_world, hash);

                    // Stamp wood segments into the chunk.
                    tree::stamp_wood_segments(
                        &mut chunk,
                        origin,
                        resolution,
                        voxel_scale,
                        &blueprint.wood_segments,
                    );

                    // Stamp leaf clusters using the shared tree module helper.
                    tree::stamp_leaf_clusters(
                        &mut chunk,
                        origin,
                        resolution,
                        voxel_scale,
                        &blueprint.leaf_clusters,
                    );
                }
            }
        }
    }

    chunk.mesh_dirty = true;
    chunk
}

fn chunk_base_voxel_coord(chunk_origin_world: glam::Vec3, resolution: usize) -> glam::IVec3 {
    glam::IVec3::new(
        (chunk_origin_world.x / DEFAULT_CHUNK_WORLD_SPAN).round() as i32 * resolution as i32,
        (chunk_origin_world.y / DEFAULT_CHUNK_WORLD_SPAN).round() as i32 * resolution as i32,
        (chunk_origin_world.z / DEFAULT_CHUNK_WORLD_SPAN).round() as i32 * resolution as i32,
    )
}

fn voxel_to_local_index(coord: i32, base: i32, resolution: usize) -> Option<usize> {
    let local = coord - base;
    if local >= 0 && (local as usize) < resolution {
        Some(local as usize)
    } else {
        None
    }
}

/// Replay helper for a single voxel edit in world voxel-grid coordinates.
pub fn replay_set_voxel_edit(
    chunk: &mut VoxelChunk,
    chunk_origin_world: glam::Vec3,
    chunk_resolution: usize,
    effective_voxel_scale: f32,
    pos: [i32; 3],
    material: VoxelMaterialId,
    density: f32,
) {
    let (resolution, _) = ChunkParams::new(chunk_resolution, effective_voxel_scale).into_parts();
    let base = chunk_base_voxel_coord(chunk_origin_world, resolution);
    let Some(lx) = voxel_to_local_index(pos[0], base.x, resolution) else {
        return;
    };
    let Some(ly) = voxel_to_local_index(pos[1], base.y, resolution) else {
        return;
    };
    let Some(lz) = voxel_to_local_index(pos[2], base.z, resolution) else {
        return;
    };

    chunk.set_voxel(
        lx,
        ly,
        lz,
        Voxel {
            material,
            density: clamp01(density),
        },
    );
}

/// Replay helper for a fill-region edit in world voxel-grid coordinates.
pub fn replay_fill_region_edit(
    chunk: &mut VoxelChunk,
    chunk_origin_world: glam::Vec3,
    chunk_resolution: usize,
    effective_voxel_scale: f32,
    min: [i32; 3],
    max: [i32; 3],
    material: VoxelMaterialId,
    density: f32,
) {
    let (resolution, _) = ChunkParams::new(chunk_resolution, effective_voxel_scale).into_parts();
    let density = clamp01(density);
    let base = chunk_base_voxel_coord(chunk_origin_world, resolution);
    let min_x = min[0].min(max[0]);
    let min_y = min[1].min(max[1]);
    let min_z = min[2].min(max[2]);
    let max_x = min[0].max(max[0]);
    let max_y = min[1].max(max[1]);
    let max_z = min[2].max(max[2]);

    for lx in 0..resolution {
        let world_x = base.x + lx as i32;
        if world_x < min_x || world_x > max_x {
            continue;
        }
        for ly in 0..resolution {
            let world_y = base.y + ly as i32;
            if world_y < min_y || world_y > max_y {
                continue;
            }
            for lz in 0..resolution {
                let world_z = base.z + lz as i32;
                if world_z < min_z || world_z > max_z {
                    continue;
                }
                chunk.set_voxel(lx, ly, lz, Voxel { material, density });
            }
        }
    }
}

/// Replay helper for a sculpt-sphere edit in world voxel-grid coordinates.
pub fn replay_sculpt_sphere_edit(
    chunk: &mut VoxelChunk,
    chunk_origin_world: glam::Vec3,
    chunk_resolution: usize,
    effective_voxel_scale: f32,
    center: [f32; 3],
    radius: f32,
    material: VoxelMaterialId,
    density: f32,
) {
    let (resolution, _) = ChunkParams::new(chunk_resolution, effective_voxel_scale).into_parts();
    let base = chunk_base_voxel_coord(chunk_origin_world, resolution);
    let radius = radius.max(0.0);
    let radius_sq = radius * radius;
    let density = clamp01(density);

    for lx in 0..resolution {
        let world_x = (base.x + lx as i32) as f32;
        for ly in 0..resolution {
            let world_y = (base.y + ly as i32) as f32;
            for lz in 0..resolution {
                let world_z = (base.z + lz as i32) as f32;
                let dx = world_x - center[0];
                let dy = world_y - center[1];
                let dz = world_z - center[2];
                if dx * dx + dy * dy + dz * dz <= radius_sq {
                    chunk.set_voxel(lx, ly, lz, Voxel { material, density });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::config::{BiomeConfig, WorldGenConfig};

    fn surface_world_y_for_column(
        chunk: &VoxelChunk,
        resolution: usize,
        origin: glam::Vec3,
        voxel_scale: f32,
        world_x: f32,
        world_z: f32,
    ) -> Option<f32> {
        let lx = world_to_local_index(world_x, origin.x, voxel_scale, resolution)?;
        let lz = world_to_local_index(world_z, origin.z, voxel_scale, resolution)?;
        let mut best = None;
        for ly in (0..resolution).rev() {
            let v = chunk.get_voxel(lx, ly, lz);
            if !v.is_air() {
                best = Some(local_to_world(origin.y, ly, voxel_scale));
                break;
            }
        }
        best
    }

    #[test]
    fn test_generate_chunk_world_surface_is_scale_stable() {
        let cfg = WorldGenConfig::default();
        let coarse_res = 8usize;
        let coarse_scale = DEFAULT_CHUNK_WORLD_SPAN / coarse_res as f32;
        let fine_res = 16usize;
        let fine_scale = DEFAULT_CHUNK_WORLD_SPAN / fine_res as f32;

        let coarse =
            generate_chunk_with_resolution(glam::IVec3::ZERO, &cfg, coarse_res, coarse_scale);
        let fine = generate_chunk_with_resolution(glam::IVec3::ZERO, &cfg, fine_res, fine_scale);

        let origin = chunk_world_origin(glam::IVec3::ZERO);
        let sample_x = 4.0;
        let sample_z = 7.0;
        let coarse_y = surface_world_y_for_column(
            &coarse,
            coarse_res,
            origin,
            coarse_scale,
            sample_x,
            sample_z,
        )
        .expect("expected coarse surface sample");
        let fine_y =
            surface_world_y_for_column(&fine, fine_res, origin, fine_scale, sample_x, sample_z)
                .expect("expected fine surface sample");

        // Different sampling density should not dramatically shift world-space surface height.
        assert!((coarse_y - fine_y).abs() <= 2.5);
    }

    #[test]
    fn test_generate_chunk_uses_matching_biome_materials() {
        let cfg = WorldGenConfig {
            base_height: 8,
            height_amplitude: 0,
            terrain_frequency: 0.0,
            smoothness: 0.0,
            cave_frequency: 0.0,
            cave_threshold: 1.0,
            ores: Vec::new(),
            biomes: vec![
                BiomeConfig {
                    name: "Lowlands".into(),
                    surface_material: VoxelMaterialId::GRASS.0,
                    sub_surface_material: VoxelMaterialId::DIRT.0,
                    tree_density: 0.0,
                    min_height: 0.0,
                    max_height: 0.4,
                    tree_config: None,
                },
                BiomeConfig {
                    name: "Midlands".into(),
                    surface_material: VoxelMaterialId::GOLD_ORE.0,
                    sub_surface_material: VoxelMaterialId::IRON_ORE.0,
                    tree_density: 0.0,
                    min_height: 0.45,
                    max_height: 0.55,
                    tree_config: None,
                },
            ],
            ..Default::default()
        };

        let chunk = generate_chunk_with_resolution(glam::IVec3::ZERO, &cfg, 16, 1.0);

        assert_eq!(chunk.get_voxel(0, 8, 0).material, VoxelMaterialId::GOLD_ORE);
        assert_eq!(chunk.get_voxel(0, 7, 0).material, VoxelMaterialId::IRON_ORE);
        assert_eq!(chunk.get_voxel(0, 2, 0).material, VoxelMaterialId::STONE);
    }

    #[test]
    fn test_generate_chunk_uses_selected_biome_tree_density() {
        let cfg = WorldGenConfig {
            base_height: 8,
            height_amplitude: 0,
            terrain_frequency: 0.0,
            smoothness: 0.0,
            cave_frequency: 0.0,
            cave_threshold: 1.0,
            ores: Vec::new(),
            biomes: vec![
                BiomeConfig {
                    name: "Sparse".into(),
                    surface_material: VoxelMaterialId::GRASS.0,
                    sub_surface_material: VoxelMaterialId::DIRT.0,
                    tree_density: 0.0,
                    min_height: 0.0,
                    max_height: 0.4,
                    tree_config: Some(TreeConfig::default()),
                },
                BiomeConfig {
                    name: "Forest".into(),
                    surface_material: VoxelMaterialId::GRASS.0,
                    sub_surface_material: VoxelMaterialId::DIRT.0,
                    tree_density: 1.0,
                    min_height: 0.45,
                    max_height: 0.55,
                    tree_config: Some(TreeConfig::default()),
                },
            ],
            ..Default::default()
        };

        let chunk = generate_chunk_with_resolution(glam::IVec3::ZERO, &cfg, 16, 1.0);
        let mut found_tree_voxel = false;

        for x in 0..16 {
            for y in 0..16 {
                for z in 0..16 {
                    let material = chunk.get_voxel(x, y, z).material;
                    if material == VoxelMaterialId::WOOD || material == VoxelMaterialId::LEAVES {
                        found_tree_voxel = true;
                        break;
                    }
                }
                if found_tree_voxel {
                    break;
                }
            }
            if found_tree_voxel {
                break;
            }
        }

        assert!(
            found_tree_voxel,
            "expected selected biome tree settings to place vegetation"
        );
    }

    #[test]
    fn test_replay_set_voxel_edit_sets_voxel_grid_position() {
        let mut chunk = VoxelChunk::new(glam::IVec3::ZERO);
        replay_set_voxel_edit(
            &mut chunk,
            chunk_world_origin(glam::IVec3::ZERO),
            16,
            1.0,
            [2, 3, 4],
            VoxelMaterialId::DIRT,
            0.7,
        );
        let v = chunk.get_voxel(2, 3, 4);
        assert_eq!(v.material, VoxelMaterialId::DIRT);
        assert!((v.density - 0.7).abs() < 1e-6);
    }

    #[test]
    fn test_replay_set_voxel_edit_uses_voxel_grid_at_non_unit_scale() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 64);
        replay_set_voxel_edit(
            &mut chunk,
            chunk_world_origin(glam::IVec3::ZERO),
            64,
            0.25,
            [2, 0, 0],
            VoxelMaterialId::DIRT,
            1.0,
        );

        assert_eq!(chunk.get_voxel(2, 0, 0).material, VoxelMaterialId::DIRT);
        assert!(chunk.get_voxel(8, 0, 0).is_air());
    }

    #[test]
    fn test_replay_fill_region_uses_voxel_grid_at_non_unit_scale() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 2);
        replay_fill_region_edit(
            &mut chunk,
            chunk_world_origin(glam::IVec3::ZERO),
            2,
            8.0,
            [1, 0, 0],
            [1, 0, 0],
            VoxelMaterialId::DIRT,
            1.0,
        );

        assert_eq!(chunk.get_voxel(1, 0, 0).material, VoxelMaterialId::DIRT);
        assert!(chunk.get_voxel(0, 0, 0).is_air());
    }

    #[test]
    fn test_replay_sculpt_sphere_edit_writes_voxels() {
        let mut chunk = VoxelChunk::new(glam::IVec3::ZERO);
        replay_sculpt_sphere_edit(
            &mut chunk,
            chunk_world_origin(glam::IVec3::ZERO),
            16,
            1.0,
            [8.0, 8.0, 8.0],
            2.0,
            VoxelMaterialId::STONE,
            1.0,
        );

        let mut found = false;
        for x in 0..16 {
            for y in 0..16 {
                for z in 0..16 {
                    if chunk.get_voxel(x, y, z).material == VoxelMaterialId::STONE {
                        found = true;
                        break;
                    }
                }
            }
        }
        assert!(found, "expected sculpt sphere to write at least one voxel");
    }

    #[test]
    fn test_replay_sculpt_sphere_uses_voxel_grid_at_non_unit_scale() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::ZERO, 2);
        replay_sculpt_sphere_edit(
            &mut chunk,
            chunk_world_origin(glam::IVec3::ZERO),
            2,
            8.0,
            [1.0, 0.0, 0.0],
            0.1,
            VoxelMaterialId::STONE,
            1.0,
        );

        assert_eq!(chunk.get_voxel(1, 0, 0).material, VoxelMaterialId::STONE);
        assert!(chunk.get_voxel(0, 0, 0).is_air());
    }
}
