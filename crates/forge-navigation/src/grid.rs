//! 2D walkability grid derived from a ground sampler.

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// Source of ground-truth height / slope data for grid construction.
///
/// Implemented by `forge_terrain::TerrainComponent` (see that crate's
/// `ground_sampler` module) and trivially by flat-plane test fixtures.
pub trait GroundSampler {
    /// World-space height at `(x, z)`. Returning `None` marks the cell as
    /// out-of-bounds / non-walkable.
    fn height(&self, x: f32, z: f32) -> Option<f32>;

    /// World-space surface slope in radians at `(x, z)`. Default implementation
    /// uses central differences on `height` with spacing `h` and returns 0 for
    /// out-of-bounds samples.
    fn slope(&self, x: f32, z: f32) -> Option<f32> {
        const H: f32 = 0.5;
        let dx = (self.height(x + H, z)? - self.height(x - H, z)?) / (2.0 * H);
        let dz = (self.height(x, z + H)? - self.height(x, z - H)?) / (2.0 * H);
        // Slope = angle between surface normal and +Y.
        let grad_len = (dx * dx + dz * dz).sqrt();
        Some(grad_len.atan())
    }
}

/// World-axis-aligned bounds for grid construction.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Bounds2D {
    pub min: Vec2,
    pub max: Vec2,
}

/// 2D walkability grid. Origin is the world-space position of cell `(0, 0)`,
/// cells extend in the +X and +Z directions. Width runs along X, height along Z.
#[derive(Debug, Clone)]
pub struct WalkGrid {
    pub cell: f32,
    pub width: u32,
    pub height: u32,
    pub origin: Vec2,
    /// Row-major bitmap: index = `y * width + x`. `true` means walkable.
    walkable: Vec<bool>,
}

impl WalkGrid {
    /// Build a grid from a ground sampler, marking cells non-walkable if the
    /// surface slope exceeds `max_slope_rad` or the sampler returns `None`.
    pub fn from_sampler(
        sampler: &dyn GroundSampler,
        bounds: Bounds2D,
        cell: f32,
        max_slope_rad: f32,
    ) -> Self {
        let cell = sanitize_cell_size(cell);
        let min = bounds.min.min(bounds.max);
        let max = bounds.min.max(bounds.max);
        let span = max - min;
        let width = ((span.x / cell).ceil() as u32).max(1);
        let height = ((span.y / cell).ceil() as u32).max(1);
        let mut walkable = vec![false; (width * height) as usize];

        for y in 0..height {
            for x in 0..width {
                let wx = min.x + (x as f32 + 0.5) * cell;
                let wz = min.y + (y as f32 + 0.5) * cell;
                let ok = match sampler.slope(wx, wz) {
                    Some(s) => s <= max_slope_rad,
                    None => false,
                };
                walkable[(y * width + x) as usize] = ok;
            }
        }

        Self {
            cell,
            width,
            height,
            origin: min,
            walkable,
        }
    }

    /// Build a fully-walkable grid (for tests / flat maps).
    pub fn flat(width: u32, height: u32, cell: f32) -> Self {
        let cell = sanitize_cell_size(cell);
        Self {
            cell,
            width,
            height,
            origin: Vec2::ZERO,
            walkable: vec![true; (width * height) as usize],
        }
    }

    pub fn set_walkable(&mut self, cell: (u32, u32), value: bool) {
        if cell.0 < self.width && cell.1 < self.height {
            self.walkable[(cell.1 * self.width + cell.0) as usize] = value;
        }
    }

    pub fn is_walkable(&self, cell: (u32, u32)) -> bool {
        if cell.0 >= self.width || cell.1 >= self.height {
            return false;
        }
        self.walkable[(cell.1 * self.width + cell.0) as usize]
    }

    /// Map a world-space point to the cell containing it. Returns `None` if
    /// outside the grid bounds.
    pub fn world_to_cell(&self, p: Vec3) -> Option<(u32, u32)> {
        let local_x = (p.x - self.origin.x) / self.cell;
        let local_y = (p.z - self.origin.y) / self.cell;
        if local_x < 0.0 || local_y < 0.0 {
            return None;
        }
        let (cx, cy) = (local_x.floor() as u32, local_y.floor() as u32);
        if cx < self.width && cy < self.height {
            Some((cx, cy))
        } else {
            None
        }
    }

