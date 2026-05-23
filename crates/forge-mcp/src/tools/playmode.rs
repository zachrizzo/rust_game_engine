//! Play mode tools: play/stop, enter/exit play mode, game mode config,
//! character spawning and properties, spawn points.

use crate::bridge::EngineCommand;
use crate::tools::{
    define_name_vec3_tool, define_no_param_tool, f32_array3_schema, optional_bool, optional_str,
    require_f32_array3, require_json_value, require_str,
};

// ── No-param play mode tools ──

define_no_param_tool!(
    PlayTool,
    "forge_play",
    "Start playing/running the game.",
    EngineCommand::Play
);

define_no_param_tool!(
    StopTool,
    "forge_stop",
    "Stop the running game.",
    EngineCommand::Stop
);

define_no_param_tool!(
    EnterPlayModeTool,
    "forge_enter_play_mode",
    "Enter play mode: activate physics, scripting, and character controllers.",
    EngineCommand::EnterPlayMode
);

define_no_param_tool!(
    ExitPlayModeTool,
    "forge_exit_play_mode",
    "Exit play mode: deactivate physics, scripting, and character controllers.",
    EngineCommand::ExitPlayMode
);

define_no_param_tool!(
    GetGameModeTool,
    "forge_get_game_mode",
    "Return the current GameModeConfig as JSON, including gravity, camera mode, spawn behavior, and player movement settings.",
    EngineCommand::GetGameMode
);

// ── Player / character tools ──

define_name_vec3_tool!(
    TeleportPlayerTool,
    "forge_teleport_player",
    "Teleport a player entity to a new position.",
    "position",
    "Target position [x, y, z]",
    TeleportPlayer,
    position
);

pub struct SpawnPlayerTool;
impl crate::tools::McpTool for SpawnPlayerTool {
    fn name(&self) -> &str {
        "forge_spawn_player"
    }
    fn description(&self) -> &str {
        "Spawn a playable character entity with CharacterController, RigidBody, Capsule Collider, and Camera at a position."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "position": f32_array3_schema("Spawn position [x, y, z]"),
                "name": { "type": "string", "description": "Entity name (default: 'Player')" },
                "camera_mode": { "type": "string", "description": "Camera mode: 'first_person' or 'third_person' (default: first_person)" }
            },
            "required": ["position"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let position = require_f32_array3(&input, "position")?;
        let name = optional_str(&input, "name");
        let camera_mode = optional_str(&input, "camera_mode");
        Ok(EngineCommand::SpawnPlayer {
            position,
            name,
            camera_mode,
        })
    }
}

pub struct SetCharacterPropertyTool;
impl crate::tools::McpTool for SetCharacterPropertyTool {
    fn name(&self) -> &str {
        "forge_set_character_property"
    }
    fn description(&self) -> &str {
        "Update a CharacterController field by entity name. Properties: move_speed, sprint_multiplier, crouch_multiplier, jump_force, air_control, mouse_sensitivity, camera_mode, camera_distance, camera_height_offset."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "Entity name" },
                "property": { "type": "string", "description": "CharacterController field name" },
                "value": { "description": "New value for the property (number, string, or bool)" }
            },
            "required": ["name", "property", "value"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let name = require_str(&input, "name")?;
        let property = require_str(&input, "property")?;
        let value = require_json_value(&input, "value")?;
        Ok(EngineCommand::SetCharacterProperty {
            name,
            property,
            value,
        })
    }
}

pub struct SetGameModeTool;
impl crate::tools::McpTool for SetGameModeTool {
    fn name(&self) -> &str {
        "forge_set_game_mode"
    }
    fn description(&self) -> &str {
        "Set a GameModeConfig property. Properties: gravity ([x,y,z]), default_camera_mode (first_person|third_person), spawn_behavior (at_editor_camera|at_spawn_point|at_origin), cursor_lock_on_play (bool), show_crosshair (bool), player_move_speed (number), player_jump_force (number), player_sprint_multiplier (number)."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "property": { "type": "string", "description": "GameModeConfig field name" },
                "value": { "description": "New value for the property (number, string, bool, or array)" }
            },
            "required": ["property", "value"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let property = require_str(&input, "property")?;
        let value = require_json_value(&input, "value")?;
        Ok(EngineCommand::SetGameMode { property, value })
    }
}

pub struct AddSpawnPointTool;
impl crate::tools::McpTool for AddSpawnPointTool {
    fn name(&self) -> &str {
        "forge_add_spawn_point"
    }
    fn description(&self) -> &str {
        "Create a Spawn Point entity at a position with a label. Used by SpawnBehavior::AtSpawnPoint to determine where players spawn."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "position": f32_array3_schema("Spawn point position [x, y, z]"),
                "label": { "type": "string", "description": "Human-readable label for the spawn point" },
                "is_default": { "type": "boolean", "description": "Whether this is the default spawn point (default: true)" }
            },
            "required": ["position", "label"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let position = require_f32_array3(&input, "position")?;
        let label = require_str(&input, "label")?;
        let is_default = optional_bool(&input, "is_default").unwrap_or(true);
        Ok(EngineCommand::AddSpawnPoint {
            position,
            label,
            is_default,
        })
    }
}

