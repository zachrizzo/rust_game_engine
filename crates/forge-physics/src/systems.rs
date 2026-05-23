//! Physics ECS systems.

use forge_core::Time;
use forge_ecs::World;
use forge_math::Transform;
use glam::Vec3;
use tracing;

use crate::components::{
    Collider, ExternalForce, ExternalImpulse, RigidBody, RigidBodyType as ForgeBodyType, Velocity,
};
use crate::physics_world::PhysicsWorld;

/// Marker resource that gates physics execution.
/// Insert this into the World to enable physics stepping (e.g., during play mode).
pub struct PhysicsActive;

/// Accumulator for fixed-timestep physics integration.
///
/// Decouples physics step rate from frame rate: the integrator always advances
/// in `Time::fixed_timestep()` increments, regardless of how long the wall-clock
/// frame took. Prevents simulation drift when the render loop runs faster or
/// slower than the physics tick rate.
#[derive(Debug, Default)]
pub struct PhysicsAccumulator {
    /// Unspent wall-clock time, in seconds.
    leftover: f32,
}

/// Upper bound on substeps per frame. Prevents a "spiral of death" where a long
/// stall causes physics to try to catch up forever, burning more CPU and falling
/// further behind.
const MAX_SUBSTEPS_PER_FRAME: u32 = 8;

/// DRY FIX #9: Run a closure with an immutable reference to the
/// `PhysicsWorld` resource, returning `R::default()` when absent.
///
/// Eliminates the repeated `if let Some(pw) = world.resource::<PhysicsWorld>()`
/// guard that appears in nearly every physics system function.
fn with_physics<R: Default>(world: &World, f: impl FnOnce(&PhysicsWorld) -> R) -> R {
    match world.resource::<PhysicsWorld>() {
        Some(pw) => f(pw),
        None => R::default(),
    }
}

/// DRY FIX #9: Run a closure with a mutable reference to the
/// `PhysicsWorld` resource, silently doing nothing when absent.
fn with_physics_mut(world: &mut World, f: impl FnOnce(&mut PhysicsWorld)) {
    if let Some(pw) = world.resource_mut::<PhysicsWorld>() {
        f(pw);
    }
}

/// Combined physics update system that only runs when `PhysicsActive` is present.
///
/// This gates all physics work behind a resource check so the editor can
/// control when simulation runs (play mode vs editing mode).
///
/// Steps:
/// 1. Insert new physics bodies for entities with RigidBody + Collider + Transform
/// 2. Sync ECS transforms → Rapier bodies
/// 3. Apply forces/impulses and step the simulation
/// 4. Sync Rapier bodies → ECS transforms
pub fn physics_update_system(world: &mut World) {
    // Only run when physics is active (i.e., play mode).
    if !world.has_resource::<PhysicsActive>() {
        return;
    }

    cleanup_physics_bodies(world);
    insert_physics_bodies(world);

    // Drive physics at a fixed timestep regardless of frame rate. Accumulate
    // wall-clock delta and run as many integration substeps as fit, leaving the
    // remainder for the next frame.
    let (dt, fixed_dt) = {
        let time = world.resource::<Time>();
        let dt = time.map(|t| t.delta_seconds()).unwrap_or(1.0 / 60.0);
        let fixed_dt = time
            .map(|t| t.fixed_timestep().as_secs_f32())
            .unwrap_or(1.0 / 60.0);
        (dt, fixed_dt)
    };

    // Configure Rapier to use the same fixed_dt the accumulator thinks it's
    // using. Without this, IntegrationParameters::default() hardcodes 1/60.
    with_physics_mut(world, |pw| {
        pw.integration_parameters.dt = fixed_dt;
    });

    // Ensure an accumulator exists, then advance it by the frame delta.
    if !world.has_resource::<PhysicsAccumulator>() {
        world.insert_resource(PhysicsAccumulator::default());
    }
    let mut leftover = world
        .resource::<PhysicsAccumulator>()
        .map(|a| a.leftover)
        .unwrap_or(0.0)
        + dt;

    let mut substeps = 0u32;
    while leftover >= fixed_dt && substeps < MAX_SUBSTEPS_PER_FRAME {
        sync_transforms_to_physics(world);
        step_physics(world);
        sync_physics_to_transforms(world);
        leftover -= fixed_dt;
        substeps += 1;
    }

    // Bleed off any remaining leftover if we hit the substep cap, so we don't
    // enter a spiral of death after a long stall.
    if substeps >= MAX_SUBSTEPS_PER_FRAME && leftover >= fixed_dt {
        tracing::warn!(
            accumulated = leftover,
            fixed_dt,
            "physics substep cap hit; dropping accumulated time"
        );
        leftover %= fixed_dt;
    }

    if let Some(acc) = world.resource_mut::<PhysicsAccumulator>() {
        acc.leftover = leftover;
    }
}

