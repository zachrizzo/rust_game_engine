//! Forge Engine asset pipeline.
//!
//! Provides asset loading, caching, handles, and hot-reload file watching.

pub mod audio_loader;
pub mod gltf_loader;
pub mod handle;
pub mod image_loader;
pub mod loader;
pub mod watcher;

pub use audio_loader::{AudioClip, AudioLoader};
pub use handle::{AssetId, Handle, HandleUntyped};
pub use loader::{AssetLoader, AssetRef, AssetServer};
pub use watcher::{FileChangeEvent, FileChangeKind, FileWatcher};