// ── FIX-B: Frame-control tools ──

pub struct StepTool;
impl crate::tools::McpTool for StepTool {
    fn name(&self) -> &str { "forge_step" }
    fn description(&self) -> &str {
        "Advance the simulation by exactly N frames (tick-accurate, ignores wall-clock). \
         Uses AppStepRequest so the engine processes the frames on its own thread. \
         Returns { ok, tick_before, tick_after } where tick_after = tick_before + frames."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "frames": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "Number of frames to advance (must be >= 1)"
                }
            },
            "required": ["frames"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<crate::bridge::EngineCommand, String> {
        let frames = input
            .get("frames")
            .and_then(|v| v.as_u64())
            .ok_or_else(|| "Missing required parameter: frames".to_string())?;
        if frames == 0 {
            return Err("frames must be >= 1".to_string());
        }
        Ok(crate::bridge::EngineCommand::StepFrames { frames: frames as u32 })
    }
}

crate::tools::define_no_param_tool!(
    PauseTool,
    "forge_pause",
    "Pause the simulation (sets PlayMode to Paused). Returns { ok, previous_mode }.",
    crate::bridge::EngineCommand::PauseSim
);

crate::tools::define_no_param_tool!(
    ResumeTool,
    "forge_resume",
    "Resume the simulation (sets PlayMode to Playing). Returns { ok, previous_mode }.",
    crate::bridge::EngineCommand::ResumeSim
);

pub struct SetTimeScaleTool;
impl crate::tools::McpTool for SetTimeScaleTool {
    fn name(&self) -> &str { "forge_set_time_scale" }
    fn description(&self) -> &str {
        "Set the global time-scale multiplier. 1.0 = realtime, 0.5 = half speed, 2.0 = double. \
         Negative values are clamped to 0.0. Returns { ok, previous_scale, new_scale }."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "scale": {
                    "type": "number",
                    "description": "Time scale multiplier (clamped to >= 0.0, 1.0 = realtime)"
                }
            },
            "required": ["scale"]
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<crate::bridge::EngineCommand, String> {
        let scale = crate::tools::require_f32(&input, "scale")?;
        Ok(crate::bridge::EngineCommand::SetTimeScale { scale: scale.max(0.0) })
    }
}

#[cfg(test)]
mod fixb_tests {
    use super::*;
    use crate::bridge::EngineCommand;
    use crate::tools::McpTool;

    #[test]
    fn step_tool_valid_input() {
        let cmd = StepTool.build_command(serde_json::json!({ "frames": 5 })).unwrap();
        match cmd {
            EngineCommand::StepFrames { frames } => assert_eq!(frames, 5),
            _ => panic!("expected StepFrames"),
        }
    }

    #[test]
    fn step_tool_missing_frames() {
        let result = StepTool.build_command(serde_json::json!({}));
        assert!(result.is_err());
    }

    #[test]
    fn step_tool_zero_frames() {
        let result = StepTool.build_command(serde_json::json!({ "frames": 0 }));
        assert!(result.is_err());
    }

    #[test]
    fn pause_tool_no_params() {
        let cmd = PauseTool.build_command(serde_json::json!({})).unwrap();
        assert!(matches!(cmd, EngineCommand::PauseSim));
    }

    #[test]
    fn resume_tool_no_params() {
        let cmd = ResumeTool.build_command(serde_json::json!({})).unwrap();
        assert!(matches!(cmd, EngineCommand::ResumeSim));
    }

    #[test]
    fn set_time_scale_valid() {
        let cmd = SetTimeScaleTool.build_command(serde_json::json!({ "scale": 2.0 })).unwrap();
        match cmd {
            EngineCommand::SetTimeScale { scale } => assert!((scale - 2.0).abs() < f32::EPSILON),
            _ => panic!("expected SetTimeScale"),
        }
    }

    #[test]
    fn set_time_scale_negative_clamped() {
        let cmd = SetTimeScaleTool.build_command(serde_json::json!({ "scale": -1.0 })).unwrap();
        match cmd {
            EngineCommand::SetTimeScale { scale } => assert_eq!(scale, 0.0),
            _ => panic!("expected SetTimeScale"),
        }
    }

    #[test]
    fn set_time_scale_missing() {
        let result = SetTimeScaleTool.build_command(serde_json::json!({}));
        assert!(result.is_err());
    }
}
