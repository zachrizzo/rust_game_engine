//! Game mode configuration for play mode.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

use crate::character_controller::CameraMode;

/// How the player is spawned when entering play mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SpawnBehavior {
    AtEditorCamera,
    AtSpawnPoint,
    AtOrigin,
}

impl Default for SpawnBehavior {
    fn default() -> Self {
        Self::AtEditorCamera
    }
}

/// Game mode settings that control play mode behavior.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct GameModeConfig {
    pub gravity: glam::Vec3,
    pub default_camera_mode: CameraMode,
    pub spawn_behavior: SpawnBehavior,
    pub cursor_lock_on_play: bool,
    pub show_crosshair: bool,
    pub player_move_speed: f32,
    pub player_jump_force: f32,
    pub player_sprint_multiplier: f32,
}

impl Default for GameModeConfig {
    fn default() -> Self {
        Self {
            gravity: glam::Vec3::new(0.0, -9.81, 0.0),
            default_camera_mode: CameraMode::FirstPerson,
            spawn_behavior: SpawnBehavior::AtEditorCamera,
            cursor_lock_on_play: true,
            show_crosshair: true,
            player_move_speed: 6.0,
            player_jump_force: 8.0,
            player_sprint_multiplier: 1.8,
        }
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
        assert_eq!(config.default_camera_mode, CameraMode::FirstPerson);
        assert_eq!(config.spawn_behavior, SpawnBehavior::AtEditorCamera);
        assert!(config.cursor_lock_on_play);
        assert!(config.show_crosshair);
        assert!(config.player_move_speed > 0.0);
        assert!(config.player_jump_force > 0.0);
        assert!(config.player_sprint_multiplier > 1.0);
    }

    #[test]
    fn ron_serialization_roundtrip() {
        let config = GameModeConfig {
            gravity: glam::Vec3::new(0.0, -15.0, 0.0),
            default_camera_mode: CameraMode::ThirdPerson,
            spawn_behavior: SpawnBehavior::AtSpawnPoint,
            cursor_lock_on_play: false,
            show_crosshair: false,
            player_move_speed: 10.0,
            player_jump_force: 12.0,
            player_sprint_multiplier: 2.5,
        };

        let ron_str =
            ron::ser::to_string_pretty(&config, ron::ser::PrettyConfig::default()).unwrap();
        let config2: GameModeConfig = ron::from_str(&ron_str).unwrap();

        assert_eq!(config2.gravity, config.gravity);
        assert_eq!(config2.default_camera_mode, CameraMode::ThirdPerson);
        assert_eq!(config2.spawn_behavior, SpawnBehavior::AtSpawnPoint);
        assert_eq!(config2.cursor_lock_on_play, false);
        assert_eq!(config2.show_crosshair, false);
        assert_eq!(config2.player_move_speed, 10.0);
        assert_eq!(config2.player_jump_force, 12.0);
        assert_eq!(config2.player_sprint_multiplier, 2.5);
    }

    #[test]
    fn spawn_behavior_variants_serialize_correctly() {
        for variant in &[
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
        assert_eq!(config.default_camera_mode, default.default_camera_mode);
        assert_eq!(config.spawn_behavior, default.spawn_behavior);
        assert_eq!(config.player_move_speed, default.player_move_speed);
    }
}
