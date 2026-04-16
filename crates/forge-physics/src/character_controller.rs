//! Character controller component for player movement and camera control.

use forge_ecs::Component;
use forge_renderer::GameCameraMode;
use serde::{Deserialize, Serialize};

/// Camera perspective mode for the player character.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum CameraMode {
    #[default]
    FirstPerson,
    ThirdPerson,
}

impl From<CameraMode> for GameCameraMode {
    fn from(mode: CameraMode) -> Self {
        match mode {
            CameraMode::FirstPerson => GameCameraMode::FirstPerson,
            CameraMode::ThirdPerson => GameCameraMode::ThirdPerson,
        }
    }
}

/// Player character controller with movement, ground detection, and camera settings.
/// Attach to an entity alongside RigidBody, Collider, and Camera for a playable character.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct CharacterController {
    // Movement
    pub move_speed: f32,
    pub sprint_multiplier: f32,
    pub crouch_multiplier: f32,
    pub jump_force: f32,
    pub air_control: f32,

    // Ground detection
    pub ground_ray_length: f32,
    pub max_slope_angle: f32,

    // Camera
    pub camera_mode: CameraMode,
    pub mouse_sensitivity: f32,
    pub pitch_min: f32,
    pub pitch_max: f32,

    // Eye height
    /// First-person eye height above entity origin.
    pub eye_height: f32,

    // Third-person
    pub camera_distance: f32,
    pub camera_height_offset: f32,

    // Runtime state (not serialized)
    #[serde(skip)]
    pub is_grounded: bool,
    #[serde(skip)]
    pub is_sprinting: bool,
    #[serde(skip)]
    pub is_crouching: bool,
    #[serde(skip)]
    pub yaw: f32,
    #[serde(skip)]
    pub pitch: f32,
    #[serde(skip)]
    pub vertical_velocity: f32,
}

impl CharacterController {
    /// Default air control factor (0 = no air control, 1 = full).
    pub const DEFAULT_AIR_CONTROL: f32 = 0.3;
    /// Default ground detection ray length.
    pub const DEFAULT_GROUND_RAY_LENGTH: f32 = 0.15;
    /// Default maximum slope angle the character can walk on (degrees).
    pub const DEFAULT_MAX_SLOPE_ANGLE: f32 = 45.0;
    /// Default pitch limit in degrees (symmetric around 0).
    pub const DEFAULT_PITCH_LIMIT_DEG: f32 = 89.0;
    /// Default third-person camera height offset for the controller.
    pub const DEFAULT_CAMERA_HEIGHT_OFFSET: f32 = 1.5;

    /// Compute the current speed multiplier based on sprint/crouch state.
    ///
    /// Returns `sprint_multiplier` when sprinting, `crouch_multiplier` when
    /// crouching, or `1.0` for normal movement.
    pub fn speed_multiplier(&self) -> f32 {
        if self.is_sprinting {
            self.sprint_multiplier
        } else if self.is_crouching {
            self.crouch_multiplier
        } else {
            1.0
        }
    }

    /// Compute the forward and right direction vectors from the current yaw.
    ///
    /// Returns `(forward, right)` where both are unit vectors in the XZ plane.
    pub fn facing_vectors(&self) -> (glam::Vec3, glam::Vec3) {
        let forward = glam::Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin()).normalize_or_zero();
        let right = forward.cross(glam::Vec3::Y).normalize_or_zero();
        (forward, right)
    }
}

impl Component for CharacterController {}

