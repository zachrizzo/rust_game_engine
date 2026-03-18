//! CPU-side signed distance field generation for meshes.
//!
//! For each mesh, voxelizes a 3D grid and computes the signed distance to the
//! nearest triangle surface. Used by the Lumen-style GI pipeline for software
//! ray tracing against mesh proxies.

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::mesh::{Mesh, Vertex};
use crate::trace_scene::MeshSdfHandle;

/// Default resolution for per-mesh SDF grids.
pub const DEFAULT_SDF_RESOLUTION: u32 = 32;

/// A 3D signed distance field for a single mesh.
///
/// Stored as a flat `Vec<f32>` in x-major order: `index = x * res*res + y * res + z`.
/// Negative values are inside the mesh, positive values are outside.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSdf {
    /// Grid resolution along each axis.
    pub resolution: u32,
    /// World-space axis-aligned bounding box minimum.
    pub bounds_min: [f32; 3],
    /// World-space axis-aligned bounding box maximum.
    pub bounds_max: [f32; 3],
    /// Flat distance values: `resolution^3` entries.
    pub distances: Vec<f32>,
}

impl MeshSdf {
    /// Size of the grid cell in world units.
    pub fn cell_size(&self) -> Vec3 {
        let min = Vec3::from(self.bounds_min);
        let max = Vec3::from(self.bounds_max);
        (max - min) / self.resolution as f32
    }

    /// Convert a grid coordinate to the world-space center of that cell.
    pub fn cell_center(&self, x: u32, y: u32, z: u32) -> Vec3 {
        let min = Vec3::from(self.bounds_min);
        let cell = self.cell_size();
        min + cell * Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5)
    }

    /// Flat index into `distances` for grid coordinate `(x, y, z)`.
    #[inline]
    pub fn index(&self, x: u32, y: u32, z: u32) -> usize {
        let r = self.resolution as usize;
        x as usize * r * r + y as usize * r + z as usize
    }

    /// Sample the distance at a grid coordinate.
    pub fn get(&self, x: u32, y: u32, z: u32) -> f32 {
        self.distances[self.index(x, y, z)]
    }

    /// Total number of cells.
    pub fn cell_count(&self) -> usize {
        (self.resolution as usize).pow(3)
    }
}

/// Collection of `MeshSdf` instances, mapping entity/mesh IDs to SDF data.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MeshSdfAtlasData {
    pub entries: Vec<MeshSdfEntry>,
}

/// One entry in the mesh SDF atlas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MeshSdfEntry {
    pub handle: MeshSdfHandle,
    pub sdf: MeshSdf,
}

impl MeshSdfAtlasData {
    /// Look up an SDF by handle.
    pub fn get(&self, handle: MeshSdfHandle) -> Option<&MeshSdf> {
        self.entries
            .iter()
            .find(|e| e.handle == handle)
            .map(|e| &e.sdf)
    }

    /// Insert or replace an SDF entry.
    pub fn insert(&mut self, handle: MeshSdfHandle, sdf: MeshSdf) {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.handle == handle) {
            entry.sdf = sdf;
        } else {
            self.entries.push(MeshSdfEntry { handle, sdf });
        }
    }

    /// Number of resident SDFs.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the atlas is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Generate a signed distance field for the given mesh.
///
/// Uses brute-force nearest-triangle distance: for each cell in the 3D grid,
/// finds the closest triangle surface and determines inside/outside via
/// pseudo-normal sign.
///
/// `resolution` controls the grid size along each axis (e.g. 32 = 32x32x32).
/// `padding` adds world-space padding around the mesh AABB.
pub fn generate_mesh_sdf(mesh: &Mesh, resolution: u32, padding: f32) -> MeshSdf {
    let resolution = resolution.max(2);

    // Compute mesh AABB.
    let (aabb_min, aabb_max) = mesh_aabb(&mesh.vertices);
    let pad = Vec3::splat(padding);
    let bounds_min = aabb_min - pad;
    let bounds_max = aabb_max + pad;

    // Precompute triangle data.
    let triangles: Vec<Triangle> = build_triangles(&mesh.vertices, &mesh.indices);

    let total = (resolution as usize).pow(3);
    let mut distances = vec![f32::MAX; total];

    let cell_size = (bounds_max - bounds_min) / resolution as f32;

    for x in 0..resolution {
        for y in 0..resolution {
            for z in 0..resolution {
                let center = bounds_min
                    + cell_size
                        * Vec3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);

                let (dist, sign) = nearest_triangle_signed_distance(center, &triangles);
                let idx = x as usize * (resolution as usize).pow(2)
                    + y as usize * resolution as usize
                    + z as usize;
                distances[idx] = dist * sign;
            }
        }
    }

    MeshSdf {
        resolution,
        bounds_min: bounds_min.into(),
        bounds_max: bounds_max.into(),
        distances,
    }
}

