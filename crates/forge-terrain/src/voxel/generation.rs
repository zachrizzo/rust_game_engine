use super::chunk::VoxelChunk;
use super::config::{BiomeConfig, WorldGenConfig};
use super::tree::{self, TreeConfig};
use super::{Voxel, VoxelMaterialId};
use std::cmp::Ordering;

fn build_perm_table(seed: u64) -> [u8; 512] {
    let mut perm = [0u8; 256];
    for i in 0..256u16 {
        perm[i as usize] = i as u8;
    }
    let mut rng = seed;
    for i in (1..256).rev() {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let j = (rng >> 33) as usize % (i + 1);
        perm.swap(i, j);
    }
    let mut table = [0u8; 512];
    for i in 0..512 {
        table[i] = perm[i % 256];
    }
    table
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + t * (b - a)
}

fn grad2d(hash: u8, x: f32, y: f32) -> f32 {
    match hash & 3 {
        0 => x + y,
        1 => -x + y,
        2 => x - y,
        _ => -x - y,
    }
}

fn grad3d(hash: u8, x: f32, y: f32, z: f32) -> f32 {
    let h = hash & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    let a = if h & 1 == 0 { u } else { -u };
    let b = if h & 2 == 0 { v } else { -v };
    a + b
}

fn perlin2d(perm: &[u8; 512], x: f32, y: f32) -> f32 {
    let xi = x.floor() as i32 & 255;
    let yi = y.floor() as i32 & 255;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let u = fade(xf);
    let v = fade(yf);
    let xi = xi as usize;
    let yi = yi as usize;
    let aa = perm[perm[xi] as usize + yi];
    let ab = perm[perm[xi] as usize + yi + 1];
    let ba = perm[perm[xi + 1] as usize + yi];
    let bb = perm[perm[xi + 1] as usize + yi + 1];
    let x1 = lerp(grad2d(aa, xf, yf), grad2d(ba, xf - 1.0, yf), u);
    let x2 = lerp(grad2d(ab, xf, yf - 1.0), grad2d(bb, xf - 1.0, yf - 1.0), u);
    (lerp(x1, x2, v) + 1.0) * 0.5
}

fn perlin3d(perm: &[u8; 512], x: f32, y: f32, z: f32) -> f32 {
    let xi = x.floor() as i32 & 255;
    let yi = y.floor() as i32 & 255;
    let zi = z.floor() as i32 & 255;
    let xf = x - x.floor();
    let yf = y - y.floor();
    let zf = z - z.floor();
    let u = fade(xf);
    let v = fade(yf);
    let w = fade(zf);
    let xi = xi as usize;
    let yi = yi as usize;
    let zi = zi as usize;

    let a = perm[xi] as usize + yi;
    let aa = perm[a] as usize + zi;
    let ab = perm[a + 1] as usize + zi;
    let b = perm[xi + 1] as usize + yi;
    let ba = perm[b] as usize + zi;
    let bb = perm[b + 1] as usize + zi;

    let x1 = lerp(
        grad3d(perm[aa], xf, yf, zf),
        grad3d(perm[ba], xf - 1.0, yf, zf),
        u,
    );
    let x2 = lerp(
        grad3d(perm[ab], xf, yf - 1.0, zf),
        grad3d(perm[bb], xf - 1.0, yf - 1.0, zf),
        u,
    );
    let y1 = lerp(x1, x2, v);

    let x3 = lerp(
        grad3d(perm[aa + 1], xf, yf, zf - 1.0),
        grad3d(perm[ba + 1], xf - 1.0, yf, zf - 1.0),
        u,
    );
    let x4 = lerp(
        grad3d(perm[ab + 1], xf, yf - 1.0, zf - 1.0),
        grad3d(perm[bb + 1], xf - 1.0, yf - 1.0, zf - 1.0),
        u,
    );
    let y2 = lerp(x3, x4, v);

    (lerp(y1, y2, w) + 1.0) * 0.5
}

fn fbm2d(
    perm: &[u8; 512],
    x: f32,
    y: f32,
    octaves: u32,
    frequency: f32,
    lacunarity: f32,
    persistence: f32,
) -> f32 {
    let mut value = 0.0f32;
    let mut freq = frequency;
    let mut amp = 1.0f32;
    let mut max_amp = 0.0f32;
    for _ in 0..octaves {
        value += perlin2d(perm, x * freq, y * freq) * amp;
        max_amp += amp;
        freq *= lacunarity;
        amp *= persistence;
    }
    value / max_amp
}

fn simple_hash(seed: u64, x: i32, z: i32) -> u64 {
    let mut h = seed;
    h = h.wrapping_add(x as u64).wrapping_mul(6364136223846793005);
    h = h.wrapping_add(z as u64).wrapping_mul(1442695040888963407);
    h ^ (h >> 33)
}

