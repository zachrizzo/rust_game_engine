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
    /// Top-down / RTS-style camera orbiting a world-space pivot point.
    ///
    /// Unlike FirstPerson/ThirdPerson — which are driven off the player
    /// character's position — TopDown owns its own pivot and does not depend
    /// on a character controller. A separate input system (not included here,
    /// since it needs `forge-input`) drives the pivot via WASD / edge-pan,
    /// the zoom via mouse wheel, and the yaw via Q/E.
    TopDown,
}

/// Top-down camera parameters. Stored alongside the first/third-person fields
/// in [`GameCameraState`] so a single resource describes all modes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopDownParams {
    /// World-space focus point the camera looks at.
    pub pivot: glam::Vec3,
    /// Camera altitude above the pivot (world units).
    pub height: f32,
    /// Downward pitch in radians. `-PI/2` is straight down; `-PI/4` gives a 45° tilt.
    pub pitch: f32,
    /// Yaw around the world Y axis (radians).
    pub yaw: f32,
    /// Ground-plane pan speed (world-units/sec) applied by the input system.
    pub pan_speed: f32,
    /// Min / max camera altitude, enforced by the zoom handler.
    pub zoom_min: f32,
    pub zoom_max: f32,
    /// Whether edge-of-screen pan is enabled.
    pub edge_pan: bool,
}

impl Default for TopDownParams {
    fn default() -> Self {
        Self {
            pivot: glam::Vec3::ZERO,
            height: 40.0,
            pitch: -std::f32::consts::FRAC_PI_4,
            yaw: 0.0,
            pan_speed: 20.0,
            zoom_min: 8.0,
            zoom_max: 120.0,
            edge_pan: true,
        }
    }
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
    /// Top-down mode parameters. Ignored when `mode` is First/ThirdPerson.
    #[serde(default)]
    pub top_down: TopDownParams,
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
            top_down: TopDownParams::default(),
        }
    }
}

/// Resolved camera placement derived from a [`GameCameraState`].
///
/// First-person, third-person, and top-down all reduce to the same shape:
/// pick a pivot, place the eye at `pivot - forward * distance`, and look at
/// the pivot. This struct is the single source of truth used by both the
/// game-camera ECS system and the editor's render-camera sync.
pub struct CameraPlacement {
    pub eye: glam::Vec3,
    pub focus: glam::Vec3,
    pub yaw: f32,
    pub pitch: f32,
}

/// Compute the camera eye/focus/yaw/pitch for the given game-camera state.
///
/// All three modes share the same math — the only differences are which
/// pivot point and which (yaw, pitch, distance) feed into it:
/// - **FirstPerson**: pivot = player + eye_height·Y; distance = 0
/// - **ThirdPerson**: pivot = player + height_offset·Y; distance = camera_distance
/// - **TopDown**: pivot = top_down.pivot; distance = top_down.height; uses its own yaw/pitch
pub fn compute_camera_placement(state: &GameCameraState) -> CameraPlacement {
    let (pivot, yaw, pitch, distance) = match state.mode {
        GameCameraMode::FirstPerson => (
            state.player_position + glam::Vec3::Y * state.eye_height,
            state.yaw,
            state.pitch,
            0.0,
        ),
        GameCameraMode::ThirdPerson => (
            state.player_position + glam::Vec3::Y * state.height_offset,
            state.yaw,
            state.pitch,
            state.distance,
        ),
        GameCameraMode::TopDown => (
            state.top_down.pivot,
            state.top_down.yaw,
            state.top_down.pitch,
            state.top_down.height,
        ),
    };

    let fwd = crate::camera::forward_from_yaw_pitch(yaw, pitch);
    let eye = pivot - fwd * distance;
    // First-person degenerate case: if eye == pivot, look one unit ahead.
    let focus = if distance > 1e-4 { pivot } else { eye + fwd };
    CameraPlacement {
        eye,
        focus,
        yaw,
        pitch,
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

    let placement = compute_camera_placement(&state);

    let mut query = QueryState::<(&mut Transform, &Camera)>::new(world);
    let mut found = false;
    query.for_each_mut(world, |(transform, camera)| {
        if !camera.is_active {
            return;
        }
        found = true;
        transform.translation = placement.eye;
        transform.rotation = crate::camera::rotation_from_yaw_pitch(placement.yaw, placement.pitch);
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
    fn active_camera_state(mode: GameCameraMode, player_position: glam::Vec3) -> GameCameraState {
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

        // At yaw=0 / pitch=0 the character faces +X, so the camera should sit
        // `distance` units in the -X direction from the player and elevated by
        // `height_offset` along Y.
        let transform = world.get::<Transform>(entity).unwrap();
        assert!((transform.translation.x + DEFAULT_CAMERA_DISTANCE).abs() < 1e-4);
        assert!((transform.translation.y - DEFAULT_CAMERA_HEIGHT_OFFSET).abs() < 1e-4);
        assert!(transform.translation.z.abs() < 1e-4);
    }

    #[test]
    fn top_down_sits_above_pivot() {
        let mut world = World::new();
        let entity = spawn_active_camera(&mut world);

        let pivot = glam::Vec3::new(10.0, 0.0, 5.0);
        let state = GameCameraState {
            active: true,
            mode: GameCameraMode::TopDown,
            top_down: TopDownParams {
                pivot,
                height: 40.0,
                pitch: -std::f32::consts::FRAC_PI_2, // straight down
                yaw: 0.0,
                ..TopDownParams::default()
            },
            ..Default::default()
        };
        world.insert_resource(state);
        game_camera_system(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        // Straight-down look: camera should be 40 units above pivot, same XZ.
        assert!((transform.translation.y - (pivot.y + 40.0)).abs() < 1e-3);
        assert!((transform.translation.x - pivot.x).abs() < 1e-3);
        assert!((transform.translation.z - pivot.z).abs() < 1e-3);
    }

    #[test]
    fn camera_rotation_does_not_roll_at_reverse_yaw() {
        let mut world = World::new();
        let entity = spawn_active_camera(&mut world);

        world.insert_resource(GameCameraState {
            active: true,
            mode: GameCameraMode::FirstPerson,
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            ..Default::default()
        });

        game_camera_system(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        assert!((transform.forward() - glam::Vec3::Z).length() < 1e-5);
        assert!(transform.up().dot(glam::Vec3::Y) > 0.999);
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