// ---------------------------------------------------------------------------
// Internal geometry helpers
// ---------------------------------------------------------------------------

struct Triangle {
    v0: Vec3,
    v1: Vec3,
    v2: Vec3,
    /// Vertex normals for interpolation at the closest point.
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
}

fn build_triangles(vertices: &[Vertex], indices: &[u32]) -> Vec<Triangle> {
    let mut tris = Vec::with_capacity(indices.len() / 3);
    for chunk in indices.chunks_exact(3) {
        let vi0 = &vertices[chunk[0] as usize];
        let vi1 = &vertices[chunk[1] as usize];
        let vi2 = &vertices[chunk[2] as usize];
        tris.push(Triangle {
            v0: Vec3::from(vi0.position),
            v1: Vec3::from(vi1.position),
            v2: Vec3::from(vi2.position),
            n0: Vec3::from(vi0.normal),
            n1: Vec3::from(vi1.normal),
            n2: Vec3::from(vi2.normal),
        });
    }
    tris
}

fn mesh_aabb(vertices: &[Vertex]) -> (Vec3, Vec3) {
    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for v in vertices {
        let p = Vec3::from(v.position);
        min = min.min(p);
        max = max.max(p);
    }
    (min, max)
}

/// Compute the unsigned distance from `point` to the closest triangle and a
/// sign (+1 outside, -1 inside) derived from interpolated vertex normals.
fn nearest_triangle_signed_distance(point: Vec3, triangles: &[Triangle]) -> (f32, f32) {
    let mut best_dist_sq = f32::MAX;
    let mut best_normal_dot = 0.0_f32;

    for tri in triangles {
        let (dist_sq, bary) = point_triangle_distance_sq(point, tri.v0, tri.v1, tri.v2);
        if dist_sq < best_dist_sq {
            best_dist_sq = dist_sq;
            // Interpolate vertex normal at the closest point for robust sign.
            let interp_normal =
                tri.n0 * bary.x + tri.n1 * bary.y + tri.n2 * bary.z;
            let closest = tri.v0 * bary.x + tri.v1 * bary.y + tri.v2 * bary.z;
            let to_point = point - closest;
            best_normal_dot = to_point.dot(interp_normal);
        }
    }

    let dist = best_dist_sq.sqrt();
    let sign = if best_normal_dot >= 0.0 { 1.0 } else { -1.0 };
    (dist, sign)
}