/// Fixed world-space chunk span for voxel terrain generation (meters).
pub const DEFAULT_CHUNK_WORLD_SPAN: f32 = 16.0;

const MIN_VOXEL_SCALE: f32 = 1e-4;
const SURFACE_BLEND_WIDTH_BASE: f32 = 6.0;
const SURFACE_GRASS_BAND_WORLD: f32 = 0.5;
const SURFACE_DIRT_BAND_WORLD: f32 = 4.5;
const TREE_CELL_WORLD: f32 = 1.0;
const TREE_MARGIN_WORLD: f32 = 2.0;

#[inline]
fn world_units_to_voxels(distance_world: f32, voxel_scale: f32) -> i32 {
    ((distance_world / voxel_scale.max(MIN_VOXEL_SCALE)).ceil() as i32).max(1)
}

#[inline]
fn is_in_bounds_i32(v: i32, max: usize) -> bool {
    v >= 0 && (v as usize) < max
}

#[inline]
fn local_to_world(origin: f32, local: usize, voxel_scale: f32) -> f32 {
    origin + local as f32 * voxel_scale
}

#[inline]
fn world_to_local_index(
    world: f32,
    origin: f32,
    voxel_scale: f32,
    resolution: usize,
) -> Option<usize> {
    let local = ((world - origin) / voxel_scale.max(MIN_VOXEL_SCALE)).floor() as i32;
    if is_in_bounds_i32(local, resolution) {
        Some(local as usize)
    } else {
        None
    }
}

