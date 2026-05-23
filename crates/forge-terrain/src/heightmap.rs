use forge_ecs::Component;
use serde::{Deserialize, Serialize};

use crate::noise::lerp;

/// Configuration for terrain dimensions and LOD.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerrainConfig {
    /// World units per side.
    pub size: f32,
    /// Maximum height in world units.
    pub height_scale: f32,
    /// Vertices per patch side.
    pub patch_size: u32,
    /// Number of LOD levels.
    pub lod_levels: u32,
}

impl Default for TerrainConfig {
    fn default() -> Self {
        Self {
            size: 4096.0,
            height_scale: 500.0,
            patch_size: 128,
            lod_levels: 5,
        }
    }
}

/// ECS component holding a heightmap-based terrain.
#[derive(Debug, Clone)]
pub struct TerrainComponent {
    pub config: TerrainConfig,
    /// Row-major height values in [0..1].
    pub heightmap: Vec<f32>,
    pub width: u32,
    pub height: u32,
}

impl Component for TerrainComponent {}

impl TerrainComponent {
    pub fn new(config: TerrainConfig, width: u32, height: u32) -> Self {
        Self {
            config,
            heightmap: vec![0.0; (width * height) as usize],
            width,
            height,
        }
    }

    /// Get the raw height at integer coordinates.
    pub fn get_height(&self, x: u32, y: u32) -> f32 {
        if x >= self.width || y >= self.height {
            return 0.0;
        }
        self.heightmap[(y * self.width + x) as usize]
    }

    /// Set the raw height at integer coordinates.
    pub fn set_height(&mut self, x: u32, y: u32, value: f32) {
        if x < self.width && y < self.height {
            self.heightmap[(y * self.width + x) as usize] = value;
        }
    }

    /// Bilinear interpolation of height at a world-space position.
    pub fn get_height_interpolated(&self, world_x: f32, world_z: f32) -> f32 {
        let size = self.config.size;
        // Map world coords to heightmap coords. World origin is at center.
        let u = (world_x / size + 0.5) * (self.width - 1) as f32;
        let v = (world_z / size + 0.5) * (self.height - 1) as f32;

        let x0 = (u.floor() as u32).min(self.width - 2);
        let y0 = (v.floor() as u32).min(self.height - 2);
        let x1 = x0 + 1;
        let y1 = y0 + 1;

        let fx = u - x0 as f32;
        let fy = v - y0 as f32;

        let h00 = self.get_height(x0, y0);
        let h10 = self.get_height(x1, y0);
        let h01 = self.get_height(x0, y1);
        let h11 = self.get_height(x1, y1);

        let h = lerp(lerp(h00, h10, fx), lerp(h01, h11, fx), fy);

        h * self.config.height_scale
    }

    /// Sample height at `coord`, clamping to the valid range `[0, max)`.
    #[inline]
    fn clamped_height_x(&self, x: u32, y: u32, offset: i32) -> f32 {
        let nx = (x as i32 + offset).clamp(0, self.width as i32 - 1) as u32;
        self.get_height(nx, y)
    }

    /// Sample height at `coord`, clamping to the valid range `[0, max)`.
    #[inline]
    fn clamped_height_y(&self, x: u32, y: u32, offset: i32) -> f32 {
        let ny = (y as i32 + offset).clamp(0, self.height as i32 - 1) as u32;
        self.get_height(x, ny)
    }

    /// Sample the world-space height at `(world_x, world_z)`, returning `None`
    /// if the query lies outside the terrain footprint.
    pub fn height_at(&self, world_x: f32, world_z: f32) -> Option<f32> {
        let half = self.config.size * 0.5;
        if world_x < -half || world_x > half || world_z < -half || world_z > half {
            return None;
        }
        Some(self.get_height_interpolated(world_x, world_z))
    }

