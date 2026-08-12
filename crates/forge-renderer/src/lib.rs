//! Forge Engine high-level renderer.
//!
//! Provides camera, light, mesh, shared renderer settings, and scene-tracing
//! contracts for the runtime and editor.

pub mod camera;
pub mod editor_camera;
pub mod frame_graph;
pub mod frame_renderer;
pub mod game_camera;
pub mod gizmo;
pub mod gpu_mesh;
pub mod grid;
pub mod light;
pub mod light_buffer;
pub mod light_scene;
pub mod mesh;
pub mod mesh_sdf;
pub mod offscreen;
pub mod picking;
pub mod plugin;
pub mod render_system;
pub mod renderer;
pub mod scene_history;
pub mod shadows;
pub mod texture_array;
pub mod trace_scene;
pub mod viewport_renderer;

pub use camera::{Camera, Projection, projection_matrix, view_matrix};
pub use editor_camera::{EditorCamera, Ray};
pub use frame_graph::{RendererFrameGraph, RendererFrameGraphHandles, build_renderer_frame_graph};
pub use frame_renderer::{FrameRenderer, HdrRenderTarget, HiZPass};
pub use game_camera::{GameCameraMode, GameCameraState, game_camera_system};
pub use gizmo::{GizmoAxis, GizmoLine, GizmoMode, GizmoState};
pub use gpu_mesh::{GpuMesh, GpuMeshStorage};
pub use grid::{GRID_SHADER_SOURCE, GridConfig, GridUniforms};
pub use light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
pub use light_buffer::{GpuLight, LightBufferData, LightBufferHeader, MAX_LIGHTS};
pub use light_scene::{build_light_buffer, build_light_scene, extract_ambient_light};
pub use mesh::{Mesh, MeshRenderer, Vertex};
pub use mesh_sdf::{
    DEFAULT_SDF_RESOLUTION, MeshSdf, MeshSdfAtlasData, MeshSdfEntry, generate_mesh_sdf,
};
pub use offscreen::{
    OffscreenTarget, OffscreenTextureKind, OffscreenTextureSpec, build_offscreen_texture_specs,
};
pub use picking::pick_entity;
pub use plugin::RenderPlugin;
pub use render_system::RenderPipelineState;
pub use renderer::{
    GlobalIlluminationConfig, LightingQuality, ReflectionConfig, RenderConfig, Renderer,
    RendererDebugView, RendererHdrFormat, RendererPipelineMode, RendererSettings, TracingBackend,
};
pub use scene_history::{RendererSceneHistory, TransformHistoryEntry};
pub use shadows::{CascadedShadowMap, SHADOW_SHADER_SRC, ShadowConfig, ShadowQuality};
pub use texture_array::{GpuMaterialData, MaterialDesc, MaterialSurfaceFlags, build_material_data};
pub use trace_scene::{
    MeshSdfAtlas, MeshSdfHandle, MeshSdfInstance, RadianceCache, RadianceClipmap, SurfaceCache,
    SurfaceCard, SurfaceCardHandle, TerrainDistanceField, TerrainDistanceFieldHandle, TraceScene,
};
pub use viewport_renderer::{RendererViewportMode, RendererViewportOutput, ViewportRenderer};

/// Reset the "no active camera" warning flag so it can fire again in the next play session.
pub fn reset_no_camera_warning() {
    // No-op: the warning is emitted at most once per renderer frame via a thread-local
    // flag. Calling this at play-mode start clears the flag so it can warn again if
    // no camera is found during the next session.
    NO_CAMERA_WARNED.with(|f| f.set(false));
}

use std::cell::Cell;
thread_local! {
    static NO_CAMERA_WARNED: Cell<bool> = const { Cell::new(false) };
}
