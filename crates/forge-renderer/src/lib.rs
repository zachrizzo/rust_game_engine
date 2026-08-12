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
pub mod gpu_util;
pub mod light;
pub mod light_buffer;
pub mod light_scene;
pub mod material_registry;
pub mod mesh;
pub mod mesh_sdf;
pub mod offscreen;
pub mod picking;
pub mod plugin;
pub mod render_system;
pub mod renderer;
pub mod scene_history;
pub mod screenshot;
pub mod shadows;
#[cfg(test)]
pub(crate) mod test_utils;
pub mod texture_array;
pub mod trace_scene;
pub mod viewport_renderer;

pub use camera::{
    Camera, DEFAULT_CLEAR_COLOR, DEFAULT_FAR_PLANE, DEFAULT_NEAR_PLANE, Projection,
    forward_from_yaw_pitch, projection_matrix, rotation_from_yaw_pitch, view_matrix,
};
pub use editor_camera::{EditorCamera, Ray};
pub use frame_graph::{RendererFrameGraph, RendererFrameGraphHandles, build_renderer_frame_graph};
pub use frame_renderer::{FrameRenderer, HdrRenderTarget, HiZPass};
pub use game_camera::{
    CameraPlacement, GameCameraMode, GameCameraState, compute_camera_placement, game_camera_system,
    reset_no_camera_warning,
};
pub use gizmo::{GizmoAxis, GizmoLine, GizmoMode, GizmoState};
pub use gpu_mesh::{GpuMesh, GpuMeshStorage};
pub use gpu_util::{
    ADDITIVE_BLEND, ATTACHMENT_USAGE, DEPTH_STENCIL_LESS, DEPTH_STENCIL_LESS_EQUAL,
    LOAD_CLEAR_BLACK, MULTISAMPLE_NONE, compute_workgroups_2d, create_compute_pipeline,
    create_fullscreen_pipeline, create_fullscreen_pipeline_with_blend, create_linear_sampler,
    create_screen_trace_compute_bg, create_screen_trace_compute_bgl, create_single_uniform_bgl,
    create_storage_texture_2d, create_texture_2d, create_texture_sampler_bgl,
    create_texture_sampler_uniform_bg, create_texture_sampler_uniform_bgl, create_uniform_buffer,
    create_uniform_buffer_init, dispatch_compute, fullscreen_color_pass, resize_storage_texture,
    run_fullscreen_pass, texel_copy_mip0, write_uniform,
};
pub use light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
pub use light_buffer::{GpuLight, LightBufferData, LightBufferHeader, MAX_LIGHTS};
pub use light_scene::{build_light_buffer, build_light_scene, extract_ambient_light};
pub use material_registry::{MaterialProperties, MaterialRegistry, builtin_material_properties};
pub use mesh::{Mesh, MeshRenderer, Vertex, builtin_mesh, builtin_mesh_names};
pub use mesh_sdf::{
    DEFAULT_SDF_RESOLUTION, MeshSdf, MeshSdfAtlasData, MeshSdfEntry, generate_mesh_sdf,
};
pub use offscreen::{
    OffscreenTarget, OffscreenTextureKind, OffscreenTextureSpec, build_offscreen_texture_specs,
};
pub use picking::{aabb_from_points, pick_entity};
pub use plugin::{RenderPlugin, register_renderer_observers};
pub use render_system::RenderPipelineState;
pub use renderer::{
    GlobalIlluminationConfig, LightingQuality, ReflectionConfig, RenderConfig, Renderer,
    RendererDebugView, RendererHdrFormat, RendererPipelineMode, RendererSettings, TracingBackend,
};
pub use scene_history::{RendererSceneHistory, TransformHistoryEntry};
pub use screenshot::{ScreenshotError, TargetSize, capture_frame_to_png, encode_rgba_to_png_bytes};
pub use shadows::{CascadedShadowMap, SHADOW_SHADER_SRC, ShadowConfig, ShadowQuality};
pub use texture_array::{GpuMaterialData, MaterialDesc, MaterialSurfaceFlags, build_material_data};
pub use trace_scene::{
    MeshSdfAtlas, MeshSdfHandle, MeshSdfInstance, RadianceCache, RadianceClipmap, SurfaceCache,
    SurfaceCard, SurfaceCardHandle, TerrainDistanceField, TerrainDistanceFieldHandle, TraceScene,
};
pub use viewport_renderer::{RendererViewportMode, RendererViewportOutput, ViewportRenderer};
