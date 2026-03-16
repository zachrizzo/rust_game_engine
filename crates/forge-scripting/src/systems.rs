//! Scripting ECS systems.

use std::path::Path;

use forge_ecs::World;
use forge_math::Transform;
use glam::Vec3;
use tracing;

use crate::api::ScriptCommand;
use crate::components::{Script, ScriptState};
use crate::engine::ScriptEngine;

/// Marker resource that gates script execution.
/// Insert this into the World to enable scripting (e.g., during play mode).
pub struct ScriptingActive;

fn entity_to_script_id(entity: forge_ecs::Entity) -> i64 {
    entity.to_bits() as i64
}

fn entity_from_script_id(entity_id: i64) -> forge_ecs::Entity {
    forge_ecs::Entity::from_bits(entity_id as u64)
}

/// Drains the script command queue for the given engine.
pub fn drain_script_commands(engine: &ScriptEngine) -> Vec<ScriptCommand> {
    let mut queue = engine
        .command_queue
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    queue.drain(..).collect()
}

/// Combined script update system that only runs when `ScriptingActive` is present.
///
/// Steps:
/// 1. For each entity with a Script component but no ScriptState, load and compile the script.
/// 2. For scripts that haven't been initialized, call `on_init(entity_id)`.
/// 3. For all initialized scripts, call `on_update(entity_id, dt)`.
/// 4. Apply deferred commands (set_translation, etc.) to the world.
pub fn script_update_system(world: &mut World, dt: f64) {
    // Only run when scripting is active (i.e., play mode).
    if !world.has_resource::<ScriptingActive>() {
        return;
    }

    // Step 1: Find entities that have Script but no ScriptState and need compilation.
    let mut needs_compile: Vec<(forge_ecs::Entity, String)> = Vec::new();
    {
        let mut query = forge_ecs::QueryState::<(forge_ecs::Entity, &Script)>::new(world);
        query.for_each(world, |(entity, script)| {
            if !world.has::<ScriptState>(entity) {
                needs_compile.push((entity, script.path.clone()));
            }
        });
    }

    // Compile scripts and attach ScriptState.
    for (entity, path) in needs_compile {
        let ast = {
            let engine = match world.resource::<ScriptEngine>() {
                Some(e) => e,
                None => {
                    tracing::warn!("ScriptEngine resource not found");
                    continue;
                }
            };

            let script_path = Path::new(&path);
            match engine.compile_file(script_path) {
                Ok(ast) => Some(ast),
                Err(e) => {
                    tracing::error!(?path, "Failed to compile script: {}", e);
                    None
                }
            }
        };

        let mut state = ScriptState::new();
        state.ast = ast;
        world.insert(entity, state);
    }

    // Step 2 & 3: Run init and update on all scripts.
    let mut to_init: Vec<forge_ecs::Entity> = Vec::new();
    let mut to_update: Vec<forge_ecs::Entity> = Vec::new();
    {
        let mut query = forge_ecs::QueryState::<(forge_ecs::Entity, &ScriptState)>::new(world);
        query.for_each(world, |(entity, state)| {
            if state.ast.is_some() {
                if !state.initialized {
                    to_init.push(entity);
                }
                to_update.push(entity);
            }
        });
    }

    // Call on_init for scripts that need initialization.
    for entity in to_init {
        let entity_id = entity_to_script_id(entity);
        let (ast, mut scope) = {
            let state = match world.get_mut::<ScriptState>(entity) {
                Some(s) => s,
                None => continue,
            };
            let ast = match state.ast.as_ref() {
                Some(a) => a.clone(),
                None => continue,
            };
            let scope = std::mem::take(&mut state.scope);
            (ast, scope)
        };

        if let Some(engine) = world.resource::<ScriptEngine>() {
            let result: Result<(), Box<rhai::EvalAltResult>> =
                engine.call_fn(&mut scope, &ast, "on_init", (entity_id,));
            if let Err(e) = &result {
                let err_str = format!("{}", e);
                if !err_str.contains("Function not found") {
                    tracing::error!(?entity, "Script on_init error: {}", e);
                }
            }
        }

        if let Some(state) = world.get_mut::<ScriptState>(entity) {
            state.scope = scope;
            state.initialized = true;
        }
    }

    // Call on_update for all initialized scripts.
    for entity in to_update {
        let entity_id = entity_to_script_id(entity);
        let (ast, mut scope) = {
            let state = match world.get_mut::<ScriptState>(entity) {
                Some(s) => s,
                None => continue,
            };
            let ast = match state.ast.as_ref() {
                Some(a) => a.clone(),
                None => continue,
            };
            let scope = std::mem::take(&mut state.scope);
            (ast, scope)
        };

        if let Some(engine) = world.resource::<ScriptEngine>() {
            let result: Result<(), Box<rhai::EvalAltResult>> =
                engine.call_fn(&mut scope, &ast, "on_update", (entity_id, dt));
            if let Err(e) = &result {
                let err_str = format!("{}", e);
                if !err_str.contains("Function not found") {
                    tracing::error!(?entity, "Script on_update error: {}", e);
                }
            }
        }

        if let Some(state) = world.get_mut::<ScriptState>(entity) {
            state.scope = scope;
        }
    }

    // Step 4: Drain and apply deferred commands.
    let commands: Vec<ScriptCommand> = {
        let engine = match world.resource::<ScriptEngine>() {
            Some(e) => e,
            None => return,
        };
        drain_script_commands(engine)
    };

    apply_script_commands(world, &commands);
}