/// Squared distance from a point to a triangle, returning barycentric coords (u, v, w)
/// where the closest point = a*u + b*v + c*w.
fn point_triangle_distance_sq(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (f32, Vec3) {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;

    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ((p - a).length_squared(), Vec3::new(1.0, 0.0, 0.0));
    }

    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return ((p - b).length_squared(), Vec3::new(0.0, 1.0, 0.0));
    }

    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        let closest = a + ab * v;
        return ((p - closest).length_squared(), Vec3::new(1.0 - v, v, 0.0));
    }

    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return ((p - c).length_squared(), Vec3::new(0.0, 0.0, 1.0));
    }

    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        let closest = a + ac * w;
        return ((p - closest).length_squared(), Vec3::new(1.0 - w, 0.0, w));
    }

    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (
            (p - (b + (c - b) * w)).length_squared(),
            Vec3::new(0.0, 1.0 - w, w),
        );
    }

    // Inside the triangle face.
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    let closest = a + ab * v + ac * w;
    (
        (p - closest).length_squared(),
        Vec3::new(1.0 - v - w, v, w),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_sdf_has_correct_dimensions() {
        let mesh = Mesh::cube();
        let sdf = generate_mesh_sdf(&mesh, 8, 0.1);
        assert_eq!(sdf.resolution, 8);
        assert_eq!(sdf.distances.len(), 8 * 8 * 8);
    }

    #[test]
    fn cube_sdf_center_is_inside() {
        let mesh = Mesh::cube();
        let sdf = generate_mesh_sdf(&mesh, 16, 0.2);
        // Center of the grid should be inside the cube (negative distance).
        let mid = sdf.resolution / 2;
        let center_dist = sdf.get(mid, mid, mid);
        assert!(
            center_dist < 0.0,
            "center distance should be negative (inside), got {center_dist}"
        );
    }

    #[test]
    fn cube_sdf_corner_is_outside() {
        let mesh = Mesh::cube();
        let sdf = generate_mesh_sdf(&mesh, 16, 0.5);
        // Corner cell (0,0,0) should be outside (positive distance).
        let corner_dist = sdf.get(0, 0, 0);
        assert!(
            corner_dist > 0.0,
            "corner distance should be positive (outside), got {corner_dist}"
        );
    }

    #[test]
    fn sphere_sdf_has_negative_interior_cells() {
        let mesh = Mesh::sphere(32, 16);
        let sdf = generate_mesh_sdf(&mesh, 32, 0.2);
        // At least some cells near the center should have negative (inside) distance.
        let negative_count = sdf
            .distances
            .iter()
            .filter(|&&d| d < 0.0)
            .count();
        assert!(
            negative_count > 0,
            "sphere SDF should have some negative (inside) cells, got 0 out of {}",
            sdf.distances.len()
        );
        // Majority of cells near the center region should be interior.
        let quarter = sdf.resolution / 4;
        let three_quarter = 3 * sdf.resolution / 4;
        let mut interior_count = 0;
        let mut total_checked = 0;
        for x in quarter..three_quarter {
            for y in quarter..three_quarter {
                for z in quarter..three_quarter {
                    total_checked += 1;
                    if sdf.get(x, y, z) < 0.0 {
                        interior_count += 1;
                    }
                }
            }
        }
        assert!(
            interior_count > total_checked / 4,
            "expected many interior cells in center region, got {interior_count}/{total_checked}"
        );
    }

    #[test]
    fn minimum_resolution_is_clamped() {
        let mesh = Mesh::cube();
        let sdf = generate_mesh_sdf(&mesh, 1, 0.0);
        assert_eq!(sdf.resolution, 2);
        assert_eq!(sdf.distances.len(), 8);
    }

    #[test]
    fn atlas_insert_and_lookup() {
        let mesh = Mesh::cube();
        let sdf = generate_mesh_sdf(&mesh, 4, 0.1);
        let mut atlas = MeshSdfAtlasData::default();
        let handle = MeshSdfHandle(42);
        atlas.insert(handle, sdf.clone());

        assert_eq!(atlas.len(), 1);
        assert!(!atlas.is_empty());
        let found = atlas.get(handle).expect("should find handle 42");
        assert_eq!(found.resolution, sdf.resolution);
        assert_eq!(found.distances.len(), sdf.distances.len());
    }

    #[test]
    fn atlas_insert_replaces_existing() {
        let mut atlas = MeshSdfAtlasData::default();
        let handle = MeshSdfHandle(1);
        let sdf_a = generate_mesh_sdf(&Mesh::cube(), 4, 0.1);
        let sdf_b = generate_mesh_sdf(&Mesh::cube(), 8, 0.1);
        atlas.insert(handle, sdf_a);
        atlas.insert(handle, sdf_b);
        assert_eq!(atlas.len(), 1);
        assert_eq!(atlas.get(handle).unwrap().resolution, 8);
    }

    #[test]
    fn point_triangle_distance_on_face() {
        // Triangle on XY plane.
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(1.0, 0.0, 0.0);
        let c = Vec3::new(0.0, 1.0, 0.0);
        let p = Vec3::new(0.25, 0.25, 1.0);
        let (dist_sq, bary) = point_triangle_distance_sq(p, a, b, c);
        assert!((dist_sq - 1.0).abs() < 1e-5, "expected ~1.0, got {dist_sq}");
        // Barycentric coords should sum to 1.
        assert!(
            (bary.x + bary.y + bary.z - 1.0).abs() < 1e-5,
            "barycentric coords should sum to 1, got {bary}"
        );
    }

    #[test]
    fn sdf_serde_roundtrip() {
        let mesh = Mesh::cube();
        let sdf = generate_mesh_sdf(&mesh, 4, 0.1);
        let json = serde_json::to_string(&sdf).expect("serialize");
        let restored: MeshSdf = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(sdf, restored);
    }
}
