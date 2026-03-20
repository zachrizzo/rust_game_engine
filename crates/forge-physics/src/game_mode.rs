//! Game mode configuration for play mode.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

use crate::character_controller::CameraMode;

/// How the player is spawned when entering play mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SpawnBehavior {
    /// Automatically detect: use Player Start if one exists, otherwise editor camera.
    Auto,
    AtEditorCamera,
    AtSpawnPoint,
    AtOrigin,
}

impl Default for SpawnBehavior {
    fn default() -> Self {
        Self::Auto
    }
}

/// A reusable player character definition (like UE5's Pawn/Character class).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerBlueprint {
    /// Unique name for this blueprint.
    pub name: String,
    /// Mesh to render (e.g., "capsule", "cube", or imported mesh name).
    pub mesh: String,
    /// Movement speed (m/s).
    pub move_speed: f32,
    /// Jump impulse force.
    pub jump_force: f32,
    /// Sprint speed multiplier.
    pub sprint_multiplier: f32,
    /// Default camera mode.
    pub camera_mode: CameraMode,
    /// Capsule collider half-height.
    pub collider_half_height: f32,
    /// Capsule collider radius.
    pub collider_radius: f32,
    /// Player mass.
    pub mass: f32,
}

impl Default for PlayerBlueprint {
    fn default() -> Self {
        Self {
            name: "Default Player".into(),
            mesh: "capsule".into(),
            move_speed: 6.0,
            jump_force: 8.0,
            sprint_multiplier: 1.8,
            camera_mode: CameraMode::FirstPerson,
            collider_half_height: 0.5,
            collider_radius: 0.3,
            mass: 80.0,
        }
    }
}

/// Game mode settings that control play mode behavior.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GameModeConfig {
    pub gravity: glam::Vec3,
    pub spawn_behavior: SpawnBehavior,
    pub cursor_lock_on_play: bool,
    pub show_crosshair: bool,
    /// Available player blueprints. Users can create multiple.
    pub player_blueprints: Vec<PlayerBlueprint>,
    /// Index of the default player blueprint used when spawning.
    pub default_player_index: usize,
}

impl Default for GameModeConfig {
    fn default() -> Self {
        Self {
            gravity: glam::Vec3::new(0.0, -9.81, 0.0),
            spawn_behavior: SpawnBehavior::Auto,
            cursor_lock_on_play: true,
            show_crosshair: true,
            player_blueprints: vec![PlayerBlueprint::default()],
            default_player_index: 0,
        }
    }
}

impl GameModeConfig {
    /// Get the default player blueprint.
    /// Falls back to a hardcoded default if blueprints list is empty.
    pub fn default_blueprint(&self) -> PlayerBlueprint {
        if self.player_blueprints.is_empty() {
            return PlayerBlueprint::default();
        }
        let idx = self.default_player_index.min(self.player_blueprints.len() - 1);
        self.player_blueprints[idx].clone()
    }

    /// Find a player blueprint by name.
    /// Returns `None` if no blueprint with the given name exists.
    pub fn find_blueprint(&self, name: &str) -> Option<&PlayerBlueprint> {
        self.player_blueprints.iter().find(|bp| bp.name == name)
    }

    /// Resolve which blueprint to use for a given spawn point.
    /// If the spawn point specifies a blueprint name and it exists, use that.
    /// Otherwise, use the default blueprint.
    pub fn resolve_blueprint(&self, blueprint_name: &str) -> PlayerBlueprint {
        if blueprint_name.is_empty() {
            return self.default_blueprint();
        }
        self.find_blueprint(blueprint_name)
            .cloned()
            .unwrap_or_else(|| self.default_blueprint())
    }
}

impl Component for GameModeConfig {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_are_sensible() {
        let config = GameModeConfig::default();
        assert_eq!(config.gravity, glam::Vec3::new(0.0, -9.81, 0.0));
        assert_eq!(config.spawn_behavior, SpawnBehavior::Auto);
        assert!(config.cursor_lock_on_play);
        assert!(config.show_crosshair);
        assert_eq!(config.player_blueprints.len(), 1);
        assert_eq!(config.default_player_index, 0);
        let bp = config.default_blueprint();
        assert_eq!(bp.name, "Default Player");
        assert_eq!(bp.mesh, "capsule");
        assert!(bp.move_speed > 0.0);
        assert!(bp.jump_force > 0.0);
        assert!(bp.sprint_multiplier > 1.0);
        assert_eq!(bp.camera_mode, CameraMode::FirstPerson);
    }

