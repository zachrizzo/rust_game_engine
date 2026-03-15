//! Forge Engine render graph (Frostbite-inspired).
//!
//! A declarative, frame-graph-based rendering system where passes declare
//! resource dependencies and the graph compiler determines execution order,
//! culls unused passes, and manages resource lifetimes.

pub mod builder;
pub mod compile;
pub mod execute;
pub mod resource;

pub use builder::{PassBuilder, PassContext, RenderGraphBuilder};
pub use compile::{CompiledRenderGraph, compile};
pub use resource::{BufferDesc, ResourceAccess, ResourceHandle, TextureDesc};