/// Removes physics bodies whose entities are gone or missing required components.
pub fn cleanup_physics_bodies(world: &mut World) {
    let entities: Vec<forge_ecs::Entity> =
        with_physics(world, |pw| pw.entity_to_body.keys().copied().collect());

    if entities.is_empty() {
        return;
    }

    let mut to_remove: Vec<forge_ecs::Entity> = Vec::new();
    for entity in entities {
        if !world.is_alive(entity)
            || !world.has::<RigidBody>(entity)
            || !world.has::<Collider>(entity)
            || !world.has::<Transform>(entity)
        {
            to_remove.push(entity);
        }
    }

    with_physics_mut(world, |pw| {
        for entity in to_remove {
            tracing::debug!(?entity, "Removing physics body");
            pw.remove_entity(entity);
        }
    });
}

/// Inserts physics bodies for entities that have RigidBody + Collider components
/// but are not yet registered in the PhysicsWorld.
pub fn insert_physics_bodies(world: &mut World) {
    let mut to_insert: Vec<(forge_ecs::Entity, RigidBody, Collider, Vec3, glam::Quat)> = Vec::new();

    {
        let mut query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &RigidBody, &Collider, &Transform)>::new(
                world,
            );

        with_physics(world, |pw| {
            query.for_each(world, |(entity, rb, collider, transform)| {
                if !pw.contains(entity) {
                    to_insert.push((
                        entity,
                        rb.clone(),
                        collider.clone(),
                        transform.translation,
                        transform.rotation,
                    ));
                }
            });
        });
    }

    with_physics_mut(world, |pw| {
        for (entity, rb, collider, pos, rot) in to_insert {
            tracing::debug!(?entity, "Inserting physics body");
            pw.insert_entity_with_rotation(entity, &rb, &collider, pos, rot);
        }
    });
}

/// Pushes ECS Transform / Velocity changes to the Rapier physics world.
///
/// The sync strategy depends on the body type:
/// - **Fixed / KinematicPositionBased**: sync position + rotation (ECS owns position).
/// - **KinematicVelocityBased**: sync velocity + rotation only (Rapier moves the body).
/// - **Dynamic**: skip position sync (Rapier owns position via forces/gravity).
pub fn sync_transforms_to_physics(world: &mut World) {
    // Collect per-body-type data in one pass.
    let mut position_updates: Vec<(forge_ecs::Entity, Vec3, glam::Quat)> = Vec::new();
    let mut velocity_updates: Vec<(forge_ecs::Entity, Vec3, glam::Quat)> = Vec::new();

    {
        let mut query = forge_ecs::QueryState::<(
            forge_ecs::Entity,
            &Transform,
            &RigidBody,
            Option<&Velocity>,
        )>::new(world);

        query.for_each(world, |(entity, transform, rb, vel)| {
            match rb.body_type {
                ForgeBodyType::Fixed | ForgeBodyType::KinematicPositionBased => {
                    position_updates.push((entity, transform.translation, transform.rotation));
                }
                ForgeBodyType::KinematicVelocityBased => {
                    let linvel = vel.map(|v| v.linear).unwrap_or(Vec3::ZERO);
                    velocity_updates.push((entity, linvel, transform.rotation));
                }
                ForgeBodyType::Dynamic => {
                    // Rapier owns position for dynamic bodies — do not overwrite.
                }
            }
        });
    }

    with_physics_mut(world, |pw| {
        for (entity, translation, rotation) in position_updates {
            pw.set_body_translation(entity, translation);
            pw.set_body_rotation(entity, rotation);
        }
        for (entity, linvel, rotation) in velocity_updates {
            pw.set_body_linvel(entity, linvel);
            pw.set_body_rotation(entity, rotation);
        }
    });
}

/// Runs the Rapier physics pipeline step.
pub fn step_physics(world: &mut World) {
    let mut forces: Vec<(forge_ecs::Entity, Vec3, Vec3)> = Vec::new();
    let mut impulses: Vec<(forge_ecs::Entity, Vec3, Vec3)> = Vec::new();

    {
        let mut force_query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &ExternalForce)>::new(world);
        force_query.for_each(world, |(entity, ef)| {
            if ef.has_force() {
                forces.push((entity, ef.force, ef.torque));
            }
        });
    }

    {
        let mut impulse_query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &ExternalImpulse)>::new(world);
        impulse_query.for_each(world, |(entity, ei)| {
            if ei.has_impulse() {
                impulses.push((entity, ei.impulse, ei.torque_impulse));
            }
        });
    }

    // DRY FIX #5: Use combined force+torque / impulse+torque_impulse
    // methods to avoid duplicated paired apply calls.
    with_physics_mut(world, |pw| {
        for (entity, force, torque) in &forces {
            pw.apply_force_and_torque(*entity, *force, *torque);
        }
        for (entity, impulse, torque_impulse) in &impulses {
            pw.apply_impulse_and_torque_impulse(*entity, *impulse, *torque_impulse);
        }
        pw.step();
    });

    // Impulses are one-shot: clear after applying.
    for (entity, _impulse, _torque_impulse) in impulses {
        if let Some(external) = world.get_mut::<ExternalImpulse>(entity) {
            external.clear();
        }
    }
}

