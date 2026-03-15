//! Forge Engine scene system (RON format).
//!
//! Provides scene loading/saving in RON format, entity descriptors, and prefab support.

pub mod loader;
pub mod prefab;
pub mod scene;
pub mod spawner;

pub use loader::{load_scene, load_scene_from_str, save_scene, scene_to_string};
pub use prefab::{Prefab, load_prefab, load_prefab_from_str, save_prefab};
pub use scene::{ComponentDescriptor, EntityDescriptor, Scene};
pub use spawner::{Children, EntityName, Parent, SceneSpawner};
