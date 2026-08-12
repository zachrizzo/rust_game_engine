//! Mesh data types, vertex formats, and primitive generators.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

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
            let phi = std::f32::consts::PI * ring as f32 / rings as f32;
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();

            for seg in 0..=segments {
                let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
                let sin_theta = theta.sin();
                let cos_theta = theta.cos();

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

        // Generate indices
        for ring in 0..rings {
            for seg in 0..segments {
                let current = ring * (segments + 1) + seg;
                let next = current + segments + 1;

                // Two triangles per quad (except at poles where one degenerates)
                indices.push(current);
                indices.push(next);
                indices.push(current + 1);

                indices.push(current + 1);
                indices.push(next);
                indices.push(next + 1);
            }
        }

        Self { vertices, indices }
    }

    /// Generate a closed cylinder with `radius`, `height`, and `segments` around the Y-axis.
    pub fn cylinder(radius: f32, height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let mut vertices = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let half = height * 0.5;
        let tau = 2.0 * std::f32::consts::PI;

        // Side vertices (two rings)
        for (yi, y) in [(0u32, half), (1, -half)] {
            let v_frac = yi as f32;
            for seg in 0..=segments {
                let theta = tau * seg as f32 / segments as f32;
                let (s, c) = theta.sin_cos();
                vertices.push(Vertex {
                    position: [c * radius, y, s * radius],
                    normal: [c, 0.0, s],
                    uv: [seg as f32 / segments as f32, v_frac],
                });
            }
        }

        // Side indices
        for seg in 0..segments {
            let top = seg;
            let bot = seg + segments + 1;
            indices.extend_from_slice(&[top, bot, top + 1, top + 1, bot, bot + 1]);
        }

        // Top cap center
        let top_center = vertices.len() as u32;
        vertices.push(Vertex { position: [0.0, half, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.5] });
        let top_ring_start = 0u32;
        for seg in 0..segments {
            indices.extend_from_slice(&[top_center, top_ring_start + seg + 1, top_ring_start + seg]);
        }

        // Bottom cap center
        let bot_center = vertices.len() as u32;
        vertices.push(Vertex { position: [0.0, -half, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 0.5] });
        let bot_ring_start = segments + 1;
        for seg in 0..segments {
            indices.extend_from_slice(&[bot_center, bot_ring_start + seg, bot_ring_start + seg + 1]);
        }

        Self { vertices, indices }
    }

    /// Generate a cone with base `radius`, `height`, and `segments` around the Y-axis.
    /// The apex is at +Y, the base is at -Y.
    pub fn cone(radius: f32, height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let mut vertices = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let half = height * 0.5;
        let tau = 2.0 * std::f32::consts::PI;

        // Apex
        let apex_idx = vertices.len() as u32;
        vertices.push(Vertex { position: [0.0, half, 0.0], normal: [0.0, 1.0, 0.0], uv: [0.5, 0.0] });

        // Base ring (for sides) with slanted normals
        let side_base_start = vertices.len() as u32;
        let slope = radius / (height.max(1e-6));
        let ny = slope / (1.0_f32 + slope * slope).sqrt();
        let nr = 1.0_f32 / (1.0_f32 + slope * slope).sqrt();
        for seg in 0..=segments {
            let theta = tau * seg as f32 / segments as f32;
            let (s, c) = theta.sin_cos();
            vertices.push(Vertex {
                position: [c * radius, -half, s * radius],
                normal: [c * nr, ny, s * nr],
                uv: [seg as f32 / segments as f32, 1.0],
            });
        }

        // Side triangles
        for seg in 0..segments {
            indices.extend_from_slice(&[apex_idx, side_base_start + seg, side_base_start + seg + 1]);
        }

        // Bottom cap center
        let bot_center = vertices.len() as u32;
        vertices.push(Vertex { position: [0.0, -half, 0.0], normal: [0.0, -1.0, 0.0], uv: [0.5, 0.5] });
        // Bottom cap ring (flat normals)
        let cap_start = vertices.len() as u32;
        for seg in 0..=segments {
            let theta = tau * seg as f32 / segments as f32;
            let (s, c) = theta.sin_cos();
            vertices.push(Vertex {
                position: [c * radius, -half, s * radius],
                normal: [0.0, -1.0, 0.0],
                uv: [(c + 1.0) * 0.5, (s + 1.0) * 0.5],
            });
        }
        for seg in 0..segments {
            indices.extend_from_slice(&[bot_center, cap_start + seg, cap_start + seg + 1]);
        }

        Self { vertices, indices }
    }

    /// Generate a torus with `major_radius` (distance from center to tube center),
    /// `minor_radius` (tube radius), and the given segment counts.
    pub fn torus(major_radius: f32, minor_radius: f32, major_segments: u32, minor_segments: u32) -> Self {
        let major_segments = major_segments.max(3);
        let minor_segments = minor_segments.max(3);
        let mut vertices = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let tau = 2.0 * std::f32::consts::PI;

        for maj in 0..=major_segments {
            let phi = tau * maj as f32 / major_segments as f32;
            let (sp, cp) = phi.sin_cos();
            for min in 0..=minor_segments {
                let theta = tau * min as f32 / minor_segments as f32;
                let (st, ct) = theta.sin_cos();
                let x = (major_radius + minor_radius * ct) * cp;
                let y = minor_radius * st;
                let z = (major_radius + minor_radius * ct) * sp;
                let nx = ct * cp;
                let ny = st;
                let nz = ct * sp;
                vertices.push(Vertex {
                    position: [x, y, z],
                    normal: [nx, ny, nz],
                    uv: [maj as f32 / major_segments as f32, min as f32 / minor_segments as f32],
                });
            }
        }

        let stride = minor_segments + 1;
        for maj in 0..major_segments {
            for min in 0..minor_segments {
                let a = maj * stride + min;
                let b = a + 1;
                let c = (maj + 1) * stride + min;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }

        Self { vertices, indices }
    }
}

