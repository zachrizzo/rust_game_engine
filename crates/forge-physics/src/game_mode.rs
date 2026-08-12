//! Game mode configuration for play mode.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::character_controller::CameraMode;

/// How the player is spawned when entering play mode.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SpawnBehavior {
    /// Automatically detect: use Spawn Point if one exists, otherwise editor camera.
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
pub struct PlayerClass {
    /// Unique name for this player class.
    pub name: String,
    /// Mesh to render (e.g., "capsule", "cube", or imported mesh name).
    pub mesh: String,
    /// Movement speed (m/s).
    pub move_speed: f32,
    /// Jump impulse force.
    pub jump_force: f32,
    /// Sprint speed multiplier.
    pub sprint_multiplier: f32,
    /// Crouch speed multiplier (0..1).
    #[serde(default = "default_crouch_multiplier")]
    pub crouch_multiplier: f32,
    /// First-person eye height above entity origin.
    #[serde(default = "default_eye_height")]
    pub eye_height: f32,
    /// Default camera mode.
    pub camera_mode: CameraMode,
    /// Mouse look sensitivity.
    #[serde(default = "default_mouse_sensitivity")]
    pub mouse_sensitivity: f32,
    /// Third-person camera distance.
    #[serde(default = "default_camera_distance")]
    pub camera_distance: f32,
    /// Camera height offset above the character pivot.
    #[serde(default = "default_camera_height_offset")]
    pub camera_height_offset: f32,
    /// Capsule collider half-height.
    pub collider_half_height: f32,
    /// Capsule collider radius.
    pub collider_radius: f32,
    /// Player mass.
    pub mass: f32,
}

/// Serde default helpers that delegate to `PlayerClass::default()` to keep a
/// single source of truth for every default value.
fn default_eye_height() -> f32 {
    PlayerClass::DEFAULT_EYE_HEIGHT
}
fn default_crouch_multiplier() -> f32 {
    PlayerClass::DEFAULT_CROUCH_MULTIPLIER
}
fn default_mouse_sensitivity() -> f32 {
    PlayerClass::DEFAULT_MOUSE_SENSITIVITY
}
fn default_camera_distance() -> f32 {
    PlayerClass::DEFAULT_CAMERA_DISTANCE
}
fn default_camera_height_offset() -> f32 {
    PlayerClass::DEFAULT_CAMERA_HEIGHT_OFFSET
}

impl PlayerClass {
    // Canonical default values — used by both `Default` and serde defaults.
    pub const DEFAULT_EYE_HEIGHT: f32 = 1.6;
    pub const DEFAULT_CROUCH_MULTIPLIER: f32 = 0.5;
    pub const DEFAULT_MOUSE_SENSITIVITY: f32 = 0.003;
    pub const DEFAULT_CAMERA_DISTANCE: f32 = 5.0;
    pub const DEFAULT_CAMERA_HEIGHT_OFFSET: f32 = 2.0;

    /// Build a [`CharacterController`] pre-configured from this player class.
    ///
    /// `yaw` sets the initial facing direction. If `camera_mode_override` is
    /// `Some`, it replaces the class's default camera mode.
    pub fn to_character_controller(
        &self,
        yaw: f32,
        camera_mode_override: Option<CameraMode>,
    ) -> crate::character_controller::CharacterController {
        let cam_mode = camera_mode_override.unwrap_or_else(|| self.camera_mode.clone());
        crate::character_controller::CharacterController {
            yaw,
            camera_mode: cam_mode,
            move_speed: self.move_speed,
            jump_force: self.jump_force,
            sprint_multiplier: self.sprint_multiplier,
            crouch_multiplier: self.crouch_multiplier,
            mouse_sensitivity: self.mouse_sensitivity,
            eye_height: self.eye_height,
            camera_distance: self.camera_distance,
            camera_height_offset: self.camera_height_offset,
            ..Default::default()
        }
    }
}

