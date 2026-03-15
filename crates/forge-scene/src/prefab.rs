//! Prefab system for reusable entity templates.

use serde::{Deserialize, Serialize};
use std::path::Path;

use forge_core::{ForgeError, ForgeResult};

use crate::scene::{ComponentDescriptor, EntityDescriptor};

/// A prefab is a reusable entity template loaded from `.prefab.ron` files.
/// Unlike a Scene, a prefab describes a single entity tree.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prefab {
    pub name: String,
    pub components: Vec<ComponentDescriptor>,
    pub children: Vec<EntityDescriptor>,
}

impl Prefab {
    /// Create a new empty prefab with a name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            components: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Convert this prefab into an entity descriptor for spawning.
    pub fn to_entity_descriptor(&self) -> EntityDescriptor {
        EntityDescriptor {
            name: self.name.clone(),
            components: self.components.clone(),
            children: self.children.clone(),
        }
    }
}

/// Load a prefab from a `.prefab.ron` file.
pub fn load_prefab(path: &Path) -> ForgeResult<Prefab> {
    let contents = std::fs::read_to_string(path)?;
    load_prefab_from_str(&contents)
}

/// Load a prefab from a RON string.
pub fn load_prefab_from_str(ron_str: &str) -> ForgeResult<Prefab> {
    ron::from_str(ron_str).map_err(|e| ForgeError::Scene(format!("Failed to parse prefab: {}", e)))
}

/// Save a prefab to a `.prefab.ron` file.
pub fn save_prefab(prefab: &Prefab, path: &Path) -> ForgeResult<()> {
    let pretty = ron::ser::PrettyConfig::new()
        .depth_limit(8)
        .struct_names(true);
    let ron_str = ron::ser::to_string_pretty(prefab, pretty)
        .map_err(|e| ForgeError::Serialization(format!("Failed to serialize prefab: {}", e)))?;
    std::fs::write(path, ron_str)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_PREFAB_RON: &str = r#"Prefab(
    name: "EnemyRobot",
    components: [
        (type_name: "Transform", data: (0.0, 0.0, 0.0)),
        (type_name: "Health", data: 100),
    ],
    children: [
        (
            name: "Gun",
            components: [
                (type_name: "Weapon", data: "blaster"),
            ],
            children: [],
        ),
    ],
)"#;

    #[test]
    fn test_load_prefab_from_str() {
        let prefab = load_prefab_from_str(SAMPLE_PREFAB_RON).unwrap();
        assert_eq!(prefab.name, "EnemyRobot");
        assert_eq!(prefab.components.len(), 2);
        assert_eq!(prefab.children.len(), 1);
        assert_eq!(prefab.children[0].name, "Gun");
    }

    #[test]
    fn test_prefab_to_entity_descriptor() {
        let prefab = load_prefab_from_str(SAMPLE_PREFAB_RON).unwrap();
        let entity = prefab.to_entity_descriptor();
        assert_eq!(entity.name, "EnemyRobot");
        assert_eq!(entity.components.len(), 2);
        assert_eq!(entity.children.len(), 1);
    }

    #[test]
    fn test_prefab_roundtrip_file() {
        let dir = std::env::temp_dir().join("forge_prefab_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("test.prefab.ron");

        let prefab = Prefab {
            name: "TestPrefab".to_string(),
            components: vec![ComponentDescriptor::new(
                "Marker",
                ron::Value::Unit,
            )],
            children: vec![],
        };

        save_prefab(&prefab, &path).unwrap();
        let loaded = load_prefab(&path).unwrap();
        assert_eq!(loaded.name, "TestPrefab");
        assert_eq!(loaded.components.len(), 1);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
