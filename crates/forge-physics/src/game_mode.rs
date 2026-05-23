//! Game mode configuration for play mode.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::character_controller::CameraMode;

/// How the player is spawned when entering play mode.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
pub enum SpawnBehavior {
    /// Automatically detect: use Spawn Point if one exists, otherwise editor camera.
    #[default]
    Auto,
    AtEditorCamera,
    AtSpawnPoint,
    AtOrigin,
}

/// A reusable player character definition (like UE5's Pawn/Character class).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerClass {
    /// Unique name for this player class.
    pub name: String,
    /// Mesh to render (e.g., "capsule", "cube", or imported mesh name).
    pub mesh: String,
    /// Movement speed (m/s).
    #[serde(default = "default_move_speed")]
    pub move_speed: f32,
    /// Jump impulse force.
    #[serde(default = "default_jump_force")]
    pub jump_force: f32,
    /// Sprint speed multiplier.
    #[serde(default = "default_sprint_multiplier")]
    pub sprint_multiplier: f32,
    /// Crouch speed multiplier (0..1).
    #[serde(default = "default_crouch_multiplier")]
    pub crouch_multiplier: f32,
    /// First-person eye height above entity origin.
    #[serde(default = "default_eye_height")]
    pub eye_height: f32,
    /// Default camera mode.
    #[serde(default = "default_camera_mode")]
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
    #[serde(default = "default_collider_half_height")]
    pub collider_half_height: f32,
    /// Capsule collider radius.
    #[serde(default = "default_collider_radius")]
    pub collider_radius: f32,
    /// Player mass.
    #[serde(default = "default_mass")]
    pub mass: f32,
}

/// DRY FIX #4: Generates serde `#[serde(default = "...")]` helper functions
/// that each return a `PlayerClass::DEFAULT_*` constant. Eliminates 11
/// copy-pasted one-line functions.
macro_rules! serde_default_fn {
    ($fn_name:ident, $const_name:ident) => {
        fn $fn_name() -> f32 {
            PlayerClass::$const_name
        }
    };
}

serde_default_fn!(default_move_speed, DEFAULT_MOVE_SPEED);
serde_default_fn!(default_jump_force, DEFAULT_JUMP_FORCE);
serde_default_fn!(default_sprint_multiplier, DEFAULT_SPRINT_MULTIPLIER);
serde_default_fn!(default_crouch_multiplier, DEFAULT_CROUCH_MULTIPLIER);
serde_default_fn!(default_eye_height, DEFAULT_EYE_HEIGHT);
serde_default_fn!(default_mouse_sensitivity, DEFAULT_MOUSE_SENSITIVITY);
serde_default_fn!(default_camera_distance, DEFAULT_CAMERA_DISTANCE);
serde_default_fn!(default_camera_height_offset, DEFAULT_CAMERA_HEIGHT_OFFSET);
serde_default_fn!(default_collider_half_height, DEFAULT_COLLIDER_HALF_HEIGHT);
serde_default_fn!(default_collider_radius, DEFAULT_COLLIDER_RADIUS);
serde_default_fn!(default_mass, DEFAULT_MASS);

fn default_camera_mode() -> CameraMode {
    PlayerClass::DEFAULT_CAMERA_MODE
}

impl PlayerClass {
    // Canonical default values — used by both `Default` and serde defaults,
    // as well as `CharacterController::default()` for consistency.
    pub const DEFAULT_MOVE_SPEED: f32 = 6.0;
    pub const DEFAULT_JUMP_FORCE: f32 = 8.0;
    pub const DEFAULT_SPRINT_MULTIPLIER: f32 = 1.8;
    pub const DEFAULT_CROUCH_MULTIPLIER: f32 = 0.5;
    pub const DEFAULT_EYE_HEIGHT: f32 = 1.6;
    pub const DEFAULT_MOUSE_SENSITIVITY: f32 = 0.003;
    pub const DEFAULT_CAMERA_MODE: CameraMode = CameraMode::ThirdPerson;
    pub const DEFAULT_CAMERA_DISTANCE: f32 = 5.0;
    pub const DEFAULT_CAMERA_HEIGHT_OFFSET: f32 = 2.0;
    pub const DEFAULT_COLLIDER_HALF_HEIGHT: f32 = 0.5;
    pub const DEFAULT_COLLIDER_RADIUS: f32 = 0.3;
    pub const DEFAULT_MASS: f32 = 80.0;

