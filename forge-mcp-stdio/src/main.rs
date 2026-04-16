//! Forge Engine MCP server -- stdio JSON-RPC transport.
//!
//! This binary runs a headless MCP server over stdin/stdout using the
//! JSON-RPC 2.0 protocol, allowing AI tools like Claude Code to interact
//! with the engine's ECS world.
//!
//! The server maintains an in-memory ECS World (no GPU/window required).
//! Scenes can be created, modified, saved to disk, and later loaded in
//! the visual editor.
//!
//! # Configuration for Claude Code
//!
//! Add to `.claude/claude_code_config.json`:
//! ```json
//! {
//!   "mcpServers": {
//!     "forge-engine": {
//!       "command": "cargo",
//!       "args": ["run", "-p", "forge-mcp-stdio"]
//!     }
//!   }
//! }
//! ```

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::Arc;

use forge_core::ForgeProject;
use forge_ecs::World;
use forge_mcp::{ForgeServer, LogBuffer, create_bridge, execute_command};
use forge_physics::GameModeConfig;
use forge_scene::EntityName;
use forge_terrain::VoxelWorldSettings;

fn main() {
    // Initialize tracing -- send logs to stderr so they don't interfere with
    // the JSON-RPC protocol on stdout.
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Forge MCP stdio server starting");

    // Create the bridge pair.
    let (mcp_bridge, engine_handle) = create_bridge();
    let server = Arc::new(ForgeServer::new(Arc::new(mcp_bridge)));

    // Engine thread: processes commands against a live headless World.
    let engine_thread = std::thread::spawn(move || {
        let mut world = World::new();
        let project_root = std::env::var_os("FORGE_PROJECT_ROOT").map(std::path::PathBuf::from);
        init_headless_world(&mut world, project_root.as_deref());

        tracing::info!("Headless ECS world initialized, waiting for commands");

        loop {
            match engine_handle.recv() {
                Some((command, responder)) => {
                    let response = execute_command(&mut world, command);
                    let _ = responder.send(response);
                }
                None => {
                    tracing::info!("Bridge closed, engine thread exiting");
                    break;
                }
            }
        }
    });

    // Main thread: read JSON-RPC from stdin, write responses to stdout.
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let reader = BufReader::new(stdin.lock());

    run_stdio_loop(reader, stdout.lock(), &server);

    // When stdin closes (EOF), drop the server which drops the bridge,
    // causing the engine thread to exit.
    drop(server);
    let _ = engine_thread.join();
}

