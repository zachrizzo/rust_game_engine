//! Spawn point marker component.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Marks an entity as a player spawn point.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SpawnPoint {
    pub is_default: bool,
    pub label: String,
}

impl Default for SpawnPoint {
    fn default() -> Self {
        Self {
            is_default: true,
            label: "Spawn".to_string(),
        }
    }
}

impl Component for SpawnPoint {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values() {
        let sp = SpawnPoint::default();
        assert!(sp.is_default);
        assert_eq!(sp.label, "Spawn");
    }

    #[test]
    fn ron_serialization_roundtrip() {
        let sp = SpawnPoint {
            is_default: false,
            label: "Player Start".to_string(),
        };

        let ron_str = ron::ser::to_string_pretty(&sp, ron::ser::PrettyConfig::default()).unwrap();
        let sp2: SpawnPoint = ron::from_str(&ron_str).unwrap();

        assert_eq!(sp2.is_default, false);
        assert_eq!(sp2.label, "Player Start");
    }

    #[test]
    fn serde_default_fills_missing_fields() {
        let ron_str = "()";
        let sp: SpawnPoint = ron::from_str(ron_str).unwrap();
        let default = SpawnPoint::default();
        assert_eq!(sp.is_default, default.is_default);
        assert_eq!(sp.label, default.label);
    }
}
