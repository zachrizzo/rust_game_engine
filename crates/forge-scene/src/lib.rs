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

/// Standard RON pretty-print configuration shared by scene and prefab serialization.
pub fn ron_pretty_config() -> ron::ser::PrettyConfig {
    ron::ser::PrettyConfig::new()
        .depth_limit(8)
        .struct_names(true)
}

/// Parse a RON string into type `T`, mapping errors to [`ForgeError::Scene`].
pub fn parse_ron<T: serde::de::DeserializeOwned>(
    ron_str: &str,
    type_label: &str,
) -> forge_core::ForgeResult<T> {
    ron::from_str(ron_str).map_err(|e| {
        forge_core::ForgeError::scene(format!("Failed to parse {}: {}", type_label, e))
    })
}

/// Serialize a value to a pretty-printed RON string using the standard config.
pub fn serialize_ron<T: serde::Serialize>(
    value: &T,
    type_label: &str,
) -> forge_core::ForgeResult<String> {
    ron::ser::to_string_pretty(value, ron_pretty_config()).map_err(|e| {
        forge_core::ForgeError::serialization(format!("Failed to serialize {}: {}", type_label, e))
    })
}

/// Load a RON file from disk and deserialize it into type `T`.
pub fn load_ron_file<T: serde::de::DeserializeOwned>(
    path: &std::path::Path,
    type_label: &str,
) -> forge_core::ForgeResult<T> {
    let contents = std::fs::read_to_string(path)?;
    parse_ron(&contents, type_label)
}

/// Save a value as a pretty-printed RON file to disk.
pub fn save_ron_file<T: serde::Serialize>(
    value: &T,
    path: &std::path::Path,
    type_label: &str,
) -> forge_core::ForgeResult<()> {
    let ron_str = serialize_ron(value, type_label)?;
    std::fs::write(path, ron_str)?;
    Ok(())
}
