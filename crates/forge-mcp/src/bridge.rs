//! McpBridge — channel-based communication between MCP server and engine.

use crossbeam_channel::{Receiver, Sender};
pub use forge_terrain::{VoxelEditOp, VoxelWorldSettings};
use serde::{Deserialize, Serialize};

/// Commands the MCP server can send to the engine.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EngineCommand {
    LoadScene {
        path: String,
    },
    SaveScene {
        path: String,
    },
    GetSceneTree,
    SpawnEntity {
        name: String,
        components: Vec<serde_json::Value>,
    },
    DespawnEntity {
        name: String,
    },
    ListEntities,
    GetComponent {
        entity: String,
        component: String,
    },
    SetComponent {
        entity: String,
        component: String,
        data: serde_json::Value,
    },
    AddComponent {
        entity: String,
        component: String,
        data: serde_json::Value,
    },
    RemoveComponent {
        entity: String,
        component: String,
    },
    ListComponentTypes,
    ListAssets {
        asset_type: Option<String>,
    },
    Play,
    Stop,
    Screenshot {
        /// Optional pixel width for the thumbnail (default: 256).
        width: Option<u32>,
        /// Optional pixel height for the thumbnail (default: 144).
        height: Option<u32>,
        /// If `Some`, save PNG to this path and return `{ saved, size_bytes }`.
        /// If `None`, return the PNG as a base64-encoded string.
        path: Option<String>,
    },
    GetLogs {
        count: usize,
        /// Optional minimum severity level ("ERROR" / "WARN" / "INFO" / "DEBUG" / "TRACE").
        /// Case-insensitive.  Only entries at or above this level are returned.
        #[serde(default)]
        level: Option<String>,
        /// Optional module-path prefix filter (case-sensitive).
        /// Only entries whose module path starts with this string are returned.
        #[serde(default)]
        module_prefix: Option<String>,
        /// Optional lower-bound tick filter (inclusive).
        /// Only entries logged at or after this tick are returned.
        #[serde(default)]
        since_tick: Option<u64>,
    },
    RunRhai {
        code: String,
    },
    CreateVoxelWorld {
        settings: VoxelWorldSettings,
    },
    GetVoxelWorld,
    UpdateVoxelWorld {
        settings: VoxelWorldSettings,
    },
    RegenerateVoxelWorld,
    SetVoxel {
        pos: [i32; 3],
        material: String,
        density: f32,
    },
    FillRegion {
        min: [i32; 3],
        max: [i32; 3],
        material: String,
        density: f32,
    },
    SculptSphere {
        center: [f32; 3],
        radius: f32,
        material: String,
        density: f32,
    },
    AddVoxelMaterial {
        name: String,
        color: [f32; 3],
        hardness: f32,
        rarity: f32,
        emissive: bool,
        roughness: Option<f32>,
        metallic: Option<f32>,
        texture_scale: Option<f32>,
        albedo_texture: Option<String>,
        normal_texture: Option<String>,
        roughness_metallic_texture: Option<String>,
    },
    UpdateVoxelMaterial {
        name: String,
        color: Option<[f32; 3]>,
        roughness: Option<f32>,
        metallic: Option<f32>,
        texture_scale: Option<f32>,
        albedo_texture: Option<String>,
        normal_texture: Option<String>,
        roughness_metallic_texture: Option<String>,
    },
    SetMeshingMode {
        mode: String,
        smoothness: f32,
    },
    SetVoxelPhysics {
        enabled: bool,
        max_evaluations_per_tick: Option<usize>,
        max_collapses_per_tick: Option<usize>,
        tick_interval: Option<u32>,
    },
    SpawnPlayer {
        position: [f32; 3],
        name: Option<String>,
        camera_mode: Option<String>,
    },
    TeleportPlayer {
        name: String,
        position: [f32; 3],
    },
    SetCharacterProperty {
        name: String,
        property: String,
        value: serde_json::Value,
    },
    EnterPlayMode,
    ExitPlayMode,
    SetGameMode {
        property: String,
        value: serde_json::Value,
    },
    GetGameMode,
    AddSpawnPoint {
        position: [f32; 3],
        label: String,
        is_default: bool,
    },

    // ── Material Management ──
    GetMaterials,
    CreateMaterial {
        name: String,
        color: Option<[f32; 3]>,
        roughness: Option<f32>,
        metallic: Option<f32>,
        emissive: Option<bool>,
        transparent: Option<bool>,
        hardness: Option<f32>,
        ai_prompt: Option<String>,
    },
    EditMaterial {
        name: String,
        color: Option<[f32; 3]>,
        roughness: Option<f32>,
        metallic: Option<f32>,
    },
    DeleteMaterial {
        name: String,
    },

    // ── Renderer Settings ──
    GetRendererSettings,
    SetRendererSettings {
        data: serde_json::Value,
    },

    // ── Entity Placement / Transform ──
    PlaceEntity {
        name: String,
        position: [f32; 3],
        mesh: Option<String>,
        material: Option<String>,
        components: Option<serde_json::Value>,
    },
    MoveEntity {
        name: String,
        position: [f32; 3],
    },
    RotateEntity {
        name: String,
        rotation: [f32; 3],
    },
    ScaleEntity {
        name: String,
        scale: [f32; 3],
    },
    DuplicateEntity {
        name: String,
        new_name: Option<String>,
    },

    // ── Selection ──
    SelectEntity {
        name: String,
    },
    GetSelection,
    ClearSelection,

    // ── Scene Info ──
    GetEntityInfo {
        name: String,
    },
    FindEntitiesByType {
        component: String,
    },

    // ── HUD ──
    /// Replace the `HudState` element list with the supplied elements.
    /// `elements` is a JSON array; each item must have a `"kind"` field
    /// (`"text"` | `"bar"` | `"image"`) plus the type-specific fields.
    SetHud {
        elements: Vec<serde_json::Value>,
    },

    // ── Audio ──
    PlaySound {
        clip: String,
        volume: f32,
        looping: bool,
    },

    // ── AI Dev Loop: Cargo tooling ──
    Build(BuildParams),
    Test(TestParams),
    Clippy(ClippyParams),

    // ── Input Replay (W5) ──
    InjectInput(InjectInputParams),

    // ── Frame-control / AI dev loop (FIX-B) ──
    /// Advance the simulation by exactly `frames` ticks (via AppStepRequest).
    StepFrames {
        frames: u32,
    },
    /// Pause the simulation (sets PlayModeState.mode = PlayMode::Paused).
    PauseSim,
    /// Resume the simulation (sets PlayModeState.mode = PlayMode::Playing).
    ResumeSim,
    /// Set the global TimeScale resource. Negative values are clamped to 0.0.
    SetTimeScale {
        scale: f32,
    },
    /// Drain gameplay events from the EventBuffer.
    GetEvents {
        since_tick: Option<u64>,
    },
    /// Validate a .scene.ron file (or the live world if path is None).
    ValidateScene {
        path: Option<String>,
    },

    // ── Observation (FIX-A) ──
    /// Return the current `Observation` snapshot as JSON.
    Observe,
    /// Return an `ObservationDiff` between the previous frame and now.
    ObserveDiff {
        since_tick: u64,
    },
}

