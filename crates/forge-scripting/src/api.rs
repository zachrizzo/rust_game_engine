//! Functions exposed to Rhai scripts.

use rhai::Engine;

/// Registers all game API functions into the Rhai engine.
/// These are stub implementations that return placeholder values.
/// The real implementations will be connected when the World is available.
pub fn register_api(engine: &mut Engine) {
    // get_translation(entity_id) -> [x, y, z]
    engine.register_fn("get_translation", |entity_id: i64| -> rhai::Array {
        let _ = entity_id;
        vec![
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
        ]
    });

    // set_translation(entity_id, x, y, z)
    engine.register_fn("set_translation", |entity_id: i64, x: f64, y: f64, z: f64| {
        let _ = (entity_id, x, y, z);
    });

    // get_rotation(entity_id) -> [x, y, z, w]
    engine.register_fn("get_rotation", |entity_id: i64| -> rhai::Array {
        let _ = entity_id;
        vec![
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(0.0),
            rhai::Dynamic::from_float(1.0),
        ]
    });

    // set_rotation(entity_id, x, y, z, w)
    engine.register_fn(
        "set_rotation",
        |entity_id: i64, x: f64, y: f64, z: f64, w: f64| {
            let _ = (entity_id, x, y, z, w);
        },
    );

    // is_key_pressed(key_name) -> bool
    engine.register_fn("is_key_pressed", |key_name: &str| -> bool {
        let _ = key_name;
        false
    });

    // apply_impulse(entity_id, x, y, z)
    engine.register_fn("apply_impulse", |entity_id: i64, x: f64, y: f64, z: f64| {
        let _ = (entity_id, x, y, z);
    });

    // apply_force(entity_id, x, y, z)
    engine.register_fn("apply_force", |entity_id: i64, x: f64, y: f64, z: f64| {
        let _ = (entity_id, x, y, z);
    });

    // spawn_entity(name) -> entity_id
    engine.register_fn("spawn_entity", |name: &str| -> i64 {
        let _ = name;
        -1 // placeholder
    });

    // despawn_entity(entity_id)
    engine.register_fn("despawn_entity", |entity_id: i64| {
        let _ = entity_id;
    });

    // log(message)
    engine.register_fn("log", |message: &str| {
        tracing::info!(script_log = message, "Script log");
    });
}
