//! Core scene types for serialization.

use serde::{Deserialize, Serialize};

/// A scene containing a hierarchy of entities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub entities: Vec<EntityDescriptor>,
}

impl Scene {
    /// Create an empty scene.
    pub fn new() -> Self {
        Self {
            entities: Vec::new(),
        }
    }

    /// Create a scene with pre-built entities.
    pub fn with_entities(entities: Vec<EntityDescriptor>) -> Self {
        Self { entities }
    }
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

/// Describes an entity to be spawned, including its components and children.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EntityDescriptor {
    pub name: String,
    pub components: Vec<ComponentDescriptor>,
    pub children: Vec<EntityDescriptor>,
}

impl EntityDescriptor {
    /// Create a new entity descriptor with a name.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            components: Vec::new(),
            children: Vec::new(),
        }
    }

    /// Add a component descriptor.
    pub fn with_component(mut self, component: ComponentDescriptor) -> Self {
        self.components.push(component);
        self
    }

    /// Add a child entity.
    pub fn with_child(mut self, child: EntityDescriptor) -> Self {
        self.children.push(child);
        self
    }
}

/// Describes a component by type name and serialized data.
///
/// Component data is stored as a `ron::Value`. For types that include enums
/// (where `ron::Value` loses variant names), the spawner falls back to the
/// `raw_ron` field if present, which preserves the original RON text.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentDescriptor {
    pub type_name: String,
    pub data: ron::Value,
    /// Optional raw RON text, used by the spawner for types with enums.
    /// This is NOT serialized in the scene file — it is populated at runtime.
    #[serde(skip)]
    pub raw_ron: Option<String>,
}

impl ComponentDescriptor {
    /// Create a new component descriptor from a ron::Value.
    pub fn new(type_name: impl Into<String>, data: ron::Value) -> Self {
        Self {
            type_name: type_name.into(),
            data,
            raw_ron: None,
        }
    }

    /// Create a component descriptor from a raw RON string.
    /// Stores both the parsed Value and the original string (for enum support).
    pub fn from_ron_str(type_name: impl Into<String>, ron_str: &str) -> Result<Self, ron::Error> {
        let data: ron::Value = ron::from_str(ron_str)?;
        Ok(Self {
            type_name: type_name.into(),
            data,
            raw_ron: Some(ron_str.to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scene_creation() {
        let scene = Scene::with_entities(vec![
            EntityDescriptor::new("Player")
                .with_component(ComponentDescriptor::new(
                    "Transform",
                    ron::Value::Map(Default::default()),
                ))
                .with_child(EntityDescriptor::new("Weapon")),
        ]);

        assert_eq!(scene.entities.len(), 1);
        assert_eq!(scene.entities[0].name, "Player");
        assert_eq!(scene.entities[0].components.len(), 1);
        assert_eq!(scene.entities[0].children.len(), 1);
        assert_eq!(scene.entities[0].children[0].name, "Weapon");
    }
}
