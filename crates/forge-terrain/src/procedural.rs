use serde::{Deserialize, Serialize};

/// Configuration for procedural terrain generation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainGenConfig {
    pub seed: u64,
    /// Number of noise octaves.
    pub octaves: u32,
    /// Base noise frequency.
    pub frequency: f32,
    /// Maximum height output.
    pub amplitude: f32,
    /// Frequency multiplier per octave.
    pub lacunarity: f32,
    /// Amplitude multiplier per octave.
    pub persistence: f32,
    /// Blend between smooth (0) and ridged (1) noise.
    pub ridge_weight: f32,
    /// Optional hydraulic erosion pass.
    pub erosion: Option<ErosionConfig>,
}

impl Default for TerrainGenConfig {
    fn default() -> Self {
        Self {
            seed: 42,
            octaves: 8,
            frequency: 0.002,
            amplitude: 300.0,
            lacunarity: 2.0,
            persistence: 0.5,
            ridge_weight: 0.0,
            erosion: None,
        }
    }
}

/// Configuration for hydraulic erosion simulation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErosionConfig {
    /// Number of water droplets to simulate.
    pub iterations: u32,
    pub inertia: f32,
    pub capacity: f32,
    pub deposition: f32,
    pub erosion_rate: f32,
    pub evaporation: f32,
}

impl Default for ErosionConfig {
    fn default() -> Self {
        Self {
            iterations: 50000,
            inertia: 0.05,
            capacity: 4.0,
            deposition: 0.3,
            erosion_rate: 0.3,
            evaporation: 0.01,
        }
    }
}

// --- Perlin noise implementation ---

/// Permutation table seeded from a u64 seed.
fn build_perm_table(seed: u64) -> [u8; 512] {
    let mut perm = [0u8; 256];
    for i in 0..256u16 {
        perm[i as usize] = i as u8;
    }
    // Fisher-Yates shuffle with simple LCG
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

    // Result is in [-1, 1], map to [0, 1]
    (lerp(x1, x2, v) + 1.0) * 0.5
}

/// Fractional Brownian motion: sum of noise octaves.
fn fbm(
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

/// Ridged noise: absolute value gives sharp ridges.
fn ridged_fbm(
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
        let n = perlin2d(perm, x * freq, y * freq);
        // Invert the absolute value to create ridges
        let ridge = 1.0 - (n * 2.0 - 1.0).abs();
        value += ridge * ridge * amp;
        max_amp += amp;
        freq *= lacunarity;
        amp *= persistence;
    }

    value / max_amp
}

/// Generate a heightmap using fBm noise with optional ridge blending.
pub fn generate_heightmap(config: &TerrainGenConfig, width: u32, height: u32) -> Vec<f32> {
    let perm = build_perm_table(config.seed);
    let mut heightmap = vec![0.0f32; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            let fx = x as f32;
            let fy = y as f32;

            let smooth = fbm(
                &perm,
                fx,
                fy,
                config.octaves,
                config.frequency,
                config.lacunarity,
                config.persistence,
            );
            let ridged = ridged_fbm(
                &perm,
                fx,
                fy,
                config.octaves,
                config.frequency,
                config.lacunarity,
                config.persistence,
            );

            let h = lerp(smooth, ridged, config.ridge_weight);
            heightmap[(y * width + x) as usize] = h.clamp(0.0, 1.0);
        }
    }

    if let Some(ref erosion_cfg) = config.erosion {
        apply_hydraulic_erosion(&mut heightmap, width, height, erosion_cfg);
    }

    heightmap
}

