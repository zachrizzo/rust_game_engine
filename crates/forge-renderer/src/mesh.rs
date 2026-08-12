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
}

impl Mesh {
    /// Generate a cylinder mesh.
    /// `radius` is the radius of the top and bottom caps, `height` is the total height,
    /// `segments` is the number of radial subdivisions.
    pub fn cylinder(radius: f32, height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let half_h = height / 2.0;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Side vertices (two rings: bottom and top)
        for ring in 0..=1u32 {
            let y = if ring == 0 { -half_h } else { half_h };
            let v = ring as f32;
            for seg in 0..=segments {
                let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
                let x = theta.cos();
                let z = theta.sin();
                vertices.push(Vertex {
                    position: [x * radius, y, z * radius],
                    normal: [x, 0.0, z],
                    uv: [seg as f32 / segments as f32, v],
                });
            }
        }

        // Side indices
        let stride = segments + 1;
        for seg in 0..segments {
            let b = seg;
            let t = seg + stride;
            indices.push(b);
            indices.push(t);
            indices.push(b + 1);
            indices.push(b + 1);
            indices.push(t);
            indices.push(t + 1);
        }

        // Bottom cap center
        let bottom_center = vertices.len() as u32;
        vertices.push(Vertex {
            position: [0.0, -half_h, 0.0],
            normal: [0.0, -1.0, 0.0],
            uv: [0.5, 0.5],
        });
        let bottom_ring_start = vertices.len() as u32;
        for seg in 0..=segments {
            let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
            vertices.push(Vertex {
                position: [theta.cos() * radius, -half_h, theta.sin() * radius],
                normal: [0.0, -1.0, 0.0],
                uv: [0.5 + 0.5 * theta.cos(), 0.5 + 0.5 * theta.sin()],
            });
        }
        for seg in 0..segments {
            indices.push(bottom_center);
            indices.push(bottom_ring_start + seg + 1);
            indices.push(bottom_ring_start + seg);
        }

        // Top cap center
        let top_center = vertices.len() as u32;
        vertices.push(Vertex {
            position: [0.0, half_h, 0.0],
            normal: [0.0, 1.0, 0.0],
            uv: [0.5, 0.5],
        });
        let top_ring_start = vertices.len() as u32;
        for seg in 0..=segments {
            let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
            vertices.push(Vertex {
                position: [theta.cos() * radius, half_h, theta.sin() * radius],
                normal: [0.0, 1.0, 0.0],
                uv: [0.5 + 0.5 * theta.cos(), 0.5 + 0.5 * theta.sin()],
            });
        }
        for seg in 0..segments {
            indices.push(top_center);
            indices.push(top_ring_start + seg);
            indices.push(top_ring_start + seg + 1);
        }

        Self { vertices, indices }
    }

    /// Generate a cone mesh.
    /// `radius` is the base radius, `height` is the total height,
    /// `segments` is the number of radial subdivisions.
    pub fn cone(radius: f32, height: f32, segments: u32) -> Self {
        let segments = segments.max(3);
        let half_h = height / 2.0;
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        // Apex vertex (one per segment for correct normals)
        // Side: each triangle has its own apex with a blended normal.
        let slope = radius / height; // rise/run for normal calc
        let normal_y = slope / (1.0f32 + slope * slope).sqrt();
        let normal_r = 1.0f32 / (1.0f32 + slope * slope).sqrt();

        for seg in 0..segments {
            let theta0 = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
            let theta1 = 2.0 * std::f32::consts::PI * (seg + 1) as f32 / segments as f32;
            let mid_theta = (theta0 + theta1) / 2.0;

            let apex_idx = vertices.len() as u32;
            vertices.push(Vertex {
                position: [0.0, half_h, 0.0],
                normal: [mid_theta.cos() * normal_r, normal_y, mid_theta.sin() * normal_r],
                uv: [0.5, 0.0],
            });

            let b0_idx = vertices.len() as u32;
            vertices.push(Vertex {
                position: [theta0.cos() * radius, -half_h, theta0.sin() * radius],
                normal: [theta0.cos() * normal_r, normal_y, theta0.sin() * normal_r],
                uv: [seg as f32 / segments as f32, 1.0],
            });

            let b1_idx = vertices.len() as u32;
            vertices.push(Vertex {
                position: [theta1.cos() * radius, -half_h, theta1.sin() * radius],
                normal: [theta1.cos() * normal_r, normal_y, theta1.sin() * normal_r],
                uv: [(seg + 1) as f32 / segments as f32, 1.0],
            });

            indices.push(apex_idx);
            indices.push(b0_idx);
            indices.push(b1_idx);
        }

        // Bottom cap
        let bottom_center = vertices.len() as u32;
        vertices.push(Vertex {
            position: [0.0, -half_h, 0.0],
            normal: [0.0, -1.0, 0.0],
            uv: [0.5, 0.5],
        });
        let bottom_ring_start = vertices.len() as u32;
        for seg in 0..=segments {
            let theta = 2.0 * std::f32::consts::PI * seg as f32 / segments as f32;
            vertices.push(Vertex {
                position: [theta.cos() * radius, -half_h, theta.sin() * radius],
                normal: [0.0, -1.0, 0.0],
                uv: [0.5 + 0.5 * theta.cos(), 0.5 + 0.5 * theta.sin()],
            });
        }
        for seg in 0..segments {
            indices.push(bottom_center);
            indices.push(bottom_ring_start + seg + 1);
            indices.push(bottom_ring_start + seg);
        }

        Self { vertices, indices }
    }

