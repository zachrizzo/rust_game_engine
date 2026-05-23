//! Entity picking: single-ray entity pick, ground ray-hit, and box-select via
//! a screen-space rectangle promoted to a world-space frustum.

use crate::camera::{Camera, projection_matrix, view_matrix};
use crate::editor_camera::Ray;
use crate::gpu_mesh::GpuMeshStorage;
use crate::mesh::{Mesh, MeshRenderer, builtin_mesh};
use forge_ecs::{Entity, QueryState, World};
use forge_math::{Aabb, Frustum, Plane, Transform};
use glam::{Mat4, UVec2, Vec3, Vec4};

/// Epsilon for ray-geometry intersection tests (parallelism / near-zero checks).
pub(crate) const RAY_EPSILON: f32 = 1e-7;

/// Pick the closest entity intersected by the given ray.
/// Uses AABB broad phase, then ray-triangle narrow phase for accuracy.
/// Returns `(entity, distance, hit_point)` or `None`.
pub fn pick_entity(ray: &Ray, world: &World) -> Option<(Entity, f32, Vec3)> {
    let mut query = QueryState::<(Entity, &MeshRenderer, &Transform)>::new(world);
    let results = query.collect(world);
    let mesh_storage = world.resource::<GpuMeshStorage>();

    let mut best: Option<(Entity, f32, Vec3)> = None;

    for (entity, mesh_renderer, transform) in results {
        // Prefer the cached CPU mesh from storage; fall back to a builtin primitive.
        let fallback;
        let mesh = match mesh_storage.and_then(|s| s.cpu_meshes.get(&mesh_renderer.mesh)) {
            Some(m) => m,
            None => {
                fallback = builtin_mesh(&mesh_renderer.mesh).unwrap_or_else(Mesh::cube);
                &fallback
            }
        };

        let local_aabb = mesh.aabb();
        let model = transform.to_matrix();
        let world_aabb = local_aabb.transform(&model);

        // Broad phase: ray-AABB
        if ray_aabb_intersect(ray, world_aabb.min, world_aabb.max).is_none() {
            continue;
        }

        // Narrow phase: ray-triangle against actual mesh geometry
        if let Some((t, hit)) = ray_mesh_intersect(ray, mesh, &model)
            && best.as_ref().is_none_or(|b| t < b.1)
        {
            best = Some((entity, t, hit));
        }
    }

    best
}

/// Compute the axis-aligned bounding box (min, max) of a set of points.
///
/// Returns `(Vec3::ZERO, Vec3::ZERO)` if the slice is empty.
///
/// Thin wrapper around `Aabb::from_points` for backward compatibility.
pub fn aabb_from_points(points: &[Vec3]) -> (Vec3, Vec3) {
    Aabb::from_points(points).to_min_max()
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

    for tri in mesh.indices.chunks_exact(3) {
        let v0 = model.transform_point3(Vec3::from(mesh.vertices[tri[0] as usize].position));
        let v1 = model.transform_point3(Vec3::from(mesh.vertices[tri[1] as usize].position));
        let v2 = model.transform_point3(Vec3::from(mesh.vertices[tri[2] as usize].position));

        if let Some(t) = ray_triangle_intersect(ray, v0, v1, v2)
            && closest.as_ref().is_none_or(|c| t < c.0)
        {
            closest = Some((t, ray.point_at(t)));
        }
    }

    closest
}

/// Interface for height sampling, allowing the picker to work against any
/// terrain representation without depending on the terrain crate.
pub trait GroundHeight {
    fn height(&self, x: f32, z: f32) -> Option<f32>;
}

/// Default ground resolution: if a [`GroundHeight`] sampler is provided, march
/// the ray in world-space and bisect on the first sign flip. Otherwise fall
/// back to intersecting the `y = 0` plane.
///
/// Returns the world-space hit point or `None` if the ray misses (e.g.
/// upward-facing ray with no sampler).
pub fn ground_ray_hit(ray: &Ray, sampler: Option<&dyn GroundHeight>) -> Option<Vec3> {
    if let Some(s) = sampler
        && let Some(hit) = march_ground_hit(ray, s)
    {
        return Some(hit);
    }
    plane_ray_hit(ray, 0.0)
}

