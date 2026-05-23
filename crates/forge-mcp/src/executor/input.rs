//! Executor for `EngineCommand::InjectInput`.
//!
//! Converts [`InjectInputParams`] into [`InputReplay`] frames and inserts (or
//! appends to) an [`InputReplayQueue`] resource in the ECS world.

use forge_ecs::World;
use forge_input::{InputFrame, InputReplay, InputReplayQueue};

use crate::bridge::{EngineResponse, InjectInputParams};

/// Execute the `InjectInput` command against the world.
///
/// Converts inline `key` / `mouse` events and (optionally) a RON file into
/// [`InputFrame`] values, then inserts or appends them to the world's
/// [`InputReplayQueue`] resource.
///
/// Returns `{ ok: true, frames_queued: N }` on success.
pub fn execute_inject_input(world: &mut World, params: InjectInputParams) -> EngineResponse {
    let mut replay = InputReplay::default();

    // --- Inline key events ---
    for key_evt in &params.keys {
        match key_evt.state.as_str() {
            "Down" => {
                // Frame 0: key down.
                replay.frames.push(InputFrame {
                    frame: 0,
                    keys_down: vec![key_evt.code.clone()],
                    ..Default::default()
                });
                if key_evt.hold_frames > 0 {
                    // Auto-generate the matching key-up at frame `hold_frames`.
                    replay.frames.push(InputFrame {
                        frame: key_evt.hold_frames,
                        keys_up: vec![key_evt.code.clone()],
                        ..Default::default()
                    });
                }
            }
            "Up" => {
                replay.frames.push(InputFrame {
                    frame: 0,
                    keys_up: vec![key_evt.code.clone()],
                    ..Default::default()
                });
            }
            other => {
                return EngineResponse::error(
                    "invalid_key_state",
                    format!(
                        "Key event for '{}' has invalid state '{}'; expected 'Down' or 'Up'",
                        key_evt.code, other
                    ),
                );
            }
        }
    }

    // --- Inline mouse events ---
    for mouse_evt in &params.mouse {
        replay.frames.push(InputFrame {
            frame: mouse_evt.frame,
            mouse_dx: mouse_evt.dx,
            mouse_dy: mouse_evt.dy,
            ..Default::default()
        });
    }

    // --- Optional file-based replay ---
    if let Some(ref path) = params.replay_path {
        match InputReplay::load(path) {
            Ok(file_replay) => {
                replay.frames.extend(file_replay.frames);
            }
            Err(e) => {
                return EngineResponse::error(
                    "replay_load_failed",
                    format!("Failed to load replay file '{path}': {e}"),
                );
            }
        }
    }

    let frames_queued = replay.frames.len();

    // Insert or append to the existing queue resource.
    if let Some(queue) = world.resource_mut::<InputReplayQueue>() {
        queue.replay.frames.extend(replay.frames);
    } else {
        world.insert_resource(InputReplayQueue {
            replay,
            current_frame: 0,
        });
    }

    EngineResponse::success(serde_json::json!({
        "ok": true,
        "frames_queued": frames_queued,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::{KeyEvent, MouseEvent};

    fn make_key_event(code: &str, state: &str, hold_frames: u32) -> KeyEvent {
        KeyEvent {
            code: code.to_string(),
            state: state.to_string(),
            hold_frames,
        }
    }

    fn make_mouse_event(dx: f32, dy: f32, frame: u32) -> MouseEvent {
        MouseEvent { dx, dy, frame }
    }

    #[test]
    fn inject_key_down_with_hold_creates_two_frames() {
        let mut world = World::new();
        let params = InjectInputParams {
            keys: vec![make_key_event("KeyW", "Down", 60)],
            mouse: vec![],
            replay_path: None,
        };
        let resp = execute_inject_input(&mut world, params);
        assert!(resp.is_success());
        match resp {
            EngineResponse::Success(data) => {
                assert_eq!(data["ok"], true);
                assert_eq!(data["frames_queued"], 2);
            }
            _ => panic!("Expected success"),
        }
        let queue = world.resource::<InputReplayQueue>().unwrap();
        assert_eq!(queue.replay.frames.len(), 2);
        assert_eq!(queue.replay.frames[0].keys_down, vec!["KeyW".to_string()]);
        assert_eq!(queue.replay.frames[1].keys_up, vec!["KeyW".to_string()]);
        assert_eq!(queue.replay.frames[1].frame, 60);
    }

    #[test]
    fn inject_mouse_event() {
        let mut world = World::new();
        let params = InjectInputParams {
            keys: vec![],
            mouse: vec![make_mouse_event(5.0, -3.0, 10)],
            replay_path: None,
        };
        let resp = execute_inject_input(&mut world, params);
        assert!(resp.is_success());
        let queue = world.resource::<InputReplayQueue>().unwrap();
        assert_eq!(queue.replay.frames.len(), 1);
        assert_eq!(queue.replay.frames[0].frame, 10);
        assert!((queue.replay.frames[0].mouse_dx - 5.0).abs() < f32::EPSILON);
    }

    #[test]
    fn inject_invalid_state_returns_error() {
        let mut world = World::new();
        let params = InjectInputParams {
            keys: vec![make_key_event("W", "Hold", 0)],
            mouse: vec![],
            replay_path: None,
        };
        let resp = execute_inject_input(&mut world, params);
        assert!(!resp.is_success());
    }

    #[test]
    fn inject_appends_to_existing_queue() {
        let mut world = World::new();
        // First injection.
        let params1 = InjectInputParams {
            keys: vec![make_key_event("W", "Down", 5)],
            mouse: vec![],
            replay_path: None,
        };
        execute_inject_input(&mut world, params1);

        // Second injection — should append.
        let params2 = InjectInputParams {
            keys: vec![make_key_event("S", "Down", 10)],
            mouse: vec![],
            replay_path: None,
        };
        execute_inject_input(&mut world, params2);

        let queue = world.resource::<InputReplayQueue>().unwrap();
        // 2 frames from first call (Down + auto-Up), 2 from second.
        assert_eq!(queue.replay.frames.len(), 4);
    }
}
