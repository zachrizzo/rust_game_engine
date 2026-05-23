//! MCP tool: `forge_inject_input` — inject scripted keyboard / mouse input.

use crate::bridge::{EngineCommand, InjectInputParams, KeyEvent, MouseEvent};
use crate::tools::McpTool;

/// `forge_inject_input` — inject keyboard and/or mouse events into the engine.
///
/// This is the primary tool for AI-driven game verification: describe which
/// keys to hold and for how many frames, and the engine will process them
/// deterministically via [`InputReplayQueue`].
pub struct InjectInputTool;

impl McpTool for InjectInputTool {
    fn name(&self) -> &str {
        "forge_inject_input"
    }

    fn description(&self) -> &str {
        "Inject scripted keyboard and mouse input into the running engine. \
         Specify key press/release events (with optional hold duration) and \
         mouse delta events, or supply the path to a RON replay file. \
         The events are queued as an InputReplayQueue resource and applied \
         frame-by-frame. Use this to drive the game without a real keyboard, \
         e.g. to verify movement: press W for 60 frames and check position."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "keys": {
                    "type": "array",
                    "description": "Key press/release events to queue.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "code": {
                                "type": "string",
                                "description": "Key code, e.g. \"KeyW\", \"W\", \"Space\", \"ShiftLeft\"."
                            },
                            "state": {
                                "type": "string",
                                "enum": ["Down", "Up"],
                                "description": "\"Down\" to press, \"Up\" to release."
                            },
                            "hold_frames": {
                                "type": "integer",
                                "minimum": 0,
                                "description": "When state is \"Down\", automatically generate a key-up after this many frames."
                            }
                        },
                        "required": ["code", "state"]
                    }
                },
                "mouse": {
                    "type": "array",
                    "description": "Mouse delta events to queue.",
                    "items": {
                        "type": "object",
                        "properties": {
                            "dx": {
                                "type": "number",
                                "description": "Horizontal mouse delta."
                            },
                            "dy": {
                                "type": "number",
                                "description": "Vertical mouse delta."
                            },
                            "frame": {
                                "type": "integer",
                                "minimum": 0,
                                "description": "Absolute frame index at which this delta is applied."
                            }
                        },
                        "required": ["dx", "dy", "frame"]
                    }
                },
                "replay_path": {
                    "type": "string",
                    "description": "Optional path to a RON InputReplay file. Frames are appended after any inline key/mouse events."
                }
            }
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        // --- keys ---
        let keys: Vec<KeyEvent> = match input.get("keys").and_then(|v| v.as_array()) {
            Some(arr) => arr
                .iter()
                .map(|v| {
                    let code = v
                        .get("code")
                        .and_then(|c| c.as_str())
                        .ok_or("Key event missing 'code'")?
                        .to_string();
                    let state = v
                        .get("state")
                        .and_then(|s| s.as_str())
                        .ok_or("Key event missing 'state'")?
                        .to_string();
                    // Validate state at parse time (D-validate-state fix).
                    if state != "Down" && state != "Up" {
                        return Err(format!(
                            "invalid state '{state}' — must be 'Down' or 'Up'"
                        ));
                    }
                    let hold_frames = v
                        .get("hold_frames")
                        .and_then(|h| h.as_u64())
                        .unwrap_or(0) as u32;
                    Ok(KeyEvent { code, state, hold_frames })
                })
                .collect::<Result<Vec<_>, String>>()?,
            None => vec![],
        };

        // --- mouse ---
        let mouse: Vec<MouseEvent> = match input.get("mouse").and_then(|v| v.as_array()) {
            Some(arr) => arr
                .iter()
                .map(|v| {
                    let dx = v
                        .get("dx")
                        .and_then(|d| d.as_f64())
                        .ok_or("Mouse event missing 'dx'")? as f32;
                    let dy = v
                        .get("dy")
                        .and_then(|d| d.as_f64())
                        .ok_or("Mouse event missing 'dy'")? as f32;
                    let frame = v
                        .get("frame")
                        .and_then(|f| f.as_u64())
                        .ok_or("Mouse event missing 'frame'")? as u32;
                    Ok(MouseEvent { dx, dy, frame })
                })
                .collect::<Result<Vec<_>, &'static str>>()
                .map_err(|e| e.to_string())?,
            None => vec![],
        };

        let replay_path = input
            .get("replay_path")
            .and_then(|v| v.as_str())
            .map(String::from);

        Ok(EngineCommand::InjectInput(InjectInputParams {
            keys,
            mouse,
            replay_path,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_command_with_key_down() {
        let tool = InjectInputTool;
        let input = serde_json::json!({
            "keys": [{ "code": "KeyW", "state": "Down", "hold_frames": 60 }]
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::InjectInput(params) => {
                assert_eq!(params.keys.len(), 1);
                assert_eq!(params.keys[0].code, "KeyW");
                assert_eq!(params.keys[0].state, "Down");
                assert_eq!(params.keys[0].hold_frames, 60);
                assert!(params.mouse.is_empty());
                assert!(params.replay_path.is_none());
            }
            _ => panic!("Expected InjectInput"),
        }
    }

    #[test]
    fn build_command_empty_input() {
        let tool = InjectInputTool;
        let input = serde_json::json!({});
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::InjectInput(params) => {
                assert!(params.keys.is_empty());
                assert!(params.mouse.is_empty());
                assert!(params.replay_path.is_none());
            }
            _ => panic!("Expected InjectInput"),
        }
    }

    #[test]
    fn build_command_with_replay_path() {
        let tool = InjectInputTool;
        let input = serde_json::json!({
            "replay_path": "/tmp/test.ron"
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::InjectInput(params) => {
                assert_eq!(params.replay_path.as_deref(), Some("/tmp/test.ron"));
            }
            _ => panic!("Expected InjectInput"),
        }
    }

    #[test]
    fn build_command_missing_code_returns_err() {
        let tool = InjectInputTool;
        let input = serde_json::json!({
            "keys": [{ "state": "Down" }]
        });
        let result = tool.build_command(input);
        assert!(result.is_err());
    }

    #[test]
    fn schema_has_type_object_and_properties() {
        let tool = InjectInputTool;
        let schema = tool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema["properties"].is_object());
    }

    #[test]
    fn build_command_rejects_bad_state() {
        let tool = InjectInputTool;
        let input = serde_json::json!({
            "keys": [{ "code": "KeyW", "state": "Foo", "hold_frames": 10 }]
        });
        let result = tool.build_command(input);
        assert!(result.is_err());
        let msg = result.unwrap_err();
        assert!(
            msg.contains("Foo"),
            "Error message should contain the bad state value, got: {msg}"
        );
    }

    #[test]
    fn build_command_accepts_valid_states() {
        let tool = InjectInputTool;
        // "Down" is valid
        let input_down = serde_json::json!({
            "keys": [{ "code": "KeyW", "state": "Down" }]
        });
        assert!(tool.build_command(input_down).is_ok());
        // "Up" is valid
        let input_up = serde_json::json!({
            "keys": [{ "code": "KeyW", "state": "Up" }]
        });
        assert!(tool.build_command(input_up).is_ok());
    }
}