impl Default for PlayerClass {
    fn default() -> Self {
        Self {
            name: "Default Player".into(),
            mesh: "capsule".into(),
            move_speed: 6.0,
            jump_force: 8.0,
            sprint_multiplier: 1.8,
            crouch_multiplier: Self::DEFAULT_CROUCH_MULTIPLIER,
            eye_height: Self::DEFAULT_EYE_HEIGHT,
            camera_mode: CameraMode::FirstPerson,
            mouse_sensitivity: Self::DEFAULT_MOUSE_SENSITIVITY,
            camera_distance: Self::DEFAULT_CAMERA_DISTANCE,
            camera_height_offset: Self::DEFAULT_CAMERA_HEIGHT_OFFSET,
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
    /// Available player classes. Users can create multiple.
    pub player_classes: Vec<PlayerClass>,
    /// Index of the default player class used when spawning.
    pub default_player_class: usize,
}

impl Default for GameModeConfig {
    fn default() -> Self {
        Self {
            gravity: crate::physics_world::DEFAULT_GRAVITY,
            spawn_behavior: SpawnBehavior::Auto,
            cursor_lock_on_play: true,
            show_crosshair: true,
            player_classes: vec![PlayerClass::default()],
            default_player_class: 0,
        }
    }
}

impl GameModeConfig {
    /// Get the default player class config.
    /// Falls back to a hardcoded default if player classes list is empty.
    pub fn default_player_class_config(&self) -> PlayerClass {
        if self.player_classes.is_empty() {
            return PlayerClass::default();
        }
        if self.default_player_class >= self.player_classes.len() {
            warn!(
                "default_player_class index {} out of bounds (only {} classes), using last",
                self.default_player_class,
                self.player_classes.len()
            );
        }
        let idx = self.default_player_class.min(self.player_classes.len() - 1);
        self.player_classes[idx].clone()
    }

    /// Find a player class by name.
    /// Returns `None` if no player class with the given name exists.
    pub fn find_player_class(&self, name: &str) -> Option<&PlayerClass> {
        self.player_classes.iter().find(|bp| bp.name == name)
    }

    /// Resolve which player class to use for a given spawn point.
    /// If the spawn point specifies a player class name and it exists, use that.
    /// Otherwise, use the default player class.
    pub fn resolve_player_class(&self, player_class_name: &str) -> PlayerClass {
        if player_class_name.is_empty() {
            return self.default_player_class_config();
        }
        match self.find_player_class(player_class_name) {
            Some(pc) => pc.clone(),
            None => {
                warn!(
                    "SpawnPoint references player class '{}' which doesn't exist, falling back to default",
                    player_class_name
                );
                self.default_player_class_config()
            }
        }
    }
}

impl Component for GameModeConfig {}

// ── Player spawning helpers ────────────────────────────────────────────────

/// Options passed to [`spawn_player_entity`].
#[derive(Debug, Clone)]
pub struct SpawnPlayerOpts {
    /// Initial yaw (horizontal facing angle in radians).
    pub yaw: f32,
    /// Override camera mode. `None` uses the PlayerClass default.
    pub camera_mode_override: Option<CameraMode>,
}

impl Default for SpawnPlayerOpts {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            camera_mode_override: None,
        }
    }
}

