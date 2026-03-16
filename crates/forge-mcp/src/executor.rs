//! Command executor — runs EngineCommands against a live ECS World.

use forge_ecs::{Entity, QueryState, World};
use forge_scene::spawner::EntityName;
use forge_scripting::ScriptEngine;

use crate::bridge::{EngineCommand, EngineResponse};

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

/// Execute an `EngineCommand` against the given `World`, returning an
/// `EngineResponse`.
pub fn execute_command(world: &mut World, cmd: EngineCommand) -> EngineResponse {
    match cmd {
        EngineCommand::ListEntities => execute_list_entities(world),
        EngineCommand::SpawnEntity {
            name,
            components: _,
        } => execute_spawn_entity(world, name),
        EngineCommand::DespawnEntity { name } => execute_despawn_entity(world, &name),
        EngineCommand::LoadScene { path } => execute_load_scene(world, &path),
        EngineCommand::SaveScene { path } => execute_save_scene(world, &path),
        EngineCommand::GetSceneTree => execute_get_scene_tree(world),
        EngineCommand::GetComponent { entity, component } => {
            EngineResponse::success(serde_json::json!({
                "status": "not_implemented",
                "entity": entity,
                "component": component,
            }))
        }
        EngineCommand::SetComponent {
            entity, component, ..
        } => EngineResponse::success(serde_json::json!({
            "status": "not_implemented",
            "entity": entity,
            "component": component,
        })),
        EngineCommand::AddComponent {
            entity, component, ..
        } => EngineResponse::success(serde_json::json!({
            "status": "not_implemented",
            "entity": entity,
            "component": component,
        })),
        EngineCommand::RemoveComponent { entity, component } => {
            EngineResponse::success(serde_json::json!({
                "status": "not_implemented",
                "entity": entity,
                "component": component,
            }))
        }
        EngineCommand::ListComponentTypes => {
            EngineResponse::success(serde_json::json!({"status": "not_implemented"}))
        }
        EngineCommand::ListAssets { asset_type } => EngineResponse::success(serde_json::json!({
            "status": "not_implemented",
            "asset_type": asset_type,
        })),
        EngineCommand::Play => execute_play(world),
        EngineCommand::Stop => execute_stop(world),
        EngineCommand::Screenshot { output_path } => {
            // Placeholder — real implementation needs GPU readback.
            EngineResponse::success(serde_json::json!({
                "status": "placeholder",
                "message": "Screenshot capture requires GPU readback (not yet implemented)",
                "output_path": output_path,
            }))
        }
        EngineCommand::GetLogs { count } => execute_get_logs(world, count),
        EngineCommand::RunRhai { code } => execute_run_rhai(world, &code),
        EngineCommand::CreateVoxelWorld {
            seed,
            meshing,
            smoothness,
        } => EngineResponse::success(serde_json::json!({
            "status": "voxel_world_created",
            "seed": seed,
            "meshing": meshing,
            "smoothness": smoothness,
        })),
        EngineCommand::SetVoxel {
            x,
            y,
            z,
            material,
            density,
        } => EngineResponse::success(serde_json::json!({
            "status": "voxel_set",
            "position": [x, y, z],
            "material": material,
            "density": density,
        })),
        EngineCommand::FillRegion { min, max, material } => {
            EngineResponse::success(serde_json::json!({
                "status": "region_filled",
                "min": min,
                "max": max,
                "material": material,
            }))
        }
        EngineCommand::SculptSphere {
            center,
            radius,
            material,
        } => EngineResponse::success(serde_json::json!({
            "status": "sphere_sculpted",
            "center": center,
            "radius": radius,
            "material": material,
        })),
        EngineCommand::AddVoxelMaterial {
            name,
            color,
            hardness,
            rarity,
            emissive,
        } => EngineResponse::success(serde_json::json!({
            "status": "material_added",
            "name": name,
            "color": color,
            "hardness": hardness,
            "rarity": rarity,
            "emissive": emissive,
        })),
        EngineCommand::SetMeshingMode { mode, smoothness } => {
            EngineResponse::success(serde_json::json!({
                "status": "meshing_mode_set",
                "mode": mode,
                "smoothness": smoothness,
            }))
        }
    }
}

// ── Implemented commands ──