/// MeshRenderer component — attaches a mesh and material to an entity for rendering.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeshRenderer {
    /// Name/path of the mesh asset.
    pub mesh: String,
    /// Optional name of the material to use.
    pub material: Option<String>,
}

impl Default for MeshRenderer {
    fn default() -> Self {
        Self {
            mesh: String::new(),
            material: None,
        }
    }
}

impl Component for MeshRenderer {}

impl Mesh {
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
            let phi = std::f32::consts::FRAC_PI_2 * ring as f32 / half_rings as f32; // 0 to PI/2
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();

            for seg in 0..=segments {
                let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
                let x = theta.cos() * sin_phi;
                let y = cos_phi;
                let z = theta.sin() * sin_phi;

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
                let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
                let x = theta.cos();
                let z = theta.sin();

                vertices.push(Vertex {
                    position: [x * radius, y_offset, z * radius],
                    normal: [x, 0.0, z],
                    uv: [seg as f32 / segments as f32, v_coord],
                });
            }
        }

        // Bottom hemisphere (offset down by half_height)
        for ring in 0..=half_rings {
            let phi = std::f32::consts::FRAC_PI_2
                + std::f32::consts::FRAC_PI_2 * ring as f32 / half_rings as f32; // PI/2 to PI
            let sin_phi = phi.sin();
            let cos_phi = phi.cos();

            for seg in 0..=segments {
                let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
                let x = theta.cos() * sin_phi;
                let y = cos_phi;
                let z = theta.sin() * sin_phi;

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
        let total_rows = (half_rings + 1) + 1 + (half_rings + 1); // top hemisphere rows + cylinder + bottom hemisphere rows
        let stride = segments + 1;
        for row in 0..(total_rows - 1) {
            for seg in 0..segments {
                let current = row * stride + seg;
                let next = current + stride;

                indices.push(current);
                indices.push(next);
                indices.push(current + 1);

                indices.push(current + 1);
                indices.push(next);
                indices.push(next + 1);
            }
        }

        Self { vertices, indices }
    }
}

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
        let plane = Mesh::plane(4.0);
        // vertices should be at +/- 2.0
        assert!((plane.vertices[0].position[0] - (-2.0)).abs() < 1e-5);
        assert!((plane.vertices[1].position[0] - 2.0).abs() < 1e-5);
        // Y should be 0
        for v in &plane.vertices {
            assert!((v.position[1]).abs() < 1e-5);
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
    fn mesh_renderer_serde_roundtrip() {
        let renderer = MeshRenderer::new("cube").with_material("pbr_standard");
        let json = serde_json::to_string(&renderer).unwrap();
        let deserialized: MeshRenderer = serde_json::from_str(&json).unwrap();
        assert_eq!(renderer, deserialized);
    }

    #[test]
    fn mesh_renderer_no_material_serde_roundtrip() {
        let renderer = MeshRenderer::new("sphere");
        let json = serde_json::to_string(&renderer).unwrap();
        let deserialized: MeshRenderer = serde_json::from_str(&json).unwrap();
        assert_eq!(renderer, deserialized);
        assert_eq!(deserialized.material, None);
    }

    #[test]
    fn vertex_serde_roundtrip() {
        let v = Vertex {
            position: [1.0, 2.0, 3.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
        };
        let json = serde_json::to_string(&v).unwrap();
        let deserialized: Vertex = serde_json::from_str(&json).unwrap();
        assert_eq!(v, deserialized);
    }
}
