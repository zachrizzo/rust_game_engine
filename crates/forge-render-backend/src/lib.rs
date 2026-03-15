//! Forge Engine render backend abstraction (wgpu + ash).
//!
//! Provides a GPU backend trait and types that the rest of the engine
//! programs against, with a wgpu implementation as the primary backend.

pub mod backend;
pub mod gpu_context;
pub mod types;
pub mod wgpu_backend;

pub use backend::RenderBackend;
pub use gpu_context::GpuContext;
pub use types::*;
pub use wgpu_backend::WgpuBackend;

// Re-export wgpu for downstream crates that need direct access.
pub use wgpu;