/// Parameters for `forge_build`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildParams {
    /// Limit to a specific package (`--package`).
    pub package: Option<String>,
    /// Build in release mode (`--release`).
    pub release: bool,
    /// Path to Cargo.toml; defaults to cwd.
    pub manifest_path: Option<String>,
}

/// Parameters for `forge_test`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestParams {
    /// Limit to a specific package (`--package`).
    pub package: Option<String>,
    /// Optional test name filter (passed as a positional arg to `cargo test`).
    pub test_name: Option<String>,
    /// Path to Cargo.toml; defaults to cwd.
    pub manifest_path: Option<String>,
}

/// Parameters for `forge_clippy`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClippyParams {
    /// Limit to a specific package (`--package`).
    pub package: Option<String>,
    /// Path to Cargo.toml; defaults to cwd.
    pub manifest_path: Option<String>,
}

/// Parameters for the `forge_inject_input` MCP tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InjectInputParams {
    /// Key press/release events to queue.
    #[serde(default)]
    pub keys: Vec<KeyEvent>,
    /// Mouse delta events to queue.
    #[serde(default)]
    pub mouse: Vec<MouseEvent>,
    /// Optional path to a RON file containing an [`InputReplay`].
    /// When supplied, the file is loaded and its frames are appended to the
    /// queue instead of (or in addition to) any inline `keys`/`mouse`.
    pub replay_path: Option<String>,
}

