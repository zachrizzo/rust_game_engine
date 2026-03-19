//! Scripting ECS systems.

use std::path::Path;

use forge_ecs::World;
use forge_input::InputState;
use forge_math::Transform;
use glam::Vec3;
use tracing;

use crate::api::{ScriptCommand, ScriptWorldSnapshot};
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

/// All KeyCode variants paired with their lowercase script name.
const KEY_NAMES: &[(forge_input::KeyCode, &str)] = &[
    (forge_input::KeyCode::A, "a"),
    (forge_input::KeyCode::B, "b"),
    (forge_input::KeyCode::C, "c"),
    (forge_input::KeyCode::D, "d"),
    (forge_input::KeyCode::E, "e"),
    (forge_input::KeyCode::F, "f"),
    (forge_input::KeyCode::G, "g"),
    (forge_input::KeyCode::H, "h"),
    (forge_input::KeyCode::I, "i"),
    (forge_input::KeyCode::J, "j"),
    (forge_input::KeyCode::K, "k"),
    (forge_input::KeyCode::L, "l"),
    (forge_input::KeyCode::M, "m"),
    (forge_input::KeyCode::N, "n"),
    (forge_input::KeyCode::O, "o"),
    (forge_input::KeyCode::P, "p"),
    (forge_input::KeyCode::Q, "q"),
    (forge_input::KeyCode::R, "r"),
    (forge_input::KeyCode::S, "s"),
    (forge_input::KeyCode::T, "t"),
    (forge_input::KeyCode::U, "u"),
    (forge_input::KeyCode::V, "v"),
    (forge_input::KeyCode::W, "w"),
    (forge_input::KeyCode::X, "x"),
    (forge_input::KeyCode::Y, "y"),
    (forge_input::KeyCode::Z, "z"),
    (forge_input::KeyCode::Key0, "0"),
    (forge_input::KeyCode::Key1, "1"),
    (forge_input::KeyCode::Key2, "2"),
    (forge_input::KeyCode::Key3, "3"),
    (forge_input::KeyCode::Key4, "4"),
    (forge_input::KeyCode::Key5, "5"),
    (forge_input::KeyCode::Key6, "6"),
    (forge_input::KeyCode::Key7, "7"),
    (forge_input::KeyCode::Key8, "8"),
    (forge_input::KeyCode::Key9, "9"),
    (forge_input::KeyCode::F1, "f1"),
    (forge_input::KeyCode::F2, "f2"),
    (forge_input::KeyCode::F3, "f3"),
    (forge_input::KeyCode::F4, "f4"),
    (forge_input::KeyCode::F5, "f5"),
    (forge_input::KeyCode::F6, "f6"),
    (forge_input::KeyCode::F7, "f7"),
    (forge_input::KeyCode::F8, "f8"),
    (forge_input::KeyCode::F9, "f9"),
    (forge_input::KeyCode::F10, "f10"),
    (forge_input::KeyCode::F11, "f11"),
    (forge_input::KeyCode::F12, "f12"),
    (forge_input::KeyCode::ShiftLeft, "shift_left"),
    (forge_input::KeyCode::ShiftRight, "shift_right"),
    (forge_input::KeyCode::ControlLeft, "control_left"),
    (forge_input::KeyCode::ControlRight, "control_right"),
    (forge_input::KeyCode::AltLeft, "alt_left"),
    (forge_input::KeyCode::AltRight, "alt_right"),
    (forge_input::KeyCode::SuperLeft, "super_left"),
    (forge_input::KeyCode::SuperRight, "super_right"),
    (forge_input::KeyCode::Up, "up"),
    (forge_input::KeyCode::Down, "down"),
    (forge_input::KeyCode::Left, "left"),
    (forge_input::KeyCode::Right, "right"),
    (forge_input::KeyCode::Space, "space"),
    (forge_input::KeyCode::Enter, "enter"),
    (forge_input::KeyCode::Backspace, "backspace"),
    (forge_input::KeyCode::Tab, "tab"),
    (forge_input::KeyCode::Escape, "escape"),
];

