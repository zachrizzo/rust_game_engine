//! Log tools: retrieve recent engine log entries.

use crate::bridge::EngineCommand;

pub struct GetLogsTool;
impl crate::tools::McpTool for GetLogsTool {
    fn name(&self) -> &str {
        "forge_get_logs"
    }
    fn description(&self) -> &str {
        "Get recent engine log entries."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "count": { "type": "integer", "description": "Number of log lines to retrieve", "default": 50 }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let count = input.get("count").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        Ok(EngineCommand::GetLogs { count, level: None, module_prefix: None, since_tick: None })
    }
}
