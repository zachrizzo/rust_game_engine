//! Core scene types for serialization.

use serde::{Deserialize, Serialize};

/// A scene containing a hierarchy of entities.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default)]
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
    #[serde(default)]
    pub components: Vec<ComponentDescriptor>,
    #[serde(default)]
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
    /// Raw RON text for the data field. Populated by the custom loader
    /// to preserve enum variant names that ron::Value loses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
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

    /// Create a component descriptor by serializing a typed component value.
    /// Stores both the parsed `ron::Value` and the raw RON string for enum fidelity.
    pub fn from_component<T: Serialize>(
        type_name: impl Into<String>,
        component: &T,
    ) -> Option<Self> {
        let raw_ron = ron::ser::to_string_pretty(component, crate::ron_pretty_config()).ok()?;
        let data: ron::Value = ron::from_str(&raw_ron).ok()?;
        Some(Self {
            type_name: type_name.into(),
            data,
            raw_ron: Some(raw_ron),
        })
    }

    /// Deserialize the component data into a concrete type `T`.
    ///
    /// Uses a 3-tier fallback strategy:
    /// 1. Parse `raw_ron` (preserves enum variant names from the original file).
    /// 2. Serialize `data` to a RON string and re-parse (handles enums that
    ///    `ron::Value::into_rust()` cannot).
    /// 3. Fall back to `into_rust()` for simple scalar types.
    pub fn deserialize_as<T: serde::de::DeserializeOwned>(&self) -> Result<T, ron::Error> {
        if let Some(ref raw) = self.raw_ron {
            match ron::from_str::<ron::Value>(raw) {
                Ok(parsed) if parsed == self.data => {
                    if let Ok(val) = ron::from_str(raw) {
                        return Ok(val);
                    }
                }
                Ok(_) => {
                    tracing::warn!(
                        component = %self.type_name,
                        "Ignoring stale raw_ron because it no longer matches component data"
                    );
                }
                Err(_) => {
                    tracing::warn!(
                        component = %self.type_name,
                        "Ignoring invalid raw_ron while deserializing component"
                    );
                }
            }
        }

        let ron_str = ron::ser::to_string(&self.data)?;
        ron::from_str(&ron_str).or_else(|_| self.data.clone().into_rust())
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

    #[test]
    fn stale_raw_ron_does_not_override_data() {
        let data = ron::from_str(
            r#"(
                projection: Orthographic(
                    left: -1.0,
                    right: 1.0,
                    bottom: -1.0,
                    top: 1.0,
                    near: 0.1,
                    far: 100.0,
                ),
                is_active: true,
                clear_color: (0.1, 0.1, 0.1, 1.0),
            )"#,
        )
        .unwrap();
        let stale_raw = r#"(
            projection: Perspective(fov: 0.7854, near: 0.1, far: 1000.0),
            is_active: true,
            clear_color: (0.1, 0.1, 0.1, 1.0),
        )"#;
        let component = ComponentDescriptor {
            type_name: "Camera".to_string(),
            data,
            raw_ron: Some(stale_raw.to_string()),
        };

        assert!(
            component
                .deserialize_as::<forge_renderer::Camera>()
                .is_err(),
            "stale raw_ron should not silently win over edited data"
        );
    }
}