    /// Approximate world-space slope (radians) at `(world_x, world_z)` using
    /// central differences. Returns `None` if outside the footprint.
    pub fn slope_at(&self, world_x: f32, world_z: f32) -> Option<f32> {
        const H: f32 = 0.5;
        let hp_x = self.height_at(world_x + H, world_z)?;
        let hm_x = self.height_at(world_x - H, world_z)?;
        let hp_z = self.height_at(world_x, world_z + H)?;
        let hm_z = self.height_at(world_x, world_z - H)?;
        let dx = (hp_x - hm_x) / (2.0 * H);
        let dz = (hp_z - hm_z) / (2.0 * H);
        Some((dx * dx + dz * dz).sqrt().atan())
    }

    /// Iteratively raycast against the heightmap. Marches in fixed steps along
    /// the ray, then bisects on the first sign flip to refine. Returns the
    /// world-space hit point or `None` if the ray misses within `max_dist`.
    ///
    /// Rays may start outside the terrain footprint (common for pick-rays
    /// cast from a camera) — out-of-bounds samples are treated as "no ground
    /// here, keep marching" rather than aborting the whole raycast.
    pub fn raycast(
        &self,
        origin: glam::Vec3,
        direction: glam::Vec3,
        max_dist: f32,
    ) -> Option<glam::Vec3> {
        const STEP: f32 = 0.5;
        let dir = direction.normalize_or_zero();
        if dir.length_squared() < 1e-10 {
            return None;
        }
        let mut t = 0.0f32;
        let mut prev_delta: Option<f32> = None;
        let mut prev_t = 0.0f32;
        while t < max_dist {
            let p = origin + dir * t;
            let ground = match self.height_at(p.x, p.z) {
                Some(g) => g,
                None => {
                    // Outside terrain footprint — reset sign-flip tracking so
                    // we don't compare samples across a gap, and keep marching.
                    prev_delta = None;
                    prev_t = t;
                    t += STEP;
                    continue;
                }
            };
            let delta = p.y - ground;
            if let Some(pd) = prev_delta
                && pd.signum() != delta.signum()
            {
                // Bisect between prev_t (above) and t (below).
                let mut lo = prev_t;
                let mut hi = t;
                for _ in 0..16 {
                    let m = 0.5 * (lo + hi);
                    let q = origin + dir * m;
                    let g = self.height_at(q.x, q.z).unwrap_or(0.0);
                    if (q.y - g) >= 0.0 {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                let final_t = 0.5 * (lo + hi);
                return Some(origin + dir * final_t);
            }
            prev_delta = Some(delta);
            prev_t = t;
            t += STEP;
        }
        None
    }

    /// Compute the surface normal at integer coordinates using central differences.
    pub fn compute_normal(&self, x: u32, y: u32) -> glam::Vec3 {
        let scale = self.config.height_scale;
        let cell_size = self.config.size / self.width as f32;

        let dx = (self.clamped_height_x(x, y, 1) - self.clamped_height_x(x, y, -1)) * scale
            / (2.0 * cell_size);
        let dz = (self.clamped_height_y(x, y, 1) - self.clamped_height_y(x, y, -1)) * scale
            / (2.0 * cell_size);

        glam::Vec3::new(-dx, 1.0, -dz).normalize()
    }

    /// Generate a mesh patch for the given patch coordinates and LOD level.
    /// Higher LOD values produce coarser meshes (fewer vertices).
    pub fn generate_patch_mesh(&self, patch_x: u32, patch_y: u32, lod: u32) -> TerrainPatchMesh {
        let patch_size = self.config.patch_size;
        let step = 1u32 << lod; // 1, 2, 4, 8, ...
        let verts_per_side = patch_size / step + 1;
        let cell_size = self.config.size / self.width as f32;

        let base_x = patch_x * (patch_size - 1);
        let base_y = patch_y * (patch_size - 1);

        let mut vertices = Vec::with_capacity((verts_per_side * verts_per_side) as usize);
        let mut indices = Vec::new();

        for vy in 0..verts_per_side {
            for vx in 0..verts_per_side {
                let hx = (base_x + vx * step).min(self.width - 1);
                let hy = (base_y + vy * step).min(self.height - 1);

                let h = self.get_height(hx, hy);
                let normal = self.compute_normal(hx, hy);

                let world_x = hx as f32 * cell_size - self.config.size * 0.5;
                let world_y = h * self.config.height_scale;
                let world_z = hy as f32 * cell_size - self.config.size * 0.5;

                let u = hx as f32 / (self.width - 1) as f32;
                let v = hy as f32 / (self.height - 1) as f32;

                vertices.push(TerrainVertex {
                    position: [world_x, world_y, world_z],
                    normal: [normal.x, normal.y, normal.z],
                    uv: [u, v],
                });
            }
        }

        // Generate triangle indices
        for vy in 0..(verts_per_side - 1) {
            for vx in 0..(verts_per_side - 1) {
                let tl = vy * verts_per_side + vx;
                let tr = tl + 1;
                let bl = (vy + 1) * verts_per_side + vx;
                let br = bl + 1;

                indices.push(tl);
                indices.push(bl);
                indices.push(tr);

                indices.push(tr);
                indices.push(bl);
                indices.push(br);
            }
        }

        TerrainPatchMesh { vertices, indices }
    }
}

/// Mesh data for a single terrain patch.
pub struct TerrainPatchMesh {
    pub vertices: Vec<TerrainVertex>,
    pub indices: Vec<u32>,
}

/// Vertex format for terrain rendering.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct TerrainVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_set_height() {
        let mut terrain = TerrainComponent::new(TerrainConfig::default(), 64, 64);
        terrain.set_height(10, 20, 0.5);
        assert!((terrain.get_height(10, 20) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_out_of_bounds_returns_zero() {
        let terrain = TerrainComponent::new(TerrainConfig::default(), 64, 64);
        assert_eq!(terrain.get_height(100, 100), 0.0);
    }

    #[test]
    fn test_normal_flat_terrain() {
        let terrain = TerrainComponent::new(TerrainConfig::default(), 64, 64);
        let n = terrain.compute_normal(32, 32);
        // Flat terrain: normal should point straight up
        assert!((n.y - 1.0).abs() < 1e-4);
        assert!(n.x.abs() < 1e-4);
        assert!(n.z.abs() < 1e-4);
    }

    #[test]
    fn test_interpolated_height_center() {
        let mut terrain = TerrainComponent::new(
            TerrainConfig {
                size: 64.0,
                height_scale: 100.0,
                ..Default::default()
            },
            64,
            64,
        );
        // Set all heights to 0.5
        for i in 0..terrain.heightmap.len() {
            terrain.heightmap[i] = 0.5;
        }
        let h = terrain.get_height_interpolated(0.0, 0.0);
        assert!((h - 50.0).abs() < 1.0); // 0.5 * 100.0
    }

    #[test]
    fn test_generate_patch_mesh() {
        let config = TerrainConfig {
            size: 128.0,
            height_scale: 100.0,
            patch_size: 16,
            lod_levels: 3,
        };
        let terrain = TerrainComponent::new(config, 128, 128);
        let mesh = terrain.generate_patch_mesh(0, 0, 0);

        // At LOD 0 with patch_size=16, we get 17 verts per side = 289 total
        assert_eq!(mesh.vertices.len(), 17 * 17);
        // And 16*16*2 triangles = 512 triangles = 1536 indices
        assert_eq!(mesh.indices.len(), 16 * 16 * 6);
    }

    #[test]
    fn test_generate_patch_mesh_lod1() {
        let config = TerrainConfig {
            size: 128.0,
            height_scale: 100.0,
            patch_size: 16,
            lod_levels: 3,
        };
        let terrain = TerrainComponent::new(config, 128, 128);
        let mesh = terrain.generate_patch_mesh(0, 0, 1);

        // LOD 1: step=2, verts_per_side = 16/2 + 1 = 9
        assert_eq!(mesh.vertices.len(), 9 * 9);
        assert_eq!(mesh.indices.len(), 8 * 8 * 6);
    }
}