    #[test]
    fn ron_serialization_roundtrip() {
        let config = GameModeConfig {
            gravity: glam::Vec3::new(0.0, -15.0, 0.0),
            spawn_behavior: SpawnBehavior::AtSpawnPoint,
            cursor_lock_on_play: false,
            show_crosshair: false,
            player_blueprints: vec![
                PlayerBlueprint::default(),
                PlayerBlueprint {
                    name: "Warrior".into(),
                    mesh: "robot".into(),
                    move_speed: 10.0,
                    jump_force: 15.0,
                    sprint_multiplier: 2.0,
                    camera_mode: CameraMode::ThirdPerson,
                    collider_half_height: 0.6,
                    collider_radius: 0.4,
                    mass: 100.0,
                },
            ],
            default_player_index: 1,
        };

        let ron_str =
            ron::ser::to_string_pretty(&config, ron::ser::PrettyConfig::default()).unwrap();
        let config2: GameModeConfig = ron::from_str(&ron_str).unwrap();

        assert_eq!(config2.gravity, config.gravity);
        assert_eq!(config2.spawn_behavior, SpawnBehavior::AtSpawnPoint);
        assert!(!config2.cursor_lock_on_play);
        assert!(!config2.show_crosshair);
        assert_eq!(config2.player_blueprints.len(), 2);
        assert_eq!(config2.default_player_index, 1);
        let bp = config2.default_blueprint();
        assert_eq!(bp.name, "Warrior");
        assert_eq!(bp.mesh, "robot");
    }

    #[test]
    fn spawn_behavior_variants_serialize_correctly() {
        for variant in &[
            SpawnBehavior::Auto,
            SpawnBehavior::AtEditorCamera,
            SpawnBehavior::AtSpawnPoint,
            SpawnBehavior::AtOrigin,
        ] {
            let ron_str = ron::ser::to_string(variant).unwrap();
            let deserialized: SpawnBehavior = ron::from_str(&ron_str).unwrap();
            assert_eq!(&deserialized, variant);
        }
    }

    #[test]
    fn serde_default_fills_missing_fields() {
        // Deserialize an empty struct -- #[serde(default)] should fill everything.
        let ron_str = "()";
        let config: GameModeConfig = ron::from_str(ron_str).unwrap();
        let default = GameModeConfig::default();
        assert_eq!(config.gravity, default.gravity);
        assert_eq!(config.spawn_behavior, default.spawn_behavior);
        assert_eq!(config.player_blueprints.len(), 1);
    }

    #[test]
    fn player_blueprint_serializes_correctly() {
        let bp = PlayerBlueprint {
            name: "Hero".into(),
            mesh: "hero_mesh".into(),
            move_speed: 8.0,
            jump_force: 12.0,
            sprint_multiplier: 2.5,
            camera_mode: CameraMode::ThirdPerson,
            collider_half_height: 0.7,
            collider_radius: 0.35,
            mass: 90.0,
        };
        let ron_str = ron::ser::to_string(&bp).unwrap();
        let deserialized: PlayerBlueprint = ron::from_str(&ron_str).unwrap();
        assert_eq!(deserialized, bp);
    }

    #[test]
    fn resolve_blueprint_by_name() {
        let config = GameModeConfig {
            player_blueprints: vec![
                PlayerBlueprint {
                    name: "Alpha".into(),
                    ..Default::default()
                },
                PlayerBlueprint {
                    name: "Beta".into(),
                    mesh: "cube".into(),
                    ..Default::default()
                },
            ],
            default_player_index: 0,
            ..Default::default()
        };
        let bp = config.resolve_blueprint("Beta");
        assert_eq!(bp.name, "Beta");
        assert_eq!(bp.mesh, "cube");

        // Empty name returns default
        let bp = config.resolve_blueprint("");
        assert_eq!(bp.name, "Alpha");

        // Unknown name returns default
        let bp = config.resolve_blueprint("NonExistent");
        assert_eq!(bp.name, "Alpha");
    }

    #[test]
    fn default_blueprint_fallback_when_empty() {
        let config = GameModeConfig {
            player_blueprints: vec![],
            ..Default::default()
        };
        let bp = config.default_blueprint();
        assert_eq!(bp.name, "Default Player");
    }
}
