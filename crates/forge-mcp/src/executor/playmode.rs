//! Play/stop, enter/exit play-mode, game-mode config, and spawn-point executors.

use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{
    GameModeConfig, PlayerClass, SpawnBehavior, SpawnPoint,
};
use forge_scene::spawner::EntityName;
use glam::Vec3;

use crate::bridge::EngineResponse;
use super::{load_game_mode_config, parse_camera_mode, store_game_mode_config};

pub(super) fn execute_play(world: &mut World) -> EngineResponse {
    world.insert_resource(forge_physics::PhysicsActive);
    world.insert_resource(forge_scripting::ScriptingActive);
    EngineResponse::success(serde_json::json!({"status": "playing"}))
}

pub(super) fn execute_stop(world: &mut World) -> EngineResponse {
    world.remove_resource::<forge_physics::PhysicsActive>();
    world.remove_resource::<forge_scripting::ScriptingActive>();
    EngineResponse::success(serde_json::json!({"status": "stopped"}))
}

pub(super) fn execute_enter_play_mode(world: &mut World) -> EngineResponse {
    let config = load_game_mode_config(world);
    if !world.has_resource::<forge_physics::PhysicsWorld>() {
        world.insert_resource(forge_physics::PhysicsWorld::new(config.gravity));
    }
    if !world.has_resource::<forge_scripting::ScriptEngine>() {
        world.insert_resource(forge_scripting::ScriptEngine::new());
    }
    world.insert_resource(forge_physics::PhysicsActive);
    world.insert_resource(forge_scripting::ScriptingActive);
    EngineResponse::success(serde_json::json!({
        "status": "play_mode_entered",
        "physics": true,
        "scripting": true,
    }))
}

pub(super) fn execute_exit_play_mode(world: &mut World) -> EngineResponse {
    world.remove_resource::<forge_physics::PhysicsActive>();
    world.remove_resource::<forge_scripting::ScriptingActive>();
    EngineResponse::success(serde_json::json!({
        "status": "play_mode_exited",
        "physics": false,
        "scripting": false,
    }))
}

pub(super) fn execute_set_game_mode(
    world: &mut World,
    property: &str,
    value: serde_json::Value,
) -> EngineResponse {
    let mut config = load_game_mode_config(world);

    match property {
        "gravity" => {
            if let Some(arr) = value.as_array() {
                if arr.len() == 3 {
                    let x = arr[0].as_f64().unwrap_or(0.0) as f32;
                    let y = arr[1].as_f64().unwrap_or(-9.81) as f32;
                    let z = arr[2].as_f64().unwrap_or(0.0) as f32;
                    config.gravity = Vec3::new(x, y, z);
                } else {
                    return EngineResponse::error(
                        "INVALID_VALUE",
                        "gravity must be an array of 3 numbers [x, y, z]",
                    );
                }
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "gravity must be an array of 3 numbers [x, y, z]",
                );
            }
        }
        "default_camera_mode" => {
            let Some(s) = value.as_str() else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "default_camera_mode must be a string",
                );
            };
            let Some(mode) = parse_camera_mode(s) else {
                return EngineResponse::error_with_suggestion(
                    "INVALID_VALUE",
                    format!("Unknown camera mode: '{}'", s),
                    "Valid modes: 'first_person', 'third_person'",
                );
            };
            if let Some(bp) = config.default_player_class_mut() {
                bp.camera_mode = mode;
            }
        }
        "spawn_behavior" => {
            if let Some(s) = value.as_str() {
                config.spawn_behavior = match s {
                    "at_editor_camera" | "AtEditorCamera" => SpawnBehavior::AtEditorCamera,
                    "at_spawn_point" | "AtSpawnPoint" => SpawnBehavior::AtSpawnPoint,
                    "at_origin" | "AtOrigin" => SpawnBehavior::AtOrigin,
                    _ => {
                        return EngineResponse::error_with_suggestion(
                            "INVALID_VALUE",
                            format!("Unknown spawn behavior: '{}'", s),
                            "Valid values: 'at_editor_camera', 'at_spawn_point', 'at_origin'",
                        );
                    }
                };
            } else {
                return EngineResponse::error("INVALID_VALUE", "spawn_behavior must be a string");
            }
        }
        "cursor_lock_on_play" => {
            if let Some(b) = value.as_bool() {
                config.cursor_lock_on_play = b;
            } else {
                return EngineResponse::error(
                    "INVALID_VALUE",
                    "cursor_lock_on_play must be a boolean",
                );
            }
        }
        "show_crosshair" => {
            if let Some(b) = value.as_bool() {
                config.show_crosshair = b;
            } else {
                return EngineResponse::error("INVALID_VALUE", "show_crosshair must be a boolean");
            }
        }
        "player_move_speed" => {
            if let Err(e) =
                set_player_class_f32(&mut config, property, &value, |bp, v| bp.move_speed = v)
            {
                return e;
            }
        }
        "player_jump_force" => {
            if let Err(e) =
                set_player_class_f32(&mut config, property, &value, |bp, v| bp.jump_force = v)
            {
                return e;
            }
        }
        "player_sprint_multiplier" => {
            if let Err(e) = set_player_class_f32(&mut config, property, &value, |bp, v| {
                bp.sprint_multiplier = v
            }) {
                return e;
            }
        }
        _ => {
            return EngineResponse::error_with_suggestion(
                "UNKNOWN_PROPERTY",
                format!("Unknown GameModeConfig property: '{}'", property),
                "Valid properties: gravity, default_camera_mode, spawn_behavior, cursor_lock_on_play, show_crosshair, player_move_speed, player_jump_force, player_sprint_multiplier",
            );
        }
    }

    store_game_mode_config(world, &config);
    EngineResponse::success(serde_json::json!({
        "status": "game_mode_updated",
        "property": property,
        "value": value,
    }))
}

