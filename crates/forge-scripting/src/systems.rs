//! Scripting ECS systems.

use std::path::Path;

use forge_ecs::World;
use forge_input::InputState;
use forge_math::Transform;
use forge_physics::{ExternalForce, ExternalImpulse};
use forge_scene::EntityName;
use glam::{Quat, Vec3};
use tracing;

use crate::api::{ScriptCommand, ScriptWorldSnapshot, lock_or_recover};
use crate::components::{Script, ScriptState};
use crate::engine::ScriptEngine;

/// Marker resource that gates script execution.
/// Insert this into the World to enable scripting (e.g., during play mode).
pub struct ScriptingActive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptCallStatus {
    Ran,
    Missing,
    Failed,
}

fn entity_to_script_id(entity: forge_ecs::Entity) -> i64 {
    entity.to_bits() as i64
}

fn entity_from_script_id(entity_id: i64) -> forge_ecs::Entity {
    forge_ecs::Entity::from_bits(entity_id as u64)
}

// ---------------------------------------------------------------------------
// FIX #6: Shared helpers for converting script f64 values to glam types,
// eliminating the repeated `*x as f32, *y as f32, *z as f32` casts in
// apply_script_commands.
// ---------------------------------------------------------------------------

/// Converts script f64 xyz values to a `glam::Vec3`.
fn vec3_from_f64(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32)
}

/// Converts script f64 xyzw values to a `glam::Quat`.
fn quat_from_f64(x: f64, y: f64, z: f64, w: f64) -> Quat {
    Quat::from_xyzw(x as f32, y as f32, z as f32, w as f32)
}

/// Drains the script command queue for the given engine.
///
/// FIX #4 applied: uses the shared `lock_or_recover` instead of inline
/// `unwrap_or_else(|e| e.into_inner())`.
pub fn drain_script_commands(engine: &ScriptEngine) -> Vec<ScriptCommand> {
    lock_or_recover(&engine.command_queue).drain(..).collect()
}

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
        for &key in forge_input::KeyCode::ALL {
            if input.key_pressed(key) {
                snapshot.pressed_keys.insert(key.script_name().to_string());
            }
        }
    }
}

/// Extracts AST and scope from a ScriptState, calls the named function, then
/// restores the scope. Silently skips "Function not found" errors (the script
/// simply doesn't implement that hook).
fn call_script_fn(
    world: &mut World,
    entity: forge_ecs::Entity,
    fn_name: &str,
    args: impl rhai::FuncArgs + Clone,
) -> ScriptCallStatus {
    let (ast, mut scope) = {
        let state = match world.get_mut::<ScriptState>(entity) {
            Some(s) => s,
            None => return ScriptCallStatus::Missing,
        };
        let ast = match state.ast.as_ref() {
            Some(a) => a.clone(),
            None => return ScriptCallStatus::Missing,
        };
        let scope = std::mem::take(&mut state.scope);
        (ast, scope)
    };

    let mut status = ScriptCallStatus::Failed;
    if let Some(engine) = world.resource::<ScriptEngine>() {
        let result: Result<(), Box<rhai::EvalAltResult>> =
            engine.call_fn(&mut scope, &ast, fn_name, args);
        status = match result {
            Ok(()) => ScriptCallStatus::Ran,
            Err(e) => {
                let is_missing_hook = matches!(
                    &*e,
                    rhai::EvalAltResult::ErrorFunctionNotFound(signature, position)
                        if position.is_none() && signature == fn_name
                );
                if is_missing_hook {
                    ScriptCallStatus::Missing
                } else {
                    tracing::error!(?entity, "Script {} error: {}", fn_name, e);
                    ScriptCallStatus::Failed
                }
            }
        };
    }

    if let Some(state) = world.get_mut::<ScriptState>(entity) {
        state.scope = scope;
    }

    status
}

// ---------------------------------------------------------------------------
// FIX #9: Extracted script compilation into a dedicated helper, eliminating
// the inline compile-and-attach block that mixed ScriptEngine lookup, file I/O,
// error handling, and ScriptState construction.
// ---------------------------------------------------------------------------

