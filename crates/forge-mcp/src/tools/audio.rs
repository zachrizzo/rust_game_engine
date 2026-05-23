//! MCP tool for audio playback: `forge_play_sound`.

use crate::bridge::EngineCommand;
use crate::tools::{McpTool, optional_bool, optional_f32, require_str};

/// MCP tool — play a sound clip, optionally looping.
///
/// Input schema:
/// ```json
/// {
///   "clip":    "sounds/footstep.ogg",   // required
///   "volume":  0.8,                      // optional, default 1.0
///   "looping": false                     // optional, default false
/// }
/// ```
///
/// Returns `{ "ok": true }` on one-shot, or `{ "ok": true, "handle": <u64> }` on looping.
/// Returns `EngineResponse::Error` with `code: "audio_clip_not_found"` if the path is invalid.
pub struct PlaySoundTool;

impl McpTool for PlaySoundTool {
    fn name(&self) -> &str {
        "forge_play_sound"
    }

    fn description(&self) -> &str {
        "Play an audio clip (ogg/wav). Optionally loop it and control volume."
    }

    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "clip": {
                    "type": "string",
                    "description": "Path or asset ID of the audio clip (.ogg or .wav)"
                },
                "volume": {
                    "type": "number",
                    "description": "Playback volume (0.0 = silence, 1.0 = full). Defaults to 1.0.",
                    "minimum": 0.0,
                    "maximum": 1.0
                },
                "looping": {
                    "type": "boolean",
                    "description": "Whether the clip should loop indefinitely. Defaults to false."
                }
            },
            "required": ["clip"]
        })
    }

    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let clip = require_str(&input, "clip")?;
        let volume = optional_f32(&input, "volume").unwrap_or(1.0);
        let looping = optional_bool(&input, "looping").unwrap_or(false);
        Ok(EngineCommand::PlaySound {
            clip,
            volume,
            looping,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::EngineCommand;

    #[test]
    fn play_sound_tool_minimal() {
        let tool = PlaySoundTool;
        let input = serde_json::json!({ "clip": "sounds/boom.ogg" });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::PlaySound {
                clip,
                volume,
                looping,
            } => {
                assert_eq!(clip, "sounds/boom.ogg");
                assert!((volume - 1.0).abs() < 1e-6);
                assert!(!looping);
            }
            _ => panic!("Expected PlaySound command"),
        }
    }

    #[test]
    fn play_sound_tool_with_options() {
        let tool = PlaySoundTool;
        let input = serde_json::json!({
            "clip": "music/theme.ogg",
            "volume": 0.5,
            "looping": true
        });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::PlaySound {
                clip,
                volume,
                looping,
            } => {
                assert_eq!(clip, "music/theme.ogg");
                assert!((volume - 0.5).abs() < 1e-6);
                assert!(looping);
            }
            _ => panic!("Expected PlaySound command"),
        }
    }

    #[test]
    fn play_sound_tool_missing_clip() {
        let tool = PlaySoundTool;
        let input = serde_json::json!({ "volume": 0.5 });
        assert!(tool.build_command(input).is_err());
    }

    #[test]
    fn play_sound_tool_schema() {
        let tool = PlaySoundTool;
        let schema = tool.input_schema();
        assert_eq!(schema["type"], "object");
        assert!(schema["properties"].get("clip").is_some());
        assert!(schema["required"].as_array().unwrap().contains(&serde_json::json!("clip")));
    }
}