/// Spawn a player entity configured from a [`PlayerClass`] and optional overrides.
///
/// Inserts `Transform`, `CharacterController`, `RigidBody`, `Collider`, and
/// `Velocity` components on the returned entity.
pub fn spawn_player_entity(
    world: &mut forge_ecs::World,
    position: glam::Vec3,
    player_class: &PlayerClass,
    opts: &SpawnPlayerOpts,
) -> forge_ecs::Entity {
    use crate::components::{Collider, ColliderShape, RigidBody, RigidBodyType, Velocity};
    use forge_math::Transform;

    let entity = world.spawn_empty();

    world.insert(
        entity,
        Transform::from_translation(position),
    );

    world.insert(
        entity,
        player_class.to_character_controller(opts.yaw, opts.camera_mode_override.clone()),
    );

    world.insert(
        entity,
        RigidBody {
            body_type: RigidBodyType::Dynamic,
            mass: player_class.mass,
            gravity_scale: 1.0,
            ..Default::default()
        },
    );

    world.insert(
        entity,
        Collider {
            shape: ColliderShape::Capsule {
                half_height: player_class.collider_half_height,
                radius: player_class.collider_radius,
            },
            ..Default::default()
        },
    );

    world.insert(entity, Velocity::default());

    entity
}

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
        assert_eq!(config.player_classes.len(), 1);
        assert_eq!(config.default_player_class, 0);
        let bp = config.default_player_class_config();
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
            player_classes: vec![
                PlayerClass::default(),
                PlayerClass {
                    name: "Warrior".into(),
                    mesh: "robot".into(),
                    move_speed: 10.0,
                    jump_force: 15.0,
                    sprint_multiplier: 2.0,
                    crouch_multiplier: 0.5,
                    eye_height: 1.8,
                    camera_mode: CameraMode::ThirdPerson,
                    mouse_sensitivity: 0.003,
                    camera_distance: 8.0,
                    camera_height_offset: 2.5,
                    collider_half_height: 0.6,
                    collider_radius: 0.4,
                    mass: 100.0,
                },
            ],
            default_player_class: 1,
        };

        let ron_str =
            ron::ser::to_string_pretty(&config, ron::ser::PrettyConfig::default()).unwrap();
        let config2: GameModeConfig = ron::from_str(&ron_str).unwrap();

        assert_eq!(config2.gravity, config.gravity);
        assert_eq!(config2.spawn_behavior, SpawnBehavior::AtSpawnPoint);
        assert!(!config2.cursor_lock_on_play);
        assert!(!config2.show_crosshair);
        assert_eq!(config2.player_classes.len(), 2);
        assert_eq!(config2.default_player_class, 1);
        let bp = config2.default_player_class_config();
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
        assert_eq!(config.player_classes.len(), 1);
    }

    #[test]
    fn player_class_serializes_correctly() {
        let bp = PlayerClass {
            name: "Hero".into(),
            mesh: "hero_mesh".into(),
            move_speed: 8.0,
            jump_force: 12.0,
            sprint_multiplier: 2.5,
            crouch_multiplier: 0.4,
            eye_height: 1.7,
            camera_mode: CameraMode::ThirdPerson,
            mouse_sensitivity: 0.005,
            camera_distance: 6.0,
            camera_height_offset: 2.0,
            collider_half_height: 0.7,
            collider_radius: 0.35,
            mass: 90.0,
        };
        let ron_str = ron::ser::to_string(&bp).unwrap();
        let deserialized: PlayerClass = ron::from_str(&ron_str).unwrap();
        assert_eq!(deserialized, bp);
    }

    #[test]
    fn resolve_player_class_by_name() {
        let config = GameModeConfig {
            player_classes: vec![
                PlayerClass {
                    name: "Alpha".into(),
                    ..Default::default()
                },
                PlayerClass {
                    name: "Beta".into(),
                    mesh: "cube".into(),
                    ..Default::default()
                },
            ],
            default_player_class: 0,
            ..Default::default()
        };
        let bp = config.resolve_player_class("Beta");
        assert_eq!(bp.name, "Beta");
        assert_eq!(bp.mesh, "cube");

        // Empty name returns default
        let bp = config.resolve_player_class("");
        assert_eq!(bp.name, "Alpha");

        // Unknown name returns default
        let bp = config.resolve_player_class("NonExistent");
        assert_eq!(bp.name, "Alpha");
    }

    #[test]
    fn default_player_class_config_fallback_when_empty() {
        let config = GameModeConfig {
            player_classes: vec![],
            ..Default::default()
        };
        let bp = config.default_player_class_config();
        assert_eq!(bp.name, "Default Player");
    }
}
