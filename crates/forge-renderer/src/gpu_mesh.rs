//! GPU-side mesh storage and upload.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use wgpu::util::DeviceExt;

use crate::mesh::{Mesh, MeshRenderer, Vertex, builtin_mesh};
use forge_ecs::{QueryState, World};
use forge_render_backend::GpuContext;

/// A mesh that has been uploaded to the GPU.
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub num_indices: u32,
}

/// Storage for all uploaded GPU meshes, keyed by name.
#[derive(Default)]
pub struct GpuMeshStorage {
    pub meshes: HashMap<String, GpuMesh>,
    pub cpu_meshes: HashMap<String, Mesh>,
    dynamic_meshes: HashSet<String>,
    stale_gpu_meshes: HashSet<String>,
}

impl GpuMeshStorage {
    pub fn new() -> Self {
        Self::default()
    }

    /// Insert or replace a runtime mesh using the same name referenced by
    /// `MeshRenderer`.
    ///
    /// Any previously uploaded GPU mesh is kept (and keeps rendering) until
    /// `mesh_upload_system` uploads the replacement — removing it here would
    /// leave the mesh invisible for the frames in between.
    pub fn insert_dynamic_mesh(&mut self, name: impl Into<String>, mesh: Mesh) {
        let name = name.into();
        self.cpu_meshes.insert(name.clone(), mesh);
        self.dynamic_meshes.insert(name.clone());
        self.stale_gpu_meshes.insert(name);
    }

    /// Remove a runtime mesh and any uploaded GPU copy for the same key.
    pub fn remove_dynamic_mesh(&mut self, name: &str) -> bool {
        if !self.dynamic_meshes.remove(name) {
            return false;
        }

        self.cpu_meshes.remove(name);
        self.meshes.remove(name);
        self.stale_gpu_meshes.remove(name);
        true
    }

    pub fn contains_cpu_mesh(&self, name: &str) -> bool {
        self.cpu_meshes.contains_key(name)
    }

    pub fn contains_dynamic_mesh(&self, name: &str) -> bool {
        self.dynamic_meshes.contains(name)
    }

    pub fn needs_upload(&self, name: &str) -> bool {
        self.dynamic_meshes.contains(name)
            && self.cpu_meshes.contains_key(name)
            && (!self.meshes.contains_key(name) || self.stale_gpu_meshes.contains(name))
    }

    fn dynamic_cpu_mesh(&self, name: &str) -> Option<Mesh> {
        if self.dynamic_meshes.contains(name) {
            self.cpu_meshes.get(name).cloned()
        } else {
            None
        }
    }
}

impl Vertex {
    const ATTRS: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];

    pub fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRS,
        }
    }
}

/// Upload a CPU Mesh to the GPU, returning a GpuMesh.
pub fn upload_mesh(device: &wgpu::Device, mesh: &Mesh, label: &str) -> GpuMesh {
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_vertices")),
        contents: bytemuck::cast_slice(&mesh.vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });

    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(&format!("{label}_indices")),
        contents: bytemuck::cast_slice(&mesh.indices),
        usage: wgpu::BufferUsages::INDEX,
    });

    GpuMesh {
        vertex_buffer,
        index_buffer,
        num_indices: mesh.indices.len() as u32,
    }
}

fn load_mesh_asset(path: &Path) -> Option<Mesh> {
    let (document, buffers, _) = gltf::import(path).ok()?;

    // Extract the first primitive from the first mesh in the document.
    let primitive = document.meshes().next()?.primitives().next()?;
    let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));

    let positions: Vec<[f32; 3]> = reader.read_positions()?.collect();
    let normals: Vec<[f32; 3]> = reader
        .read_normals()
        .map(|values| values.collect())
        .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()]);
    let tex_coords: Vec<[f32; 2]> = reader
        .read_tex_coords(0)
        .map(|values| values.into_f32().collect())
        .unwrap_or_else(|| vec![[0.0, 0.0]; positions.len()]);

    let vertices: Vec<Vertex> = positions
        .iter()
        .enumerate()
        .map(|(index, position)| Vertex {
            position: *position,
            normal: normals[index],
            uv: tex_coords[index],
        })
        .collect();

    let indices: Vec<u32> = reader
        .read_indices()
        .map(|values| values.into_u32().collect())
        .unwrap_or_else(|| (0..vertices.len() as u32).collect());

    Some(Mesh { vertices, indices })
}

