//! Forge Engine high-level renderer.
//!
//! Provides camera, light, and mesh components, a `Renderer` struct,
//! and `RenderConfig` resource for controlling rendering.

pub mod camera;
pub mod gpu_mesh;
pub mod light;
pub mod mesh;
pub mod plugin;
pub mod render_system;
pub mod renderer;

pub use camera::{Camera, Projection, projection_matrix, view_matrix};
pub use gpu_mesh::{GpuMesh, GpuMeshStorage};
pub use light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
pub use mesh::{Mesh, MeshRenderer, Vertex};
pub use plugin::RenderPlugin;
pub use render_system::RenderPipelineState;
pub use renderer::{RenderConfig, Renderer};
