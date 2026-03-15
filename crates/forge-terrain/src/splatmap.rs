use serde::{Deserialize, Serialize};

use crate::heightmap::TerrainComponent;

/// Defines the set of texture layers applied to a terrain.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainMaterial {
    pub layers: Vec<TerrainLayer>,
}

/// A single texture layer with optional auto-assignment rules.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainLayer {
    pub name: String,
    /// Path to the albedo texture.
    pub albedo: String,
    pub roughness: f32,
    /// Auto-assign above this slope angle (degrees).
    pub slope_min: Option<f32>,
    /// Auto-assign below this slope angle (degrees).
    pub slope_max: Option<f32>,
    /// Auto-assign above this normalized height.
    pub height_min: Option<f32>,
    /// Auto-assign below this normalized height.
    pub height_max: Option<f32>,
}

/// Per-texel blend weights for up to 4 terrain layers.
pub struct SplatMap {
    /// RGBA weights for 4 texture layers, per texel.
    pub weights: Vec<[f32; 4]>,
    pub width: u32,
    pub height: u32,
}

impl SplatMap {
    pub fn new(width: u32, height: u32) -> Self {
        // Default: all weight on layer 0
        let mut weights = vec![[0.0f32; 4]; (width * height) as usize];
        for w in &mut weights {
            w[0] = 1.0;
        }
        Self {
            weights,
            width,
            height,
        }
    }

    /// Automatically generate splatmap weights based on terrain slope and height.
    pub fn auto_generate(&mut self, terrain: &TerrainComponent, material: &TerrainMaterial) {
        let layer_count = material.layers.len().min(4);
        if layer_count == 0 {
            return;
        }

        for y in 0..self.height {
            for x in 0..self.width {
                // Map splatmap coords to terrain coords
                let tx = (x as f32 / self.width as f32 * (terrain.width - 1) as f32) as u32;
                let ty = (y as f32 / self.height as f32 * (terrain.height - 1) as f32) as u32;

                let h = terrain.get_height(tx, ty);
                let normal = terrain.compute_normal(tx, ty);
                let slope_deg = normal.y.clamp(0.0, 1.0).acos().to_degrees();

                let mut w = [0.0f32; 4];

                for (i, layer) in material.layers.iter().enumerate().take(layer_count) {
                    let mut score = 0.0f32;
                    let mut criteria = 0;

                    if let (Some(smin), Some(smax)) = (layer.slope_min, layer.slope_max) {
                        criteria += 1;
                        if slope_deg >= smin && slope_deg <= smax {
                            // Smooth blend based on how centered the slope is
                            let range = smax - smin;
                            let center = (smin + smax) * 0.5;
                            let dist = (slope_deg - center).abs() / (range * 0.5);
                            score += 1.0 - dist.clamp(0.0, 1.0);
                        }
                    }

                    if let (Some(hmin), Some(hmax)) = (layer.height_min, layer.height_max) {
                        criteria += 1;
                        if h >= hmin && h <= hmax {
                            let range = hmax - hmin;
                            let center = (hmin + hmax) * 0.5;
                            let dist = (h - center).abs() / (range * 0.5);
                            score += 1.0 - dist.clamp(0.0, 1.0);
                        }
                    }

                    if criteria > 0 {
                        w[i] = score / criteria as f32;
                    }
                }

                // If no layer matched, default to layer 0
                let total: f32 = w.iter().sum();
                if total < 1e-6 {
                    w[0] = 1.0;
                } else {
                    // Normalize
                    for v in &mut w {
                        *v /= total;
                    }
                }

                self.weights[(y * self.width + x) as usize] = w;
            }
        }
    }

