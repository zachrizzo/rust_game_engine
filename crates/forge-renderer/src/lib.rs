//! Forge Engine high-level renderer.
//!
//! Provides camera, light, and mesh components, a `Renderer` struct,
//! and `RenderConfig` resource for controlling rendering.

pub mod camera;
pub mod light;
pub mod mesh;
pub mod renderer;

pub use camera::{Camera, Projection, projection_matrix, view_matrix};
pub use light::{AmbientLight, DirectionalLight, PointLight, SpotLight};
pub use mesh::{Mesh, MeshRenderer, Vertex};
pub use renderer::{RenderConfig, Renderer};