/// Pulls Rapier positions back to ECS Transform components.
///
/// Dynamic and velocity-based kinematic bodies also copy Rapier velocity back
/// into ECS. Position-based kinematic characters keep ECS-owned velocity so
/// controller impulses (jumping, gravity, collision response) survive the sync.
pub fn sync_physics_to_transforms(world: &mut World) {
    // Collect state snapshots from the physics world via `get_body_state`.
    let mut state_updates: Vec<(
        forge_ecs::Entity,
        ForgeBodyType,
        crate::physics_world::BodyState,
    )> = Vec::new();

    {
        let mut query = forge_ecs::QueryState::<(forge_ecs::Entity, &RigidBody)>::new(world);

        with_physics(world, |pw| {
            query.for_each(world, |(entity, rb)| {
                if let Some(state) = pw.get_body_state(entity) {
                    state_updates.push((entity, rb.body_type, state));
                }
            });
        });
    }

    for (entity, body_type, state) in state_updates {
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            transform.translation = state.translation;
            transform.rotation = state.rotation;
        }
        if matches!(
            body_type,
            ForgeBodyType::Dynamic | ForgeBodyType::KinematicVelocityBased
        ) {
            if let Some(vel) = world.get_mut::<Velocity>(entity) {
                vel.linear = state.linvel;
                vel.angular = state.angvel;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{ColliderShape, ExternalImpulse, RigidBodyType};
    use crate::test_utils::{spawn_dynamic_ball, world_with_active_physics, world_with_physics};

    #[test]
    fn physics_update_system_skips_when_inactive() {
        let mut world = world_with_physics();
        let entity = spawn_dynamic_ball(&mut world, Vec3::new(0.0, 10.0, 0.0));

        // No PhysicsActive resource — system should be a no-op.
        physics_update_system(&mut world);

        let t = world.get::<Transform>(entity).unwrap();
        assert_eq!(
            t.translation.y, 10.0,
            "Transform should be unchanged without PhysicsActive"
        );
    }

    #[test]
    fn physics_update_system_runs_when_active() {
        let mut world = world_with_active_physics();
        let entity = spawn_dynamic_ball(&mut world, Vec3::new(0.0, 10.0, 0.0));

        // Run the combined system multiple times to let gravity take effect.
        for _ in 0..60 {
            physics_update_system(&mut world);
        }

        let t = world.get::<Transform>(entity).unwrap();
        assert!(
            t.translation.y < 10.0,
            "Body should have fallen: y={}",
            t.translation.y
        );
    }

    #[test]
    fn physics_cleans_up_missing_components() {
        let mut world = world_with_physics();
        let entity = spawn_dynamic_ball(&mut world, Vec3::ZERO);

        insert_physics_bodies(&mut world);
        assert!(world.resource::<PhysicsWorld>().unwrap().contains(entity));

        world.remove::<Collider>(entity);
        cleanup_physics_bodies(&mut world);

        assert!(
            !world.resource::<PhysicsWorld>().unwrap().contains(entity),
            "Physics body should be removed when Collider is missing"
        );
    }

    #[test]
    fn insert_physics_bodies_preserves_initial_rotation() {
        let mut world = world_with_physics();
        let rotation = glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let entity = world.spawn((
            RigidBody {
                body_type: RigidBodyType::Dynamic,
                ..Default::default()
            },
            Collider {
                shape: ColliderShape::Box {
                    half_extents: Vec3::splat(0.5),
                },
                ..Default::default()
            },
            Transform {
                rotation,
                ..Default::default()
            },
        ));

        insert_physics_bodies(&mut world);
        sync_physics_to_transforms(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        assert!(
            transform.rotation.dot(rotation).abs() > 0.999,
            "dynamic body should keep authored initial rotation"
        );
    }

    #[test]
    fn physics_impulse_is_one_shot_and_applies_torque() {
        let mut world = world_with_active_physics();
        let entity = spawn_dynamic_ball(&mut world, Vec3::ZERO);
        world.insert(
            entity,
            ExternalImpulse {
                impulse: Vec3::new(1.0, 0.0, 0.0),
                torque_impulse: Vec3::new(0.0, 1.0, 0.0),
            },
        );

        insert_physics_bodies(&mut world);
        step_physics(&mut world);

        let ei = world.get::<ExternalImpulse>(entity).unwrap();
        assert_eq!(ei.impulse, Vec3::ZERO);
        assert_eq!(ei.torque_impulse, Vec3::ZERO);

        let pw = world.resource::<PhysicsWorld>().unwrap();
        let handle = pw.entity_to_body.get(&entity).unwrap();
        let body = pw.rigid_body_set.get(*handle).unwrap();
        let angvel = body.angvel();
        assert!(
            angvel.y.abs() > 0.0,
            "Torque impulse should change angular velocity"
        );
    }
}
