//! McpBridge — channel-based communication between MCP server and engine.

use crossbeam_channel::{Receiver, Sender};
use serde::{Deserialize, Serialize};

/// A request from the MCP server to the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineRequest {
    pub id: u64,
    pub command: EngineCommand,
}

/// Commands the MCP server can send to the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EngineCommand {
    LoadScene { path: String },
    SaveScene { path: String },
    GetSceneTree,
    SpawnEntity { name: String, parent: Option<String> },
    DespawnEntity { name: String },
    ListEntities,
    GetComponent { entity: String, component: String },
    SetComponent { entity: String, component: String, data: serde_json::Value },
    AddComponent { entity: String, component: String, data: serde_json::Value },
    RemoveComponent { entity: String, component: String },
    ListComponentTypes,
    ListAssets,
    Play,
    Stop,
    Screenshot,
    GetLogs { count: usize },
    GetPerformance,
    RunRhai { script: String },
    GetScriptErrors,
}

/// A response from the engine to the MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineResponse {
    pub id: u64,
    pub success: bool,
    pub data: serde_json::Value,
    pub error: Option<String>,
}

impl EngineResponse {
    pub fn ok(id: u64, data: serde_json::Value) -> Self {
        Self {
            id,
            success: true,
            data,
            error: None,
        }
    }

    pub fn err(id: u64, error: impl Into<String>) -> Self {
        Self {
            id,
            success: false,
            data: serde_json::Value::Null,
            error: Some(error.into()),
        }
    }
}

/// The MCP bridge provides two-way communication between the MCP server and engine.
///
/// The MCP server sends `EngineRequest`s and receives `EngineResponse`s.
/// The engine receives requests and sends back responses.
pub struct McpBridge {
    /// Send requests to the engine.
    pub request_tx: Sender<EngineRequest>,
    /// Receive responses from the engine.
    pub response_rx: Receiver<EngineResponse>,
}

/// The engine-side handle of the MCP bridge.
pub struct EngineBridgeHandle {
    /// Receive requests from the MCP server.
    pub request_rx: Receiver<EngineRequest>,
    /// Send responses back to the MCP server.
    pub response_tx: Sender<EngineResponse>,
}

/// Create a connected pair of (McpBridge, EngineBridgeHandle).
pub fn create_bridge() -> (McpBridge, EngineBridgeHandle) {
    let (req_tx, req_rx) = crossbeam_channel::unbounded();
    let (resp_tx, resp_rx) = crossbeam_channel::unbounded();

    let mcp_side = McpBridge {
        request_tx: req_tx,
        response_rx: resp_rx,
    };

    let engine_side = EngineBridgeHandle {
        request_rx: req_rx,
        response_tx: resp_tx,
    };

    (mcp_side, engine_side)
}

impl McpBridge {
    /// Send a request to the engine and wait for the response.
    pub fn send_request(&self, command: EngineCommand) -> EngineResponse {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let request = EngineRequest { id, command };
        let _ = self.request_tx.send(request);

        // Wait for matching response
        // In a real engine this would be async; for now we block.
        loop {
            match self.response_rx.recv() {
                Ok(response) if response.id == id => return response,
                Ok(_) => continue, // not our response, skip
                Err(_) => {
                    return EngineResponse::err(id, "Bridge channel closed");
                }
            }
        }
    }

    /// Send a request and wait with a timeout.
    pub fn send_request_timeout(
        &self,
        command: EngineCommand,
        timeout: std::time::Duration,
    ) -> EngineResponse {
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

        let request = EngineRequest { id, command };
        let _ = self.request_tx.send(request);

        let deadline = std::time::Instant::now() + timeout;
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return EngineResponse::err(id, "Request timed out");
            }
            match self.response_rx.recv_timeout(remaining) {
                Ok(response) if response.id == id => return response,
                Ok(_) => continue,
                Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                    return EngineResponse::err(id, "Request timed out");
                }
                Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                    return EngineResponse::err(id, "Bridge channel closed");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bridge_roundtrip() {
        let (mcp, engine) = create_bridge();

        // Spawn a thread to simulate the engine side
        let handle = std::thread::spawn(move || {
            let req = engine.request_rx.recv().unwrap();
            assert!(matches!(req.command, EngineCommand::ListEntities));
            engine
                .response_tx
                .send(EngineResponse::ok(
                    req.id,
                    serde_json::json!(["Player", "Camera"]),
                ))
                .unwrap();
        });

        let response = mcp.send_request(EngineCommand::ListEntities);
        assert!(response.success);
        assert_eq!(response.data, serde_json::json!(["Player", "Camera"]));

        handle.join().unwrap();
    }

    #[test]
    fn test_bridge_error_response() {
        let (mcp, engine) = create_bridge();

        let handle = std::thread::spawn(move || {
            let req = engine.request_rx.recv().unwrap();
            engine
                .response_tx
                .send(EngineResponse::err(req.id, "Scene not found"))
                .unwrap();
        });

        let response = mcp.send_request(EngineCommand::LoadScene {
            path: "missing.ron".to_string(),
        });
        assert!(!response.success);
        assert_eq!(response.error.as_deref(), Some("Scene not found"));

        handle.join().unwrap();
    }
}
