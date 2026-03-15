//! Forge Engine shader system (WGSL + hot-reload).
//!
//! Provides shader loading, compilation, caching, permutation variants,
//! and file-watcher-based hot-reloading.

pub mod permutation;
pub mod registry;
pub mod source;

pub use permutation::ShaderPermutationKey;
pub use registry::{CompiledShader, ShaderRegistry};
pub use source::ShaderSource;
