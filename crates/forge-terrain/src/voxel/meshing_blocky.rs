use super::chunk::{ChunkMesh, VoxelChunk, VoxelVertex, CHUNK_SIZE};
use super::VoxelMaterial;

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

pub fn mesh_chunk_blocky(chunk: &VoxelChunk, materials: &[VoxelMaterial]) -> ChunkMesh {
    let mut mesh = ChunkMesh::new();
    let cs = CHUNK_SIZE as i32;

    for x in 0..CHUNK_SIZE {
        for y in 0..CHUNK_SIZE {
            for z in 0..CHUNK_SIZE {
                let voxel = chunk.get_voxel(x, y, z);
                if voxel.is_air() {
                    continue;
                }

                let color = materials
                    .get(voxel.material.0 as usize)
                    .map(|m| m.color)
                    .unwrap_or([1.0, 0.0, 1.0]);

                let world_x =
                    chunk.position.x as f32 * CHUNK_SIZE as f32 + x as f32;
                let world_y =
                    chunk.position.y as f32 * CHUNK_SIZE as f32 + y as f32;
                let world_z =
                    chunk.position.z as f32 * CHUNK_SIZE as f32 + z as f32;

                for (face_idx, offset) in NEIGHBOR_OFFSETS.iter().enumerate() {
                    let nx = x as i32 + offset[0];
                    let ny = y as i32 + offset[1];
                    let nz = z as i32 + offset[2];

                    let neighbor_is_air = if nx < 0
                        || ny < 0
                        || nz < 0
                        || nx >= cs
                        || ny >= cs
                        || nz >= cs
                    {
                        true
                    } else {
                        chunk
                            .get_voxel(nx as usize, ny as usize, nz as usize)
                            .is_air()
                    };

                    if !neighbor_is_air {
                        continue;
                    }

                    let face = &FACES[face_idx];
                    let base_idx = mesh.vertices.len() as u32;

                    for vert_pos in &face.vertices {
                        mesh.vertices.push(VoxelVertex {
                            position: [
                                world_x + vert_pos[0],
                                world_y + vert_pos[1],
                                world_z + vert_pos[2],
                            ],
                            normal: face.normal,
                            color,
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
