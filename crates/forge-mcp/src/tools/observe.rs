//! Observation tools: get events and observe game state.

use crate::bridge::EngineCommand;
use crate::tools::McpTool;

pub struct GetEventsTool;
impl McpTool for GetEventsTool {
    fn name(&self) -> &str {
        "forge_get_events"
    }
    fn description(&self) -> &str {
        "Read gameplay events from the EventBuffer. If since_tick is provided, returns all \
         events with tick > since_tick. If omitted, returns the last 50 events. \
         Returns { events: [{tick, kind, data}], latest_tick: u64 }."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "since_tick": {
                    "type": "integer",
                    "minimum": 0,
                    "description": "Return only events with tick > since_tick. Omit to get last 50."
                }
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
    fn get_events_with_since_tick() {
        let tool = GetEventsTool;
        let input = serde_json::json!({ "since_tick": 42 });
        let cmd = tool.build_command(input).unwrap();
        match cmd {
            EngineCommand::GetEvents { since_tick } => assert_eq!(since_tick, Some(42)),
            _ => panic!("expected GetEvents"),
        }
    }

    #[test]
    fn get_events_without_since_tick() {
        let tool = GetEventsTool;
        let cmd = tool.build_command(serde_json::json!({})).unwrap();
        match cmd {
            EngineCommand::GetEvents { since_tick } => assert!(since_tick.is_none()),
            _ => panic!("expected GetEvents"),
        }
    }
}