/// Applies deferred script commands to the world.
pub fn apply_script_commands(world: &mut World, commands: &[ScriptCommand]) {
    for cmd in commands {
        match cmd {
            ScriptCommand::SetTranslation { entity_id, x, y, z } => {
                let entity = entity_from_script_id(*entity_id);
                if let Some(transform) = world.get_mut::<Transform>(entity) {
                    transform.translation = Vec3::new(*x as f32, *y as f32, *z as f32);
                }
            }
            ScriptCommand::SetRotation {
                entity_id,
                x,
                y,
                z,
                w,
            } => {
                let entity = entity_from_script_id(*entity_id);
                if let Some(transform) = world.get_mut::<Transform>(entity) {
                    transform.rotation =
                        glam::Quat::from_xyzw(*x as f32, *y as f32, *z as f32, *w as f32);
                }
            }
            ScriptCommand::ApplyImpulse { entity_id, x, y, z } => {
                tracing::debug!(
                    entity_id,
                    x,
                    y,
                    z,
                    "Script requested apply_impulse (requires physics integration)"
                );
            }
            ScriptCommand::ApplyForce { entity_id, x, y, z } => {
                tracing::debug!(
                    entity_id,
                    x,
                    y,
                    z,
                    "Script requested apply_force (requires physics integration)"
                );
            }
            ScriptCommand::SpawnEntity { name } => {
                tracing::debug!(name, "Script requested spawn_entity");
            }
            ScriptCommand::DespawnEntity { entity_id } => {
                let entity = entity_from_script_id(*entity_id);
                world.despawn(entity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Script;
    use crate::engine::ScriptEngine;
    use std::io::Write;

    #[test]
    fn script_update_skips_when_inactive() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());

        let entity = world.spawn(Script {
            path: "nonexistent.rhai".to_string(),
        });

        // No ScriptingActive — should be a no-op (no panic, no ScriptState added).
        script_update_system(&mut world, 0.016);

        assert!(
            !world.has::<ScriptState>(entity),
            "ScriptState should not be added when ScriptingActive is absent"
        );
    }

    #[test]
    fn script_update_compiles_and_runs() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());
        world.insert_resource(ScriptingActive);

        // Write a temporary script file.
        let dir = std::env::temp_dir().join("forge_script_test");
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("test_script.rhai");
        {
            let mut f = std::fs::File::create(&script_path).unwrap();
            writeln!(
                f,
                r#"
fn on_init(entity_id) {{
    log("init called for entity " + entity_id);
}}

fn on_update(entity_id, dt) {{
    log("update called for entity " + entity_id + " dt=" + dt);
}}
"#
            )
            .unwrap();
        }

        let entity = world.spawn(Script {
            path: script_path.to_string_lossy().to_string(),
        });

        // First tick: should compile, init, and update.
        script_update_system(&mut world, 0.016);

        assert!(
            world.has::<ScriptState>(entity),
            "ScriptState should be added after first tick"
        );
        let state = world.get::<ScriptState>(entity).unwrap();
        assert!(state.initialized, "Script should be initialized");
        assert!(state.ast.is_some(), "AST should be compiled");

        // Second tick: should just call on_update (no panic).
        script_update_system(&mut world, 0.016);

        // Cleanup.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_set_translation_deferred() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());
        world.insert_resource(ScriptingActive);

        // Write a script that calls set_translation.
        let dir = std::env::temp_dir().join("forge_script_test_translate");
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("translate.rhai");
        {
            let mut f = std::fs::File::create(&script_path).unwrap();
            writeln!(
                f,
                r#"
fn on_update(entity_id, dt) {{
    set_translation(entity_id, 5.0, 10.0, 15.0);
}}
"#
            )
            .unwrap();
        }

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform::default(),
        ));

        script_update_system(&mut world, 0.016);

        let t = world.get::<Transform>(entity).unwrap();
        assert!(
            (t.translation.x - 5.0).abs() < 1e-5,
            "x should be 5.0, got {}",
            t.translation.x
        );
        assert!(
            (t.translation.y - 10.0).abs() < 1e-5,
            "y should be 10.0, got {}",
            t.translation.y
        );
        assert!(
            (t.translation.z - 15.0).abs() < 1e-5,
            "z should be 15.0, got {}",
            t.translation.z
        );

        // Cleanup.
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_preserves_entity_generation_in_commands() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());
        world.insert_resource(ScriptingActive);

        // Write a script that applies translation to the provided entity id.
        let dir = std::env::temp_dir().join("forge_script_test_generation");
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("translate_gen.rhai");
        {
            let mut f = std::fs::File::create(&script_path).unwrap();
            writeln!(
                f,
                r#"
fn on_update(entity_id, dt) {{
    set_translation(entity_id, 1.0, 2.0, 3.0);
}}
"#
            )
            .unwrap();
        }

        // Allocate and free an entity so the next spawn uses a non-zero generation.
        let placeholder = world.spawn(Transform::default());
        world.despawn(placeholder);

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform::default(),
        ));

        assert!(
            entity.generation() > 0,
            "Expected a non-zero generation for the test entity"
        );

        script_update_system(&mut world, 0.016);

        let t = world.get::<Transform>(entity).unwrap();
        assert!((t.translation.x - 1.0).abs() < 1e-5);
        assert!((t.translation.y - 2.0).abs() < 1e-5);
        assert!((t.translation.z - 3.0).abs() < 1e-5);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
