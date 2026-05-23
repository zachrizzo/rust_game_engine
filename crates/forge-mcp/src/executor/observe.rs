//! Observation executors — read the `Observation` / `PreviousObservation` resources
//! and return compact JSON snapshots for AI agent queries.

use forge_ecs::World;
use forge_observe::{Observation, system::PreviousObservation};

use crate::bridge::EngineResponse;

/// Execute `forge_observe`: return the current `Observation` snapshot.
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
/// `Observation` and the current one.
///
/// `since_tick` is accepted for API symmetry but is informational only —
/// the actual diff is always from `PreviousObservation` to current.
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
