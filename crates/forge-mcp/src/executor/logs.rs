//! Log buffer resource and execute_get_logs.

use forge_ecs::World;

use crate::bridge::EngineResponse;

/// A single structured log entry stored in the in-memory buffer.
#[derive(Debug, Clone)]
pub struct LogEntry {
    /// Severity level string (e.g. "ERROR", "WARN", "INFO", "DEBUG", "TRACE").
    pub level: String,
    /// Dotted module path from which the entry was emitted (e.g. "forge_physics::broad_phase").
    pub module: String,
    /// Engine tick at which the entry was logged.  Zero if not tracked.
    pub tick: u64,
    /// Human-readable log message.
    pub message: String,
}

impl LogEntry {
    /// Create a new log entry.  `level` is uppercased automatically.
    pub fn new(level: impl Into<String>, module: impl Into<String>, tick: u64, message: impl Into<String>) -> Self {
        Self {
            level: level.into().to_uppercase(),
            module: module.into(),
            tick,
            message: message.into(),
        }
    }

    /// Numeric severity for >= comparisons (higher == more severe).
    fn severity(level: &str) -> u8 {
        match level {
            "ERROR" => 5,
            "WARN"  => 4,
            "INFO"  => 3,
            "DEBUG" => 2,
            "TRACE" => 1,
            _       => 0,
        }
    }

    /// Return true if this entry's level is at or above `min_level`.
    pub fn at_or_above(&self, min_level: &str) -> bool {
        Self::severity(&self.level) >= Self::severity(&min_level.to_uppercase())
    }
}

/// Simple in-memory log buffer resource for GetLogs.
pub struct LogBuffer {
    pub entries: Vec<LogEntry>,
    pub max_entries: usize,
}

impl LogBuffer {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
        }
    }

    /// Push a structured entry, evicting the oldest if at capacity.
    pub fn push(&mut self, entry: LogEntry) {
        if self.entries.len() >= self.max_entries {
            self.entries.remove(0);
        }
        self.entries.push(entry);
    }

    /// Convenience: push a plain message with INFO level, empty module, tick 0.
    pub fn push_str(&mut self, msg: impl Into<String>) {
        self.push(LogEntry::new("INFO", "", 0, msg));
    }
}

pub(super) fn execute_get_logs(
    world: &World,
    count: usize,
    level: Option<String>,
    module_prefix: Option<String>,
    since_tick: Option<u64>,
) -> EngineResponse {
    let entries: Vec<serde_json::Value> = match world.resource::<LogBuffer>() {
        Some(buf) => {
            // Apply filters, then take up to `count` from the tail.
            let filtered: Vec<&LogEntry> = buf
                .entries
                .iter()
                .filter(|e| {
                    // level filter: keep entries at or above the requested level.
                    if let Some(ref lvl) = level {
                        if !e.at_or_above(lvl) {
                            return false;
                        }
                    }
                    // module_prefix filter: case-sensitive prefix match.
                    if let Some(ref prefix) = module_prefix {
                        if !e.module.starts_with(prefix.as_str()) {
                            return false;
                        }
                    }
                    // since_tick filter: keep entries at or after this tick.
                    if let Some(min_tick) = since_tick {
                        if e.tick < min_tick {
                            return false;
                        }
                    }
                    true
                })
                .collect();

            let start = filtered.len().saturating_sub(count);
            filtered[start..]
                .iter()
                .map(|e| {
                    serde_json::json!({
                        "level": e.level,
                        "module": e.module,
                        "tick": e.tick,
                        "message": e.message,
                    })
                })
                .collect()
        }
        None => Vec::new(),
    };

    let returned = entries.len();
    EngineResponse::success(serde_json::json!({
        "logs": entries,
        "count": returned,
    }))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use forge_ecs::World;
    use crate::bridge::EngineCommand;
    use crate::executor::execute_command;

    fn world_with_logs(entries: Vec<LogEntry>) -> World {
        let mut world = World::new();
        let mut buf = LogBuffer::new(1000);
        for e in entries {
            buf.push(e);
        }
        world.insert_resource(buf);
        world
    }

    #[test]
    fn get_logs_filter_by_level() {
        let mut world = world_with_logs(vec![
            LogEntry::new("ERROR", "forge_renderer", 1, "render error"),
            LogEntry::new("INFO",  "forge_physics",  2, "physics info"),
            LogEntry::new("DEBUG", "forge_audio",    3, "audio debug"),
        ]);
        // Filter level="WARN" → only entries >= WARN are returned; that's ERROR only.
        let resp = execute_command(
            &mut world,
            EngineCommand::GetLogs {
                count: 50,
                level: Some("WARN".to_string()),
                module_prefix: None,
                since_tick: None,
            },
        );
        assert!(resp.is_success());
        if let EngineResponse::Success(data) = resp {
            let logs = data["logs"].as_array().unwrap();
            assert_eq!(logs.len(), 1, "only ERROR should survive WARN filter");
            assert_eq!(logs[0]["level"], "ERROR");
        }
    }

    #[test]
    fn get_logs_filter_by_module_prefix() {
        let mut world = world_with_logs(vec![
            LogEntry::new("INFO", "forge_physics::broad_phase", 1, "bp msg"),
            LogEntry::new("INFO", "forge_renderer::shadows",    2, "shadow msg"),
            LogEntry::new("INFO", "forge_physics::narrow_phase",3, "np msg"),
        ]);
        let resp = execute_command(
            &mut world,
            EngineCommand::GetLogs {
                count: 50,
                level: None,
                module_prefix: Some("forge_physics".to_string()),
                since_tick: None,
            },
        );
        assert!(resp.is_success());
        if let EngineResponse::Success(data) = resp {
            let logs = data["logs"].as_array().unwrap();
            assert_eq!(logs.len(), 2, "only forge_physics:: entries should be returned");
            for entry in logs {
                assert!(entry["module"].as_str().unwrap().starts_with("forge_physics"));
            }
        }
    }

    #[test]
    fn get_logs_combined_filters() {
        let mut world = world_with_logs(vec![
            LogEntry::new("ERROR", "forge_physics::broad_phase", 10, "old error"),
            LogEntry::new("WARN",  "forge_physics::narrow_phase",20, "recent warn"),
            LogEntry::new("INFO",  "forge_physics::broad_phase", 30, "recent info, filtered by level"),
            LogEntry::new("ERROR", "forge_renderer::shadows",    40, "wrong module"),
        ]);
        // level>=WARN + module=forge_physics + since_tick=15
        let resp = execute_command(
            &mut world,
            EngineCommand::GetLogs {
                count: 50,
                level: Some("WARN".to_string()),
                module_prefix: Some("forge_physics".to_string()),
                since_tick: Some(15),
            },
        );
        assert!(resp.is_success());
        if let EngineResponse::Success(data) = resp {
            let logs = data["logs"].as_array().unwrap();
            // Only "recent warn" matches all three filters.
            assert_eq!(logs.len(), 1);
            assert_eq!(logs[0]["message"], "recent warn");
        }
    }
}
