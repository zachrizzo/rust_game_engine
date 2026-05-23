//! Executors for observation tools: get_events, observe, observe_diff.

use forge_ecs::World;
use forge_observe::{EventBuffer, Observation, system::PreviousObservation};

use crate::bridge::EngineResponse;

/// Default number of events to return when `since_tick` is not specified.
const DEFAULT_EVENT_LIMIT: usize = 50;

pub(super) fn execute_get_events(world: &mut World, since_tick: Option<u64>) -> EngineResponse {
    let buf = world
        .resource::<EventBuffer>()
        .cloned()
        .unwrap_or_default();

    let events: Vec<serde_json::Value> = match since_tick {
        Some(t) => buf
            .since_tick(t)
            .into_iter()
            .map(event_to_json)
            .collect(),
        None => {
            // No since_tick — return the last DEFAULT_EVENT_LIMIT events by
            // using tick 0 and then truncating from the front.
            let all = buf.since_tick(0);
            let start = all.len().saturating_sub(DEFAULT_EVENT_LIMIT);
            all[start..].iter().cloned().map(event_to_json).collect()
        }
    };

    let latest_tick = events
        .iter()
        .filter_map(|e| e.get("tick").and_then(|t| t.as_u64()))
        .max()
        .unwrap_or(0);

    EngineResponse::success(serde_json::json!({
        "events": events,
        "latest_tick": latest_tick,
        "count": events.len(),
    }))
}

/// Execute `forge_observe`: return the current `Observation` snapshot as JSON.
pub(super) fn execute_observe(world: &World) -> EngineResponse {
    match world.resource::<Observation>() {
        Some(obs) => match serde_json::to_value(obs) {
            Ok(v) => EngineResponse::success(v),
            Err(e) => EngineResponse::error(
                "serialization_error",
                format!("Failed to serialize Observation: {e}"),
            ),
        },
        None => EngineResponse::error_with_suggestion(
            "observation_not_initialized",
            "Observation resource is not present in the World.",
            "Use App::new() which automatically inserts Observation via init_observation().",
        ),
    }
}

/// Execute `forge_observe_diff`: return the diff between the previous frame's
/// `Observation` and the current one. `since_tick` is accepted for API symmetry.
pub(super) fn execute_observe_diff(world: &World, since_tick: u64) -> EngineResponse {
    let current = match world.resource::<Observation>() {
        Some(obs) => obs,
        None => {
            return EngineResponse::error_with_suggestion(
                "observation_not_initialized",
                "Observation resource is not present in the World.",
                "Use App::new() which automatically inserts Observation via init_observation().",
            )
        }
    };

    let default_obs;
    let prev: &Observation = match world.resource::<PreviousObservation>() {
        Some(p) => &p.0,
        None => {
            default_obs = Observation::default();
            &default_obs
        }
    };

    let diff = current.diff(since_tick, prev);
    match serde_json::to_value(&diff) {
        Ok(v) => EngineResponse::success(v),
        Err(e) => EngineResponse::error(
            "serialization_error",
            format!("Failed to serialize ObservationDiff: {e}"),
        ),
    }
}

