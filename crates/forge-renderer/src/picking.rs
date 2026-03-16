//! Entity picking via ray-AABB broad phase and ray-triangle narrow phase.

use crate::editor_camera::Ray;
use crate::gpu_mesh::GpuMeshStorage;
use crate::mesh::{Mesh, MeshRenderer};
use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use glam::Vec3;

/// Pick the closest entity intersected by the given ray.
/// Uses AABB broad phase, then ray-triangle narrow phase for accuracy.
/// Returns `(entity, distance, hit_point)` or `None`.
pub fn pick_entity(ray: &Ray, world: &World) -> Option<(Entity, f32, Vec3)> {
    let mut query = QueryState::<(Entity, &MeshRenderer, &Transform)>::new(world);
    let results = query.collect(world);
    let mesh_storage = world.resource::<GpuMeshStorage>();

    let mut best: Option<(Entity, f32, Vec3)> = None;

    for (entity, mesh_renderer, transform) in results {
        if let Some(mesh) = mesh_storage
            .and_then(|storage| storage.cpu_meshes.get(&mesh_renderer.mesh))
        {
            let (aabb_min, aabb_max) = mesh_aabb(mesh);

            let model = transform.to_matrix();
            let (world_min, world_max) = transform_aabb(aabb_min, aabb_max, &model);

            // Broad phase: ray-AABB
            if ray_aabb_intersect(ray, world_min, world_max).is_none() {
                continue;
            }

            // Narrow phase: ray-triangle against actual mesh geometry
            if let Some((t, hit)) = ray_mesh_intersect(ray, mesh, &model) {
                if best.as_ref().map_or(true, |b| t < b.1) {
                    best = Some((entity, t, hit));
                }
            }
        } else {
            let mesh = mesh_for_name(&mesh_renderer.mesh);
            let (aabb_min, aabb_max) = mesh_aabb(&mesh);

            let model = transform.to_matrix();
            let (world_min, world_max) = transform_aabb(aabb_min, aabb_max, &model);

            // Broad phase: ray-AABB
            if ray_aabb_intersect(ray, world_min, world_max).is_none() {
                continue;
            }

            // Narrow phase: ray-triangle against actual mesh geometry
            if let Some((t, hit)) = ray_mesh_intersect(ray, &mesh, &model) {
                if best.as_ref().map_or(true, |b| t < b.1) {
                    best = Some((entity, t, hit));
                }
            }
        }
    }

    best
}

/// Compute local-space AABB for a mesh.
fn mesh_aabb(mesh: &Mesh) -> (Vec3, Vec3) {
    if mesh.vertices.is_empty() {
        return (Vec3::ZERO, Vec3::ZERO);
    }

    let mut min = Vec3::splat(f32::MAX);
    let mut max = Vec3::splat(f32::MIN);
    for v in &mesh.vertices {
        let pos = Vec3::from(v.position);
        min = min.min(pos);
        max = max.max(pos);
    }
    (min, max)
}

/// Get a CPU mesh for a given mesh name (for picking purposes).
fn mesh_for_name(mesh_name: &str) -> Mesh {
    let lower = mesh_name.to_lowercase();
    if lower.contains("sphere") {
        Mesh::sphere(16, 8)
    } else if lower.contains("plane") {
        Mesh::plane(10.0)
    } else {
        Mesh::cube()
    }
}

/// Compute the world-space AABB from a local AABB and a model matrix.
fn transform_aabb(local_min: Vec3, local_max: Vec3, model: &glam::Mat4) -> (Vec3, Vec3) {
    let corners = [
        Vec3::new(local_min.x, local_min.y, local_min.z),
        Vec3::new(local_max.x, local_min.y, local_min.z),
        Vec3::new(local_min.x, local_max.y, local_min.z),
        Vec3::new(local_max.x, local_max.y, local_min.z),
        Vec3::new(local_min.x, local_min.y, local_max.z),
        Vec3::new(local_max.x, local_min.y, local_max.z),
        Vec3::new(local_min.x, local_max.y, local_max.z),
        Vec3::new(local_max.x, local_max.y, local_max.z),
    ];

    let mut world_min = Vec3::splat(f32::MAX);
    let mut world_max = Vec3::splat(f32::MIN);

    for corner in &corners {
        let world_corner = model.transform_point3(*corner);
        world_min = world_min.min(world_corner);
        world_max = world_max.max(world_corner);
    }

    (world_min, world_max)
}

/// Ray-AABB intersection test (slab method). Returns distance t or None.
fn ray_aabb_intersect(ray: &Ray, aabb_min: Vec3, aabb_max: Vec3) -> Option<f32> {
    let inv_dir = Vec3::new(
        1.0 / ray.direction.x,
        1.0 / ray.direction.y,
        1.0 / ray.direction.z,
    );

    let t1 = (aabb_min.x - ray.origin.x) * inv_dir.x;
    let t2 = (aabb_max.x - ray.origin.x) * inv_dir.x;
    let t3 = (aabb_min.y - ray.origin.y) * inv_dir.y;
    let t4 = (aabb_max.y - ray.origin.y) * inv_dir.y;
    let t5 = (aabb_min.z - ray.origin.z) * inv_dir.z;
    let t6 = (aabb_max.z - ray.origin.z) * inv_dir.z;

    let tmin = t1.min(t2).max(t3.min(t4)).max(t5.min(t6));
    let tmax = t1.max(t2).min(t3.max(t4)).min(t5.max(t6));

    if tmax < 0.0 || tmin > tmax {
        return None;
    }

    let t = if tmin < 0.0 { tmax } else { tmin };
    if t < 0.0 { None } else { Some(t) }
}

/// Ray-mesh intersection: test all triangles, return closest hit (t, world-space point).
fn ray_mesh_intersect(ray: &Ray, mesh: &Mesh, model: &glam::Mat4) -> Option<(f32, Vec3)> {
    let mut closest: Option<(f32, Vec3)> = None;

    let tri_count = mesh.indices.len() / 3;
    for i in 0..tri_count {
        let i0 = mesh.indices[i * 3] as usize;
        let i1 = mesh.indices[i * 3 + 1] as usize;
        let i2 = mesh.indices[i * 3 + 2] as usize;

        let v0 = model.transform_point3(Vec3::from(mesh.vertices[i0].position));
        let v1 = model.transform_point3(Vec3::from(mesh.vertices[i1].position));
        let v2 = model.transform_point3(Vec3::from(mesh.vertices[i2].position));

        if let Some(t) = ray_triangle_intersect(ray, v0, v1, v2) {
            if closest.as_ref().map_or(true, |c| t < c.0) {
                closest = Some((t, ray.point_at(t)));
            }
        }
    }

    closest
}

/// Moller-Trumbore ray-triangle intersection. Returns distance t or None.
fn ray_triangle_intersect(ray: &Ray, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let edge1 = v1 - v0;
    let edge2 = v2 - v0;
    let h = ray.direction.cross(edge2);
    let a = edge1.dot(h);

    if a.abs() < 1e-7 {
        return None; // Ray parallel to triangle
    }

    let f = 1.0 / a;
    let s = ray.origin - v0;
    let u = f * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }

    let q = s.cross(edge1);
    let v = f * ray.direction.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }

    let t = f * edge2.dot(q);
    if t > 1e-7 { Some(t) } else { None }
}