pub(super) fn execute_get_game_mode(world: &mut World) -> EngineResponse {
    let config = load_game_mode_config(world);

    let config_json = serde_json::to_value(&config).unwrap_or_else(|_| serde_json::json!({}));
    EngineResponse::success(serde_json::json!({
        "status": "game_mode_config",
        "config": config_json,
    }))
}

pub(super) fn execute_add_spawn_point(
    world: &mut World,
    position: [f32; 3],
    label: String,
    is_default: bool,
) -> EngineResponse {
    let entity_name = format!("Spawn Point {}", label);
    let entity = world.spawn(EntityName(entity_name.clone()));
    world.insert(
        entity,
        Transform {
            translation: Vec3::new(position[0], position[1], position[2]),
            ..Default::default()
        },
    );
    world.insert(
        entity,
        SpawnPoint {
            is_default,
            label: label.clone(),
            player_class: String::new(),
        },
    );

    EngineResponse::success(serde_json::json!({
        "status": "spawn_point_added",
        "entity_id": entity.index(),
        "name": entity_name,
        "label": label,
        "position": position,
        "is_default": is_default,
    }))
}

/// Set a numeric player-class property on a `GameModeConfig`, returning an error on type mismatch.
fn set_player_class_f32(
    config: &mut GameModeConfig,
    property: &str,
    value: &serde_json::Value,
    setter: fn(&mut PlayerClass, f32),
) -> Result<(), EngineResponse> {
    let Some(v) = value.as_f64() else {
        return Err(EngineResponse::error(
            "INVALID_VALUE",
            format!("{} must be a number", property),
        ));
    };
    if let Some(bp) = config.default_player_class_mut() {
        setter(bp, v as f32);
    }
    Ok(())
}


// ── FIX-B: Frame-control executors ──

use forge_core::{AppStepRequest, PlayMode, PlayModeState, SimulationTick, TimeScale};

/// Queue `frames` simulation ticks via `AppStepRequest`.
///
/// The MCP executor only touches the World. `App::update` on the engine thread
/// consumes one step per call. `tick_after` = tick_before + frames (expected target).
pub(super) fn execute_step(world: &mut World, frames: u32) -> EngineResponse {
    let tick_before = world
        .resource::<SimulationTick>()
        .map(|t| t.0)
        .unwrap_or(0);

    if let Some(r) = world.resource_mut::<AppStepRequest>() {
        r.0 = r.0.saturating_add(frames);
    } else {
        world.insert_resource(AppStepRequest(frames));
    }

    EngineResponse::success(serde_json::json!({
        "ok": true,
        "tick_before": tick_before,
        "tick_after": tick_before + frames as u64,
    }))
}

/// Pause the simulation (sets PlayModeState.mode = PlayMode::Paused).
pub(super) fn execute_pause(world: &mut World) -> EngineResponse {
    let previous_mode = world
        .resource::<PlayModeState>()
        .map(|s| format!("{:?}", s.mode))
        .unwrap_or_else(|| "Editing".to_string());

    if world.resource::<PlayModeState>().is_none() {
        world.insert_resource(PlayModeState::default());
    }
    if let Some(state) = world.resource_mut::<PlayModeState>() {
        state.mode = PlayMode::Paused;
    }

    EngineResponse::success(serde_json::json!({
        "ok": true,
        "previous_mode": previous_mode,
    }))
}

/// Resume the simulation (sets PlayModeState.mode = PlayMode::Playing).
pub(super) fn execute_resume(world: &mut World) -> EngineResponse {
    let previous_mode = world
        .resource::<PlayModeState>()
        .map(|s| format!("{:?}", s.mode))
        .unwrap_or_else(|| "Editing".to_string());

    if world.resource::<PlayModeState>().is_none() {
        world.insert_resource(PlayModeState::default());
    }
    if let Some(state) = world.resource_mut::<PlayModeState>() {
        state.mode = PlayMode::Playing;
    }

    EngineResponse::success(serde_json::json!({
        "ok": true,
        "previous_mode": previous_mode,
    }))
}

/// Set the global TimeScale resource. Negative values are clamped to 0.0.
pub(super) fn execute_set_time_scale(world: &mut World, scale: f32) -> EngineResponse {
    let scale = scale.max(0.0);
    let previous_scale = world
        .resource::<TimeScale>()
        .map(|ts| ts.0)
        .unwrap_or(1.0);

    world.insert_resource(TimeScale(scale));

    EngineResponse::success(serde_json::json!({
        "ok": true,
        "previous_scale": previous_scale,
        "new_scale": scale,
    }))
}