    /// Paint a layer at the given splatmap coordinates with a circular brush.
    pub fn paint(&mut self, cx: u32, cy: u32, layer: usize, strength: f32, radius: f32) {
        if layer >= 4 {
            return;
        }

        let r = radius.ceil() as i32;
        let cx = cx as i32;
        let cy = cy as i32;

        for dy in -r..=r {
            for dx in -r..=r {
                let px = cx + dx;
                let py = cy + dy;
                if px < 0 || py < 0 || px >= self.width as i32 || py >= self.height as i32 {
                    continue;
                }

                let dist = ((dx * dx + dy * dy) as f32).sqrt();
                if dist > radius {
                    continue;
                }

                // Falloff from center
                let falloff = 1.0 - (dist / radius);
                let amount = strength * falloff;

                let idx = (py as u32 * self.width + px as u32) as usize;
                let w = &mut self.weights[idx];
                w[layer] = (w[layer] + amount).min(1.0);
            }
        }

        // Normalize affected region
        for dy in -r..=r {
            for dx in -r..=r {
                let px = cx + dx;
                let py = cy + dy;
                if px < 0 || py < 0 || px >= self.width as i32 || py >= self.height as i32 {
                    continue;
                }
                let idx = (py as u32 * self.width + px as u32) as usize;
                let w = &mut self.weights[idx];
                let total: f32 = w.iter().sum();
                if total > 0.0 {
                    for v in w.iter_mut() {
                        *v /= total;
                    }
                }
            }
        }
    }

    /// Ensure all weights sum to 1.0 per texel.
    pub fn normalize(&mut self) {
        for w in &mut self.weights {
            let total: f32 = w.iter().sum();
            if total > 0.0 {
                for v in w.iter_mut() {
                    *v /= total;
                }
            } else {
                w[0] = 1.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heightmap::{TerrainComponent, TerrainConfig};

    #[test]
    fn test_new_splatmap_defaults_to_layer0() {
        let sm = SplatMap::new(16, 16);
        for w in &sm.weights {
            assert!((w[0] - 1.0).abs() < 1e-6);
            assert!((w[1]).abs() < 1e-6);
            assert!((w[2]).abs() < 1e-6);
            assert!((w[3]).abs() < 1e-6);
        }
    }

    #[test]
    fn test_normalize() {
        let mut sm = SplatMap::new(4, 4);
        sm.weights[0] = [2.0, 2.0, 0.0, 0.0];
        sm.normalize();
        assert!((sm.weights[0][0] - 0.5).abs() < 1e-6);
        assert!((sm.weights[0][1] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_paint_adds_weight() {
        let mut sm = SplatMap::new(16, 16);
        sm.paint(8, 8, 1, 0.5, 3.0);

        // Center texel should have layer 1 weight > 0
        let w = sm.weights[(8 * 16 + 8) as usize];
        assert!(w[1] > 0.0);
        // Weights should sum to 1.0 after paint (which normalizes)
        let total: f32 = w.iter().sum();
        assert!((total - 1.0).abs() < 1e-4);
    }

    #[test]
    fn test_auto_generate_produces_valid_weights() {
        let config = TerrainConfig {
            size: 64.0,
            height_scale: 100.0,
            patch_size: 16,
            lod_levels: 3,
        };
        let mut terrain = TerrainComponent::new(config, 64, 64);
        // Create a simple slope: heights increase linearly
        for y in 0..64u32 {
            for x in 0..64u32 {
                terrain.set_height(x, y, y as f32 / 63.0);
            }
        }

        let material = TerrainMaterial {
            layers: vec![
                TerrainLayer {
                    name: "grass".into(),
                    albedo: "textures/grass.png".into(),
                    roughness: 0.8,
                    slope_min: Some(0.0),
                    slope_max: Some(30.0),
                    height_min: Some(0.0),
                    height_max: Some(0.5),
                },
                TerrainLayer {
                    name: "rock".into(),
                    albedo: "textures/rock.png".into(),
                    roughness: 0.9,
                    slope_min: Some(20.0),
                    slope_max: Some(90.0),
                    height_min: Some(0.3),
                    height_max: Some(1.0),
                },
            ],
        };

        let mut sm = SplatMap::new(64, 64);
        sm.auto_generate(&terrain, &material);

        // All weights should sum to 1.0
        for w in &sm.weights {
            let total: f32 = w.iter().sum();
            assert!(
                (total - 1.0).abs() < 1e-4,
                "Weights don't sum to 1.0: {:?}",
                w
            );
        }
    }
}
