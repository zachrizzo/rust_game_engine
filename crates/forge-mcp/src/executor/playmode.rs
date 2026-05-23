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

