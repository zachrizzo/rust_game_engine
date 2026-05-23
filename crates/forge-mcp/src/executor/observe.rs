//! Executors for observation tools: get_events, observe, observe_diff.

use forge_ecs::World;
use forge_observe::{EventBuffer, Observation};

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
#[allow(dead_code)]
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

/// Execute `forge_observe_diff`: diff the current snapshot against tick `since_tick`.
#[allow(dead_code)]
///
/// Diffs the current `Observation` resource against a default (zero-state) observation.
/// When FIX-A lands and adds a `PreviousObservation` resource, this function can be
/// upgraded to use it for a more precise diff.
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

    // Use a default (zero) observation as "previous" until PreviousObservation lands.
    let prev = Observation::default();
    let diff = current.diff(since_tick, &prev);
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
