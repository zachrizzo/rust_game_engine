//! Mesh data types, vertex formats, and primitive generators.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Default number of radial segments for builtin round primitives (sphere, cylinder, etc.).
pub const BUILTIN_SEGMENTS: u32 = 32;
/// Default number of vertical rings for builtin round primitives (sphere, capsule, torus).
pub const BUILTIN_RINGS: u32 = 16;

/// Standard vertex format: position + normal + UV.
#[repr(C)]
#[derive(
    Debug, Clone, Copy, PartialEq, Serialize, Deserialize, bytemuck::Pod, bytemuck::Zeroable,
)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
}

/// CPU-side mesh data with vertices and indices.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    /// Compute the local-space axis-aligned bounding box of this mesh.
    ///
    /// Returns an `Aabb` with `min` and `max` corners. If the mesh has no
    /// vertices, returns an `Aabb` centered at the origin with zero size.
    pub fn aabb(&self) -> forge_math::Aabb {
        let points: Vec<glam::Vec3> = self
            .vertices
            .iter()
            .map(|v| glam::Vec3::from(v.position))
            .collect();
        forge_math::Aabb::from_points(&points)
    }

    /// Generate a unit cube mesh (side length 1, centered at origin).
    pub fn cube() -> Self {
        #[rustfmt::skip]
        let vertices = vec![
            // Front face (+Z)
            Vertex { position: [-0.5, -0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0] },
            Vertex { position: [ 0.5,  0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [1.0, 0.0] },
            Vertex { position: [-0.5,  0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0] },
            // Back face (-Z)
            Vertex { position: [ 0.5, -0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [0.0, 1.0] },
            Vertex { position: [-0.5, -0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [1.0, 1.0] },
            Vertex { position: [-0.5,  0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [1.0, 0.0] },
            Vertex { position: [ 0.5,  0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [0.0, 0.0] },
            // Right face (+X)
            Vertex { position: [ 0.5, -0.5,  0.5], normal: [1.0, 0.0, 0.0], uv: [0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5, -0.5], normal: [1.0, 0.0, 0.0], uv: [1.0, 1.0] },
            Vertex { position: [ 0.5,  0.5, -0.5], normal: [1.0, 0.0, 0.0], uv: [1.0, 0.0] },
            Vertex { position: [ 0.5,  0.5,  0.5], normal: [1.0, 0.0, 0.0], uv: [0.0, 0.0] },
            // Left face (-X)
            Vertex { position: [-0.5, -0.5, -0.5], normal: [-1.0, 0.0, 0.0], uv: [0.0, 1.0] },
            Vertex { position: [-0.5, -0.5,  0.5], normal: [-1.0, 0.0, 0.0], uv: [1.0, 1.0] },
            Vertex { position: [-0.5,  0.5,  0.5], normal: [-1.0, 0.0, 0.0], uv: [1.0, 0.0] },
            Vertex { position: [-0.5,  0.5, -0.5], normal: [-1.0, 0.0, 0.0], uv: [0.0, 0.0] },
            // Top face (+Y)
            Vertex { position: [-0.5,  0.5,  0.5], normal: [0.0, 1.0, 0.0], uv: [0.0, 1.0] },
            Vertex { position: [ 0.5,  0.5,  0.5], normal: [0.0, 1.0, 0.0], uv: [1.0, 1.0] },
            Vertex { position: [ 0.5,  0.5, -0.5], normal: [0.0, 1.0, 0.0], uv: [1.0, 0.0] },
            Vertex { position: [-0.5,  0.5, -0.5], normal: [0.0, 1.0, 0.0], uv: [0.0, 0.0] },
            // Bottom face (-Y)
            Vertex { position: [-0.5, -0.5, -0.5], normal: [0.0, -1.0, 0.0], uv: [0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5, -0.5], normal: [0.0, -1.0, 0.0], uv: [1.0, 1.0] },
            Vertex { position: [ 0.5, -0.5,  0.5], normal: [0.0, -1.0, 0.0], uv: [1.0, 0.0] },
            Vertex { position: [-0.5, -0.5,  0.5], normal: [0.0, -1.0, 0.0], uv: [0.0, 0.0] },
        ];

        #[rustfmt::skip]
        let indices: Vec<u32> = vec![
             0,  1,  2,  2,  3,  0, // front
             4,  5,  6,  6,  7,  4, // back
             8,  9, 10, 10, 11,  8, // right
            12, 13, 14, 14, 15, 12, // left
            16, 17, 18, 18, 19, 16, // top
            20, 21, 22, 22, 23, 20, // bottom
        ];

        Self { vertices, indices }
    }

    /// Generate a flat plane in the XZ plane, centered at origin.
    pub fn plane(size: f32) -> Self {
        let h = size / 2.0;
        let vertices = vec![
            Vertex {
                position: [-h, 0.0, -h],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 0.0],
            },
            Vertex {
                position: [h, 0.0, -h],
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 0.0],
            },
            Vertex {
                position: [h, 0.0, h],
                normal: [0.0, 1.0, 0.0],
                uv: [1.0, 1.0],
            },
            Vertex {
                position: [-h, 0.0, h],
                normal: [0.0, 1.0, 0.0],
                uv: [0.0, 1.0],
            },
        ];
        let indices = vec![0, 1, 2, 2, 3, 0];
        Self { vertices, indices }
    }

    /// Generate a UV sphere with the given number of segments (longitude) and rings (latitude).
    pub fn sphere(segments: u32, rings: u32) -> Self {
        let segments = segments.max(3);
        let rings = rings.max(2);

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        for ring in 0..=rings {
            let phi = PI * ring as f32 / rings as f32;
            let (sin_phi, cos_phi) = phi.sin_cos();

            for seg in 0..=segments {
                let theta = TAU * seg as f32 / segments as f32;
                let (sin_theta, cos_theta) = theta.sin_cos();

                let x = cos_theta * sin_phi;
                let y = cos_phi;
                let z = sin_theta * sin_phi;

                let u = seg as f32 / segments as f32;
                let v = ring as f32 / rings as f32;

                vertices.push(Vertex {
                    position: [x * 0.5, y * 0.5, z * 0.5], // radius 0.5 (diameter 1)
                    normal: [x, y, z],
                    uv: [u, v],
                });
            }
        }

        for ring in 0..rings {
            for seg in 0..segments {
                let current = ring * (segments + 1) + seg;
                let next = current + segments + 1;
                indices.extend_from_slice(&[
                    current,
                    current + 1,
                    next,
                    current + 1,
                    next + 1,
                    next,
                ]);
            }
        }

        Self { vertices, indices }
    }

    /// Generate a cylinder centered at the origin.
    pub fn cylinder(radius: f32, height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let half_height = height * 0.5;

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Side wall
        for seg in 0..=segments {
            let theta = TAU * seg as f32 / segments as f32;
            let (sin_theta, cos_theta) = theta.sin_cos();
            let x = cos_theta * radius;
            let z = sin_theta * radius;
            let u = seg as f32 / segments as f32;

            vertices.push(Vertex {
                position: [x, half_height, z],
                normal: [cos_theta, 0.0, sin_theta],
                uv: [u, 0.0],
            });
            vertices.push(Vertex {
                position: [x, -half_height, z],
                normal: [cos_theta, 0.0, sin_theta],
                uv: [u, 1.0],
            });
        }

        for seg in 0..segments {
            let base = seg * 2;
            indices.extend_from_slice(&[base, base + 2, base + 1, base + 2, base + 3, base + 1]);
        }

        // Top cap (counter-clockwise winding viewed from above)
        append_disc_cap(
            &mut vertices,
            &mut indices,
            half_height,
            1.0,
            radius,
            segments,
            false,
        );
        // Bottom cap (clockwise winding viewed from above)
        append_disc_cap(
            &mut vertices,
            &mut indices,
            -half_height,
            -1.0,
            radius,
            segments,
            true,
        );

        Self { vertices, indices }
    }

    /// Generate a cone centered at the origin.
    pub fn cone(radius: f32, height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let half_height = height * 0.5;
        let slope = radius / height.max(f32::EPSILON);
        let normal_len = (1.0 + slope * slope).sqrt();

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Side surface. Duplicate the apex per segment to keep the seam simple.
        for seg in 0..=segments {
            let theta = TAU * seg as f32 / segments as f32;
            let (sin_theta, cos_theta) = theta.sin_cos();
            let u = seg as f32 / segments as f32;
            let normal = [
                cos_theta / normal_len,
                slope / normal_len,
                sin_theta / normal_len,
            ];

            vertices.push(Vertex {
                position: [0.0, half_height, 0.0],
                normal,
                uv: [u, 0.0],
            });
            vertices.push(Vertex {
                position: [cos_theta * radius, -half_height, sin_theta * radius],
                normal,
                uv: [u, 1.0],
            });
        }

        for seg in 0..segments {
            let base = seg * 2;
            indices.extend_from_slice(&[base, base + 3, base + 1]);
        }

        // Base cap (clockwise winding viewed from above)
        append_disc_cap(
            &mut vertices,
            &mut indices,
            -half_height,
            -1.0,
            radius,
            segments,
            true,
        );

        Self { vertices, indices }
    }

    /// Generate a torus centered at the origin.
    pub fn torus(
        major_radius: f32,
        minor_radius: f32,
        major_segments: u32,
        minor_segments: u32,
    ) -> Self {
        let major_segments = major_segments.max(3);
        let minor_segments = minor_segments.max(3);

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        for major in 0..=major_segments {
            let u = TAU * major as f32 / major_segments as f32;
            let (sin_u, cos_u) = u.sin_cos();

            for minor in 0..=minor_segments {
                let v = TAU * minor as f32 / minor_segments as f32;
                let (sin_v, cos_v) = v.sin_cos();

                let ring_radius = major_radius + minor_radius * cos_v;
                let position = [
                    ring_radius * cos_u,
                    minor_radius * sin_v,
                    ring_radius * sin_u,
                ];
                let normal = [cos_u * cos_v, sin_v, sin_u * cos_v];
                let uv = [
                    major as f32 / major_segments as f32,
                    minor as f32 / minor_segments as f32,
                ];

                vertices.push(Vertex {
                    position,
                    normal,
                    uv,
                });
            }
        }

        let stride = minor_segments + 1;
        for major in 0..major_segments {
            for minor in 0..minor_segments {
                let current = major * stride + minor;
                let next = current + stride;
                indices.extend_from_slice(&[
                    current,
                    current + 1,
                    next,
                    current + 1,
                    next + 1,
                    next,
                ]);
            }
        }

        Self { vertices, indices }
    }

    /// Generate a capsule mesh (two hemispheres + cylinder).
    /// `radius` is the capsule radius, `half_height` is the distance from center to the top of the cylinder (not including caps).
    /// Total height = 2 * (half_height + radius).
    pub fn capsule(radius: f32, half_height: f32, segments: u32, rings: u32) -> Self {
        let segments = segments.max(4);
        let rings = rings.max(2);

        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Top hemisphere (offset up by half_height)
        let half_rings = rings / 2;
        for ring in 0..=half_rings {
            let phi = FRAC_PI_2 * ring as f32 / half_rings as f32;
            let (sin_phi, cos_phi) = phi.sin_cos();

            for seg in 0..=segments {
                let theta = TAU * seg as f32 / segments as f32;
                let (sin_theta, cos_theta) = theta.sin_cos();
                let x = cos_theta * sin_phi;
                let y = cos_phi;
                let z = sin_theta * sin_phi;

                let u = seg as f32 / segments as f32;
                let v = ring as f32 / (rings + 1) as f32;

                vertices.push(Vertex {
                    position: [x * radius, y * radius + half_height, z * radius],
                    normal: [x, y, z],
                    uv: [u, v],
                });
            }
        }

        // Cylinder body (2 rings at top and bottom of cylinder)
        for i in 0..=1u32 {
            let y_offset = if i == 0 { half_height } else { -half_height };
            let v_coord = if i == 0 {
                half_rings as f32 / (rings + 1) as f32
            } else {
                (half_rings + 1) as f32 / (rings + 1) as f32
            };

            for seg in 0..=segments {
                let theta = TAU * seg as f32 / segments as f32;
                let (sin_theta, cos_theta) = theta.sin_cos();

                vertices.push(Vertex {
                    position: [cos_theta * radius, y_offset, sin_theta * radius],
                    normal: [cos_theta, 0.0, sin_theta],
                    uv: [seg as f32 / segments as f32, v_coord],
                });
            }
        }

        // Bottom hemisphere (offset down by half_height)
        for ring in 0..=half_rings {
            let phi = FRAC_PI_2 + FRAC_PI_2 * ring as f32 / half_rings as f32;
            let (sin_phi, cos_phi) = phi.sin_cos();

            for seg in 0..=segments {
                let theta = TAU * seg as f32 / segments as f32;
                let (sin_theta, cos_theta) = theta.sin_cos();
                let x = cos_theta * sin_phi;
                let y = cos_phi;
                let z = sin_theta * sin_phi;

                let u = seg as f32 / segments as f32;
                let v = (half_rings + 1 + ring) as f32 / (rings + 1) as f32;

                vertices.push(Vertex {
                    position: [x * radius, y * radius - half_height, z * radius],
                    normal: [x, y, z],
                    uv: [u, v],
                });
            }
        }

        // Generate indices for all sections
        let total_rows = (half_rings + 1) + 1 + (half_rings + 1);
        let stride = segments + 1;
        for row in 0..(total_rows - 1) {
            for seg in 0..segments {
                let current = row * stride + seg;
                let next = current + stride;
                indices.extend_from_slice(&[
                    current,
                    current + 1,
                    next,
                    current + 1,
                    next + 1,
                    next,
                ]);
            }
        }

        Self { vertices, indices }
    }
}

/// Append a disc cap to the given vertex/index buffers.
///
/// - `y`: the Y position of the cap
/// - `normal_y`: +1.0 for top caps, -1.0 for bottom caps
/// - `radius`: radius of the disc
/// - `segments`: number of segments around the circumference
/// - `clockwise`: winding direction (`true` for bottom caps, `false` for top caps)
fn append_disc_cap(
    vertices: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    y: f32,
    normal_y: f32,
    radius: f32,
    segments: u32,
    clockwise: bool,
) {
    let center = vertices.len() as u32;
    vertices.push(Vertex {
        position: [0.0, y, 0.0],
        normal: [0.0, normal_y, 0.0],
        uv: [0.5, 0.5],
    });
    for seg in 0..=segments {
        let theta = TAU * seg as f32 / segments as f32;
        let (sin_theta, cos_theta) = theta.sin_cos();
        vertices.push(Vertex {
            position: [cos_theta * radius, y, sin_theta * radius],
            normal: [0.0, normal_y, 0.0],
            uv: [(cos_theta + 1.0) * 0.5, (sin_theta + 1.0) * 0.5],
        });
    }
    for seg in 0..segments {
        let current = center + 1 + seg;
        if clockwise {
            indices.extend_from_slice(&[center, current, current + 1]);
        } else {
            indices.extend_from_slice(&[center, current + 1, current]);
        }
    }
}

/// MeshRenderer component -- attaches a mesh and material to an entity for rendering.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct MeshRenderer {
    /// Name/path of the mesh asset.
    pub mesh: String,
    /// Optional name of the material to use.
    pub material: Option<String>,
}

impl Component for MeshRenderer {}

impl MeshRenderer {
    pub fn new(mesh: impl Into<String>) -> Self {
        Self {
            mesh: mesh.into(),
            material: None,
        }
    }

    pub fn with_material(mut self, material: impl Into<String>) -> Self {
        self.material = Some(material.into());
        self
    }
}

// ---------------------------------------------------------------------------
// Built-in mesh registry
// ---------------------------------------------------------------------------

const BUILTIN_MESH_NAMES: &[&str] = &[
    "cube", "sphere", "cylinder", "cone", "torus", "plane", "capsule",
];

/// Returns the list of built-in mesh primitive names available via [`builtin_mesh`].
pub fn builtin_mesh_names() -> &'static [&'static str] {
    BUILTIN_MESH_NAMES
}