/// Compiles a script file and attaches a `ScriptState` to the entity.
///
/// Logs and returns gracefully on missing engine or compilation errors.
fn compile_script_for_entity(world: &mut World, entity: forge_ecs::Entity, path: &str) {
    let engine = match world.resource::<ScriptEngine>() {
        Some(e) => e,
        None => {
            tracing::warn!("ScriptEngine resource not found");
            return;
        }
    };

    let ast = match engine.compile_file(Path::new(path)) {
        Ok(ast) => ast,
        Err(e) => {
            tracing::error!(path, "Failed to compile script: {}", e);
            return;
        }
    };

    let mut state = ScriptState::new();
    state.ast = Some(ast);
    world.insert(entity, state);
}

// ---------------------------------------------------------------------------
// FIX #10: Extracted `require_script_engine` helper to eliminate the three
// separate `world.resource::<ScriptEngine>()` + match-or-return blocks in
// `script_update_system`.
// ---------------------------------------------------------------------------

/// Returns the `ScriptEngine` resource or `None`, suitable for early-return
/// call-sites that need engine access.
fn require_script_engine(world: &World) -> Option<&ScriptEngine> {
    world.resource::<ScriptEngine>()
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
        let snapshot_arc = match require_script_engine(world) {
            Some(e) => e.snapshot.clone(),
            None => return,
        };
        let mut snap = lock_or_recover(&snapshot_arc);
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

    // Compile scripts and attach ScriptState (FIX #9).
    for (entity, path) in needs_compile {
        compile_script_for_entity(world, entity, &path);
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
                } else {
                    to_update.push(entity);
                }
            }
        });
    }

    // Call on_init for scripts that need initialization.
    for entity in to_init {
        let entity_id = entity_to_script_id(entity);
        match call_script_fn(world, entity, "on_init", (entity_id,)) {
            ScriptCallStatus::Ran | ScriptCallStatus::Missing => {
                if let Some(state) = world.get_mut::<ScriptState>(entity) {
                    state.initialized = true;
                }
                to_update.push(entity);
            }
            ScriptCallStatus::Failed => {
                tracing::warn!(
                    ?entity,
                    "Script on_init failed; leaving script uninitialized for retry"
                );
            }
        }
    }

    // Call on_update for all initialized scripts.
    for entity in to_update {
        let entity_id = entity_to_script_id(entity);
        call_script_fn(world, entity, "on_update", (entity_id, dt));
    }

    // Step 4: Drain and apply deferred commands (FIX #10).
    let commands = match require_script_engine(world) {
        Some(e) => drain_script_commands(e),
        None => return,
    };

    apply_script_commands(world, &commands);
}

// ---------------------------------------------------------------------------
// FIX #5: Entity ID conversion factored out of each match arm. Each arm that
// operates on a specific entity now goes through `get_entity_transform`, and
// the entity_from_script_id call is shared.
// ---------------------------------------------------------------------------

/// Applies deferred script commands to the world.
pub fn apply_script_commands(world: &mut World, commands: &[ScriptCommand]) {
    for cmd in commands {
        match cmd {
            // FIX #5 + #6: entity conversion and Vec3/Quat construction use shared helpers.
            ScriptCommand::SetTranslation { entity_id, x, y, z } => {
                let entity = entity_from_script_id(*entity_id);
                if let Some(transform) = world.get_mut::<Transform>(entity) {
                    transform.translation = vec3_from_f64(*x, *y, *z);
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
                    transform.rotation = quat_from_f64(*x, *y, *z, *w);
                }
            }
            ScriptCommand::ApplyImpulse { entity_id, x, y, z } => {
                let entity = entity_from_script_id(*entity_id);
                if !world.is_alive(entity) {
                    continue;
                }
                let impulse = vec3_from_f64(*x, *y, *z);
                if let Some(external) = world.get_mut::<ExternalImpulse>(entity) {
                    external.impulse += impulse;
                } else {
                    world.insert(
                        entity,
                        ExternalImpulse {
                            impulse,
                            torque_impulse: Vec3::ZERO,
                        },
                    );
                }
            }
            ScriptCommand::ApplyForce { entity_id, x, y, z } => {
                let entity = entity_from_script_id(*entity_id);
                if !world.is_alive(entity) {
                    continue;
                }
                let force = vec3_from_f64(*x, *y, *z);
                if let Some(external) = world.get_mut::<ExternalForce>(entity) {
                    external.force += force;
                } else {
                    world.insert(
                        entity,
                        ExternalForce {
                            force,
                            torque: Vec3::ZERO,
                        },
                    );
                }
            }
            ScriptCommand::SpawnEntity { name } => {
                let entity = world.spawn((EntityName(name.clone()), Transform::default()));
                tracing::debug!(?entity, name, "Script spawned entity");
            }
            ScriptCommand::DespawnEntity { entity_id } => {
                let entity = entity_from_script_id(*entity_id);
                world.despawn(entity);
            }
        }
    }
}

