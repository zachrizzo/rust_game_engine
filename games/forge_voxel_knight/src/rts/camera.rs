//! RTS camera toggle — third increment; pan/zoom/rotate — fourth increment.
//!
//! Press Tab to toggle between the first-person player view and a top-down RTS
//! overview camera. Stores state in `CommandViewState`.
//!
//! When `CommandViewState.active` is true:
//!   - `gated_rts_camera_system` runs `rts_camera_system` each frame, which
//!     handles WASD pan, scroll zoom, and Q/E rotate on the `RtsCameraController`
//!     entity spawned in `setup_rts_economy`.
//!   - `sync_command_camera_system` copies the controller's state to
//!     `GameCameraState.top_down` so the renderer always sees up-to-date values.
//!
//! When `CommandViewState.active` is false, `sync_game_camera` in
//! `player_input_system` (lib.rs) restores `FirstPerson` mode on the next frame.

use forge_ecs::{QueryState, World};
use forge_gameplay::controllers::rts::{RtsCameraController, rts_camera_system};
use forge_input::{InputState, KeyCode};
use forge_renderer::{GameCameraMode, GameCameraState, game_camera::TopDownParams};
use serde::{Deserialize, Serialize};

// ── Resource ──────────────────────────────────────────────────────────────────

/// Tracks whether the RTS top-down command view is active.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CommandViewState {
    pub active: bool,
}

impl Default for CommandViewState {
    fn default() -> Self {
        Self { active: false }
    }
}

// ── Systems ───────────────────────────────────────────────────────────────────

/// Toggle the RTS command view with the Tab key.
///
/// - Tab → activates top-down camera mode (actual params come from
///   `RtsCameraController` via `sync_command_camera_system`).
/// - Tab again → returns to first-person.
pub fn camera_toggle_system(world: &mut World) {
    if !super::super::is_running(world) {
        return;
    }

    let tab_pressed = world
        .resource::<InputState>()
        .map(|i| i.key_just_pressed(KeyCode::Tab) && !i.viewport_consumed())
        .unwrap_or(false);

    if !tab_pressed {
        return;
    }

    let currently_active = world
        .resource::<CommandViewState>()
        .map(|s| s.active)
        .unwrap_or(false);

    let new_active = !currently_active;
    world.insert_resource(CommandViewState { active: new_active });

    if new_active {
        // Switch renderer to top-down mode. Actual params come from
        // `sync_command_camera_system` which runs each frame.
        if let Some(cam) = world.resource_mut::<GameCameraState>() {
            cam.active = true;
            cam.mode = GameCameraMode::TopDown;
        }
    }
    // Deactivation: `sync_game_camera` in `player_input_system` will restore
    // FirstPerson on the next frame when active is false.
}

/// Run `rts_camera_system` only when the command view is active.
///
/// Register this in `PRE_UPDATE` so input is processed before rendering.
pub fn gated_rts_camera_system(world: &mut World) {
    let active = world
        .resource::<CommandViewState>()
        .map(|s| s.active)
        .unwrap_or(false);
    if !active {
        return;
    }
    rts_camera_system(world);
}

/// Copy the first `RtsCameraController`'s state to `GameCameraState.top_down`
/// every frame while the command view is active.
pub fn sync_command_camera_system(world: &mut World) {
    let active = world
        .resource::<CommandViewState>()
        .map(|s| s.active)
        .unwrap_or(false);
    if !active {
        return;
    }

    // Read controller state.
    let ctrl_state: Option<(glam::Vec3, f32, f32, f32)> = {
        let mut q = QueryState::<&RtsCameraController>::new(world);
        q.collect(world)
            .into_iter()
            .next()
            .map(|ctrl| (ctrl.pivot, ctrl.altitude, ctrl.pitch, ctrl.yaw))
    };

    let Some((pivot, altitude, pitch, yaw)) = ctrl_state else {
        return;
    };

    // Push controller state into GameCameraState.
    if let Some(cam) = world.resource_mut::<GameCameraState>() {
        cam.active = true;
        cam.mode = GameCameraMode::TopDown;
        cam.top_down = TopDownParams {
            pivot,
            height: altitude,
            pitch,
            yaw,
            pan_speed: 28.0,
            zoom_min: 20.0,
            zoom_max: 140.0,
            edge_pan: false,
        };
    }
}
