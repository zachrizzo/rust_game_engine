//! Game camera system — updates the camera transform based on the character controller.
//!
//! Run this each frame during play mode, AFTER the physics step.
//!
//! To decouple forge-renderer from forge-physics (avoiding circular dependencies),
//! the character system writes to a [`GameCameraState`] resource, and this camera
//! system reads from it.

use std::sync::atomic::{AtomicBool, Ordering};

use forge_ecs::{QueryState, World};
use forge_math::Transform;
use serde::{Deserialize, Serialize};

use crate::camera::Camera;

/// Static flag to ensure we only warn once about missing active cameras.
static WARNED_NO_ACTIVE_CAMERA: AtomicBool = AtomicBool::new(false);

/// Default first-person eye height above entity origin.
/// Mirrors `PlayerClass::DEFAULT_EYE_HEIGHT` from forge-physics (no cross-crate dep).
pub const DEFAULT_EYE_HEIGHT: f32 = 1.6;
/// Default third-person camera distance behind the player.
/// Mirrors `PlayerClass::DEFAULT_CAMERA_DISTANCE` from forge-physics.
pub const DEFAULT_CAMERA_DISTANCE: f32 = 5.0;
/// Default third-person camera height offset above the player pivot.
/// Mirrors `PlayerClass::DEFAULT_CAMERA_HEIGHT_OFFSET` from forge-physics.
pub const DEFAULT_CAMERA_HEIGHT_OFFSET: f32 = 1.5;

/// Camera mode enum (mirrors CameraMode from forge-physics but without the dependency).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum GameCameraMode {
    FirstPerson,
    ThirdPerson,
}

/// Intermediate state written by the character system, read by the camera system.
/// This decouples forge-physics from forge-renderer.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameCameraState {
    pub active: bool,
    pub mode: GameCameraMode,
    pub player_position: glam::Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub eye_height: f32,
    pub distance: f32,
    pub height_offset: f32,
}

impl Default for GameCameraState {
    fn default() -> Self {
        Self {
            active: false,
            mode: GameCameraMode::FirstPerson,
            player_position: glam::Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            eye_height: DEFAULT_EYE_HEIGHT,
            distance: DEFAULT_CAMERA_DISTANCE,
            height_offset: DEFAULT_CAMERA_HEIGHT_OFFSET,
        }
    }
}

/// Set the transform's rotation to face along `look_dir`, treating NEG_Z as the
/// default forward direction.  Does nothing if `look_dir` is near-zero.
fn set_look_rotation(transform: &mut Transform, look_dir: glam::Vec3) {
    if look_dir.length_squared() > 0.0 {
        transform.rotation = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, look_dir);
    }
}

/// Reset the "warned once" flag. Call this when entering play mode so the
/// warning can fire again for a new play session.
pub fn reset_no_camera_warning() {
    WARNED_NO_ACTIVE_CAMERA.store(false, Ordering::Relaxed);
}

