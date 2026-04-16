use forge_core::{ForgeError, ForgeResult};
use forge_renderer::mesh::{Mesh, Vertex};

/// Load a .glb or .gltf file and extract the first mesh.
pub fn load_gltf(path: &std::path::Path) -> ForgeResult<Mesh> {
    let path_str = path.display().to_string();
    let (document, buffers, _) =
        gltf::import(path).map_err(|e| ForgeError::asset_load_failed(&path_str, e))?;

    for mesh in document.meshes() {
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));

            let positions: Vec<[f32; 3]> = reader
                .read_positions()
                .ok_or_else(|| ForgeError::asset_load_failed(&path_str, MissingPositionData))?
                .collect();
            let normals: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|n| n.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
            let tex_coords: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|t| t.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);

            let vertices: Vec<Vertex> = positions
                .iter()
                .enumerate()
                .map(|(i, pos)| Vertex {
                    position: *pos,
                    normal: normals[i],
                    uv: tex_coords[i],
                })
                .collect();

            let indices: Vec<u32> = reader
                .read_indices()
                .map(|idx| idx.into_u32().collect())
                .unwrap_or_else(|| (0..vertices.len() as u32).collect());

            return Ok(Mesh { vertices, indices });
        }
    }

    Err(ForgeError::asset_load_failed(&path_str, NoMeshesFound))
}

/// Sentinel error for missing position data in a glTF primitive.
#[derive(Debug)]
struct MissingPositionData;
impl std::fmt::Display for MissingPositionData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No position data in mesh")
    }
}
impl std::error::Error for MissingPositionData {}

/// Sentinel error for glTF files containing no meshes.
#[derive(Debug)]
struct NoMeshesFound;
impl std::fmt::Display for NoMeshesFound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("No meshes found in glTF file")
    }
}
impl std::error::Error for NoMeshesFound {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal valid GLB (Binary glTF) containing a single triangle.
    fn make_triangle_glb() -> Vec<u8> {
        // 3 vertices: positions only (no normals/UVs — loader should fill defaults).
        // Positions: (0,0,0), (1,0,0), (0,1,0)
        let positions: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        // Indices: 0, 1, 2 (u16 for compact size)
        let indices: [u16; 3] = [0, 1, 2];

        // Binary buffer: positions then indices (with padding for alignment).
        let pos_bytes: Vec<u8> = positions
            .iter()
            .flat_map(|p| p.iter().flat_map(|f| f.to_le_bytes()))
            .collect();
        let idx_bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        // Pad idx_bytes to 4-byte alignment.
        let mut bin_data = Vec::new();
        bin_data.extend_from_slice(&pos_bytes); // 36 bytes
        bin_data.extend_from_slice(&idx_bytes); // 6 bytes
        // Pad to 4-byte alignment.
        while bin_data.len() % 4 != 0 {
            bin_data.push(0);
        }

        let pos_min = [0.0f32, 0.0, 0.0];
        let pos_max = [1.0f32, 1.0, 0.0];

        let json_str = format!(
            r#"{{
  "asset": {{ "version": "2.0" }},
  "buffers": [{{ "byteLength": {} }}],
  "bufferViews": [
    {{ "buffer": 0, "byteOffset": 0, "byteLength": 36, "target": 34962 }},
    {{ "buffer": 0, "byteOffset": 36, "byteLength": 6, "target": 34963 }}
  ],
  "accessors": [
    {{ "bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "max": [{}, {}, {}], "min": [{}, {}, {}] }},
    {{ "bufferView": 1, "componentType": 5123, "count": 3, "type": "SCALAR", "max": [2], "min": [0] }}
  ],
  "meshes": [{{
    "primitives": [{{ "attributes": {{ "POSITION": 0 }}, "indices": 1 }}]
  }}],
  "nodes": [{{ "mesh": 0 }}],
  "scenes": [{{ "nodes": [0] }}],
  "scene": 0
}}"#,
            bin_data.len(),
            pos_max[0],
            pos_max[1],
            pos_max[2],
            pos_min[0],
            pos_min[1],
            pos_min[2]
        );

        // Pad JSON to 4-byte alignment with spaces (GLB spec).
        let mut json_bytes = json_str.into_bytes();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }

        // GLB structure: header (12) + JSON chunk (8 + json_len) + BIN chunk (8 + bin_len)
        let json_chunk_len = json_bytes.len() as u32;
        let bin_chunk_len = bin_data.len() as u32;
        let total_len = 12 + 8 + json_chunk_len + 8 + bin_chunk_len;

        let mut glb = Vec::with_capacity(total_len as usize);

        // GLB Header
        glb.extend_from_slice(b"glTF"); // magic
        glb.extend_from_slice(&2u32.to_le_bytes()); // version
        glb.extend_from_slice(&total_len.to_le_bytes()); // length

        // JSON chunk
        glb.extend_from_slice(&json_chunk_len.to_le_bytes()); // chunk length
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes()); // chunk type: JSON
        glb.extend_from_slice(&json_bytes);

        // BIN chunk
        glb.extend_from_slice(&bin_chunk_len.to_le_bytes()); // chunk length
        glb.extend_from_slice(&0x004E4942u32.to_le_bytes()); // chunk type: BIN
        glb.extend_from_slice(&bin_data);

        glb
    }

    #[test]
    fn load_triangle_glb() {
        let dir = std::env::temp_dir().join("forge_gltf_test");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("triangle.glb");

        std::fs::write(&path, make_triangle_glb()).unwrap();

        let mesh = load_gltf(&path).unwrap();
        assert_eq!(mesh.vertices.len(), 3, "triangle should have 3 vertices");
        assert_eq!(mesh.indices.len(), 3, "triangle should have 3 indices");

        // Check positions.
        assert_eq!(mesh.vertices[0].position, [0.0, 0.0, 0.0]);
        assert_eq!(mesh.vertices[1].position, [1.0, 0.0, 0.0]);
        assert_eq!(mesh.vertices[2].position, [0.0, 1.0, 0.0]);

        // Normals should be default [0,1,0] since we provided none.
        for v in &mesh.vertices {
            assert_eq!(v.normal, [0.0, 1.0, 0.0]);
        }

        // UVs should be default [0,0] since we provided none.
        for v in &mesh.vertices {
            assert_eq!(v.uv, [0.0, 0.0]);
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_nonexistent_gltf_returns_error() {
        let result = load_gltf(std::path::Path::new("/nonexistent/model.glb"));
        assert!(result.is_err());
    }
}
