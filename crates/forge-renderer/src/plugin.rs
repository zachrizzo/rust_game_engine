//! RenderPlugin — registers shared renderer resources and systems.

use forge_app::{App, Plugin};
use forge_observe::ObserveRegistry;
use forge_postprocess::PostProcessConfig;

use crate::gpu_mesh::GpuMeshStorage;
use crate::material_registry::MaterialRegistry;
use crate::renderer::{
    GlobalIlluminationConfig, ReflectionConfig, RenderConfig, Renderer, RendererSettings,
};
use crate::scene_history::RendererSceneHistory;
use crate::shadows::ShadowConfig;
use crate::trace_scene::TraceScene;
use crate::viewport_renderer::RendererViewportOutput;

pub struct RenderPlugin;

/// Register all renderer `Component + Serialize` types into an [`ObserveRegistry`].
///
/// Called automatically by [`RenderPlugin::build`] when an `ObserveRegistry`
/// resource is present.  Extracted as a free function so tests can exercise the
/// registration list without constructing a GPU device.
pub fn register_renderer_observers(reg: &mut ObserveRegistry) {
    reg.register::<crate::camera::Camera>("Camera");
    reg.register::<crate::mesh::MeshRenderer>("MeshRenderer");
    reg.register::<crate::light::DirectionalLight>("DirectionalLight");
    reg.register::<crate::light::PointLight>("PointLight");
    reg.register::<crate::light::SpotLight>("SpotLight");
    reg.register::<crate::light::AmbientLight>("AmbientLight");
}

impl Plugin for RenderPlugin {
    fn build(&self, app: &mut App) {
        let render_config = RenderConfig::default();

        app.insert_resource(GpuMeshStorage::new());
        app.insert_resource(Renderer::new(render_config.clone()));
        app.insert_resource(render_config.clone());
        app.insert_resource(RendererSettings::default());
        app.insert_resource(MaterialRegistry::default());
        app.insert_resource(ShadowConfig::default());
        app.insert_resource(PostProcessConfig::default());
        app.insert_resource(GlobalIlluminationConfig::default());
        app.insert_resource(ReflectionConfig::default());
        app.insert_resource(RendererSceneHistory::default());
        app.insert_resource(RendererViewportOutput::SurfaceBacked {
            width: render_config.width,
            height: render_config.height,
        });
        app.insert_resource(TraceScene::default());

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

        // Register renderer components into ObserveRegistry so every game that
        // uses RenderPlugin gets Camera/MeshRenderer/Light components tracked
        // automatically without any per-game registration boilerplate.
        if let Some(reg) = app.world_mut().resource_mut::<ObserveRegistry>() {
            register_renderer_observers(reg);
        }
    }
}
