//! Mesh data types and vertex formats.

use forge_ecs::Component;
use forge_math::Aabb;
use glam::Vec3;
use serde::{Deserialize, Serialize};

/// Standard vertex format: position + normal + UV + tangent.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub tangent: [f32; 4], // xyz = tangent direction, w = handedness (-1 or 1)
}

impl Vertex {
    pub const LAYOUT: VertexLayout = VertexLayout {
        stride: std::mem::size_of::<Vertex>() as u64,
        attributes: &[
            VertexAttributeDesc {
                format: VertexAttributeFormat::Float32x3,
                offset: 0,
                shader_location: 0, // position
            },
            VertexAttributeDesc {
                format: VertexAttributeFormat::Float32x3,
                offset: 12,
                shader_location: 1, // normal
            },
            VertexAttributeDesc {
                format: VertexAttributeFormat::Float32x2,
                offset: 24,
                shader_location: 2, // uv
            },
            VertexAttributeDesc {
                format: VertexAttributeFormat::Float32x4,
                offset: 32,
                shader_location: 3, // tangent
            },
        ],
    };
}

/// Simple vertex format: position only.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PositionVertex {
    pub position: [f32; 3],
}

impl PositionVertex {
    pub const LAYOUT: VertexLayout = VertexLayout {
        stride: std::mem::size_of::<PositionVertex>() as u64,
        attributes: &[VertexAttributeDesc {
            format: VertexAttributeFormat::Float32x3,
            offset: 0,
            shader_location: 0,
        }],
    };
}

/// Vertex with position + color (useful for debug rendering).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ColorVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

impl ColorVertex {
    pub const LAYOUT: VertexLayout = VertexLayout {
        stride: std::mem::size_of::<ColorVertex>() as u64,
        attributes: &[
            VertexAttributeDesc {
                format: VertexAttributeFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            VertexAttributeDesc {
                format: VertexAttributeFormat::Float32x4,
                offset: 12,
                shader_location: 1,
            },
        ],
    };
}

/// Vertex attribute format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexAttributeFormat {
    Float32x2,
    Float32x3,
    Float32x4,
}

impl VertexAttributeFormat {
    pub fn to_wgpu(self) -> wgpu::VertexFormat {
        match self {
            Self::Float32x2 => wgpu::VertexFormat::Float32x2,
            Self::Float32x3 => wgpu::VertexFormat::Float32x3,
            Self::Float32x4 => wgpu::VertexFormat::Float32x4,
        }
    }
}

/// Description of a single vertex attribute in a layout.
#[derive(Debug, Clone, Copy)]
pub struct VertexAttributeDesc {
    pub format: VertexAttributeFormat,
    pub offset: u64,
    pub shader_location: u32,
}

/// Description of a vertex buffer layout.
#[derive(Debug, Clone, Copy)]
pub struct VertexLayout {
    pub stride: u64,
    pub attributes: &'static [VertexAttributeDesc],
}

/// Index format for meshes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IndexFormat {
    Uint16,
    Uint32,
}

impl IndexFormat {
    pub fn to_wgpu(self) -> wgpu::IndexFormat {
        match self {
            Self::Uint16 => wgpu::IndexFormat::Uint16,
            Self::Uint32 => wgpu::IndexFormat::Uint32,
        }
    }
}

/// CPU-side mesh data. Once uploaded to the GPU, a `GpuMesh` is created.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshData {
    /// Raw vertex data as bytes (type-erased for flexibility).
    #[serde(skip)]
    pub vertex_data: Vec<u8>,
    /// Number of vertices.
    pub vertex_count: u32,
    /// Optional index data.
    #[serde(skip)]
    pub index_data: Option<Vec<u8>>,
    /// Number of indices (0 if no index buffer).
    pub index_count: u32,
    /// Index format.
    pub index_format: IndexFormat,
    /// Local-space bounding box.
    pub bounds: Aabb,
}

impl Default for MeshData {
    fn default() -> Self {
        Self {
            vertex_data: Vec::new(),
            vertex_count: 0,
            index_data: None,
            index_count: 0,
            index_format: IndexFormat::Uint32,
            bounds: Aabb::new(Vec3::ZERO, Vec3::ZERO),
        }
    }
}

impl MeshData {
    /// Create a mesh from typed vertices with u32 indices.
    pub fn from_vertices<V: bytemuck::Pod>(vertices: &[V], indices: &[u32]) -> Self {
        let bounds = Self::compute_bounds_from_positions(vertices);
        Self {
            vertex_data: bytemuck::cast_slice(vertices).to_vec(),
            vertex_count: vertices.len() as u32,
            index_data: Some(bytemuck::cast_slice(indices).to_vec()),
            index_count: indices.len() as u32,
            index_format: IndexFormat::Uint32,
            bounds,
        }
    }