/// A single key press or release event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyEvent {
    /// Key code string (e.g. `"KeyW"`, `"W"`, `"Space"`).
    pub code: String,
    /// `"Down"` or `"Up"`.
    pub state: String,
    /// Number of frames to hold the key in the `Down` state before the `Up`
    /// event is automatically generated.  Ignored when `state` is `"Up"`.
    #[serde(default)]
    pub hold_frames: u32,
}

/// A mouse delta event at a specific frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MouseEvent {
    /// Horizontal mouse delta.
    pub dx: f32,
    /// Vertical mouse delta.
    pub dy: f32,
    /// Absolute frame index at which this delta is applied.
    pub frame: u32,
}

/// A response from the engine to the MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EngineResponse {
    Success(serde_json::Value),
    Error {
        code: String,
        message: String,
        suggestion: Option<String>,
    },
}

impl EngineResponse {
    /// Create a success response.
    pub fn success(data: serde_json::Value) -> Self {
        Self::Success(data)
    }

    /// Create an error response.
    pub fn error(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::Error {
            code: code.into(),
            message: message.into(),
            suggestion: None,
        }
    }

    /// Create an error response with a suggestion.
    pub fn error_with_suggestion(
        code: impl Into<String>,
        message: impl Into<String>,
        suggestion: impl Into<String>,
    ) -> Self {
        Self::Error {
            code: code.into(),
            message: message.into(),
            suggestion: Some(suggestion.into()),
        }
    }

    /// Returns true if this is a success response.
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success(_))
    }
}

/// A request bundled with its oneshot response sender.
pub type BridgeRequest = (EngineCommand, crossbeam_channel::Sender<EngineResponse>);

/// The MCP-side bridge — sends commands and receives responses.
pub struct McpBridge {
    pub command_tx: Sender<BridgeRequest>,
}

/// The engine-side handle — receives commands and sends responses.
pub struct EngineBridgeHandle {
    pub command_rx: Receiver<BridgeRequest>,
}

/// Create a connected pair of (McpBridge, EngineBridgeHandle).
pub fn create_bridge() -> (McpBridge, EngineBridgeHandle) {
    let (tx, rx) = crossbeam_channel::unbounded();
    (
        McpBridge { command_tx: tx },
        EngineBridgeHandle { command_rx: rx },
    )
}

impl McpBridge {
    /// Send a command to the engine and block until the response arrives.
    pub fn send(&self, command: EngineCommand) -> EngineResponse {
        let (resp_tx, resp_rx) = crossbeam_channel::bounded(1);
        if self.command_tx.send((command, resp_tx)).is_err() {
            return EngineResponse::error("bridge_closed", "Engine bridge channel is closed");
        }
        resp_rx
            .recv()
            .unwrap_or_else(|_| EngineResponse::error("bridge_closed", "Response channel dropped"))
    }

    /// Send a command with a timeout.
    pub fn send_timeout(
        &self,
        command: EngineCommand,
        timeout: std::time::Duration,
    ) -> EngineResponse {
        let (resp_tx, resp_rx) = crossbeam_channel::bounded(1);
        if self.command_tx.send((command, resp_tx)).is_err() {
            return EngineResponse::error("bridge_closed", "Engine bridge channel is closed");
        }
        match resp_rx.recv_timeout(timeout) {
            Ok(resp) => resp,
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                EngineResponse::error("timeout", "Engine did not respond in time")
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                EngineResponse::error("bridge_closed", "Response channel dropped")
            }
        }
    }
}