/// Initialize a headless ECS World with a default scene.
///
/// This mirrors `EditorApp::new_scene` but without any GPU-dependent resources.
fn init_headless_world(world: &mut World, project_root: Option<&Path>) {
    use forge_math::Transform;
    use forge_renderer::{AmbientLight, Camera, DirectionalLight};
    use forge_terrain::VOXEL_WORLD_ENTITY_NAME;

    *world = World::new();
    world.insert_resource(GameModeConfig::default());
    world.insert_resource(forge_scripting::ScriptEngine::new());
    world.insert_resource(LogBuffer::new(1000));

    if let Some(project_root) = project_root {
        match ForgeProject::load(project_root) {
            Ok(project) => {
                let scene_path = project.default_scene_path();
                match forge_scene::load_scene(&scene_path) {
                    Ok(scene) => {
                        if let Err(error) =
                            forge_scene::SceneSpawner::new().spawn_scene(world, &scene)
                        {
                            tracing::warn!(
                                "Failed to spawn project default scene {}: {}",
                                scene_path.display(),
                                error
                            );
                        } else {
                            tracing::info!(
                                "Loaded default project scene for MCP server: {}",
                                scene_path.display()
                            );
                            return;
                        }
                    }
                    Err(error) => {
                        tracing::warn!(
                            "Failed to load project default scene {}: {}",
                            scene_path.display(),
                            error
                        );
                    }
                }
            }
            Err(error) => {
                tracing::warn!(
                    "Failed to open project at {}: {}",
                    project_root.display(),
                    error
                );
            }
        }
    }

    // Default camera.
    let cam = world.spawn(EntityName("Main Camera".to_string()));
    world.insert(
        cam,
        Transform::from_translation(forge_math::Vec3::new(0.0, 5.0, -10.0)),
    );
    world.insert(cam, Camera::default());

    // Default directional light.
    let light = world.spawn(EntityName("Directional Light".to_string()));
    world.insert(
        light,
        Transform {
            translation: forge_math::Vec3::new(0.0, 10.0, 0.0),
            rotation: forge_math::Quat::from_euler(
                forge_math::EulerRot::XYZ,
                -std::f32::consts::FRAC_PI_4,
                std::f32::consts::FRAC_PI_4,
                0.0,
            ),
            ..Default::default()
        },
    );
    world.insert(light, DirectionalLight::default());

    // Ambient light.
    let ambient = world.spawn(EntityName("Ambient Light".to_string()));
    world.insert(ambient, AmbientLight::default());

    // Voxel world entity with default settings.
    let voxel = world.spawn(EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
    world.insert(voxel, VoxelWorldSettings::default());
}

/// Run the stdio JSON-RPC loop.
///
/// Reads newline-delimited JSON-RPC 2.0 messages from `reader` and writes
/// responses to `writer`. This implements the MCP protocol subset needed for
/// tool discovery and invocation.
fn run_stdio_loop(mut reader: impl BufRead, mut writer: impl Write, server: &ForgeServer) {
    let mut line = String::new();

    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => {
                tracing::info!("stdin EOF, shutting down");
                break;
            }
            Ok(_) => {}
            Err(e) => {
                tracing::error!("stdin read error: {}", e);
                break;
            }
        }

        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Parse JSON-RPC request.
        let request: serde_json::Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let error_response = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {
                        "code": -32700,
                        "message": format!("Parse error: {}", e)
                    }
                });
                write_json_rpc(&mut writer, &error_response);
                continue;
            }
        };

        let id = request
            .get("id")
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        let method = request.get("method").and_then(|m| m.as_str()).unwrap_or("");
        let params = request
            .get("params")
            .cloned()
            .unwrap_or(serde_json::json!({}));

        // Notifications (no "id" field) don't get a response.
        let is_notification = !request.as_object().map_or(false, |o| o.contains_key("id"));

        let response = match method {
            // ── MCP lifecycle ──
            "initialize" => {
                let info = server.get_info();
                Some(serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {
                            "tools": {}
                        },
                        "serverInfo": {
                            "name": info.name,
                            "version": info.version
                        }
                    }
                }))
            }

            "notifications/initialized" => {
                tracing::info!("Client initialized");
                None // Notification -- no response
            }

            // ── Tool discovery ──
            "tools/list" => {
                let tools = server.list_tools_info();
                Some(serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "tools": tools
                    }
                }))
            }

            // ── Tool invocation ──
            "tools/call" => {
                let tool_name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let arguments = params
                    .get("arguments")
                    .cloned()
                    .unwrap_or(serde_json::json!({}));

                tracing::debug!("tools/call: {} with {:?}", tool_name, arguments);

                Some(match server.call_tool_by_name(tool_name, arguments) {
                    Ok(engine_resp) => match engine_resp {
                        forge_mcp::EngineResponse::Success(data) => {
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "content": [{
                                        "type": "text",
                                        "text": serde_json::to_string_pretty(&data)
                                            .unwrap_or_default()
                                    }]
                                }
                            })
                        }
                        forge_mcp::EngineResponse::Error {
                            code,
                            message,
                            suggestion,
                        } => {
                            let mut text = format!("Error [{}]: {}", code, message);
                            if let Some(sug) = suggestion {
                                text.push_str(&format!("\nSuggestion: {}", sug));
                            }
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": id,
                                "result": {
                                    "content": [{
                                        "type": "text",
                                        "text": text
                                    }],
                                    "isError": true
                                }
                            })
                        }
                    },
                    Err(e) => {
                        serde_json::json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "error": {
                                "code": -32601,
                                "message": e
                            }
                        })
                    }
                })
            }

            // ── Keepalive ──
            "ping" => Some(serde_json::json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {}
            })),

            _ => {
                if is_notification {
                    // Unknown notifications are silently ignored per spec.
                    tracing::debug!("Ignoring unknown notification: {}", method);
                    None
                } else {
                    Some(serde_json::json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {
                            "code": -32601,
                            "message": format!("Method not found: {}", method)
                        }
                    }))
                }
            }
        };

        if let Some(resp) = response {
            write_json_rpc(&mut writer, &resp);
        }
    }
}

/// Write a JSON-RPC response to the writer, newline-delimited.
fn write_json_rpc(writer: &mut impl Write, value: &serde_json::Value) {
    let json = serde_json::to_string(value).unwrap_or_default();
    let _ = writeln!(writer, "{}", json);
    let _ = writer.flush();
}