    /// Create a mesh from typed vertices without indices.
    pub fn from_vertices_only<V: bytemuck::Pod>(vertices: &[V]) -> Self {
        let bounds = Self::compute_bounds_from_positions(vertices);
        Self {
            vertex_data: bytemuck::cast_slice(vertices).to_vec(),
            vertex_count: vertices.len() as u32,
            index_data: None,
            index_count: 0,
            index_format: IndexFormat::Uint32,
            bounds,
        }
    }

    /// Compute AABB by treating the first 3 floats of each vertex as position.
    fn compute_bounds_from_positions<V: bytemuck::Pod>(vertices: &[V]) -> Aabb {
        if vertices.is_empty() {
            return Aabb::new(Vec3::ZERO, Vec3::ZERO);
        }

        let stride = std::mem::size_of::<V>();
        if stride < 12 {
            return Aabb::new(Vec3::ZERO, Vec3::ZERO);
        }

        let bytes = bytemuck::cast_slice::<V, u8>(vertices);
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);

        for i in 0..vertices.len() {
            let offset = i * stride;
            let pos: [f32; 3] = [
                f32::from_le_bytes([
                    bytes[offset],
                    bytes[offset + 1],
                    bytes[offset + 2],
                    bytes[offset + 3],
                ]),
                f32::from_le_bytes([
                    bytes[offset + 4],
                    bytes[offset + 5],
                    bytes[offset + 6],
                    bytes[offset + 7],
                ]),
                f32::from_le_bytes([
                    bytes[offset + 8],
                    bytes[offset + 9],
                    bytes[offset + 10],
                    bytes[offset + 11],
                ]),
            ];
            min = min.min(Vec3::from(pos));
            max = max.max(Vec3::from(pos));
        }