/// Populates the snapshot from the current world state.
fn populate_snapshot(world: &World, snapshot: &mut ScriptWorldSnapshot) {
    snapshot.translations.clear();
    snapshot.rotations.clear();
    snapshot.pressed_keys.clear();

    // Extract transforms for all entities.
    let mut query = forge_ecs::QueryState::<(forge_ecs::Entity, &Transform)>::new(world);
    query.for_each(world, |(entity, transform)| {
        let id = entity_to_script_id(entity);
        let t = transform.translation;
        snapshot
            .translations
            .insert(id, (t.x as f64, t.y as f64, t.z as f64));
        let r = transform.rotation;
        snapshot
            .rotations
            .insert(id, (r.x as f64, r.y as f64, r.z as f64, r.w as f64));
    });

    // Extract pressed keys from InputState if available.
    if let Some(input) = world.resource::<InputState>() {
        for &(key, name) in KEY_NAMES {
            if input.key_pressed(key) {
                snapshot.pressed_keys.insert(name.to_string());
            }
        }
    }
}

/// Combined script update system that only runs when `ScriptingActive` is present.
///
/// Steps:
/// 0. Populate the world snapshot so scripts can read transforms and input.
/// 1. For each entity with a Script component but no ScriptState, load and compile the script.
/// 2. For scripts that haven't been initialized, call `on_init(entity_id)`.
/// 3. For all initialized scripts, call `on_update(entity_id, dt)`.
/// 4. Apply deferred commands (set_translation, etc.) to the world.
pub fn script_update_system(world: &mut World, dt: f64) {
    // Only run when scripting is active (i.e., play mode).
    if !world.has_resource::<ScriptingActive>() {
        return;
    }

    // Step 0: Populate the world snapshot for script reads.
    {
        let snapshot_arc = match world.resource::<ScriptEngine>() {
            Some(e) => e.snapshot.clone(),
            None => return,
        };
        let mut snap = snapshot_arc.lock().unwrap_or_else(|e| e.into_inner());
        populate_snapshot(world, &mut snap);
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

    #[test]
    fn script_get_translation_reads_world() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());
        world.insert_resource(ScriptingActive);

        // Write a script that reads translation via get_translation and copies it elsewhere.
        let dir = std::env::temp_dir().join("forge_script_test_get_translation");
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("read_pos.rhai");
        {
            let mut f = std::fs::File::create(&script_path).unwrap();
            writeln!(
                f,
                r#"
fn on_update(entity_id, dt) {{
    let pos = get_translation(entity_id);
    // Write the read position back offset by 100 to prove we read it.
    set_translation(entity_id, pos[0] + 100.0, pos[1] + 100.0, pos[2] + 100.0);
}}
"#
            )
            .unwrap();
        }

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform {
                translation: Vec3::new(1.0, 2.0, 3.0),
                ..Default::default()
            },
        ));

        script_update_system(&mut world, 0.016);

        let t = world.get::<Transform>(entity).unwrap();
        // Should be original (1,2,3) + 100 = (101,102,103).
        assert!(
            (t.translation.x - 101.0).abs() < 1e-3,
            "x should be 101.0, got {}",
            t.translation.x
        );
        assert!(
            (t.translation.y - 102.0).abs() < 1e-3,
            "y should be 102.0, got {}",
            t.translation.y
        );
        assert!(
            (t.translation.z - 103.0).abs() < 1e-3,
            "z should be 103.0, got {}",
            t.translation.z
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_is_key_pressed_reads_input() {
        use forge_input::state::RawInputEvent;

        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());
        world.insert_resource(ScriptingActive);

        // Set up InputState with W pressed.
        let mut input = InputState::new();
        input.process_event(&RawInputEvent::KeyPressed(forge_input::KeyCode::W));
        world.insert_resource(input);

        // Write a script that moves the entity up if W is pressed.
        let dir = std::env::temp_dir().join("forge_script_test_key_pressed");
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join("key_move.rhai");
        {
            let mut f = std::fs::File::create(&script_path).unwrap();
            writeln!(
                f,
                r#"
fn on_update(entity_id, dt) {{
    if is_key_pressed("w") {{
        set_translation(entity_id, 0.0, 99.0, 0.0);
    }}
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
            (t.translation.y - 99.0).abs() < 1e-3,
            "y should be 99.0 (W was pressed), got {}",
            t.translation.y
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