/// System that queries MeshRenderers and uploads missing meshes, including
/// built-in primitives and glTF assets.
pub fn mesh_upload_system(world: &mut World) {
    // Collect the unique mesh names referenced by renderers.
    let mut needed: HashSet<String> = HashSet::new();
    {
        let mut query = QueryState::<&MeshRenderer>::new(world);
        query.for_each(world, |mr| {
            if !needed.contains(mr.mesh.as_str()) {
                needed.insert(mr.mesh.clone());
            }
        });
    }

    // Narrow to meshes that are missing or stale before cloning any CPU data —
    // dynamic meshes (voxel chunks) can be large and this system runs per frame.
    let Some(storage) = world.resource::<GpuMeshStorage>() else {
        return;
    };
    let to_upload: Vec<(String, Option<Mesh>)> = needed
        .into_iter()
        .filter(|name| {
            !storage.meshes.contains_key(name) || storage.stale_gpu_meshes.contains(name)
        })
        .map(|name| {
            let dynamic_cpu = storage.dynamic_cpu_mesh(&name);
            (name, dynamic_cpu)
        })
        .collect();
    if to_upload.is_empty() {
        return;
    }

    let Some(gpu_ctx) = world.resource::<GpuContext>() else {
        return;
    };
    let device = &gpu_ctx.device;

    let mut new_meshes: Vec<(String, GpuMesh, Mesh)> = Vec::new();

    for (name, dynamic_cpu) in to_upload {
        let cpu_mesh = dynamic_cpu.or_else(|| {
            builtin_mesh(&name).or_else(|| {
                let path = Path::new(&name);
                match path.extension().and_then(|ext| ext.to_str()) {
                    Some("gltf") | Some("glb") => load_mesh_asset(path),
                    _ => None,
                }
            })
        });

        if let Some(mesh) = cpu_mesh {
            let gpu_mesh = upload_mesh(device, &mesh, &name);
            new_meshes.push((name, gpu_mesh, mesh));
        }
    }

    // Insert new meshes into storage.
    if !new_meshes.is_empty()
        && let Some(storage) = world.resource_mut::<GpuMeshStorage>()
    {
        for (name, gpu_mesh, cpu_mesh) in new_meshes {
            storage.meshes.insert(name.clone(), gpu_mesh);
            storage.cpu_meshes.insert(name.clone(), cpu_mesh);
            storage.stale_gpu_meshes.remove(&name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_dynamic_mesh_preserves_cpu_mesh_and_marks_gpu_key_stale() {
        let mut storage = GpuMeshStorage::new();
        let name = "runtime/triangle";

        storage.insert_dynamic_mesh(name, test_mesh(1.0));
        storage.stale_gpu_meshes.clear();

        storage.insert_dynamic_mesh(name, test_mesh(2.0));

        let cpu_mesh = storage
            .cpu_meshes
            .get(name)
            .expect("dynamic mesh should keep CPU data");
        assert_eq!(cpu_mesh.vertices[0].position, [2.0, 0.0, 0.0]);
        assert_eq!(cpu_mesh.indices, vec![0, 1, 2]);
        assert!(storage.contains_dynamic_mesh(name));
        assert!(storage.stale_gpu_meshes.contains(name));
        assert!(storage.needs_upload(name));
    }

    #[test]
    fn remove_dynamic_mesh_clears_cpu_dynamic_and_stale_state() {
        let mut storage = GpuMeshStorage::new();
        let name = "runtime/remove-me";

        storage.insert_dynamic_mesh(name, test_mesh(1.0));

        assert!(storage.remove_dynamic_mesh(name));
        assert!(!storage.contains_cpu_mesh(name));
        assert!(!storage.contains_dynamic_mesh(name));
        assert!(!storage.stale_gpu_meshes.contains(name));
        assert!(!storage.needs_upload(name));
        assert!(!storage.remove_dynamic_mesh(name));
    }

    #[test]
    fn builtins_are_not_dynamic_unless_explicitly_inserted() {
        let mut storage = GpuMeshStorage::new();
        let name = "cube";

        storage.cpu_meshes.insert(name.to_string(), Mesh::cube());

        assert!(storage.contains_cpu_mesh(name));
        assert!(!storage.contains_dynamic_mesh(name));
        assert!(!storage.needs_upload(name));

        storage.insert_dynamic_mesh(name, test_mesh(3.0));

        assert!(storage.contains_dynamic_mesh(name));
        assert!(storage.needs_upload(name));
        assert_eq!(
            storage.cpu_meshes[name].vertices[0].position,
            [3.0, 0.0, 0.0]
        );
    }

    fn test_mesh(scale: f32) -> Mesh {
        Mesh {
            vertices: vec![
                Vertex {
                    position: [scale, 0.0, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    uv: [0.0, 0.0],
                },
                Vertex {
                    position: [0.0, scale, 0.0],
                    normal: [0.0, 1.0, 0.0],
                    uv: [1.0, 0.0],
                },
                Vertex {
                    position: [0.0, 0.0, scale],
                    normal: [0.0, 1.0, 0.0],
                    uv: [0.0, 1.0],
                },
            ],
            indices: vec![0, 1, 2],
        }
    }
}