// ===========================================================================
// Tests
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Script;
    use crate::engine::ScriptEngine;
    use std::io::Write;
    use std::path::PathBuf;

    // -----------------------------------------------------------------------
    // FIX #7: Shared test setup helper that creates a World with the standard
    // scripting resources (ScriptEngine + ScriptingActive), eliminating the
    // duplicated boilerplate in every test.
    // -----------------------------------------------------------------------

    /// Creates a `World` pre-configured with `ScriptEngine` and `ScriptingActive`.
    fn test_world() -> World {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());
        world.insert_resource(ScriptingActive);
        world
    }

    /// Writes a temporary `.rhai` script file and returns its path.
    ///
    /// The caller should clean up `dir` after the test.
    fn write_test_script(dir_name: &str, file_name: &str, source: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(dir_name);
        std::fs::create_dir_all(&dir).unwrap();
        let script_path = dir.join(file_name);
        {
            let mut f = std::fs::File::create(&script_path).unwrap();
            writeln!(f, "{}", source).unwrap();
        }
        (dir, script_path)
    }

    // -----------------------------------------------------------------------
    // FIX #8: Shared assertion helper for approximate Vec3 comparison,
    // replacing the repeated per-component epsilon checks.
    // -----------------------------------------------------------------------

    /// Asserts that a `Vec3` is approximately equal to expected values.
    fn assert_vec3_approx(actual: Vec3, expected: Vec3, epsilon: f32, label: &str) {
        assert!(
            (actual.x - expected.x).abs() < epsilon,
            "{}: x should be {}, got {}",
            label,
            expected.x,
            actual.x,
        );
        assert!(
            (actual.y - expected.y).abs() < epsilon,
            "{}: y should be {}, got {}",
            label,
            expected.y,
            actual.y,
        );
        assert!(
            (actual.z - expected.z).abs() < epsilon,
            "{}: z should be {}, got {}",
            label,
            expected.z,
            actual.z,
        );
    }

    #[test]
    fn script_update_skips_when_inactive() {
        let mut world = World::new();
        world.insert_resource(ScriptEngine::new());

        let entity = world.spawn(Script {
            path: "nonexistent.rhai".to_string(),
        });

        // No ScriptingActive -- should be a no-op (no panic, no ScriptState added).
        script_update_system(&mut world, 0.016);

        assert!(
            !world.has::<ScriptState>(entity),
            "ScriptState should not be added when ScriptingActive is absent"
        );
    }

    #[test]
    fn script_update_compiles_and_runs() {
        let mut world = test_world();

        let (dir, script_path) = write_test_script(
            "forge_script_test",
            "test_script.rhai",
            r#"
fn on_init(entity_id) {
    log("init called for entity " + entity_id);
}

fn on_update(entity_id, dt) {
    log("update called for entity " + entity_id + " dt=" + dt);
}
"#,
        );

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

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_set_translation_deferred() {
        let mut world = test_world();

        let (dir, script_path) = write_test_script(
            "forge_script_test_translate",
            "translate.rhai",
            r#"
fn on_update(entity_id, dt) {
    set_translation(entity_id, 5.0, 10.0, 15.0);
}
"#,
        );

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform::default(),
        ));

        script_update_system(&mut world, 0.016);

        let t = world.get::<Transform>(entity).unwrap();
        assert_vec3_approx(
            t.translation,
            Vec3::new(5.0, 10.0, 15.0),
            1e-5,
            "set_translation",
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_preserves_entity_generation_in_commands() {
        let mut world = test_world();

        let (dir, script_path) = write_test_script(
            "forge_script_test_generation",
            "translate_gen.rhai",
            r#"
fn on_update(entity_id, dt) {
    set_translation(entity_id, 1.0, 2.0, 3.0);
}
"#,
        );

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
        assert_vec3_approx(t.translation, Vec3::new(1.0, 2.0, 3.0), 1e-5, "generation");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_get_translation_reads_world() {
        let mut world = test_world();

        let (dir, script_path) = write_test_script(
            "forge_script_test_get_translation",
            "read_pos.rhai",
            r#"
fn on_update(entity_id, dt) {
    let pos = get_translation(entity_id);
    // Write the read position back offset by 100 to prove we read it.
    set_translation(entity_id, pos[0] + 100.0, pos[1] + 100.0, pos[2] + 100.0);
}
"#,
        );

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
        assert_vec3_approx(
            t.translation,
            Vec3::new(101.0, 102.0, 103.0),
            1e-3,
            "get_translation offset",
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_is_key_pressed_reads_input() {
        use forge_input::state::RawInputEvent;

        let mut world = test_world();

        // Set up InputState with W pressed.
        let mut input = InputState::new();
        input.process_event(&RawInputEvent::KeyPressed(forge_input::KeyCode::W));
        world.insert_resource(input);

        let (dir, script_path) = write_test_script(
            "forge_script_test_key_pressed",
            "key_move.rhai",
            r#"
fn on_update(entity_id, dt) {
    if is_key_pressed("w") {
        set_translation(entity_id, 0.0, 99.0, 0.0);
    }
}
"#,
        );

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform::default(),
        ));

        script_update_system(&mut world, 0.016);

        let t = world.get::<Transform>(entity).unwrap();
        assert_vec3_approx(
            t.translation,
            Vec3::new(0.0, 99.0, 0.0),
            1e-3,
            "is_key_pressed move",
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_compile_failures_retry_until_the_script_is_fixed() {
        let mut world = test_world();

        let (dir, script_path) = write_test_script(
            "forge_script_test_retry",
            "retry.rhai",
            r#"
fn on_update(entity_id, dt) {
    let broken =
}
"#,
        );

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform::default(),
        ));

        script_update_system(&mut world, 0.016);
        assert!(
            !world.has::<ScriptState>(entity),
            "A failed compile should not leave behind a dead ScriptState"
        );

        std::fs::write(
            &script_path,
            r#"
fn on_update(entity_id, dt) {
    set_translation(entity_id, 7.0, 8.0, 9.0);
}
"#,
        )
        .unwrap();

        script_update_system(&mut world, 0.016);
        assert!(world.has::<ScriptState>(entity));
        let t = world.get::<Transform>(entity).unwrap();
        assert_vec3_approx(
            t.translation,
            Vec3::new(7.0, 8.0, 9.0),
            1e-3,
            "retry compile",
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn script_init_failure_does_not_initialize_or_update() {
        let mut world = test_world();

        let (dir, script_path) = write_test_script(
            "forge_script_test_init_failure",
            "init_failure.rhai",
            r#"
fn on_init(entity_id) {
    missing_function();
}

fn on_update(entity_id, dt) {
    set_translation(entity_id, 9.0, 9.0, 9.0);
}
"#,
        );

        let entity = world.spawn((
            Script {
                path: script_path.to_string_lossy().to_string(),
            },
            Transform::default(),
        ));

        script_update_system(&mut world, 0.016);

        let state = world.get::<ScriptState>(entity).unwrap();
        assert!(
            !state.initialized,
            "failed on_init should leave the script uninitialized for retry"
        );
        let t = world.get::<Transform>(entity).unwrap();
        assert_vec3_approx(
            t.translation,
            Vec3::ZERO,
            1e-5,
            "on_update should not run after a failed init",
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_script_commands_bridge_to_physics_components() {
        let mut world = test_world();
        let entity = world.spawn(Transform::default());

        apply_script_commands(
            &mut world,
            &[
                ScriptCommand::ApplyImpulse {
                    entity_id: entity_to_script_id(entity),
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                },
                ScriptCommand::ApplyForce {
                    entity_id: entity_to_script_id(entity),
                    x: 4.0,
                    y: 5.0,
                    z: 6.0,
                },
            ],
        );

        let impulse = world.get::<ExternalImpulse>(entity).unwrap();
        assert_vec3_approx(
            impulse.impulse,
            Vec3::new(1.0, 2.0, 3.0),
            1e-5,
            "script impulse",
        );
        let force = world.get::<ExternalForce>(entity).unwrap();
        assert_vec3_approx(force.force, Vec3::new(4.0, 5.0, 6.0), 1e-5, "script force");
    }

    #[test]
    fn apply_script_commands_spawn_named_entities() {
        let mut world = test_world();

        apply_script_commands(
            &mut world,
            &[ScriptCommand::SpawnEntity {
                name: "Spawned".to_string(),
            }],
        );

        let mut query = forge_ecs::QueryState::<(&EntityName, &Transform)>::new(&world);
        let spawned = query.collect(&world);
        assert_eq!(spawned.len(), 1);
        assert_eq!(spawned[0].0.0, "Spawned");
    }
}
