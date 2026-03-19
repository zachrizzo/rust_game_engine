use super::Voxel;
use super::VoxelMaterial;
use super::chunk::{ChunkMesh, VoxelChunk, VoxelVertex};

struct Face {
    normal: [f32; 3],
    vertices: [[f32; 3]; 4],
}

const FACES: [Face; 6] = [
    // +X
    Face {
        normal: [1.0, 0.0, 0.0],
        vertices: [
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 1.0],
        ],
    },
    // -X
    Face {
        normal: [-1.0, 0.0, 0.0],
        vertices: [
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
        ],
    },
    // +Y
    Face {
        normal: [0.0, 1.0, 0.0],
        vertices: [
            [0.0, 1.0, 0.0],
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
        ],
    },
    // -Y
    Face {
        normal: [0.0, -1.0, 0.0],
        vertices: [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
        ],
    },
    // +Z
    Face {
        normal: [0.0, 0.0, 1.0],
        vertices: [
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
    },
    // -Z
    Face {
        normal: [0.0, 0.0, -1.0],
        vertices: [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
        ],
    },
];

const NEIGHBOR_OFFSETS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Mesh a chunk with neighbor awareness to eliminate seams at chunk boundaries.
/// `get_world_voxel` should return the voxel at world coordinates (handles cross-chunk lookups).
/// `voxel_scale` converts voxel-space positions to world-space (meters).
pub fn mesh_chunk_blocky_with_neighbors(
    chunk: &VoxelChunk,
    materials: &[VoxelMaterial],
    get_world_voxel: impl Fn(i32, i32, i32) -> Voxel,
    voxel_scale: f32,
    original_chunk_resolution: usize,
) -> ChunkMesh {
    let mut mesh = ChunkMesh::new();
    let cs = chunk.resolution() as i32;
    // Use the original (pre-downsample) resolution for world-space base so that
    // LOD-downsampled chunks still map to the correct world coordinates.
    let ocs = original_chunk_resolution as i32;
    let base_x = chunk.position.x * ocs;
    let base_y = chunk.position.y * ocs;
    let base_z = chunk.position.z * ocs;

    for x in 0..cs as usize {
        for y in 0..cs as usize {
            for z in 0..cs as usize {
                let voxel = chunk.get_voxel(x, y, z);
                if voxel.is_air() {
                    continue;
                }

                let color = materials
                    .get(voxel.material.0 as usize)
                    .map(|m| m.color)
                    .unwrap_or([1.0, 0.0, 1.0]);

                let wx = base_x + x as i32;
                let wy = base_y + y as i32;
                let wz = base_z + z as i32;

                for (face_idx, offset) in NEIGHBOR_OFFSETS.iter().enumerate() {
                    // Check neighbor using WORLD coordinates (crosses chunk boundaries)
                    let neighbor = get_world_voxel(wx + offset[0], wy + offset[1], wz + offset[2]);

                    if !neighbor.is_air() {
                        continue; // neighbor is solid — don't draw this face
                    }

                    let face = &FACES[face_idx];
                    let base_idx = mesh.vertices.len() as u32;

                    for vert_pos in &face.vertices {
                        mesh.vertices.push(VoxelVertex {
                            position: [
                                (wx as f32 + vert_pos[0]) * voxel_scale,
                                (wy as f32 + vert_pos[1]) * voxel_scale,
                                (wz as f32 + vert_pos[2]) * voxel_scale,
                            ],
                            normal: face.normal,
                            color,
                            material_id: voxel.material.0 as u32,
                        });
                    }

                    mesh.indices.push(base_idx);
                    mesh.indices.push(base_idx + 1);
                    mesh.indices.push(base_idx + 2);
                    mesh.indices.push(base_idx);
                    mesh.indices.push(base_idx + 2);
                    mesh.indices.push(base_idx + 3);
                }
            }
        }
    }

    mesh
}

/// Legacy function without neighbor awareness (for backward compatibility).
pub fn mesh_chunk_blocky(chunk: &VoxelChunk, materials: &[VoxelMaterial]) -> ChunkMesh {
    mesh_chunk_blocky_with_neighbors(
        chunk,
        materials,
        |_x, _y, _z| Voxel::air(),
        1.0,
        chunk.resolution(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::VoxelMaterialId;
    use crate::voxel::default_materials;

    #[test]
    fn test_blocky_meshing_uses_runtime_resolution_for_world_offset() {
        let mut chunk = VoxelChunk::with_resolution(glam::IVec3::new(1, 0, 0), 4);
        chunk.set_voxel(0, 0, 0, Voxel::solid(VoxelMaterialId::STONE));

        let materials = default_materials();
        let mesh =
            mesh_chunk_blocky_with_neighbors(&chunk, &materials, |_x, _y, _z| Voxel::air(), 1.0, chunk.resolution());
        assert!(!mesh.vertices.is_empty());

        let min_x = mesh
            .vertices
            .iter()
            .map(|v| v.position[0])
            .fold(f32::INFINITY, f32::min);
        assert!(
            (min_x - 4.0).abs() < 1e-6,
            "expected chunk world offset to use runtime resolution (4), got {}",
            min_x
        );
    }
}