impl EngineBridgeHandle {
    /// Try to receive a pending command (non-blocking).
    pub fn try_recv(&self) -> Option<(EngineCommand, crossbeam_channel::Sender<EngineResponse>)> {
        self.command_rx.try_recv().ok()
    }

    /// Block until a command arrives.
    pub fn recv(&self) -> Option<(EngineCommand, crossbeam_channel::Sender<EngineResponse>)> {
        self.command_rx.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bridge_roundtrip() {
        let (mcp, engine) = create_bridge();

        let handle = std::thread::spawn(move || {
            let (cmd, resp_tx) = engine.recv().unwrap();
            assert!(matches!(cmd, EngineCommand::ListEntities));
            resp_tx
                .send(EngineResponse::success(serde_json::json!([
                    "Player", "Camera"
                ])))
                .unwrap();
        });

        let response = mcp.send(EngineCommand::ListEntities);
        assert!(response.is_success());
        match response {
            EngineResponse::Success(data) => {
                assert_eq!(data, serde_json::json!(["Player", "Camera"]));
            }
            _ => panic!("Expected success"),
        }

        handle.join().unwrap();
    }

    #[test]
    fn test_bridge_error_response() {
        let (mcp, engine) = create_bridge();

        let handle = std::thread::spawn(move || {
            let (_, resp_tx) = engine.recv().unwrap();
            resp_tx
                .send(EngineResponse::error("not_found", "Scene not found"))
                .unwrap();
        });

        let response = mcp.send(EngineCommand::LoadScene {
            path: "missing.ron".to_string(),
        });
        assert!(!response.is_success());
        match response {
            EngineResponse::Error { code, message, .. } => {
                assert_eq!(code, "not_found");
                assert_eq!(message, "Scene not found");
            }
            _ => panic!("Expected error"),
        }

        handle.join().unwrap();
    }

    #[test]
    fn test_bridge_error_with_suggestion() {
        let resp = EngineResponse::error_with_suggestion(
            "invalid_component",
            "Component 'Transfrom' not found",
            "Did you mean 'Transform'?",
        );
        match resp {
            EngineResponse::Error {
                code,
                message,
                suggestion,
            } => {
                assert_eq!(code, "invalid_component");
                assert_eq!(message, "Component 'Transfrom' not found");
                assert_eq!(suggestion.as_deref(), Some("Did you mean 'Transform'?"));
            }
            _ => panic!("Expected error"),
        }
    }

    #[test]
    fn test_bridge_timeout() {
        let (mcp, _engine) = create_bridge();
        // Don't consume from engine side — should timeout
        let response = mcp.send_timeout(EngineCommand::Play, std::time::Duration::from_millis(50));
        assert!(!response.is_success());
        match response {
            EngineResponse::Error { code, .. } => assert_eq!(code, "timeout"),
            _ => panic!("Expected timeout error"),
        }
    }

    #[test]
    fn test_bridge_spawn_entity_command() {
        let (mcp, engine) = create_bridge();

        let handle = std::thread::spawn(move || {
            let (cmd, resp_tx) = engine.recv().unwrap();
            match cmd {
                EngineCommand::SpawnEntity { name, components } => {
                    assert_eq!(name, "Enemy");
                    assert_eq!(components.len(), 1);
                    resp_tx
                        .send(EngineResponse::success(
                            serde_json::json!({ "entity_id": 42 }),
                        ))
                        .unwrap();
                }
                _ => panic!("Expected SpawnEntity"),
            }
        });

        let response = mcp.send(EngineCommand::SpawnEntity {
            name: "Enemy".to_string(),
            components: vec![serde_json::json!({"type": "Transform", "x": 0.0})],
        });
        assert!(response.is_success());
        handle.join().unwrap();
    }
}
