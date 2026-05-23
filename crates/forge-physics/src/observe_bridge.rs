//! Bridge-writer systems that copy physics/renderer runtime state into the
//! lightweight `forge-observe` resources.
//!
//! These systems break the coupling between `forge-observe` (which cannot
//! depend on `forge-physics` or `forge-renderer` without creating circular
//! dependencies) and the actual game-state sources.
//!
//! # Registration
//!
//! Both systems should run in the UPDATE stage, before `observation_update_system`
//! which runs in POST_UPDATE.  Register them via `App::add_system(...)`:
//!
//! ```rust,ignore
//! use forge_physics::observe_bridge::{
//!     character_obs_bridge_system, camera_obs_bridge_system,
//! };
//! app.add_system(character_obs_bridge_system);
//! app.add_system(camera_obs_bridge_system);
//! ```

use forge_ecs::{QueryState, World};
use forge_observe::system::{CameraObsState, PlayerCharacterObs, PlayerVelocityObs};
use forge_renderer::GameCameraState;

use crate::character_controller::CharacterController;
use crate::components::Velocity;

/// Copy the first `CharacterController` + `Velocity` component pair found into
/// the `PlayerVelocityObs` and `PlayerCharacterObs` bridge resources so the
/// `forge-observe` producer can read them without depending on `forge-physics`.
///
/// Runs in UPDATE, before `observation_update_system` (POST_UPDATE).
pub fn character_obs_bridge_system(world: &mut World) {
    // Collect from the query first to release the immutable borrow.
    let snapshot: Option<(PlayerVelocityObs, PlayerCharacterObs)> = {
        let mut q = QueryState::<(&CharacterController, &Velocity)>::new(world);
        let mut found = None;
        q.for_each(world, |(cc, vel)| {
            if found.is_some() {
                return; // use the first player entity only
            }
            found = Some((
                PlayerVelocityObs {
                    linear: [vel.linear.x, vel.linear.y, vel.linear.z],
                },
                PlayerCharacterObs {
                    yaw: cc.yaw,
                    pitch: cc.pitch,
                    grounded: cc.is_grounded,
                    health: None, // health is not tracked by the character controller
                },
            ));
        });
        found
    };

    if let Some((vel_obs, char_obs)) = snapshot {
        world.insert_resource(vel_obs);
        world.insert_resource(char_obs);
    }
}

/// Copy the `GameCameraState` resource (written by `game_camera_system` / the
/// demo's `sync_game_camera_state`) into the `CameraObsState` bridge resource
/// so that `observation_update_system` can report camera position and mode.
///
/// Runs in UPDATE, before `observation_update_system` (POST_UPDATE).
pub fn camera_obs_bridge_system(world: &mut World) {
    let snapshot: Option<CameraObsState> = world.resource::<GameCameraState>().map(|gcs| {
        // Derive the eye position using the same math as `compute_camera_placement`.
        let placement = forge_renderer::compute_camera_placement(gcs);
        let fwd = (placement.focus - placement.eye).normalize_or_zero();
        let mode = match gcs.mode {
            forge_renderer::GameCameraMode::FirstPerson => "FirstPerson",
            forge_renderer::GameCameraMode::ThirdPerson => "ThirdPerson",
            forge_renderer::GameCameraMode::TopDown => "TopDown",
        };
        CameraObsState {
            pos: [placement.eye.x, placement.eye.y, placement.eye.z],
            fwd: [fwd.x, fwd.y, fwd.z],
            mode: mode.to_string(),
        }
    });

    if let Some(cam_obs) = snapshot {
        world.insert_resource(cam_obs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_math::Transform;
    use forge_renderer::{GameCameraMode, GameCameraState};

    use crate::character_controller::CharacterController;
    use crate::components::Velocity;

    #[test]
    fn character_bridge_writes_velocity_and_angles() {
        let mut world = forge_ecs::World::new();

        let mut cc = CharacterController::default();
        cc.yaw = 1.0;
        cc.pitch = 0.3;
        cc.is_grounded = true;

        let vel = Velocity::from_linear(glam::Vec3::new(2.0, 0.0, -1.0));

        world.spawn((cc, vel, Transform::default()));

        character_obs_bridge_system(&mut world);

        let vel_obs = world.resource::<PlayerVelocityObs>().expect("PlayerVelocityObs");
        assert!((vel_obs.linear[0] - 2.0).abs() < 1e-5, "vx");
        assert!((vel_obs.linear[2] + 1.0).abs() < 1e-5, "vz");

        let char_obs = world.resource::<PlayerCharacterObs>().expect("PlayerCharacterObs");
        assert!((char_obs.yaw - 1.0).abs() < 1e-5, "yaw");
        assert!((char_obs.pitch - 0.3).abs() < 1e-5, "pitch");
        assert!(char_obs.grounded, "grounded");
    }

    #[test]
    fn character_bridge_no_panic_on_empty_world() {
        let mut world = forge_ecs::World::new();
        character_obs_bridge_system(&mut world);
        // No resources inserted when no CharacterController exists.
        assert!(world.resource::<PlayerVelocityObs>().is_none());
    }

    #[test]
    fn camera_bridge_writes_position_and_mode() {
        let mut world = forge_ecs::World::new();

        // First-person at origin, no yaw/pitch → camera is at eye height above player.
        let gcs = GameCameraState {
            active: true,
            mode: GameCameraMode::FirstPerson,
            player_position: glam::Vec3::new(0.0, 0.0, 0.0),
            yaw: 0.0,
            pitch: 0.0,
            ..GameCameraState::default()
        };
        world.insert_resource(gcs);

        camera_obs_bridge_system(&mut world);

        let cam_obs = world.resource::<CameraObsState>().expect("CameraObsState");
        assert_eq!(cam_obs.mode, "FirstPerson");
        // Eye should be above the player (y = eye_height).
        assert!(cam_obs.pos[1] > 0.0, "camera y should be above ground");
    }

    #[test]
    fn camera_bridge_no_panic_on_empty_world() {
        let mut world = forge_ecs::World::new();
        camera_obs_bridge_system(&mut world);
        assert!(world.resource::<CameraObsState>().is_none());
    }
}