/// Look up a built-in primitive mesh by name (case-insensitive, trimmed).
///
/// Returns `None` if the name does not match any built-in primitive.
pub fn builtin_mesh(name: &str) -> Option<Mesh> {
    let normalized = name.trim().to_ascii_lowercase();
    match normalized.as_str() {
        "cube" => Some(Mesh::cube()),
        "sphere" => Some(Mesh::sphere(BUILTIN_SEGMENTS, BUILTIN_RINGS)),
        "cylinder" => Some(Mesh::cylinder(0.5, 1.0, BUILTIN_SEGMENTS)),
        "cone" => Some(Mesh::cone(0.5, 1.0, BUILTIN_SEGMENTS)),
        "torus" => Some(Mesh::torus(0.35, 0.15, BUILTIN_SEGMENTS, BUILTIN_RINGS)),
        "plane" => Some(Mesh::plane(10.0)),
        "capsule" => Some(Mesh::capsule(0.3, 0.5, BUILTIN_SEGMENTS, BUILTIN_RINGS)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_vertex_and_index_counts() {
        let cube = Mesh::cube();
        assert_eq!(cube.vertices.len(), 24); // 6 faces * 4 vertices
        assert_eq!(cube.indices.len(), 36); // 6 faces * 2 triangles * 3 indices
    }

    #[test]
    fn plane_vertex_and_index_counts() {
        let plane = Mesh::plane(10.0);
        assert_eq!(plane.vertices.len(), 4);
        assert_eq!(plane.indices.len(), 6);
    }

    #[test]
    fn plane_is_centered_at_origin() {
        use crate::test_utils::assert_f32_near;
        let plane = Mesh::plane(4.0);
        // vertices should be at +/- 2.0
        assert_f32_near!(plane.vertices[0].position[0], -2.0);
        assert_f32_near!(plane.vertices[1].position[0], 2.0);
        // Y should be 0
        for v in &plane.vertices {
            assert_f32_near!(v.position[1], 0.0);
        }
    }

    #[test]
    fn sphere_vertex_and_index_counts() {
        let segments = 16u32;
        let rings = 8u32;
        let sphere = Mesh::sphere(segments, rings);
        let expected_verts = (rings + 1) * (segments + 1);
        assert_eq!(sphere.vertices.len(), expected_verts as usize);
        let expected_indices = rings * segments * 6;
        assert_eq!(sphere.indices.len(), expected_indices as usize);
    }

    #[test]
    fn sphere_normals_are_unit_length() {
        let sphere = Mesh::sphere(8, 4);
        for v in &sphere.vertices {
            let len =
                (v.normal[0] * v.normal[0] + v.normal[1] * v.normal[1] + v.normal[2] * v.normal[2])
                    .sqrt();
            // Pole normals are exactly unit; other normals should also be unit
            // (they are on a unit sphere before scaling)
            assert!(
                (len - 1.0).abs() < 1e-4 || len < 1e-6, // degenerate pole vertices have zero sin_phi
                "normal length {len} at vertex {v:?}"
            );
        }
    }

    #[test]
    fn sphere_minimum_segments_and_rings() {
        // Even with tiny values, should clamp to min 3 segments, 2 rings
        let sphere = Mesh::sphere(1, 1);
        assert!(sphere.vertices.len() >= 12); // (2+1) * (3+1) = 12
        assert!(!sphere.indices.is_empty());
    }

    #[test]
    fn cylinder_has_vertices_and_indices() {
        let cylinder = Mesh::cylinder(0.5, 1.0, 16);
        assert!(!cylinder.vertices.is_empty());
        assert!(!cylinder.indices.is_empty());
    }

    #[test]
    fn cone_has_vertices_and_indices() {
        let cone = Mesh::cone(0.5, 1.0, 16);
        assert!(!cone.vertices.is_empty());
        assert!(!cone.indices.is_empty());
    }

    #[test]
    fn torus_has_vertices_and_indices() {
        let torus = Mesh::torus(0.35, 0.15, 16, 8);
        assert!(!torus.vertices.is_empty());
        assert!(!torus.indices.is_empty());
    }

    #[test]
    fn round_primitives_use_outward_ccw_winding() {
        for (name, mesh) in [
            ("sphere", Mesh::sphere(16, 8)),
            ("cylinder", Mesh::cylinder(0.5, 1.0, 16)),
            ("cone", Mesh::cone(0.5, 1.0, 16)),
            ("torus", Mesh::torus(0.35, 0.15, 16, 8)),
            ("capsule", Mesh::capsule(0.3, 0.5, 16, 8)),
        ] {
            assert_winding_matches_normals(name, &mesh);
        }
    }

    #[test]
    fn builtin_mesh_registry_contains_editor_primitives() {
        assert!(builtin_mesh_names().contains(&"cube"));
        assert!(builtin_mesh_names().contains(&"sphere"));
        assert!(builtin_mesh_names().contains(&"cylinder"));
        assert!(builtin_mesh_names().contains(&"cone"));
        assert!(builtin_mesh_names().contains(&"torus"));
        assert!(builtin_mesh_names().contains(&"plane"));
    }

    #[test]
    fn every_builtin_name_resolves_to_a_mesh() {
        for name in builtin_mesh_names() {
            assert!(
                builtin_mesh(name).is_some(),
                "builtin_mesh_names() lists '{}' but builtin_mesh() returned None",
                name,
            );
        }
    }

    #[test]
    fn builtin_sphere_is_not_cube_geometry() {
        let sphere = builtin_mesh("sphere").expect("sphere should be built in");
        let cube = Mesh::cube();
        assert!(sphere.vertices.len() > cube.vertices.len());
    }

    #[test]
    fn mesh_renderer_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            MeshRenderer::new("cube").with_material("pbr_standard"),
            MeshRenderer
        );
    }

    #[test]
    fn mesh_renderer_no_material_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        let renderer = MeshRenderer::new("sphere");
        assert_eq!(renderer.material, None);
        assert_json_roundtrip!(renderer, MeshRenderer);
    }

    #[test]
    fn vertex_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            Vertex {
                position: [1.0, 2.0, 3.0],
                normal: [0.0, 1.0, 0.0],
                uv: [0.5, 0.5],
            },
            Vertex
        );
    }

    #[test]
    fn cube_aabb_is_half_unit() {
        use crate::test_utils::assert_f32_near;
        let cube = Mesh::cube();
        let aabb = cube.aabb();
        assert_f32_near!(aabb.min.x, -0.5);
        assert_f32_near!(aabb.min.y, -0.5);
        assert_f32_near!(aabb.min.z, -0.5);
        assert_f32_near!(aabb.max.x, 0.5);
        assert_f32_near!(aabb.max.y, 0.5);
        assert_f32_near!(aabb.max.z, 0.5);
    }

    #[test]
    fn empty_mesh_aabb_is_zero() {
        let empty = Mesh {
            vertices: Vec::new(),
            indices: Vec::new(),
        };
        let aabb = empty.aabb();
        assert_eq!(aabb.min, glam::Vec3::ZERO);
        assert_eq!(aabb.max, glam::Vec3::ZERO);
    }

    fn assert_winding_matches_normals(name: &str, mesh: &Mesh) {
        for tri in mesh.indices.chunks_exact(3) {
            let a = mesh.vertices[tri[0] as usize];
            let b = mesh.vertices[tri[1] as usize];
            let c = mesh.vertices[tri[2] as usize];
            let pa = glam::Vec3::from_array(a.position);
            let pb = glam::Vec3::from_array(b.position);
            let pc = glam::Vec3::from_array(c.position);
            let face_normal = (pb - pa).cross(pc - pa);
            if face_normal.length_squared() < 1e-8 {
                continue;
            }

            let avg_normal = glam::Vec3::from_array(a.normal)
                + glam::Vec3::from_array(b.normal)
                + glam::Vec3::from_array(c.normal);
            if avg_normal.length_squared() < 1e-8 {
                continue;
            }

            assert!(
                face_normal.dot(avg_normal) > 0.0,
                "{name} triangle {:?} has inward winding: face={face_normal:?} avg={avg_normal:?}",
                tri,
            );
        }
    }
}
