//! 2D grid A* with 8-connected neighborhoods.

use std::cmp::Ordering;
use std::collections::BinaryHeap;

use glam::Vec3;

use crate::grid::WalkGrid;

/// Heap node: ordered by `f` ascending (BinaryHeap is max-heap, so we reverse).
#[derive(Debug)]
struct Node {
    f: f32,
    g: f32,
    cell: (u32, u32),
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.f == other.f
    }
}

impl Eq for Node {}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse for min-heap behavior.
        other.f.partial_cmp(&self.f).unwrap_or(Ordering::Equal)
    }
}

/// Octile distance — admissible, consistent for 8-connected grids where
/// diagonals cost √2 and cardinals cost 1.
fn heuristic(a: (u32, u32), b: (u32, u32)) -> f32 {
    let dx = (a.0 as i32 - b.0 as i32).unsigned_abs() as f32;
    let dy = (a.1 as i32 - b.1 as i32).unsigned_abs() as f32;
    let (dmin, dmax) = if dx < dy { (dx, dy) } else { (dy, dx) };
    std::f32::consts::SQRT_2 * dmin + (dmax - dmin)
}

fn neighbors(cell: (u32, u32), grid: &WalkGrid) -> impl Iterator<Item = ((u32, u32), f32)> + '_ {
    const OFFSETS: [(i32, i32); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (1, -1),
        (-1, 1),
        (-1, -1),
    ];
    OFFSETS.iter().filter_map(move |&(dx, dy)| {
        let nx = cell.0 as i32 + dx;
        let ny = cell.1 as i32 + dy;
        if nx < 0 || ny < 0 {
            return None;
        }
        let n = (nx as u32, ny as u32);
        if !grid.is_walkable(n) {
            return None;
        }
        // Block corner-cutting through blocked cells.
        if dx != 0 && dy != 0 {
            let cardinal_a = (cell.0 as i32 + dx, cell.1 as i32);
            let cardinal_b = (cell.0 as i32, cell.1 as i32 + dy);
            if cardinal_a.0 < 0 || cardinal_a.1 < 0 || cardinal_b.0 < 0 || cardinal_b.1 < 0 {
                return None;
            }
            if !grid.is_walkable((cardinal_a.0 as u32, cardinal_a.1 as u32))
                || !grid.is_walkable((cardinal_b.0 as u32, cardinal_b.1 as u32))
            {
                return None;
            }
        }
        let cost = if dx != 0 && dy != 0 {
            std::f32::consts::SQRT_2
        } else {
            1.0
        };
        Some((n, cost))
    })
}

/// Find a path from `start` to `goal` through walkable cells of `grid`.
///
/// `budget` bounds the number of nodes expanded before giving up — callers
/// should pass a value proportional to grid size (e.g. `width * height`) to
/// guarantee completeness on small grids while bounding worst-case runtime.
///
/// Returns a sequence of world-space waypoints (cell centers) including
/// `goal`, or `None` if no path exists.
pub fn find_path(grid: &WalkGrid, start: Vec3, goal: Vec3, budget: usize) -> Option<Vec<Vec3>> {
    let start_cell = grid.world_to_cell(start)?;
    let goal_cell = grid.world_to_cell(goal)?;
    if !grid.is_walkable(start_cell) || !grid.is_walkable(goal_cell) {
        return None;
    }

    let size = (grid.width * grid.height) as usize;
    let mut came_from: Vec<Option<(u32, u32)>> = vec![None; size];
    let mut g_score: Vec<f32> = vec![f32::INFINITY; size];

    let to_index = |(cx, cy): (u32, u32)| (cy * grid.width + cx) as usize;

    g_score[to_index(start_cell)] = 0.0;
    let mut open = BinaryHeap::<Node>::new();
    open.push(Node {
        f: heuristic(start_cell, goal_cell),
        g: 0.0,
        cell: start_cell,
    });

    let mut expanded = 0usize;
    while let Some(Node { cell, g, .. }) = open.pop() {
        if cell == goal_cell {
            return Some(reconstruct(&came_from, cell, grid));
        }
        expanded += 1;
        if expanded > budget {
            return None;
        }
        // Skip stale entries whose g has been improved.
        if g > g_score[to_index(cell)] {
            continue;
        }
        for (nbr, cost) in neighbors(cell, grid) {
            let tentative = g + cost;
            let nbr_idx = to_index(nbr);
            if tentative < g_score[nbr_idx] {
                came_from[nbr_idx] = Some(cell);
                g_score[nbr_idx] = tentative;
                open.push(Node {
                    f: tentative + heuristic(nbr, goal_cell),
                    g: tentative,
                    cell: nbr,
                });
            }
        }
    }
    None
}

fn reconstruct(
    came_from: &[Option<(u32, u32)>],
    goal: (u32, u32),
    grid: &WalkGrid,
) -> Vec<Vec3> {
    let to_index = |(cx, cy): (u32, u32)| (cy * grid.width + cx) as usize;
    let mut cells = vec![goal];
    let mut cur = goal;
    while let Some(prev) = came_from[to_index(cur)] {
        cells.push(prev);
        cur = prev;
    }
    cells.reverse();
    cells.into_iter().map(|c| grid.cell_center(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn straight_line_on_open_grid() {
        let grid = WalkGrid::flat(10, 10, 1.0);
        let path = find_path(
            &grid,
            Vec3::new(0.5, 0.0, 0.5),
            Vec3::new(9.5, 0.0, 0.5),
            1000,
        )
        .expect("should find path");
        // Path contains at least start and end cell centers.
        assert!(path.len() >= 2);
        assert!((path[path.len() - 1].x - 9.5).abs() < 1e-4);
    }

    #[test]
    fn blocked_grid_returns_none() {
        let mut grid = WalkGrid::flat(5, 5, 1.0);
        // Wall across the middle row.
        for x in 0..grid.width {
            grid.set_walkable((x, 2), false);
        }
        let path = find_path(
            &grid,
            Vec3::new(0.5, 0.0, 0.5),
            Vec3::new(0.5, 0.0, 4.5),
            1000,
        );
        assert!(path.is_none());
    }

    #[test]
    fn goes_around_obstacle() {
        let mut grid = WalkGrid::flat(5, 5, 1.0);
        // Wall across middle row except x=0.
        for x in 1..grid.width {
            grid.set_walkable((x, 2), false);
        }
        let path = find_path(
            &grid,
            Vec3::new(4.5, 0.0, 0.5),
            Vec3::new(4.5, 0.0, 4.5),
            1000,
        );
        assert!(path.is_some());
    }

    #[test]
    fn respects_budget() {
        let grid = WalkGrid::flat(50, 50, 1.0);
        let path = find_path(
            &grid,
            Vec3::new(0.5, 0.0, 0.5),
            Vec3::new(49.5, 0.0, 49.5),
            5, // absurdly small
        );
        assert!(path.is_none());
    }
}
