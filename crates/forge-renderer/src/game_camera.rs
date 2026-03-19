//! Game camera system — updates the camera transform based on the character controller.
//!
//! Run this each frame during play mode, AFTER the physics step.
//!
//! To decouple forge-renderer from forge-physics (avoiding circular dependencies),
//! the character system writes to a [`GameCameraState`] resource, and this camera
//! system reads from it.

use forge_ecs::{QueryState, World};
use forge_math::Transform;
use serde::{Deserialize, Serialize};

use crate::camera::Camera;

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
            eye_height: 1.6,
            distance: 5.0,
            height_offset: 1.5,
        }
    }
}

/// Game camera system — updates the camera transform based on the character controller.
///
/// Reads [`GameCameraState`] from the world's resources and applies the appropriate
/// first-person or third-person transform to the active [`Camera`] entity.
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
    query.for_each_mut(world, |(transform, camera)| {
        if !camera.is_active {
            return;
        }

        match state.mode {
            GameCameraMode::FirstPerson => {
                let eye_offset = glam::Vec3::new(0.0, state.eye_height, 0.0);
                transform.translation = state.player_position + eye_offset;
                let look_dir = glam::Vec3::new(
                    state.yaw.cos() * state.pitch.cos(),
                    state.pitch.sin(),
                    state.yaw.sin() * state.pitch.cos(),
                )
                .normalize_or_zero();
                if look_dir.length_squared() > 0.0 {
                    transform.rotation = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, look_dir);
                }
            }
            GameCameraMode::ThirdPerson => {
                let target = state.player_position + glam::Vec3::new(0.0, state.height_offset, 0.0);
                let cam_rotation = glam::Quat::from_rotation_y(state.yaw)
                    * glam::Quat::from_rotation_x(state.pitch);
                let back = cam_rotation * glam::Vec3::new(0.0, 0.0, state.distance);
                transform.translation = target + back;
                // Look at the target.
                let look_dir = (target - transform.translation).normalize();
                if look_dir.length_squared() > 0.0 {
                    transform.rotation = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, look_dir);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_is_inactive() {
        let state = GameCameraState::default();
        assert!(!state.active);
        assert_eq!(state.mode, GameCameraMode::FirstPerson);
        assert_eq!(state.player_position, glam::Vec3::ZERO);
        assert!((state.eye_height - 1.6).abs() < f32::EPSILON);
        assert!((state.distance - 5.0).abs() < f32::EPSILON);
        assert!((state.height_offset - 1.5).abs() < f32::EPSILON);
    }

    #[test]
    fn system_no_panic_on_empty_world() {
        let mut world = World::new();
        // No resource, no entities — should just return early.
        game_camera_system(&mut world);
    }

    #[test]
    fn system_no_panic_with_inactive_state() {
        let mut world = World::new();
        world.insert_resource(GameCameraState::default()); // active = false
        game_camera_system(&mut world);
    }

    #[test]
    fn first_person_sets_eye_position() {
        let mut world = World::new();
        let entity = world.spawn((
            Transform::default(),
            Camera {
                is_active: true,
                ..Camera::default()
            },
        ));

        world.insert_resource(GameCameraState {
            active: true,
            mode: GameCameraMode::FirstPerson,
            player_position: glam::Vec3::new(10.0, 0.0, 5.0),
            yaw: 0.0,
            pitch: 0.0,
            eye_height: 1.6,
            distance: 5.0,
            height_offset: 1.5,
        });

        game_camera_system(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        let expected = glam::Vec3::new(10.0, 1.6, 5.0);
        assert!((transform.translation - expected).length() < 1e-5);
    }

    #[test]
    fn third_person_offsets_camera_behind_player() {
        let mut world = World::new();
        let entity = world.spawn((
            Transform::default(),
            Camera {
                is_active: true,
                ..Camera::default()
            },
        ));

        world.insert_resource(GameCameraState {
            active: true,
            mode: GameCameraMode::ThirdPerson,
            player_position: glam::Vec3::new(0.0, 0.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            eye_height: 1.6,
            distance: 5.0,
            height_offset: 1.5,
        });

        game_camera_system(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        // With yaw=0, pitch=0 the camera should be offset along +Z (behind in right-hand coords).
        assert!((transform.translation.z - 5.0).abs() < 1e-4);
        assert!((transform.translation.y - 1.5).abs() < 1e-4);
    }

    #[test]
    fn inactive_camera_is_skipped() {
        let mut world = World::new();
        let entity = world.spawn((
            Transform::from_translation(glam::Vec3::new(99.0, 99.0, 99.0)),
            Camera {
                is_active: false,
                ..Camera::default()
            },
        ));

        world.insert_resource(GameCameraState {
            active: true,
            mode: GameCameraMode::FirstPerson,
            player_position: glam::Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            eye_height: 1.6,
            distance: 5.0,
            height_offset: 1.5,
        });

        game_camera_system(&mut world);

        // Transform should remain unchanged since camera.is_active == false.
        let transform = world.get::<Transform>(entity).unwrap();
        assert!((transform.translation.x - 99.0).abs() < 1e-5);
    }
}
