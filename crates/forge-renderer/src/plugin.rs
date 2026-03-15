//! RenderPlugin — registers mesh upload and render systems.

use crate::gpu_mesh::GpuMeshStorage;
use forge_app::{App, Plugin};

pub struct RenderPlugin;

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(GpuMeshStorage::new());

        // Mesh upload runs before rendering.
        app.add_system_to_stage(
            forge_ecs::stage_label::PRE_UPDATE,
            crate::gpu_mesh::mesh_upload_system,
        );

        // Render system runs after all updates.
        app.add_system_to_stage(
            forge_ecs::stage_label::POST_UPDATE,
            crate::render_system::render_system,
        );
    }
}