/// Game camera system — updates the camera transform based on the character controller.
///
/// Reads [`GameCameraState`] from the world's resources and applies the appropriate
/// first-person or third-person transform to the active [`Camera`] entity.
///
/// If no active camera is found, logs a warning once per play session rather than
/// spamming every frame.
pub fn game_camera_system(world: &mut World) {
    // Clone the resource so we release the immutable borrow before doing mutable queries.
    let state = match world.resource::<GameCameraState>() {
        Some(s) => s.clone(),
        None => return,
    };

    if !state.active {
        return;
    }

    // Find the active camera entity and update its transform.
    let mut query = QueryState::<(&mut Transform, &Camera)>::new(world);
    let mut found = false;
    query.for_each_mut(world, |(transform, camera)| {
        if !camera.is_active {
            return;
        }
        found = true;

        match state.mode {
            GameCameraMode::FirstPerson => {
                let eye_offset = glam::Vec3::new(0.0, state.eye_height, 0.0);
                transform.translation = state.player_position + eye_offset;
                let look_dir = crate::camera::forward_from_yaw_pitch(state.yaw, state.pitch);
                set_look_rotation(transform, look_dir);
            }
            GameCameraMode::ThirdPerson => {
                let target = state.player_position + glam::Vec3::new(0.0, state.height_offset, 0.0);
                let cam_rotation = glam::Quat::from_rotation_y(state.yaw)
                    * glam::Quat::from_rotation_x(state.pitch);
                let back = cam_rotation * glam::Vec3::new(0.0, 0.0, state.distance);
                transform.translation = target + back;
                let look_dir = (target - transform.translation).normalize();
                set_look_rotation(transform, look_dir);
            }
        }
    });

    if !found && !WARNED_NO_ACTIVE_CAMERA.swap(true, Ordering::Relaxed) {
        tracing::warn!("Game camera system: no active Camera entity found.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_ecs::Entity;

    /// Create an active `GameCameraState` for tests, positioned at the given
    /// location with the specified mode. All other fields use sensible defaults.
    fn active_camera_state(
        mode: GameCameraMode,
        player_position: glam::Vec3,
    ) -> GameCameraState {
        GameCameraState {
            active: true,
            mode,
            player_position,
            ..Default::default()
        }
    }

    /// Spawn a camera entity with an active `Camera` and a default transform.
    fn spawn_active_camera(world: &mut World) -> Entity {
        world.spawn((
            Transform::default(),
            Camera {
                is_active: true,
                ..Camera::default()
            },
        ))
    }

    #[test]
    fn default_state_is_inactive() {
        let state = GameCameraState::default();
        assert!(!state.active);
        assert_eq!(state.mode, GameCameraMode::FirstPerson);
        assert_eq!(state.player_position, glam::Vec3::ZERO);
        assert!((state.eye_height - DEFAULT_EYE_HEIGHT).abs() < f32::EPSILON);
        assert!((state.distance - DEFAULT_CAMERA_DISTANCE).abs() < f32::EPSILON);
        assert!((state.height_offset - DEFAULT_CAMERA_HEIGHT_OFFSET).abs() < f32::EPSILON);
    }

    #[test]
    fn system_no_panic_on_empty_world() {
        let mut world = World::new();
        game_camera_system(&mut world);
    }

    #[test]
    fn system_no_panic_with_inactive_state() {
        let mut world = World::new();
        world.insert_resource(GameCameraState::default());
        game_camera_system(&mut world);
    }

    #[test]
    fn first_person_sets_eye_position() {
        let mut world = World::new();
        let entity = spawn_active_camera(&mut world);

        world.insert_resource(active_camera_state(
            GameCameraMode::FirstPerson,
            glam::Vec3::new(10.0, 0.0, 5.0),
        ));

        game_camera_system(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        let expected = glam::Vec3::new(10.0, DEFAULT_EYE_HEIGHT, 5.0);
        assert!((transform.translation - expected).length() < 1e-5);
    }

    #[test]
    fn third_person_offsets_camera_behind_player() {
        let mut world = World::new();
        let entity = spawn_active_camera(&mut world);

        world.insert_resource(active_camera_state(
            GameCameraMode::ThirdPerson,
            glam::Vec3::ZERO,
        ));

        game_camera_system(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        assert!((transform.translation.z - DEFAULT_CAMERA_DISTANCE).abs() < 1e-4);
        assert!((transform.translation.y - DEFAULT_CAMERA_HEIGHT_OFFSET).abs() < 1e-4);
    }

    #[test]
    fn inactive_camera_is_skipped_when_active_exists() {
        let mut world = World::new();
        let inactive_entity = world.spawn((
            Transform::from_translation(glam::Vec3::new(99.0, 99.0, 99.0)),
            Camera {
                is_active: false,
                ..Camera::default()
            },
        ));
        let _active_entity = spawn_active_camera(&mut world);

        world.insert_resource(active_camera_state(
            GameCameraMode::FirstPerson,
            glam::Vec3::ZERO,
        ));

        game_camera_system(&mut world);

        let transform = world.get::<Transform>(inactive_entity).unwrap();
        assert!((transform.translation.x - 99.0).abs() < 1e-5);
    }
}
