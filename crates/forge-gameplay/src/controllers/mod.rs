//! Genre-specific character controllers built on top of forge-physics.
//!
//! - [`fps`] — First-person controller (mouse-look, WASD, jump, sprint).
//! - [`tps`] — Third-person controller (camera-relative, spring follow-cam). [stub — see W3]
//! - [`rts`] — RTS top-down controller (pan/zoom/rotate, selection, click-to-move). [stub — see W4]
//!
//! # Design note: CharacterController component location
//!
//! `CharacterController` (and its companion `CameraMode`) intentionally remain
//! in `forge-physics`. Two constraints prevent moving them here:
//!
//! 1. `CharacterController::default()` reads `PlayerClass::DEFAULT_*` constants
//!    from `forge_physics::game_mode`, and `CharacterController` is constructed
//!    by `forge_physics::player::spawn_player_entity`. Moving the type would
//!    either split the `PlayerClass` coupling or force a circular dependency
//!    (`forge-gameplay → forge-physics → forge-gameplay`).
//!
//! 2. `CameraMode` already implements `From<CameraMode> for GameCameraMode`
//!    (forge-renderer type), tying it to a renderer dependency that
//!    `forge-gameplay` deliberately avoids.
//!
//! The gameplay controllers consume `CharacterController` as an opaque ECS
//! component via `forge_physics::CharacterController` and translate input
//! into velocity/transform mutations.

pub mod fps;
pub mod rts;
pub mod tps;

pub use rts::{
    RtsCameraController, RtsDragSelect, RtsSelectionGroups, RtsUnit,
    rts_camera_system, rts_command_system, rts_pathfind_system, rts_selection_system,
};