#[inline]
fn sample_surface_height_factor(
    config: &WorldGenConfig,
    perm: &[u8; 512],
    world_x: f32,
    world_z: f32,
) -> f32 {
    fbm2d(
        perm,
        world_x,
        world_z,
        config.terrain_octaves,
        config.terrain_frequency,
        config.terrain_lacunarity,
        config.terrain_persistence,
    )
    .clamp(0.0, 1.0)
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
    if min <= max {
        (min, max)
    } else {
        (max, min)
    }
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

#[inline]
fn classify_surface_material(
    dist_to_surface_world: f32,
    slope: f32,
    biome: Option<&BiomeConfig>,
) -> VoxelMaterialId {
    let surface_material = biome
        .map(|biome| VoxelMaterialId(biome.surface_material))
        .unwrap_or(VoxelMaterialId::GRASS);
    let sub_surface_material = biome
        .map(|biome| VoxelMaterialId(biome.sub_surface_material))
        .unwrap_or(VoxelMaterialId::DIRT);

    if dist_to_surface_world < SURFACE_GRASS_BAND_WORLD && slope > SLOPE_GRASS_THRESHOLD {
        surface_material
    } else if dist_to_surface_world < SURFACE_GRASS_BAND_WORLD {
        sub_surface_material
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
    let chunk_resolution = (DEFAULT_CHUNK_WORLD_SPAN / voxel_scale.max(MIN_VOXEL_SCALE))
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
    let resolution = chunk_resolution.max(2);
    let voxel_scale = effective_voxel_scale.max(MIN_VOXEL_SCALE);

    let mut chunk = VoxelChunk::with_resolution(position, resolution);
    let perm = build_perm_table(config.seed);
    let origin = chunk_world_origin(position);

    // Pass 1: terrain shape using true signed-distance density field.
    let blend_width = blend_width_from_smoothness(config.smoothness);
    for lx in 0..resolution {
        for lz in 0..resolution {
            let world_x = local_to_world(origin.x, lx, voxel_scale);
            let world_z = local_to_world(origin.z, lz, voxel_scale);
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

                let world_x = local_to_world(origin.x, lx, voxel_scale);
                let world_z = local_to_world(origin.z, lz, voxel_scale);
                let cave_val = perlin3d(
                    &cave_perm,
                    world_x * config.cave_frequency,
                    world_y * config.cave_frequency,
                    world_z * config.cave_frequency,
                );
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
        let depth_range = (ore.max_depth - ore.min_depth).max(1) as f32;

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

                    let world_x = local_to_world(origin.x, lx, voxel_scale);
                    let world_z = local_to_world(origin.z, lz, voxel_scale);

                    // Primary noise for vein shape
                    let primary = perlin3d(
                        &ore_perm,
                        world_x * ore.frequency,
                        world_y * ore.frequency,
                        world_z * ore.frequency,
                    );
                    // Detail noise using vein_size for tighter clustering
                    let detail_freq = ore.frequency / ore.vein_size.max(0.01);
                    let detail = perlin3d(
                        &detail_perm,
                        world_x * detail_freq,
                        world_y * detail_freq,
                        world_z * detail_freq,
                    );
                    let ore_val = primary * 0.7 + detail * 0.3;

                    // Depth weighting: ore is more common deeper
                    let normalized_depth = (world_y - ore.min_depth as f32) / depth_range;
                    let depth_bonus = (1.0 - normalized_depth) * 0.05;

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
                    let world_x = local_to_world(origin.x, lx, voxel_scale);
                    let world_z = local_to_world(origin.z, lz, voxel_scale);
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

                    // Stamp leaf clusters as spherical fills at the terrain voxel scale.
                    for cluster in &blueprint.leaf_clusters {
                        let radius_voxels = world_units_to_voxels(cluster.radius, voxel_scale);
                        for dx in -radius_voxels..=radius_voxels {
                            for dy in -radius_voxels..=radius_voxels {
                                for dz in -radius_voxels..=radius_voxels {
                                    let dist_sq = (dx * dx + dy * dy + dz * dz) as f32;
                                    if dist_sq > (radius_voxels as f32 * radius_voxels as f32) {
                                        continue;
                                    }
                                    let wx = cluster.center.x + dx as f32 * voxel_scale;
                                    let wy = cluster.center.y + dy as f32 * voxel_scale;
                                    let wz = cluster.center.z + dz as f32 * voxel_scale;
                                    if let (Some(clx), Some(cly), Some(clz)) = (
                                        world_to_local_index(wx, origin.x, voxel_scale, resolution),
                                        world_to_local_index(wy, origin.y, voxel_scale, resolution),
                                        world_to_local_index(wz, origin.z, voxel_scale, resolution),
                                    ) {
                                        if chunk.get_voxel(clx, cly, clz).is_air() {
                                            chunk.set_voxel(
                                                clx,
                                                cly,
                                                clz,
                                                Voxel::solid(VoxelMaterialId::LEAVES),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    chunk.mesh_dirty = true;
    chunk
}

/// Replay helper for a single voxel edit in world-space coordinates.
pub fn replay_set_voxel_edit(
    chunk: &mut VoxelChunk,
    chunk_origin_world: glam::Vec3,
    chunk_resolution: usize,
    effective_voxel_scale: f32,
    pos: [i32; 3],
    material: VoxelMaterialId,
    density: f32,
) {
    let resolution = chunk_resolution.max(2);
    let voxel_scale = effective_voxel_scale.max(MIN_VOXEL_SCALE);
    let world_x = pos[0] as f32;
    let world_y = pos[1] as f32;
    let world_z = pos[2] as f32;

    let Some(lx) = world_to_local_index(world_x, chunk_origin_world.x, voxel_scale, resolution)
    else {
        return;
    };
    let Some(ly) = world_to_local_index(world_y, chunk_origin_world.y, voxel_scale, resolution)
    else {
        return;
    };
    let Some(lz) = world_to_local_index(world_z, chunk_origin_world.z, voxel_scale, resolution)
    else {
        return;
    };

    chunk.set_voxel(
        lx,
        ly,
        lz,
        Voxel {
            material,
            density: density.clamp(0.0, 1.0),
        },
    );
}

/// Replay helper for a fill-region edit in world-space coordinates.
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
    let resolution = chunk_resolution.max(2);
    let voxel_scale = effective_voxel_scale.max(MIN_VOXEL_SCALE);
    let density = density.clamp(0.0, 1.0);
    let min_x = min[0].min(max[0]) as f32;
    let min_y = min[1].min(max[1]) as f32;
    let min_z = min[2].min(max[2]) as f32;
    let max_x = min[0].max(max[0]) as f32;
    let max_y = min[1].max(max[1]) as f32;
    let max_z = min[2].max(max[2]) as f32;

    for lx in 0..resolution {
        let world_x = local_to_world(chunk_origin_world.x, lx, voxel_scale);
        if world_x < min_x || world_x > max_x {
            continue;
        }
        for ly in 0..resolution {
            let world_y = local_to_world(chunk_origin_world.y, ly, voxel_scale);
            if world_y < min_y || world_y > max_y {
                continue;
            }
            for lz in 0..resolution {
                let world_z = local_to_world(chunk_origin_world.z, lz, voxel_scale);
                if world_z < min_z || world_z > max_z {
                    continue;
                }
                chunk.set_voxel(lx, ly, lz, Voxel { material, density });
            }
        }
    }
}

/// Replay helper for a sculpt-sphere edit in world-space coordinates.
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
    let resolution = chunk_resolution.max(2);
    let voxel_scale = effective_voxel_scale.max(MIN_VOXEL_SCALE);
    let radius = radius.max(0.0);
    let radius_sq = radius * radius;
    let density = density.clamp(0.0, 1.0);

    for lx in 0..resolution {
        let world_x = local_to_world(chunk_origin_world.x, lx, voxel_scale);
        for ly in 0..resolution {
            let world_y = local_to_world(chunk_origin_world.y, ly, voxel_scale);
            for lz in 0..resolution {
                let world_z = local_to_world(chunk_origin_world.z, lz, voxel_scale);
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
    fn test_replay_set_voxel_edit_sets_world_position() {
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
}