fn event_to_json(ev: forge_observe::GameplayEvent) -> serde_json::Value {
    match &ev {
        forge_observe::GameplayEvent::Collision { tick, a, b } => serde_json::json!({
            "tick": tick, "kind": "Collision", "data": { "a": a, "b": b }
        }),
        forge_observe::GameplayEvent::Damage { tick, target, amount, source } => serde_json::json!({
            "tick": tick, "kind": "Damage",
            "data": { "target": target, "amount": amount, "source": source }
        }),
        forge_observe::GameplayEvent::Death { tick, entity } => serde_json::json!({
            "tick": tick, "kind": "Death", "data": { "entity": entity }
        }),
        forge_observe::GameplayEvent::Spawn { tick, entity, archetype } => serde_json::json!({
            "tick": tick, "kind": "Spawn", "data": { "entity": entity, "archetype": archetype }
        }),
        forge_observe::GameplayEvent::Despawn { tick, entity } => serde_json::json!({
            "tick": tick, "kind": "Despawn", "data": { "entity": entity }
        }),
        forge_observe::GameplayEvent::Score { tick, value } => serde_json::json!({
            "tick": tick, "kind": "Score", "data": { "value": value }
        }),
        forge_observe::GameplayEvent::Win { tick } => serde_json::json!({
            "tick": tick, "kind": "Win", "data": {}
        }),
        forge_observe::GameplayEvent::Lose { tick } => serde_json::json!({
            "tick": tick, "kind": "Lose", "data": {}
        }),
        forge_observe::GameplayEvent::SceneLoad { tick, path } => serde_json::json!({
            "tick": tick, "kind": "SceneLoad", "data": { "path": path }
        }),
        forge_observe::GameplayEvent::AssetReload { tick, path } => serde_json::json!({
            "tick": tick, "kind": "AssetReload", "data": { "path": path }
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::{PlayModeState, SimulationTick, TimeScale};
    use forge_ecs::{Entity, QueryState, World};
    use forge_math::Transform;
    use forge_observe::system::{
        PlayerMarker, init_observation, observation_update_system,
    };

    fn make_world_with_player(pos: [f32; 3]) -> World {
        let mut world = World::new();
        world.insert_resource(SimulationTick::default());
        world.insert_resource(PlayModeState::default());
        world.insert_resource(TimeScale::default());
        init_observation(&mut world);
        let e = world.spawn(PlayerMarker);
        world.insert(
            e,
            Transform::from_translation(glam::Vec3::new(pos[0], pos[1], pos[2])),
        );
        world
    }

    #[test]
    fn observe_returns_player_position() {
        let mut world = make_world_with_player([1.0, 2.0, 3.0]);
        observation_update_system(&mut world);

        let resp = execute_observe(&world);
        assert!(resp.is_success(), "observe should succeed");
        if let crate::bridge::EngineResponse::Success(v) = resp {
            let pos = &v["player"]["pos"];
            assert!((pos[0].as_f64().unwrap() - 1.0).abs() < 1e-4);
            assert!((pos[1].as_f64().unwrap() - 2.0).abs() < 1e-4);
            assert!((pos[2].as_f64().unwrap() - 3.0).abs() < 1e-4);
        }
    }

    #[test]
    fn observe_errors_when_resource_absent() {
        let world = World::new();
        let resp = execute_observe(&world);
        assert!(!resp.is_success());
        if let crate::bridge::EngineResponse::Error { code, .. } = resp {
            assert_eq!(code, "observation_not_initialized");
        }
    }

    #[test]
    fn observe_diff_returns_movement_delta() {
        let mut world = make_world_with_player([0.0, 0.0, 0.0]);
        observation_update_system(&mut world);

        // Move the player
        let player_e: Option<Entity> = {
            let mut q = QueryState::<(Entity, &PlayerMarker)>::new(&world);
            q.collect(&world).into_iter().next().map(|(e, _)| e)
        };
        if let Some(e) = player_e {
            if let Some(t) = world.get_mut::<Transform>(e) {
                t.translation = glam::Vec3::new(5.0, 0.0, 0.0);
            }
        }
        observation_update_system(&mut world);

        let resp = execute_observe_diff(&world, 0);
        assert!(resp.is_success());
        if let crate::bridge::EngineResponse::Success(v) = resp {
            let delta = v["player_pos_delta"].as_array().expect("delta array");
            assert!((delta[0].as_f64().unwrap() - 5.0).abs() < 1e-3);
        }
    }

    #[test]
    fn observe_diff_errors_when_no_observation() {
        let world = World::new();
        let resp = execute_observe_diff(&world, 0);
        assert!(!resp.is_success());
    }
}