    /// Generate a torus mesh.
    /// `major_radius` is the distance from the torus center to the tube center,
    /// `minor_radius` is the radius of the tube,
    /// `major_segments` is the number of segments around the major ring,
    /// `minor_segments` is the number of segments around the tube.
    pub fn torus(major_radius: f32, minor_radius: f32, major_segments: u32, minor_segments: u32) -> Self {
        let major_segments = major_segments.max(3);
        let minor_segments = minor_segments.max(3);
        let mut vertices = Vec::new();
        let mut indices = Vec::new();

        for maj in 0..=major_segments {
            let phi = 2.0 * std::f32::consts::PI * maj as f32 / major_segments as f32;
            let cos_phi = phi.cos();
            let sin_phi = phi.sin();

            for min in 0..=minor_segments {
                let theta = 2.0 * std::f32::consts::PI * min as f32 / minor_segments as f32;
                let cos_theta = theta.cos();
                let sin_theta = theta.sin();

                let x = (major_radius + minor_radius * cos_theta) * cos_phi;
                let y = minor_radius * sin_theta;
                let z = (major_radius + minor_radius * cos_theta) * sin_phi;

                let nx = cos_theta * cos_phi;
                let ny = sin_theta;
                let nz = cos_theta * sin_phi;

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
                let b = a + stride;
                indices.push(a);
                indices.push(b);
                indices.push(a + 1);
                indices.push(a + 1);
                indices.push(b);
                indices.push(b + 1);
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

impl Mesh {
    /// Generate a house mesh with four walls and a gabled roof.
    ///
    /// The house is 6 units wide (X), 5 units deep (Z), with 3.5 unit walls
    /// and a 2.5 unit tall gabled roof. Base sits at Y = 0.
    pub fn house() -> Self {
        let hw = 3.0f32; // half-width X
        let hd = 2.5f32; // half-depth Z
        let wh = 3.5f32; // wall height
        let rh = 2.5f32; // roof height above walls
        let roof_y = wh + rh; // ridge apex Y

        // Slope normals: perpendicular to the slope face, pointing outward
        let slope_len = (rh * rh + hw * hw).sqrt();
        let left_sn = [-rh / slope_len, hw / slope_len, 0.0f32];
        let right_sn = [rh / slope_len, hw / slope_len, 0.0f32];

        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();

        macro_rules! quad {
            ($a:expr, $b:expr, $c:expr, $d:expr) => {{
                let base = vertices.len() as u32;
                vertices.push($a);
                vertices.push($b);
                vertices.push($c);
                vertices.push($d);
                indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 3, base]);
            }};
        }

        macro_rules! tri {
            ($a:expr, $b:expr, $c:expr) => {{
                let base = vertices.len() as u32;
                vertices.push($a);
                vertices.push($b);
                vertices.push($c);
                indices.extend_from_slice(&[base, base + 1, base + 2]);
            }};
        }

        macro_rules! v {
            ($px:expr, $py:expr, $pz:expr; $nx:expr, $ny:expr, $nz:expr; $u:expr, $vt:expr) => {
                Vertex {
                    position: [$px, $py, $pz],
                    normal: [$nx, $ny, $nz],
                    uv: [$u, $vt],
                }
            };
        }

        // ── WALLS ────────────────────────────────────────────────────────────

        // Front wall (+Z)
        quad!(
            v!(-hw, 0.0, hd;  0.0, 0.0, 1.0;  0.0, 1.0),
            v!( hw, 0.0, hd;  0.0, 0.0, 1.0;  1.0, 1.0),
            v!( hw,  wh, hd;  0.0, 0.0, 1.0;  1.0, 0.0),
            v!(-hw,  wh, hd;  0.0, 0.0, 1.0;  0.0, 0.0)
        );

        // Back wall (-Z)
        quad!(
            v!( hw, 0.0, -hd;  0.0, 0.0, -1.0;  0.0, 1.0),
            v!(-hw, 0.0, -hd;  0.0, 0.0, -1.0;  1.0, 1.0),
            v!(-hw,  wh, -hd;  0.0, 0.0, -1.0;  1.0, 0.0),
            v!( hw,  wh, -hd;  0.0, 0.0, -1.0;  0.0, 0.0)
        );

        // Right wall (+X)
        quad!(
            v!(hw, 0.0,  hd;  1.0, 0.0, 0.0;  0.0, 1.0),
            v!(hw, 0.0, -hd;  1.0, 0.0, 0.0;  1.0, 1.0),
            v!(hw,  wh, -hd;  1.0, 0.0, 0.0;  1.0, 0.0),
            v!(hw,  wh,  hd;  1.0, 0.0, 0.0;  0.0, 0.0)
        );

        // Left wall (-X)
        quad!(
            v!(-hw, 0.0, -hd; -1.0, 0.0, 0.0;  0.0, 1.0),
            v!(-hw, 0.0,  hd; -1.0, 0.0, 0.0;  1.0, 1.0),
            v!(-hw,  wh,  hd; -1.0, 0.0, 0.0;  1.0, 0.0),
            v!(-hw,  wh, -hd; -1.0, 0.0, 0.0;  0.0, 0.0)
        );

        // Floor (-Y)
        quad!(
            v!(-hw, 0.0, -hd;  0.0, -1.0, 0.0;  0.0, 1.0),
            v!( hw, 0.0, -hd;  0.0, -1.0, 0.0;  1.0, 1.0),
            v!( hw, 0.0,  hd;  0.0, -1.0, 0.0;  1.0, 0.0),
            v!(-hw, 0.0,  hd;  0.0, -1.0, 0.0;  0.0, 0.0)
        );

        // ── GABLED ROOF ──────────────────────────────────────────────────────

        // Left slope (from −X eave up to ridge)
        quad!(
            v!(-hw, wh,   hd;  left_sn[0], left_sn[1], left_sn[2];  0.0, 1.0),
            v!( 0.0, roof_y, hd;  left_sn[0], left_sn[1], left_sn[2];  0.5, 0.0),
            v!( 0.0, roof_y, -hd; left_sn[0], left_sn[1], left_sn[2];  0.5, 0.0),
            v!(-hw, wh,  -hd;  left_sn[0], left_sn[1], left_sn[2];  1.0, 1.0)
        );

        // Right slope (from +X eave up to ridge)
        quad!(
            v!( hw, wh,  -hd;  right_sn[0], right_sn[1], right_sn[2];  0.0, 1.0),
            v!( 0.0, roof_y, -hd; right_sn[0], right_sn[1], right_sn[2];  0.5, 0.0),
            v!( 0.0, roof_y,  hd; right_sn[0], right_sn[1], right_sn[2];  0.5, 0.0),
            v!( hw, wh,   hd;  right_sn[0], right_sn[1], right_sn[2];  1.0, 1.0)
        );

        // Front gable triangle (+Z)
        tri!(
            v!(-hw, wh, hd;  0.0, 0.0, 1.0;  0.0, 1.0),
            v!( hw, wh, hd;  0.0, 0.0, 1.0;  1.0, 1.0),
            v!( 0.0, roof_y, hd;  0.0, 0.0, 1.0;  0.5, 0.0)
        );

        // Back gable triangle (-Z)
        tri!(
            v!(-hw,   wh,    -hd;  0.0, 0.0, -1.0;  0.0, 1.0),
            v!( 0.0, roof_y, -hd;  0.0, 0.0, -1.0;  0.5, 0.0),
            v!( hw,   wh,    -hd;  0.0, 0.0, -1.0;  1.0, 1.0)
        );

        Self {
            vertices,
            indices,
        }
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
