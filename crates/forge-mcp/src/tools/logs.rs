//! Log tools: retrieve recent engine log entries with optional filters.

use crate::bridge::EngineCommand;

pub struct GetLogsTool;
impl crate::tools::McpTool for GetLogsTool {
    fn name(&self) -> &str {
        "forge_get_logs"
    }
    fn description(&self) -> &str {
        "Get recent engine log entries. Supports optional filters for severity level, \
         module path prefix, and minimum tick."
    }
    fn input_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": {
                "count": {
                    "type": "integer",
                    "description": "Maximum number of log lines to retrieve (most recent).",
                    "default": 50
                },
                "level": {
                    "type": "string",
                    "description": "Minimum severity level (case-insensitive). \
                        One of: ERROR, WARN, INFO, DEBUG, TRACE. \
                        Only entries at or above this level are returned.",
                    "enum": ["ERROR", "WARN", "INFO", "DEBUG", "TRACE"]
                },
                "module_prefix": {
                    "type": "string",
                    "description": "Case-sensitive prefix filter on the module path \
                        (e.g. \"forge_physics\" returns all forge_physics::* entries)."
                },
                "since_tick": {
                    "type": "integer",
                    "description": "Minimum engine tick (inclusive). \
                        Only entries logged at or after this tick are returned."
                }
            }
        })
    }
    fn build_command(&self, input: serde_json::Value) -> Result<EngineCommand, String> {
        let count = input.get("count").and_then(|v| v.as_u64()).unwrap_or(50) as usize;
        let level = input
            .get("level")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let module_prefix = input
            .get("module_prefix")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let since_tick = input
            .get("since_tick")
            .and_then(|v| v.as_u64());
        Ok(EngineCommand::GetLogs { count, level, module_prefix, since_tick })
    }
}