impl Default for CharacterController {
    fn default() -> Self {
        use crate::game_mode::PlayerClass;

        Self {
            move_speed: PlayerClass::DEFAULT_MOVE_SPEED,
            sprint_multiplier: PlayerClass::DEFAULT_SPRINT_MULTIPLIER,
            crouch_multiplier: PlayerClass::DEFAULT_CROUCH_MULTIPLIER,
            jump_force: PlayerClass::DEFAULT_JUMP_FORCE,
            air_control: Self::DEFAULT_AIR_CONTROL,
            ground_ray_length: Self::DEFAULT_GROUND_RAY_LENGTH,
            max_slope_angle: Self::DEFAULT_MAX_SLOPE_ANGLE,
            camera_mode: CameraMode::FirstPerson,
            mouse_sensitivity: PlayerClass::DEFAULT_MOUSE_SENSITIVITY,
            pitch_min: (-Self::DEFAULT_PITCH_LIMIT_DEG).to_radians(),
            pitch_max: Self::DEFAULT_PITCH_LIMIT_DEG.to_radians(),
            eye_height: PlayerClass::DEFAULT_EYE_HEIGHT,
            camera_distance: PlayerClass::DEFAULT_CAMERA_DISTANCE,
            camera_height_offset: Self::DEFAULT_CAMERA_HEIGHT_OFFSET,
            is_grounded: false,
            is_sprinting: false,
            is_crouching: false,
            yaw: 0.0,
            pitch: 0.0,
            vertical_velocity: 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_are_sensible() {
        let cc = CharacterController::default();
        assert!(cc.move_speed > 0.0, "move_speed should be positive");
        assert!(
            cc.sprint_multiplier > 1.0,
            "sprint_multiplier should be > 1"
        );
        assert!(
            cc.crouch_multiplier > 0.0 && cc.crouch_multiplier < 1.0,
            "crouch_multiplier should be between 0 and 1"
        );
        assert!(cc.jump_force > 0.0, "jump_force should be positive");
        assert!(
            cc.air_control >= 0.0 && cc.air_control <= 1.0,
            "air_control should be in [0, 1]"
        );
        assert!(
            cc.ground_ray_length > 0.0,
            "ground_ray_length should be positive"
        );
        assert!(
            cc.max_slope_angle > 0.0 && cc.max_slope_angle <= 90.0,
            "max_slope_angle should be in (0, 90]"
        );
        assert!(
            cc.mouse_sensitivity > 0.0,
            "mouse_sensitivity should be positive"
        );
        assert!(cc.pitch_min < 0.0, "pitch_min should be negative");
        assert!(cc.pitch_max > 0.0, "pitch_max should be positive");
        assert!(cc.pitch_min < cc.pitch_max, "pitch_min < pitch_max");
        assert!(
            cc.camera_distance > 0.0,
            "camera_distance should be positive"
        );
        assert_eq!(cc.camera_mode, CameraMode::FirstPerson);
        // Runtime state should start at defaults
        assert!(!cc.is_grounded);
        assert!(!cc.is_sprinting);
        assert!(!cc.is_crouching);
        assert_eq!(cc.yaw, 0.0);
        assert_eq!(cc.pitch, 0.0);
        assert_eq!(cc.vertical_velocity, 0.0);
    }

    #[test]
    fn ron_serialization_roundtrip() {
        let cc = CharacterController {
            move_speed: 10.0,
            sprint_multiplier: 2.0,
            camera_mode: CameraMode::ThirdPerson,
            camera_distance: 8.0,
            ..Default::default()
        };

        let ron_str = ron::ser::to_string_pretty(&cc, ron::ser::PrettyConfig::default()).unwrap();
        let cc2: CharacterController = ron::from_str(&ron_str).unwrap();

        assert_eq!(cc2.move_speed, 10.0);
        assert_eq!(cc2.sprint_multiplier, 2.0);
        assert_eq!(cc2.camera_mode, CameraMode::ThirdPerson);
        assert_eq!(cc2.camera_distance, 8.0);
        // Non-modified fields should survive the roundtrip
        assert_eq!(cc2.jump_force, cc.jump_force);
        assert_eq!(cc2.mouse_sensitivity, cc.mouse_sensitivity);
    }

    #[test]
    fn serde_skip_fields_not_in_serialized_output() {
        let mut cc = CharacterController::default();
        cc.is_grounded = true;
        cc.is_sprinting = true;
        cc.is_crouching = true;
        cc.yaw = 1.5;
        cc.pitch = -0.3;
        cc.vertical_velocity = -9.8;

        let ron_str = ron::ser::to_string(&cc).unwrap();
        assert!(
            !ron_str.contains("is_grounded"),
            "is_grounded should be skipped"
        );
        assert!(
            !ron_str.contains("is_sprinting"),
            "is_sprinting should be skipped"
        );
        assert!(
            !ron_str.contains("is_crouching"),
            "is_crouching should be skipped"
        );
        assert!(!ron_str.contains("yaw"), "yaw should be skipped");
        assert!(
            !ron_str.contains("\"pitch\""),
            "pitch field should be skipped"
        );
        assert!(
            !ron_str.contains("vertical_velocity"),
            "vertical_velocity should be skipped"
        );

        // Deserialize and verify skipped fields are at defaults
        let cc2: CharacterController = ron::from_str(&ron_str).unwrap();
        assert!(!cc2.is_grounded);
        assert!(!cc2.is_sprinting);
        assert!(!cc2.is_crouching);
        assert_eq!(cc2.yaw, 0.0);
        assert_eq!(cc2.pitch, 0.0);
        assert_eq!(cc2.vertical_velocity, 0.0);
    }

    #[test]
    fn camera_mode_variants_serialize_correctly() {
        let first_person = CameraMode::FirstPerson;
        let ron_fp = ron::ser::to_string(&first_person).unwrap();
        assert!(ron_fp.contains("FirstPerson"));
        let deserialized_fp: CameraMode = ron::from_str(&ron_fp).unwrap();
        assert_eq!(deserialized_fp, CameraMode::FirstPerson);

        let third_person = CameraMode::ThirdPerson;
        let ron_tp = ron::ser::to_string(&third_person).unwrap();
        assert!(ron_tp.contains("ThirdPerson"));
        let deserialized_tp: CameraMode = ron::from_str(&ron_tp).unwrap();
        assert_eq!(deserialized_tp, CameraMode::ThirdPerson);
    }
}
