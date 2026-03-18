//! Forge Engine high-level renderer.
//!
//! Provides camera, light, and mesh components, a `Renderer` struct,
//! and `RenderConfig` resource for controlling rendering.

pub mod camera;
pub mod editor_camera;
pub mod game_camera;
pub mod gizmo;
pub mod gpu_mesh;
pub mod grid;
pub mod light;
pub mod light_buffer;
pub mod mesh;
pub mod offscreen;
pub mod picking;
pub mod plugin;
pub mod render_system;
pub mod renderer;
pub mod shadows;
pub mod texture_array;

pub use camera::{Camera, Projection, projection_matrix, view_matrix};
pub use editor_camera::{EditorCamera, Ray};
pub use game_camera::{GameCameraMode, GameCameraState, game_camera_system};
pub use gizmo::{GizmoAxis, GizmoLine, GizmoMode, GizmoState};
pub use gpu_mesh::{GpuMesh, GpuMeshStorage};
pub use grid::{GRID_SHADER_SOURCE, GridConfig, GridUniforms};
pub use light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
pub use light_buffer::{GpuLight, LightBufferData, LightBufferHeader, MAX_LIGHTS};
pub use mesh::{Mesh, MeshRenderer, Vertex};
pub use offscreen::OffscreenTarget;
pub use picking::pick_entity;
pub use plugin::RenderPlugin;
pub use render_system::RenderPipelineState;
pub use renderer::{RenderConfig, Renderer};
pub use shadows::{CascadedShadowMap, SHADOW_SHADER_SRC, ShadowConfig, ShadowQuality};
pub use texture_array::{GpuMaterialData, MaterialDesc, build_material_data};
