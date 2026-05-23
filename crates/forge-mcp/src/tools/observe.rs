//! Observation MCP tools: get a compact game-state snapshot or delta.

use crate::bridge::EngineCommand;
use crate::tools::McpTool;

/// Return the full `Observation` snapshot (tick, sim_time, player pos/vel, camera, flags, ...).
/// ~400 bytes JSON; use this when the agent wants the complete current state.
pub struct ObserveTool;
impl McpTool for ObserveTool {
    fn name(&self) -> &str {
        "forge_observe"
    }
    fn description(&self) -> &str {
        "Return the current game-state observation snapshot. \
         Includes simulation tick, play mode, time scale, player position/velocity/heading, \
         camera position/forward/mode, event count, and game flags (win/lose/score). \
         This is the primary tool for AI agents to verify player movement and world state. \
         ~400 bytes JSON."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({ "type": "object", "properties": {} })
    }
    fn build_command(&self, _input: serde_json::Value) -> Result<EngineCommand, String> {
        Ok(EngineCommand::Observe)
    }
}

/// Return only what changed since the last frame — much smaller payload when idle.
/// ~80 bytes JSON when the player hasn't moved.
pub struct ObserveDiffTool;
impl McpTool for ObserveDiffTool {
    fn name(&self) -> &str {
        "forge_observe_diff"
    }
    fn description(&self) -> &str {
        "Return a compact delta between the previous frame's observation and the current one. \
         Only non-zero fields are included (position delta, velocity delta, event count, \
         selection and play-mode change flags). ~80 bytes when idle. \
         Use `since_tick` to tag your query; the actual diff window is always previous→current frame."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "since_tick": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Informational: the tick you last observed. \
                                    The diff is always from the previous frame to now."
                }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let since_tick = input
            .get("since_tick")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        Ok(EngineCommand::ObserveDiff { since_tick })
    }
}

/// Drain gameplay events since a given tick.
pub struct GetEventsTool;
impl McpTool for GetEventsTool {
    fn name(&self) -> &str {
        "forge_get_events"
    }
    fn description(&self) -> &str {
        "Return gameplay events from the EventBuffer. If since_tick is supplied, returns \
         only events with tick > since_tick; otherwise returns the last 50 events."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "since_tick": { "type": "integer", "minimum": 0,
                    "description": "Only return events with tick > since_tick." }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let since_tick = input.get("since_tick").and_then(|v| v.as_u64());
        Ok(EngineCommand::GetEvents { since_tick })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::EngineCommand;

    #[test]
    fn observe_tool_builds_observe_command() {
        let tool = ObserveTool;
        let cmd = tool.build_command(serde_json::json!({})).unwrap();
        assert!(matches!(cmd, EngineCommand::Observe));
    }

    #[test]
    fn observe_diff_tool_with_since_tick() {
        let tool = ObserveDiffTool;
        let cmd = tool.build_command(serde_json::json!({ "since_tick": 99 })).unwrap();
        match cmd {
            EngineCommand::ObserveDiff { since_tick } => assert_eq!(since_tick, 99),
            _ => panic!("expected ObserveDiff"),
        }
    }

    #[test]
    fn observe_diff_tool_defaults_to_zero() {
        let tool = ObserveDiffTool;
        let cmd = tool.build_command(serde_json::json!({})).unwrap();
        match cmd {
            EngineCommand::ObserveDiff { since_tick } => assert_eq!(since_tick, 0),
            _ => panic!("expected ObserveDiff"),
        }
    }
}