/// Intersect `ray` with the horizontal plane `y = plane_y`. Returns `None` if
/// the ray is parallel to or receding from the plane.
pub fn plane_ray_hit(ray: &Ray, plane_y: f32) -> Option<Vec3> {
    if ray.direction.y.abs() < RAY_EPSILON {
        return None;
    }
    let t = (plane_y - ray.origin.y) / ray.direction.y;
    if t <= 0.0 {
        return None;
    }
    Some(ray.point_at(t))
}

const MARCH_STEP: f32 = 0.5;
const MARCH_MAX_DIST: f32 = 10_000.0;

/// March `ray` in world-space, bisecting on the first sign-flip between ray
/// height and ground height. Precision target: within one `MARCH_STEP` cell
/// before bisection, which refines to ~1 cm in a few iterations.
fn march_ground_hit(ray: &Ray, sampler: &dyn GroundHeight) -> Option<Vec3> {
    let mut t = 0.0f32;
    let mut prev_delta: Option<f32> = None;
    let mut prev_t = 0.0f32;

    while t < MARCH_MAX_DIST {
        let p = ray.point_at(t);
        let ground = sampler.height(p.x, p.z)?;
        let delta = p.y - ground;
        if let Some(pd) = prev_delta
            && pd.signum() != delta.signum()
        {
            return Some(bisect_ground(ray, sampler, prev_t, t));
        }
        prev_delta = Some(delta);
        prev_t = t;
        t += MARCH_STEP;
    }
    None
}

/// Bisect between `t_lo` (above ground) and `t_hi` (below ground) to refine
/// the intersection. Sixteen iterations reduces the bracket by ≈65,536× —
/// well under 1 cm at world scales.
fn bisect_ground(ray: &Ray, sampler: &dyn GroundHeight, mut t_lo: f32, mut t_hi: f32) -> Vec3 {
    for _ in 0..16 {
        let t_mid = 0.5 * (t_lo + t_hi);
        let p = ray.point_at(t_mid);
        let g = sampler.height(p.x, p.z).unwrap_or(0.0);
        if (p.y - g) >= 0.0 {
            t_lo = t_mid;
        } else {
            t_hi = t_mid;
        }
    }
    ray.point_at(0.5 * (t_lo + t_hi))
}

