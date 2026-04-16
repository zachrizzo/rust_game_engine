use serde::{Deserialize, Serialize};

use crate::noise::{build_perm_table, fbm2d, lcg_step, lerp, ridged_fbm2d};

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

/// Sample a blended height value (smooth fBm + ridged fBm) at the given
/// coordinates. Extracted to avoid repeating the smooth+ridged+lerp pattern
/// at every sampling site.
#[inline]
fn sample_blended_height(perm: &[u8; 512], x: f32, y: f32, config: &TerrainGenConfig) -> f32 {
    let smooth = fbm2d(
        perm,
        x,
        y,
        config.octaves,
        config.frequency,
        config.lacunarity,
        config.persistence,
    );
    let ridged = ridged_fbm2d(
        perm,
        x,
        y,
        config.octaves,
        config.frequency,
        config.lacunarity,
        config.persistence,
    );
    lerp(smooth, ridged, config.ridge_weight)
}

/// Check whether a grid position is within the safe interior bounds for
/// erosion gradient lookups (needs one cell of margin on each side).
#[inline]
fn is_within_erosion_bounds(ix: usize, iy: usize, w: usize, h: usize) -> bool {
    ix >= 1 && iy >= 1 && ix < w - 1 && iy < h - 1
}

/// Compute the heightmap gradient at a grid position using central differences
/// from the four cardinal neighbors.
#[inline]
fn heightmap_gradient(heightmap: &[f32], idx: usize, w: usize) -> (f32, f32) {
    let gx = heightmap[idx + 1] - heightmap[idx.saturating_sub(1)];
    let gy = heightmap[idx + w] - heightmap[idx.saturating_sub(w)];
    (gx, gy)
}

/// Mutable state for a single erosion droplet, bundling the repeated
/// set of variables that every droplet simulation step needs.
struct Droplet {
    pos_x: f32,
    pos_y: f32,
    dir_x: f32,
    dir_y: f32,
    speed: f32,
    water: f32,
    sediment: f32,
}

impl Droplet {
    fn new(pos_x: f32, pos_y: f32) -> Self {
        Self {
            pos_x,
            pos_y,
            dir_x: 0.0,
            dir_y: 0.0,
            speed: 1.0,
            water: 1.0,
            sediment: 0.0,
        }
    }
}

/// Clamp every value in the heightmap to `[0, 1]`.
fn clamp_heightmap(heightmap: &mut [f32]) {
    for v in heightmap.iter_mut() {
        *v = v.clamp(0.0, 1.0);
    }
}

/// Generate a heightmap using fBm noise with optional ridge blending.
pub fn generate_heightmap(config: &TerrainGenConfig, width: u32, height: u32) -> Vec<f32> {
    let perm = build_perm_table(config.seed);
    let mut heightmap = vec![0.0f32; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            let h = sample_blended_height(&perm, x as f32, y as f32, config);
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
        rng = lcg_step(rng);
        let start_x = (rng >> 33) as f32 % (width - 2) as f32 + 1.0;
        rng = lcg_step(rng);
        let start_y = (rng >> 33) as f32 % (height - 2) as f32 + 1.0;

        let mut droplet = Droplet::new(start_x, start_y);

        for _ in 0..64 {
            let ix = droplet.pos_x as usize;
            let iy = droplet.pos_y as usize;

            if !is_within_erosion_bounds(ix, iy, w, h) {
                break;
            }

            // Compute gradient using neighbors
            let idx = iy * w + ix;
            let h_here = heightmap[idx];
            let (gx, gy) = heightmap_gradient(heightmap, idx, w);

            // Update direction with inertia
            droplet.dir_x = droplet.dir_x * config.inertia - gx * (1.0 - config.inertia);
            droplet.dir_y = droplet.dir_y * config.inertia - gy * (1.0 - config.inertia);

            let len = (droplet.dir_x * droplet.dir_x + droplet.dir_y * droplet.dir_y).sqrt();
            if len < 1e-6 {
                break;
            }
            droplet.dir_x /= len;
            droplet.dir_y /= len;

            // Move the droplet
            let new_x = droplet.pos_x + droplet.dir_x;
            let new_y = droplet.pos_y + droplet.dir_y;

            let nix = new_x as usize;
            let niy = new_y as usize;
            if !is_within_erosion_bounds(nix, niy, w, h) {
                break;
            }

            let h_new = heightmap[niy * w + nix];
            let h_diff = h_new - h_here;

            // Compute sediment capacity
            let cap = (-h_diff * droplet.speed * droplet.water * config.capacity).max(0.01);

            if droplet.sediment > cap || h_diff > 0.0 {
                // Deposit sediment
                let deposit = if h_diff > 0.0 {
                    h_diff.min(droplet.sediment)
                } else {
                    (droplet.sediment - cap) * config.deposition
                };
                heightmap[idx] += deposit;
                droplet.sediment -= deposit;
            } else {
                // Erode terrain
                let erode = ((cap - droplet.sediment) * config.erosion_rate).min(-h_diff);
                heightmap[idx] -= erode;
                droplet.sediment += erode;
            }

            droplet.pos_x = new_x;
            droplet.pos_y = new_y;
            droplet.speed = (droplet.speed * droplet.speed + h_diff).sqrt().max(0.01);
            droplet.water *= 1.0 - config.evaporation;

            if droplet.water < 0.01 {
                break;
            }
        }
    }

    // Clamp final heights
    clamp_heightmap(heightmap);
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