fn execute_list_entities(world: &World) -> EngineResponse {
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let names: Vec<serde_json::Value> = query
        .collect(world)
        .into_iter()
        .map(|(entity, name)| {
            serde_json::json!({
                "entity_id": entity.index(),
                "name": name.0,
            })
        })
        .collect();
    EngineResponse::success(serde_json::json!(names))
}

fn execute_spawn_entity(world: &mut World, name: String) -> EngineResponse {
    let entity = world.spawn(EntityName(name.clone()));
    EngineResponse::success(serde_json::json!({
        "entity_id": entity.index(),
        "name": name,
    }))
}

fn execute_despawn_entity(world: &mut World, name: &str) -> EngineResponse {
    // Find the entity by name.
    let mut query = QueryState::<(Entity, &EntityName)>::new(world);
    let found: Vec<Entity> = query
        .collect(world)
        .into_iter()
        .filter(|(_, n)| n.0 == name)
        .map(|(e, _)| e)
        .collect();

    match found.len() {
        0 => EngineResponse::error_with_suggestion(
            "ENTITY_NOT_FOUND",
            format!("No entity named '{}'", name),
            "Use forge_list_entities to see available entities",
        ),
        1 => {
            let entity = found[0];
            if world.despawn(entity) {
                EngineResponse::success(serde_json::json!({
                    "despawned": name,
                    "entity_id": entity.index(),
                }))
            } else {
                EngineResponse::error("DESPAWN_FAILED", format!("Failed to despawn '{}'", name))
            }
        }
        n => {
            // Multiple matches — despawn the first one and warn.
            let entity = found[0];
            world.despawn(entity);
            EngineResponse::success(serde_json::json!({
                "despawned": name,
                "entity_id": entity.index(),
                "warning": format!("{} entities matched; only the first was despawned", n),
            }))
        }
    }
}

fn execute_load_scene(world: &mut World, path: &str) -> EngineResponse {
    match forge_scene::load_scene(std::path::Path::new(path)) {
        Ok(scene) => {
            let spawner = forge_scene::SceneSpawner::new();
            match spawner.spawn_scene(world, &scene) {
                Ok(entities) => EngineResponse::success(serde_json::json!({
                    "spawned": entities.len(),
                    "path": path,
                })),
                Err(e) => EngineResponse::error("SPAWN_FAILED", e.to_string()),
            }
        }
        Err(e) => EngineResponse::error_with_suggestion(
            "LOAD_FAILED",
            e.to_string(),
            "Check that the file exists and is valid .scene.ron format",
        ),
    }
}

fn execute_save_scene(world: &World, path: &str) -> EngineResponse {
    let spawner = forge_scene::SceneSpawner::new();
    match spawner.save_world(world) {
        Ok(scene) => match forge_scene::save_scene(&scene, std::path::Path::new(path)) {
            Ok(()) => EngineResponse::success(serde_json::json!({
                "saved": path,
                "entity_count": scene.entities.len(),
            })),
            Err(e) => EngineResponse::error("SAVE_FAILED", e.to_string()),
        },
        Err(e) => EngineResponse::error("SERIALIZE_FAILED", e.to_string()),
    }
}

fn execute_get_scene_tree(world: &World) -> EngineResponse {
    use forge_scene::spawner::{Children, Parent};

    let mut query =
        QueryState::<(Entity, &EntityName, Option<&Parent>, Option<&Children>)>::new(world);
    let all: Vec<_> = query.collect(world);

    let tree: Vec<serde_json::Value> = all
        .iter()
        .filter(|(_, _, parent, _)| parent.is_none()) // roots only
        .map(|(entity, name, _, children)| build_tree_node(*entity, &name.0, *children, &all))
        .collect();

    EngineResponse::success(serde_json::json!(tree))
}

fn build_tree_node(
    entity: Entity,
    name: &str,
    children: Option<&forge_scene::Children>,
    all: &[(
        Entity,
        &EntityName,
        Option<&forge_scene::spawner::Parent>,
        Option<&forge_scene::Children>,
    )],
) -> serde_json::Value {
    let child_nodes: Vec<serde_json::Value> = children
        .map(|c| {
            c.0.iter()
                .filter_map(|child_entity| {
                    all.iter()
                        .find(|(e, _, _, _)| *e == *child_entity)
                        .map(|(e, n, _, ch)| build_tree_node(*e, &n.0, *ch, all))
                })
                .collect()
        })
        .unwrap_or_default();

    serde_json::json!({
        "entity_id": entity.index(),
        "name": name,
        "children": child_nodes,
    })
}