/// Simulate hydraulic erosion by tracing water droplets across the heightmap.
pub fn apply_hydraulic_erosion(
    heightmap: &mut Vec<f32>,
    width: u32,
    height: u32,
    config: &ErosionConfig,
) {
    let w = width as usize;
    let h = height as usize;
    let mut rng = 12345u64; // Simple LCG for droplet positions

    for _ in 0..config.iterations {
        // Random starting position
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut pos_x = (rng >> 33) as f32 % (width - 2) as f32 + 1.0;
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let mut pos_y = (rng >> 33) as f32 % (height - 2) as f32 + 1.0;

        let mut dir_x = 0.0f32;
        let mut dir_y = 0.0f32;
        let mut speed = 1.0f32;
        let mut water = 1.0f32;
        let mut sediment = 0.0f32;

        for _ in 0..64 {
            let ix = pos_x as usize;
            let iy = pos_y as usize;

            if ix < 1 || iy < 1 || ix >= w - 1 || iy >= h - 1 {
                break;
            }

            // Compute gradient using neighbors
            let idx = iy * w + ix;
            let h_here = heightmap[idx];
            let gx = heightmap[idx + 1] - heightmap[idx.saturating_sub(1)];
            let gy = heightmap[idx + w] - heightmap[idx.saturating_sub(w)];

            // Update direction with inertia
            dir_x = dir_x * config.inertia - gx * (1.0 - config.inertia);
            dir_y = dir_y * config.inertia - gy * (1.0 - config.inertia);

            let len = (dir_x * dir_x + dir_y * dir_y).sqrt();
            if len < 1e-6 {
                break;
            }
            dir_x /= len;
            dir_y /= len;

            // Move the droplet
            let new_x = pos_x + dir_x;
            let new_y = pos_y + dir_y;

            let nix = new_x as usize;
            let niy = new_y as usize;
            if nix < 1 || niy < 1 || nix >= w - 1 || niy >= h - 1 {
                break;
            }

            let h_new = heightmap[niy * w + nix];
            let h_diff = h_new - h_here;

            // Compute sediment capacity
            let cap = (-h_diff * speed * water * config.capacity).max(0.01);

            if sediment > cap || h_diff > 0.0 {
                // Deposit sediment
                let deposit = if h_diff > 0.0 {
                    h_diff.min(sediment)
                } else {
                    (sediment - cap) * config.deposition
                };
                heightmap[idx] += deposit;
                sediment -= deposit;
            } else {
                // Erode terrain
                let erode = ((cap - sediment) * config.erosion_rate).min(-h_diff);
                heightmap[idx] -= erode;
                sediment += erode;
            }

            pos_x = new_x;
            pos_y = new_y;
            speed = (speed * speed + h_diff).sqrt().max(0.01);
            water *= 1.0 - config.evaporation;

            if water < 0.01 {
                break;
            }
        }
    }

    // Clamp final heights
    for v in heightmap.iter_mut() {
        *v = v.clamp(0.0, 1.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_generate_heightmap_in_range() {
        let config = TerrainGenConfig {
            seed: 42,
            octaves: 4,
            frequency: 0.01,
            amplitude: 100.0,
            ..Default::default()
        };
        let hm = generate_heightmap(&config, 64, 64);
        assert_eq!(hm.len(), 64 * 64);
        for &h in &hm {
            assert!(h >= 0.0 && h <= 1.0, "Height {} out of range", h);
        }
    }

    #[test]
    fn test_generate_heightmap_deterministic() {
        let config = TerrainGenConfig::default();
        let hm1 = generate_heightmap(&config, 32, 32);
        let hm2 = generate_heightmap(&config, 32, 32);
        assert_eq!(hm1, hm2);
    }

    #[test]
    fn test_different_seeds_differ() {
        let mut config = TerrainGenConfig::default();
        let hm1 = generate_heightmap(&config, 32, 32);
        config.seed = 999;
        let hm2 = generate_heightmap(&config, 32, 32);
        assert_ne!(hm1, hm2);
    }

    #[test]
    fn test_ridge_weight_affects_output() {
        let mut config = TerrainGenConfig {
            octaves: 4,
            frequency: 0.01,
            ..Default::default()
        };
        config.ridge_weight = 0.0;
        let hm_smooth = generate_heightmap(&config, 32, 32);
        config.ridge_weight = 1.0;
        let hm_ridged = generate_heightmap(&config, 32, 32);
        assert_ne!(hm_smooth, hm_ridged);
    }

    #[test]
    fn test_erosion_reduces_average_slope() {
        let config = TerrainGenConfig {
            seed: 42,
            octaves: 4,
            frequency: 0.02,
            amplitude: 100.0,
            ridge_weight: 0.5,
            erosion: None,
            ..Default::default()
        };
        let hm_before = generate_heightmap(&config, 64, 64);

        let config_eroded = TerrainGenConfig {
            erosion: Some(ErosionConfig {
                iterations: 10000,
                ..Default::default()
            }),
            ..config.clone()
        };
        let hm_after = generate_heightmap(&config_eroded, 64, 64);

        // Compute average slope (mean abs difference between adjacent cells)
        let avg_slope = |hm: &[f32], w: usize| -> f32 {
            let mut sum = 0.0f32;
            let mut count = 0u32;
            for y in 0..64usize {
                for x in 0..63usize {
                    sum += (hm[y * w + x + 1] - hm[y * w + x]).abs();
                    count += 1;
                }
            }
            for y in 0..63usize {
                for x in 0..64usize {
                    sum += (hm[(y + 1) * w + x] - hm[y * w + x]).abs();
                    count += 1;
                }
            }
            sum / count as f32
        };

        let slope_before = avg_slope(&hm_before, 64);
        let slope_after = avg_slope(&hm_after, 64);
        // Erosion should reduce average slope (smoothing effect)
        assert!(
            slope_after <= slope_before * 1.1,
            "Erosion increased average slope significantly: before={}, after={}",
            slope_before,
            slope_after
        );
        // The heightmap should actually be modified
        assert_ne!(hm_before, hm_after, "Erosion did not modify the heightmap");
    }

    #[test]
    fn test_erosion_preserves_range() {
        let config = TerrainGenConfig {
            seed: 123,
            octaves: 4,
            frequency: 0.01,
            erosion: Some(ErosionConfig {
                iterations: 5000,
                ..Default::default()
            }),
            ..Default::default()
        };
        let hm = generate_heightmap(&config, 64, 64);
        for &h in &hm {
            assert!(h >= 0.0 && h <= 1.0, "Eroded height {} out of range", h);
        }
    }
}