        Aabb::new(min, max)
    }

    /// Generate a unit cube mesh.
    pub fn cube() -> Self {
        #[rustfmt::skip]
        let vertices = vec![
            // Front face
            Vertex { position: [-0.5, -0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5,  0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [1.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [-0.5,  0.5,  0.5], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            // Back face
            Vertex { position: [ 0.5, -0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [0.0, 1.0], tangent: [-1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [-0.5, -0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [1.0, 1.0], tangent: [-1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [-0.5,  0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [1.0, 0.0], tangent: [-1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5,  0.5, -0.5], normal: [0.0, 0.0, -1.0], uv: [0.0, 0.0], tangent: [-1.0, 0.0, 0.0, 1.0] },
            // Right face
            Vertex { position: [ 0.5, -0.5,  0.5], normal: [1.0, 0.0, 0.0], uv: [0.0, 1.0], tangent: [0.0, 0.0, -1.0, 1.0] },
            Vertex { position: [ 0.5, -0.5, -0.5], normal: [1.0, 0.0, 0.0], uv: [1.0, 1.0], tangent: [0.0, 0.0, -1.0, 1.0] },
            Vertex { position: [ 0.5,  0.5, -0.5], normal: [1.0, 0.0, 0.0], uv: [1.0, 0.0], tangent: [0.0, 0.0, -1.0, 1.0] },
            Vertex { position: [ 0.5,  0.5,  0.5], normal: [1.0, 0.0, 0.0], uv: [0.0, 0.0], tangent: [0.0, 0.0, -1.0, 1.0] },
            // Left face
            Vertex { position: [-0.5, -0.5, -0.5], normal: [-1.0, 0.0, 0.0], uv: [0.0, 1.0], tangent: [0.0, 0.0, 1.0, 1.0] },
            Vertex { position: [-0.5, -0.5,  0.5], normal: [-1.0, 0.0, 0.0], uv: [1.0, 1.0], tangent: [0.0, 0.0, 1.0, 1.0] },
            Vertex { position: [-0.5,  0.5,  0.5], normal: [-1.0, 0.0, 0.0], uv: [1.0, 0.0], tangent: [0.0, 0.0, 1.0, 1.0] },
            Vertex { position: [-0.5,  0.5, -0.5], normal: [-1.0, 0.0, 0.0], uv: [0.0, 0.0], tangent: [0.0, 0.0, 1.0, 1.0] },
            // Top face
            Vertex { position: [-0.5,  0.5,  0.5], normal: [0.0, 1.0, 0.0], uv: [0.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5,  0.5,  0.5], normal: [0.0, 1.0, 0.0], uv: [1.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5,  0.5, -0.5], normal: [0.0, 1.0, 0.0], uv: [1.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [-0.5,  0.5, -0.5], normal: [0.0, 1.0, 0.0], uv: [0.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            // Bottom face
            Vertex { position: [-0.5, -0.5, -0.5], normal: [0.0, -1.0, 0.0], uv: [0.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5, -0.5], normal: [0.0, -1.0, 0.0], uv: [1.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5,  0.5], normal: [0.0, -1.0, 0.0], uv: [1.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [-0.5, -0.5,  0.5], normal: [0.0, -1.0, 0.0], uv: [0.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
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

        Self::from_vertices(&vertices, &indices)
    }

    /// Generate a unit quad in the XY plane.
    pub fn quad() -> Self {
        let vertices = vec![
            Vertex { position: [-0.5, -0.5, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5, -0.5, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 1.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [ 0.5,  0.5, 0.0], normal: [0.0, 0.0, 1.0], uv: [1.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
            Vertex { position: [-0.5,  0.5, 0.0], normal: [0.0, 0.0, 1.0], uv: [0.0, 0.0], tangent: [1.0, 0.0, 0.0, 1.0] },
        ];
        let indices = vec![0, 1, 2, 2, 3, 0];
        Self::from_vertices(&vertices, &indices)
    }
}

/// A handle referencing a mesh stored in the renderer's mesh storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MeshHandle(pub u64);

/// MeshRenderer component — attaches a mesh and material to an entity for rendering.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MeshRenderer {
    /// Handle to the mesh data.
    pub mesh: MeshHandle,
    /// Name of the material to use.
    pub material: String,
    /// Whether this object is visible.
    pub visible: bool,
    /// Whether this object casts shadows.
    pub cast_shadows: bool,
    /// Whether this object receives shadows.
    pub receive_shadows: bool,
}

impl Default for MeshRenderer {
    fn default() -> Self {
        Self {
            mesh: MeshHandle(0),
            material: String::new(),
            visible: true,
            cast_shadows: true,
            receive_shadows: true,
        }
    }
}

impl Component for MeshRenderer {}

impl MeshRenderer {
    pub fn new(mesh: MeshHandle, material: impl Into<String>) -> Self {
        Self {
            mesh,
            material: material.into(),
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertex_layout_matches_size() {
        assert_eq!(std::mem::size_of::<Vertex>(), 48); // 3+3+2+4 = 12 floats * 4 bytes
        assert_eq!(Vertex::LAYOUT.stride, 48);
        assert_eq!(Vertex::LAYOUT.attributes.len(), 4);
    }

    #[test]
    fn position_vertex_layout() {
        assert_eq!(std::mem::size_of::<PositionVertex>(), 12);
        assert_eq!(PositionVertex::LAYOUT.stride, 12);
        assert_eq!(PositionVertex::LAYOUT.attributes.len(), 1);
    }

    #[test]
    fn color_vertex_layout() {
        assert_eq!(std::mem::size_of::<ColorVertex>(), 28);
        assert_eq!(ColorVertex::LAYOUT.stride, 28);
        assert_eq!(ColorVertex::LAYOUT.attributes.len(), 2);
    }

    #[test]
    fn cube_mesh_has_correct_counts() {
        let cube = MeshData::cube();
        assert_eq!(cube.vertex_count, 24); // 6 faces * 4 vertices
        assert_eq!(cube.index_count, 36);  // 6 faces * 2 triangles * 3 indices
    }

    #[test]
    fn cube_mesh_has_valid_bounds() {
        let cube = MeshData::cube();
        assert!((cube.bounds.min.x - (-0.5)).abs() < 1e-5);
        assert!((cube.bounds.max.x - 0.5).abs() < 1e-5);
        assert!((cube.bounds.min.y - (-0.5)).abs() < 1e-5);
        assert!((cube.bounds.max.y - 0.5).abs() < 1e-5);
    }

    #[test]
    fn quad_mesh_has_correct_counts() {
        let quad = MeshData::quad();
        assert_eq!(quad.vertex_count, 4);
        assert_eq!(quad.index_count, 6);
    }

    #[test]
    fn mesh_renderer_component() {
        let renderer = MeshRenderer::new(MeshHandle(42), "pbr_standard");
        assert_eq!(renderer.mesh, MeshHandle(42));
        assert_eq!(renderer.material, "pbr_standard");
        assert!(renderer.visible);
        assert!(renderer.cast_shadows);
    }

    #[test]
    fn mesh_renderer_serialization() {
        let renderer = MeshRenderer::new(MeshHandle(1), "metal");
        let json = serde_json::to_string(&renderer).unwrap();
        let deserialized: MeshRenderer = serde_json::from_str(&json).unwrap();
        assert_eq!(renderer, deserialized);
    }
}
