//! Log buffer resource and execute_get_logs.

use forge_ecs::World;

use crate::bridge::EngineResponse;

/// Simple in-memory log buffer resource for GetLogs.
pub struct LogBuffer {
    pub entries: Vec<String>,
    pub max_entries: usize,
}

impl LogBuffer {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
        }
    }

    pub fn push(&mut self, msg: String) {
        if self.entries.len() >= self.max_entries {
            self.entries.remove(0);
        }
        self.entries.push(msg);
    }
}

pub(super) fn execute_get_logs(
    world: &World,
    count: usize,
    _level: Option<String>,
    _module_prefix: Option<String>,
    _since_tick: Option<u64>,
) -> EngineResponse {
    let entries = match world.resource::<LogBuffer>() {
        Some(buf) => {
            let start = buf.entries.len().saturating_sub(count);
            buf.entries[start..].to_vec()
        }
        None => Vec::new(),
    };
    EngineResponse::success(serde_json::json!({
        "logs": entries,
        "count": entries.len(),
    }))
}
