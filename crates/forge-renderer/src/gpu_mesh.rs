//! GPU-side mesh storage and upload.

use std::collections::HashMap;
use wgpu::util::DeviceExt;

use crate::mesh::{Mesh, MeshRenderer, Vertex};
use forge_ecs::{QueryState, World};
use forge_render_backend::GpuContext;

/// A mesh that has been uploaded to the GPU.
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub num_indices: u32,
}

/// Storage for all uploaded GPU meshes, keyed by name.
pub struct GpuMeshStorage {
    pub meshes: HashMap<String, GpuMesh>,
    pub cpu_meshes: HashMap<String, Mesh>,
}

impl GpuMeshStorage {
    pub fn new() -> Self {
        Self {
            meshes: HashMap::new(),
            cpu_meshes: HashMap::new(),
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

/// System that queries MeshRenderers and uploads missing meshes (cube/plane/sphere primitives).
pub fn mesh_upload_system(world: &mut World) {
    // Collect mesh names that need uploading.
    let mut needed: Vec<String> = Vec::new();
    {
        let mut query = QueryState::<&MeshRenderer>::new(world);
        query.for_each(world, |mr| {
            needed.push(mr.mesh.clone());
        });
    }

    // Check which ones are already uploaded.
    let already_uploaded: Vec<String> = {
        match world.resource::<GpuMeshStorage>() {
            Some(storage) => storage.meshes.keys().cloned().collect(),
            None => return,
        }
    };

    let gpu_ctx = match world.resource::<GpuContext>() {
        Some(ctx) => ctx,
        None => return,
    };
    let device = &gpu_ctx.device;

    let mut new_meshes: Vec<(String, GpuMesh, Mesh)> = Vec::new();

    for name in &needed {
        if already_uploaded.contains(name) {
            continue;
        }
        // Check if we already queued it this frame.
        if new_meshes.iter().any(|(n, _, _)| n == name) {
            continue;
        }

        let cpu_mesh = match name.as_str() {
            "cube" => Some(Mesh::cube()),
            "plane" => Some(Mesh::plane(10.0)),
            "sphere" => Some(Mesh::sphere(32, 16)),
            _ => None,
        };

        if let Some(mesh) = cpu_mesh {
            let gpu_mesh = upload_mesh(device, &mesh, name);
            new_meshes.push((name.clone(), gpu_mesh, mesh));
        }
    }

    // Insert new meshes into storage.
    if !new_meshes.is_empty() {
        if let Some(storage) = world.resource_mut::<GpuMeshStorage>() {
            for (name, gpu_mesh, cpu_mesh) in new_meshes {
                storage.meshes.insert(name.clone(), gpu_mesh);
                storage.cpu_meshes.insert(name, cpu_mesh);
            }
        }
    }
}