    /// Build a [`RigidBody`] configured for this player class.
    ///
    /// The body is kinematic-velocity-based (Rapier does not own position)
    /// with mass from `self.mass` and default damping.
    pub fn to_rigid_body(&self) -> crate::components::RigidBody {
        // KinematicPositionBased: the ECS owns position. Each frame, the
        // character controller system shape-casts via
        // `PhysicsWorld::move_character` to get a collision-clamped
        // translation, applies it to the Transform, then sync pushes the
        // new Transform into Rapier. This is the only body type that plays
        // nicely with `KinematicCharacterController::move_shape`.
        crate::components::RigidBody {
            body_type: crate::components::RigidBodyType::KinematicPositionBased,
            mass: self.mass,
            gravity_scale: 1.0,
            ..Default::default()
        }
    }

    /// Build a [`Collider`] configured for this player class.
    ///
    /// Uses a capsule shape with `collider_half_height` and `collider_radius`.
    pub fn to_collider(&self) -> crate::components::Collider {
        crate::components::Collider {
            shape: crate::components::ColliderShape::Capsule {
                half_height: self.collider_half_height,
                radius: self.collider_radius,
            },
            ..Default::default()
        }
    }

    /// Build a [`CharacterController`] pre-configured from this player class.
    ///
    /// `yaw` sets the initial facing direction. If `camera_mode_override` is
    /// `Some`, it replaces the class's default camera mode.
    pub fn to_character_controller(
        &self,
        yaw: f32,
        camera_mode_override: Option<CameraMode>,
    ) -> crate::character_controller::CharacterController {
        let cam_mode = camera_mode_override.unwrap_or(self.camera_mode);
        let pitch = match cam_mode {
            CameraMode::FirstPerson => 0.0,
            CameraMode::ThirdPerson => {
                crate::character_controller::CharacterController::DEFAULT_THIRD_PERSON_PITCH_DEG
                    .to_radians()
            }
            // TopDown: controller pitch is unused; camera pitch comes from TopDownParams.
            CameraMode::TopDown => 0.0,
        };
        crate::character_controller::CharacterController {
            yaw,
            pitch,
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
            move_speed: Self::DEFAULT_MOVE_SPEED,
            jump_force: Self::DEFAULT_JUMP_FORCE,
            sprint_multiplier: Self::DEFAULT_SPRINT_MULTIPLIER,
            crouch_multiplier: Self::DEFAULT_CROUCH_MULTIPLIER,
            eye_height: Self::DEFAULT_EYE_HEIGHT,
            camera_mode: Self::DEFAULT_CAMERA_MODE,
            mouse_sensitivity: Self::DEFAULT_MOUSE_SENSITIVITY,
            camera_distance: Self::DEFAULT_CAMERA_DISTANCE,
            camera_height_offset: Self::DEFAULT_CAMERA_HEIGHT_OFFSET,
            collider_half_height: Self::DEFAULT_COLLIDER_HALF_HEIGHT,
            collider_radius: Self::DEFAULT_COLLIDER_RADIUS,
            mass: Self::DEFAULT_MASS,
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
    /// DRY FIX #8: Resolve the clamped index for the default player class.
    ///
    /// Returns `None` when the player classes list is empty, and warns if
    /// `self.default_player_class` is out of bounds. Used by both
    /// `default_player_class_config` and `default_player_class_mut` to
    /// avoid duplicating the bounds-check + clamp logic.
    fn resolved_default_index(&self) -> Option<usize> {
        if self.player_classes.is_empty() {
            return None;
        }
        if self.default_player_class >= self.player_classes.len() {
            warn!(
                "default_player_class index {} out of bounds (only {} classes), using last",
                self.default_player_class,
                self.player_classes.len()
            );
        }
        Some(self.default_player_class.min(self.player_classes.len() - 1))
    }

    /// Get the default player class config.
    /// Falls back to a hardcoded default if player classes list is empty.
    pub fn default_player_class_config(&self) -> PlayerClass {
        match self.resolved_default_index() {
            Some(idx) => self.player_classes[idx].clone(),
            None => PlayerClass::default(),
        }
    }

    /// Get a mutable reference to the default player class.
    /// Returns `None` if the player classes list is empty.
    pub fn default_player_class_mut(&mut self) -> Option<&mut PlayerClass> {
        let idx = self.resolved_default_index()?;
        self.player_classes.get_mut(idx)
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

/// Preset templates for creating new player classes with sensible defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayerClassPreset {
    /// Classic first-person shooter: high sensitivity, tight collider, FP camera.
    Fps,
    /// Third-person action: orbit camera behind the character.
    Tps,
    /// Platformer: high jump, responsive air control, TP camera pulled back.
    Platformer,
    /// Top-down / RTS: overhead camera, faster movement, no jump needed.
    TopDown,
}

impl PlayerClassPreset {
    pub const ALL: &'static [PlayerClassPreset] =
        &[Self::Fps, Self::Tps, Self::Platformer, Self::TopDown];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fps => "First-Person Shooter",
            Self::Tps => "Third-Person Action",
            Self::Platformer => "Platformer",
            Self::TopDown => "Top-Down",
        }
    }

    /// Build a `PlayerClass` pre-configured for this preset.
    pub fn build(self, name: String) -> PlayerClass {
        match self {
            Self::Fps => PlayerClass {
                name,
                camera_mode: CameraMode::FirstPerson,
                move_speed: 6.0,
                jump_force: 8.0,
                sprint_multiplier: 2.0,
                crouch_multiplier: 0.4,
                eye_height: 1.7,
                mouse_sensitivity: 0.003,
                ..PlayerClass::default()
            },
            Self::Tps => PlayerClass {
                name,
                camera_mode: CameraMode::ThirdPerson,
                move_speed: 5.5,
                jump_force: 7.0,
                sprint_multiplier: 1.8,
                camera_distance: 6.0,
                camera_height_offset: 2.0,
                ..PlayerClass::default()
            },
            Self::Platformer => PlayerClass {
                name,
                camera_mode: CameraMode::ThirdPerson,
                move_speed: 8.0,
                jump_force: 12.0,
                sprint_multiplier: 1.4,
                camera_distance: 8.0,
                camera_height_offset: 1.5,
                ..PlayerClass::default()
            },
            Self::TopDown => PlayerClass {
                name,
                camera_mode: CameraMode::TopDown,
                move_speed: 7.0,
                jump_force: 0.0,
                // camera_height_offset is reused as top-down altitude
                camera_height_offset: 40.0,
                ..PlayerClass::default()
            },
        }
    }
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
        assert_eq!(bp.camera_mode, CameraMode::ThirdPerson);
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
    fn player_class_deserializes_saved_camera_mode() {
        let ron_str = r#"(
            name: "Legacy First Person",
            mesh: "capsule",
            camera_mode: FirstPerson,
        )"#;

        let deserialized: PlayerClass = ron::from_str(ron_str).unwrap();
        assert_eq!(deserialized.camera_mode, CameraMode::FirstPerson);
    }