/// Convert a screen-space rectangle (pixels) to a world-space frustum, given
/// the active camera. The resulting frustum can be tested against world points
/// with [`Frustum::contains_point`] to implement box-select.
///
/// `rect` is `[min_x, min_y, max_x, max_y]` in screen pixels with +Y down
/// (standard windowing convention); `viewport` is the full viewport size.
pub fn screen_rect_to_frustum(
    cam: &Camera,
    cam_transform: &Transform,
    rect: [f32; 4],
    viewport: UVec2,
) -> Frustum {
    let aspect = viewport.x as f32 / viewport.y as f32;
    let proj = projection_matrix(&cam.projection, aspect);
    let view = view_matrix(cam_transform);
    let inv_vp: Mat4 = (proj * view).inverse();

    let vp_w = viewport.x as f32;
    let vp_h = viewport.y as f32;

    let screen_to_world = |sx: f32, sy: f32, nz: f32| -> Vec3 {
        let ndc_x = (2.0 * sx / vp_w) - 1.0;
        let ndc_y = 1.0 - (2.0 * sy / vp_h);
        let p = inv_vp * Vec4::new(ndc_x, ndc_y, nz, 1.0);
        p.truncate() / p.w
    };

    // Eight corners of the screen-rect frustum (near + far).
    //
    // `Camera::projection_matrix` uses `Mat4::perspective_rh`, which follows
    // the wgpu / Vulkan / Metal / D3D depth convention with NDC z ∈ [0, 1]
    // (near = 0, far = 1) — NOT the OpenGL [-1, 1] convention. Passing
    // `nz = -1.0` for the near corners would unproject to a point between
    // the eye and the real near plane, shifting the frustum inward and
    // skewing the centroid-based plane orientation below.
    let nl_b = screen_to_world(rect[0], rect[3], 0.0);
    let nr_b = screen_to_world(rect[2], rect[3], 0.0);
    let nl_t = screen_to_world(rect[0], rect[1], 0.0);
    let nr_t = screen_to_world(rect[2], rect[1], 0.0);
    let fl_b = screen_to_world(rect[0], rect[3], 1.0);
    let fr_b = screen_to_world(rect[2], rect[3], 1.0);
    let fl_t = screen_to_world(rect[0], rect[1], 1.0);
    let fr_t = screen_to_world(rect[2], rect[1], 1.0);

    // Centroid of the eight corners — guaranteed to lie inside the frustum,
    // used to orient each plane so its normal points INTO the frustum
    // (matches the [`Frustum::contains_point`] convention of
    // `signed_distance >= 0` for every plane).
    let centroid = (nl_b + nr_b + nl_t + nr_t + fl_b + fr_b + fl_t + fr_t) / 8.0;
    let oriented_plane = |a: Vec3, b: Vec3, c: Vec3| -> Plane {
        let mut n = (b - a).cross(c - a).normalize_or_zero();
        // Flip so the plane's positive half-space contains the centroid.
        if n.dot(centroid - a) < 0.0 {
            n = -n;
        }
        let d = -n.dot(a);
        // Construct directly to skip re-normalization (n is already unit-length).
        Plane {
            normal: n,
            distance: d,
        }
    };

    let near = oriented_plane(nl_b, nr_b, nr_t);
    let far = oriented_plane(fr_b, fl_b, fl_t);
    let left = oriented_plane(nl_t, nl_b, fl_b);
    let right = oriented_plane(nr_b, nr_t, fr_t);
    let top = oriented_plane(nr_t, nl_t, fl_t);
    let bottom = oriented_plane(nl_b, nr_b, fr_b);

    Frustum {
        planes: [near, far, left, right, top, bottom],
    }
}

/// Collect every entity satisfying `filter` whose Transform translation lies
/// inside `frustum`. Intended for cheap box-select over ~thousands of units.
pub fn pick_entities_in_frustum(
    world: &World,
    frustum: &Frustum,
    mut filter: impl FnMut(Entity) -> bool,
) -> Vec<Entity> {
    let mut query = QueryState::<(Entity, &Transform)>::new(world);
    let mut out = Vec::new();
    for (entity, transform) in query.collect(world) {
        if !filter(entity) {
            continue;
        }
        if frustum.contains_point(transform.translation) {
            out.push(entity);
        }
    }
    out
}

