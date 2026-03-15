//! Physics ECS systems.

use forge_ecs::World;
use forge_math::Transform;
use glam::Vec3;
use tracing;

use crate::components::{Collider, ExternalForce, ExternalImpulse, RigidBody, Velocity};
use crate::physics_world::PhysicsWorld;

/// Inserts physics bodies for entities that have RigidBody + Collider components
/// but are not yet registered in the PhysicsWorld.
pub fn insert_physics_bodies(world: &mut World) {
    let mut to_insert: Vec<(forge_ecs::Entity, RigidBody, Collider, Vec3)> = Vec::new();

    {
        let mut query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &RigidBody, &Collider, &Transform)>::new(
                world,
            );

        if let Some(pw) = world.resource::<PhysicsWorld>() {
            query.for_each(world, |(entity, rb, collider, transform)| {
                if !pw.contains(entity) {
                    to_insert.push((entity, rb.clone(), collider.clone(), transform.translation));
                }
            });
        }
    }

    if let Some(pw) = world.resource_mut::<PhysicsWorld>() {
        for (entity, rb, collider, pos) in to_insert {
            tracing::debug!(?entity, "Inserting physics body");
            pw.insert_entity(entity, &rb, &collider, pos);
        }
    }
}

/// Pushes ECS Transform changes to the Rapier physics world.
pub fn sync_transforms_to_physics(world: &mut World) {
    let mut updates: Vec<(forge_ecs::Entity, Vec3)> = Vec::new();

    {
        let mut query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &Transform, &RigidBody)>::new(world);
        query.for_each(world, |(entity, transform, _rb)| {
            updates.push((entity, transform.translation));
        });
    }

    if let Some(pw) = world.resource_mut::<PhysicsWorld>() {
        for (entity, translation) in updates {
            pw.set_body_translation(entity, translation);
        }
    }
}

/// Runs the Rapier physics pipeline step.
pub fn step_physics(world: &mut World) {
    let mut forces: Vec<(forge_ecs::Entity, Vec3, Vec3)> = Vec::new();
    let mut impulses: Vec<(forge_ecs::Entity, Vec3, Vec3)> = Vec::new();

    {
        let mut force_query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &ExternalForce)>::new(world);
        force_query.for_each(world, |(entity, ef)| {
            if ef.force != Vec3::ZERO || ef.torque != Vec3::ZERO {
                forces.push((entity, ef.force, ef.torque));
            }
        });
    }

    {
        let mut impulse_query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &ExternalImpulse)>::new(world);
        impulse_query.for_each(world, |(entity, ei)| {
            if ei.impulse != Vec3::ZERO || ei.torque_impulse != Vec3::ZERO {
                impulses.push((entity, ei.impulse, ei.torque_impulse));
            }
        });
    }

    if let Some(pw) = world.resource_mut::<PhysicsWorld>() {
        for (entity, force, _torque) in &forces {
            pw.apply_force(*entity, *force);
        }
        for (entity, impulse, _torque_impulse) in &impulses {
            pw.apply_impulse(*entity, *impulse);
        }
        pw.step();
    }
}

/// Pulls Rapier positions back to ECS Transform components.
pub fn sync_physics_to_transforms(world: &mut World) {
    // Collect transform and velocity updates from the physics world.
    let mut transform_updates: Vec<(forge_ecs::Entity, Vec3, glam::Quat)> = Vec::new();
    let mut velocity_updates: Vec<(forge_ecs::Entity, Vec3, Vec3)> = Vec::new();

    {
        let mut query = forge_ecs::QueryState::<(forge_ecs::Entity, &RigidBody)>::new(world);

        if let Some(pw) = world.resource::<PhysicsWorld>() {
            query.for_each(world, |(entity, _rb)| {
                if let Some(handle) = pw.entity_to_body.get(&entity) {
                    if let Some(body) = pw.rigid_body_set.get(*handle) {
                        let t = body.translation();
                        let r = body.rotation();
                        transform_updates.push((
                            entity,
                            Vec3::new(t.x, t.y, t.z),
                            glam::Quat::from_xyzw(r.x, r.y, r.z, r.w),
                        ));

                        let linvel = body.linvel();
                        let angvel = body.angvel();
                        velocity_updates.push((
                            entity,
                            Vec3::new(linvel.x, linvel.y, linvel.z),
                            Vec3::new(angvel.x, angvel.y, angvel.z),
                        ));
                    }
                }
            });
        }
    }

    // Apply transform updates.
    for (entity, translation, rotation) in transform_updates {
        if let Some(transform) = world.get_mut::<Transform>(entity) {
            transform.translation = translation;
            transform.rotation = rotation;
        }
    }

    // Apply velocity updates.
    for (entity, linear, angular) in velocity_updates {
        if let Some(vel) = world.get_mut::<Velocity>(entity) {
            vel.linear = linear;
            vel.angular = angular;
        }
    }
}