    #[test]
    fn player_class_preset_builds_correct_camera_mode() {
        assert_eq!(
            PlayerClassPreset::Fps.build("Test".into()).camera_mode,
            CameraMode::FirstPerson
        );
        assert_eq!(
            PlayerClassPreset::Tps.build("Test".into()).camera_mode,
            CameraMode::ThirdPerson
        );
        assert_eq!(
            PlayerClassPreset::Platformer
                .build("Test".into())
                .camera_mode,
            CameraMode::ThirdPerson
        );
        assert_eq!(
            PlayerClassPreset::TopDown.build("Test".into()).camera_mode,
            CameraMode::TopDown
        );
    }

    #[test]
    fn all_presets_produce_valid_player_classes() {
        for preset in PlayerClassPreset::ALL {
            let pc = preset.build(format!("{:?}", preset));
            assert!(!pc.name.is_empty(), "preset name should be set");
            // TopDown intentionally has jump_force = 0 to discourage jumping in overhead games
            if !matches!(preset, PlayerClassPreset::TopDown) {
                assert!(
                    pc.jump_force > 0.0,
                    "{:?} jump_force should be positive",
                    preset
                );
            }
        }
    }

    #[test]
    fn player_class_missing_camera_mode_defaults_to_third_person() {
        let ron_str = r#"(
            name: "New Default",
            mesh: "capsule",
        )"#;

        let deserialized: PlayerClass = ron::from_str(ron_str).unwrap();
        assert_eq!(deserialized.camera_mode, CameraMode::ThirdPerson);
    }

    #[test]
    fn third_person_player_class_starts_with_downward_pitch() {
        let controller = PlayerClass::default().to_character_controller(0.0, None);
        assert_eq!(controller.camera_mode, CameraMode::ThirdPerson);
        assert!(
            controller.pitch < 0.0,
            "third-person controller should start pitched slightly downward"
        );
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