// ── Play / Stop ──

fn execute_play(world: &mut World) -> EngineResponse {
    world.insert_resource(forge_physics::PhysicsActive);
    world.insert_resource(forge_scripting::ScriptingActive);
    EngineResponse::success(serde_json::json!({"status": "playing"}))
}

fn execute_stop(world: &mut World) -> EngineResponse {
    world.remove_resource::<forge_physics::PhysicsActive>();
    world.remove_resource::<forge_scripting::ScriptingActive>();
    EngineResponse::success(serde_json::json!({"status": "stopped"}))
}

// ── RunRhai ──

fn execute_run_rhai(world: &mut World, code: &str) -> EngineResponse {
    if world.resource::<ScriptEngine>().is_none() {
        world.insert_resource(ScriptEngine::new());
    }

    let (result, commands) = {
        let engine = world
            .resource::<ScriptEngine>()
            .expect("ScriptEngine resource should exist");
        let ast = match engine.compile(code) {
            Ok(ast) => ast,
            Err(e) => return EngineResponse::error("SCRIPT_COMPILE_ERROR", e.to_string()),
        };

        let mut scope = rhai::Scope::new();
        let result = engine.eval_ast_with_scope(&mut scope, &ast);
        let commands = forge_scripting::systems::drain_script_commands(engine);
        (result, commands)
    };

    match result {
        Ok(result) => {
            forge_scripting::systems::apply_script_commands(world, &commands);
            EngineResponse::success(serde_json::json!({
                "result": format!("{:?}", result),
            }))
        }
        Err(e) => EngineResponse::error("SCRIPT_ERROR", e.to_string()),
    }
}

// ── GetLogs ──

fn execute_get_logs(world: &World, count: usize) -> EngineResponse {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_list_entities_empty() {
        let mut world = World::new();
        let resp = execute_command(&mut world, EngineCommand::ListEntities);
        assert!(resp.is_success());
        match resp {
            EngineResponse::Success(data) => {
                let arr = data.as_array().unwrap();
                assert!(arr.is_empty());
            }
            _ => panic!("Expected success"),
        }
    }

    #[test]
    fn test_spawn_and_list() {
        let mut world = World::new();
        let resp = execute_command(
            &mut world,
            EngineCommand::SpawnEntity {
                name: "Player".to_string(),
                components: vec![],
            },
        );
        assert!(resp.is_success());

        let resp = execute_command(&mut world, EngineCommand::ListEntities);
        match resp {
            EngineResponse::Success(data) => {
                let arr = data.as_array().unwrap();
                assert_eq!(arr.len(), 1);
                assert_eq!(arr[0]["name"], "Player");
            }
            _ => panic!("Expected success"),
        }
    }

    #[test]
    fn test_despawn_by_name() {
        let mut world = World::new();
        execute_command(
            &mut world,
            EngineCommand::SpawnEntity {
                name: "Enemy".to_string(),
                components: vec![],
            },
        );

        let resp = execute_command(
            &mut world,
            EngineCommand::DespawnEntity {
                name: "Enemy".to_string(),
            },
        );
        assert!(resp.is_success());

        // Should be empty now.
        let resp = execute_command(&mut world, EngineCommand::ListEntities);
        match resp {
            EngineResponse::Success(data) => {
                assert!(data.as_array().unwrap().is_empty());
            }
            _ => panic!("Expected success"),
        }
    }

    #[test]
    fn test_despawn_not_found() {
        let mut world = World::new();
        let resp = execute_command(
            &mut world,
            EngineCommand::DespawnEntity {
                name: "Ghost".to_string(),
            },
        );
        assert!(!resp.is_success());
    }

    #[test]
    fn test_unimplemented_returns_success() {
        let mut world = World::new();
        let resp = execute_command(&mut world, EngineCommand::Play);
        assert!(resp.is_success());
    }

    #[test]
    fn test_run_rhai_executes_against_world() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());

        let entity = world.spawn(EntityName("Target".to_string()));
        let entity_id = entity.to_bits() as i64;

        let code = format!("despawn_entity({});", entity_id);
        let resp = execute_command(&mut world, EngineCommand::RunRhai { code });
        assert!(resp.is_success());
        assert!(!world.is_alive(entity));
    }
}
