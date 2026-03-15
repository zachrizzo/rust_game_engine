//! Forge Engine high-level renderer.
//!
//! Provides camera, light, and mesh components, a `Renderer` struct,
//! and `RenderConfig` resource for controlling rendering.

pub mod camera;
pub mod editor_camera;
pub mod gizmo;
pub mod gpu_mesh;
pub mod grid;
pub mod light;
pub mod mesh;
pub mod offscreen;
pub mod picking;
pub mod plugin;
pub mod render_system;
pub mod renderer;
pub mod shadows;

pub use camera::{Camera, Projection, projection_matrix, view_matrix};
pub use editor_camera::{EditorCamera, Ray};
pub use gizmo::{GizmoAxis, GizmoLine, GizmoMode, GizmoState};
pub use gpu_mesh::{GpuMesh, GpuMeshStorage};
pub use grid::{GridConfig, GridUniforms, GRID_SHADER_SOURCE};
pub use light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
pub use mesh::{Mesh, MeshRenderer, Vertex};
pub use offscreen::OffscreenTarget;
pub use picking::pick_entity;
pub use plugin::RenderPlugin;
pub use render_system::RenderPipelineState;
pub use renderer::{RenderConfig, Renderer};
pub use shadows::{CascadedShadowMap, ShadowConfig, SHADOW_SHADER_SRC};