    /// World-space center of cell `(cx, cy)`.
    pub fn cell_center(&self, cell: (u32, u32)) -> Vec3 {
        let wx = self.origin.x + (cell.0 as f32 + 0.5) * self.cell;
        let wz = self.origin.y + (cell.1 as f32 + 0.5) * self.cell;
        Vec3::new(wx, 0.0, wz)
    }
}

fn sanitize_cell_size(cell: f32) -> f32 {
    if cell.is_finite() && cell > 0.0 {
        cell
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FlatSampler;
    impl GroundSampler for FlatSampler {
        fn height(&self, _x: f32, _z: f32) -> Option<f32> {
            Some(0.0)
        }
    }

    /// Single step: flat for x < 0, elevated wall for x >= 0.
    struct StepSampler;
    impl GroundSampler for StepSampler {
        fn height(&self, x: f32, _z: f32) -> Option<f32> {
            if x < 0.0 { Some(0.0) } else { Some(5.0) }
        }
    }

    #[test]
    fn flat_terrain_is_all_walkable() {
        let bounds = Bounds2D {
            min: Vec2::new(-10.0, -10.0),
            max: Vec2::new(10.0, 10.0),
        };
        let grid = WalkGrid::from_sampler(&FlatSampler, bounds, 1.0, 0.5);
        for y in 0..grid.height {
            for x in 0..grid.width {
                assert!(grid.is_walkable((x, y)));
            }
        }
    }

    #[test]
    fn step_creates_unwalkable_seam() {
        let bounds = Bounds2D {
            min: Vec2::new(-5.0, -5.0),
            max: Vec2::new(5.0, 5.0),
        };
        // Slope of 5 units over a 1-unit step is huge; should clip at max_slope.
        let grid = WalkGrid::from_sampler(&StepSampler, bounds, 1.0, 0.5);
        // At least one cell should fail the slope test.
        let any_blocked = (0..grid.width * grid.height).any(|i| !grid.walkable[i as usize]);
        assert!(any_blocked);
    }

    #[test]
    fn world_to_cell_roundtrip() {
        let grid = WalkGrid::flat(10, 10, 2.0);
        let cell = grid.world_to_cell(Vec3::new(5.0, 0.0, 5.0)).unwrap();
        assert_eq!(cell, (2, 2));
        let center = grid.cell_center(cell);
        assert!((center.x - 5.0).abs() < 1e-5);
        assert!((center.z - 5.0).abs() < 1e-5);
    }

    #[test]
    fn out_of_bounds_cell_is_not_walkable() {
        let grid = WalkGrid::flat(4, 4, 1.0);
        assert!(!grid.is_walkable((99, 99)));
        assert!(grid.world_to_cell(Vec3::new(-1.0, 0.0, 0.0)).is_none());
    }

    #[test]
    fn invalid_cell_size_falls_back_to_one_meter() {
        let grid = WalkGrid::from_sampler(
            &FlatSampler,
            Bounds2D {
                min: Vec2::ZERO,
                max: Vec2::new(2.0, 2.0),
            },
            0.0,
            0.5,
        );

        assert_eq!(grid.cell, 1.0);
        assert_eq!((grid.width, grid.height), (2, 2));
    }

    #[test]
    fn reversed_bounds_are_normalized() {
        let grid = WalkGrid::from_sampler(
            &FlatSampler,
            Bounds2D {
                min: Vec2::new(4.0, 4.0),
                max: Vec2::ZERO,
            },
            2.0,
            0.5,
        );

        assert_eq!(grid.origin, Vec2::ZERO);
        assert_eq!((grid.width, grid.height), (2, 2));
        assert_eq!(grid.world_to_cell(Vec3::new(1.0, 0.0, 1.0)), Some((0, 0)));
    }
}
