use super::chunk::{VoxelChunk, CHUNK_SIZE};
use super::config::WorldGenConfig;
use super::{Voxel, VoxelMaterialId};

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
    let x2 = lerp(
        grad2d(ab, xf, yf - 1.0),
        grad2d(bb, xf - 1.0, yf - 1.0),
        u,
    );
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

pub fn generate_chunk(position: glam::IVec3, config: &WorldGenConfig, voxel_scale: f32) -> VoxelChunk {
    let mut chunk = VoxelChunk::new(position);
    let perm = build_perm_table(config.seed);

    let cs = CHUNK_SIZE as i32;
    let base_x = position.x * cs;
    let base_y = position.y * cs;
    let base_z = position.z * cs;

    // Pass 1: terrain shape
    for lx in 0..CHUNK_SIZE {
        for lz in 0..CHUNK_SIZE {
            let wx = base_x + lx as i32;
            let wz = base_z + lz as i32;

            // Scale noise coordinates by voxel_scale so terrain features
            // stay the same world-space size regardless of voxel resolution.
            let noise_x = wx as f32 * voxel_scale;
            let noise_z = wz as f32 * voxel_scale;

            let height_noise = fbm2d(
                &perm,
                noise_x,
                noise_z,
                config.terrain_octaves,
                config.terrain_frequency,
                config.terrain_lacunarity,
                config.terrain_persistence,
            );
            // Surface height in voxel space: divide world-space height by voxel_scale
            let surface_y_world = config.base_height as f32 + height_noise * config.height_amplitude as f32;
            let surface_y = (surface_y_world / voxel_scale) as i32;

            for ly in 0..CHUNK_SIZE {
                let wy = base_y + ly as i32;

                // Compute smooth density for marching cubes:
                // Spread the gradient over ~6 voxels for truly smooth surfaces
                // density = 1.0 deep underground, 0.5 at surface, 0.0 well above
                let dist_from_surface = surface_y as f32 - wy as f32;
                let density = (dist_from_surface / 6.0 + 0.5).clamp(0.0, 1.0);

                if density <= 0.01 {
                    // Air above surface
                    continue;
                }

                let material = if dist_from_surface < 0.5 {
                    VoxelMaterialId::GRASS
                } else if dist_from_surface < 4.5 {
                    VoxelMaterialId::DIRT
                } else {
                    VoxelMaterialId::STONE
                };

                chunk.set_voxel(lx, ly, lz, Voxel { material, density });
            }
        }
    }

    // Pass 2: caves using 3D noise
    let cave_perm = build_perm_table(config.seed.wrapping_add(1));
    for lx in 0..CHUNK_SIZE {
        for ly in 0..CHUNK_SIZE {
            for lz in 0..CHUNK_SIZE {
                let wx = base_x + lx as i32;
                let wy = base_y + ly as i32;
                let wz = base_z + lz as i32;

                if chunk.get_voxel(lx, ly, lz).is_air() {
                    continue;
                }

                // Scale cave noise coordinates to world-space
                let cave_val = perlin3d(
                    &cave_perm,
                    wx as f32 * voxel_scale * config.cave_frequency,
                    wy as f32 * voxel_scale * config.cave_frequency,
                    wz as f32 * voxel_scale * config.cave_frequency,
                );

                if cave_val > config.cave_threshold {
                    chunk.set_voxel(lx, ly, lz, Voxel::air());
                }
            }
        }
    }

    // Pass 3: ore veins
    for ore in &config.ores {
        let ore_perm = build_perm_table(config.seed.wrapping_add(100 + ore.material_id as u64));
        let ore_mat = VoxelMaterialId(ore.material_id);

        for lx in 0..CHUNK_SIZE {
            for ly in 0..CHUNK_SIZE {
                for lz in 0..CHUNK_SIZE {
                    let wy = base_y + ly as i32;

                    // Convert ore depth bounds to voxel space for comparison
                    let min_depth_voxel = (ore.min_depth as f32 / voxel_scale) as i32;
                    let max_depth_voxel = (ore.max_depth as f32 / voxel_scale) as i32;
                    if wy < min_depth_voxel || wy > max_depth_voxel {
                        continue;
                    }

                    let current = chunk.get_voxel(lx, ly, lz);
                    if current.material != VoxelMaterialId::STONE {
                        continue;
                    }

                    let wx = base_x + lx as i32;
                    let wz = base_z + lz as i32;

                    // Scale ore noise coordinates to world-space
                    let ore_val = perlin3d(
                        &ore_perm,
                        wx as f32 * voxel_scale * ore.frequency,
                        wy as f32 * voxel_scale * ore.frequency,
                        wz as f32 * voxel_scale * ore.frequency,
                    );

                    if ore_val > ore.threshold {
                        chunk.set_voxel(lx, ly, lz, Voxel::solid(ore_mat));
                    }
                }
            }
        }
    }

    // Pass 4: trees on surface
    if !config.biomes.is_empty() {
        let biome = &config.biomes[0];
        for lx in 2..CHUNK_SIZE - 2 {
            for lz in 2..CHUNK_SIZE - 2 {
                let wx = base_x + lx as i32;
                let wz = base_z + lz as i32;

                let noise_x = wx as f32 * voxel_scale;
                let noise_z = wz as f32 * voxel_scale;

                let height_noise = fbm2d(
                    &perm,
                    noise_x,
                    noise_z,
                    config.terrain_octaves,
                    config.terrain_frequency,
                    config.terrain_lacunarity,
                    config.terrain_persistence,
                );
                let surface_y_world = config.base_height as f32 + height_noise * config.height_amplitude as f32;
                let surface_y = (surface_y_world / voxel_scale) as i32;

                let local_surface_y = surface_y - base_y;
                if local_surface_y < 0 || local_surface_y >= CHUNK_SIZE as i32 {
                    continue;
                }

                let hash = simple_hash(config.seed, wx, wz);
                let tree_chance = (hash % 1000) as f32 / 1000.0;
                if tree_chance >= biome.tree_density {
                    continue;
                }

                // Scale tree dimensions to voxel space so they keep
                // the same world-space size regardless of voxel_scale
                let trunk_height = ((4 + (hash % 3) as i32) as f32 / voxel_scale) as i32;
                for ty in 1..=trunk_height {
                    let ly = local_surface_y + ty;
                    if ly >= 0 && (ly as usize) < CHUNK_SIZE {
                        chunk.set_voxel(lx, ly as usize, lz, Voxel::solid(VoxelMaterialId::WOOD));
                    }
                }

                // Leaves canopy
                let canopy_base = local_surface_y + trunk_height - 1;
                let canopy_layers = (3.0 / voxel_scale).ceil() as i32;
                let canopy_large_r = (2.0 / voxel_scale).ceil() as i32;
                let canopy_small_r = (1.0 / voxel_scale).ceil() as i32;
                for dy in 0..canopy_layers {
                    let radius = if dy < canopy_layers - 1 { canopy_large_r } else { canopy_small_r };
                    for dx in -radius..=radius {
                        for dz in -radius..=radius {
                            let lxl = lx as i32 + dx;
                            let lyl = canopy_base + dy;
                            let lzl = lz as i32 + dz;
                            if lxl >= 0
                                && lxl < CHUNK_SIZE as i32
                                && lyl >= 0
                                && lyl < CHUNK_SIZE as i32
                                && lzl >= 0
                                && lzl < CHUNK_SIZE as i32
                            {
                                let cur = chunk.get_voxel(lxl as usize, lyl as usize, lzl as usize);
                                if cur.is_air() {
                                    chunk.set_voxel(
                                        lxl as usize,
                                        lyl as usize,
                                        lzl as usize,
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

    chunk.mesh_dirty = true;
    chunk
}