/// Moller-Trumbore ray-triangle intersection. Returns distance t or None.
fn ray_triangle_intersect(ray: &Ray, v0: Vec3, v1: Vec3, v2: Vec3) -> Option<f32> {
    let edge1 = v1 - v0;
    let edge2 = v2 - v0;
    let h = ray.direction.cross(edge2);
    let a = edge1.dot(h);

    if a.abs() < RAY_EPSILON {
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
    if t > RAY_EPSILON { Some(t) } else { None }
}

#[cfg(test)]
mod m1_tests {
    use super::*;
    use crate::camera::{Camera, Projection};

    struct SlopeSampler;
    impl GroundHeight for SlopeSampler {
        fn height(&self, x: f32, _z: f32) -> Option<f32> {
            Some(x * 0.5)
        }
    }

    #[test]
    fn plane_ray_hit_basic() {
        let ray = Ray {
            origin: Vec3::new(0.0, 10.0, 0.0),
            direction: Vec3::new(0.0, -1.0, 0.0),
        };
        let hit = plane_ray_hit(&ray, 0.0).unwrap();
        assert!((hit.y).abs() < 1e-5);
    }

    #[test]
    fn plane_ray_hit_parallel_returns_none() {
        let ray = Ray {
            origin: Vec3::new(0.0, 10.0, 0.0),
            direction: Vec3::new(1.0, 0.0, 0.0),
        };
        assert!(plane_ray_hit(&ray, 0.0).is_none());
    }

    #[test]
    fn plane_ray_hit_upward_returns_none() {
        let ray = Ray {
            origin: Vec3::new(0.0, 1.0, 0.0),
            direction: Vec3::new(0.0, 1.0, 0.0),
        };
        assert!(plane_ray_hit(&ray, 0.0).is_none());
    }

    #[test]
    fn ground_ray_hit_against_sloped_sampler_accurate_within_1cm() {
        // Ray from (5, 20, 0) straight down; ground height at x=5 is 2.5.
        let ray = Ray {
            origin: Vec3::new(5.0, 20.0, 0.0),
            direction: Vec3::new(0.0, -1.0, 0.0),
        };
        let hit = ground_ray_hit(&ray, Some(&SlopeSampler)).expect("ray should hit ground");
        assert!((hit.y - 2.5).abs() < 0.01, "got {}", hit.y);
        assert!((hit.x - 5.0).abs() < 1e-4);
    }

    #[test]
    fn ground_ray_hit_fallback_plane() {
        let ray = Ray {
            origin: Vec3::new(0.0, 10.0, 0.0),
            direction: Vec3::new(0.0, -1.0, 0.0),
        };
        let hit = ground_ray_hit(&ray, None).unwrap();
        assert!(hit.y.abs() < 1e-5);
    }

    #[test]
    fn screen_rect_to_frustum_near_plane_matches_wgpu_convention() {
        // Regression for the GL-vs-wgpu NDC bug: `Mat4::perspective_rh` uses
        // the [0, 1] depth range, so the near plane must unproject from
        // `ndc_z = 0`, not `-1`. A point just in front of the camera (between
        // the eye and the near plane) must be EXCLUDED from the frustum.
        let cam_transform = Transform {
            translation: Vec3::new(0.0, 0.0, 10.0),
            rotation: glam::Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let cam = Camera {
            projection: Projection::Perspective {
                fov: std::f32::consts::FRAC_PI_4,
                near: 1.0,
                far: 100.0,
            },
            is_active: true,
            clear_color: [0.0; 4],
        };
        let viewport = UVec2::new(1920, 1080);
        let frustum =
            screen_rect_to_frustum(&cam, &cam_transform, [0.0, 0.0, 1920.0, 1080.0], viewport);

        // Camera at z=10 looking -Z, near=1 → near plane at world z=9.
        // A point at z=9.5 is between eye and near plane → OUTSIDE frustum.
        assert!(
            !frustum.contains_point(Vec3::new(0.0, 0.0, 9.5)),
            "point between eye and near plane must be excluded"
        );
        // A point at z=5 is comfortably inside the frustum between near and far.
        assert!(frustum.contains_point(Vec3::new(0.0, 0.0, 5.0)));
    }

    #[test]
    fn screen_rect_to_frustum_contains_world_origin_for_centered_camera() {
        // Camera at (0, 0, 10) looking toward -Z.
        let cam_transform = Transform {
            translation: Vec3::new(0.0, 0.0, 10.0),
            rotation: glam::Quat::IDENTITY,
            scale: Vec3::ONE,
        };
        let cam = Camera {
            projection: Projection::Perspective {
                fov: std::f32::consts::FRAC_PI_4,
                near: 0.1,
                far: 100.0,
            },
            is_active: true,
            clear_color: [0.0; 4],
        };
        // Full-viewport rect.
        let viewport = UVec2::new(1920, 1080);
        let rect = [0.0, 0.0, 1920.0, 1080.0];
        let frustum = screen_rect_to_frustum(&cam, &cam_transform, rect, viewport);
        // World origin is in front of the camera, inside the frustum.
        assert!(frustum.contains_point(Vec3::ZERO));
        // A point behind the camera should be excluded.
        assert!(!frustum.contains_point(Vec3::new(0.0, 0.0, 50.0)));
    }
}
