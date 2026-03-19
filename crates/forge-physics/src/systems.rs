//! Physics ECS systems.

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
    sync_transforms_to_physics(world);
    step_physics(world);
    sync_physics_to_transforms(world);
}

/// Removes physics bodies whose entities are gone or missing required components.
pub fn cleanup_physics_bodies(world: &mut World) {
    let entities: Vec<forge_ecs::Entity> = match world.resource::<PhysicsWorld>() {
        Some(pw) => pw.entity_to_body.keys().copied().collect(),
        None => return,
    };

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

    if let Some(pw) = world.resource_mut::<PhysicsWorld>() {
        for entity in to_remove {
            tracing::debug!(?entity, "Removing physics body");
            pw.remove_entity(entity);
        }
    }
}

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

    if let Some(pw) = world.resource_mut::<PhysicsWorld>() {
        for (entity, translation, rotation) in position_updates {
            pw.set_body_translation(entity, translation);
            pw.set_body_rotation(entity, rotation);
        }
        for (entity, linvel, rotation) in velocity_updates {
            pw.set_body_linvel(entity, linvel);
            pw.set_body_rotation(entity, rotation);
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
        for (entity, force, torque) in &forces {
            pw.apply_force(*entity, *force);
            pw.apply_torque(*entity, *torque);
        }
        for (entity, impulse, torque_impulse) in &impulses {
            pw.apply_impulse(*entity, *impulse);
            pw.apply_torque_impulse(*entity, *torque_impulse);
        }
        pw.step();
    }

    // Impulses are one-shot: clear after applying.
    for (entity, _impulse, _torque_impulse) in impulses {
        if let Some(external) = world.get_mut::<ExternalImpulse>(entity) {
            external.impulse = Vec3::ZERO;
            external.torque_impulse = Vec3::ZERO;
        }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Collider, ColliderShape, ExternalImpulse, RigidBody};

    #[test]
    fn physics_update_system_skips_when_inactive() {
        let mut world = World::new();
        world.insert_resource(PhysicsWorld::with_default_gravity());

        let entity = world.spawn((
            RigidBody::default(),
            Collider {
                shape: ColliderShape::Ball { radius: 1.0 },
                ..Default::default()
            },
            Transform {
                translation: Vec3::new(0.0, 10.0, 0.0),
                ..Default::default()
            },
        ));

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
        let mut world = World::new();
        world.insert_resource(PhysicsWorld::with_default_gravity());
        world.insert_resource(PhysicsActive);

        let entity = world.spawn((
            RigidBody::default(),
            Collider {
                shape: ColliderShape::Ball { radius: 1.0 },
                ..Default::default()
            },
            Transform {
                translation: Vec3::new(0.0, 10.0, 0.0),
                ..Default::default()
            },
        ));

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
        let mut world = World::new();
        world.insert_resource(PhysicsWorld::with_default_gravity());

        let entity = world.spawn((
            RigidBody::default(),
            Collider {
                shape: ColliderShape::Ball { radius: 1.0 },
                ..Default::default()
            },
            Transform::default(),
        ));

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
    fn physics_impulse_is_one_shot_and_applies_torque() {
        let mut world = World::new();
        world.insert_resource(PhysicsWorld::with_default_gravity());
        world.insert_resource(PhysicsActive);

        let entity = world.spawn((
            RigidBody::default(),
            Collider {
                shape: ColliderShape::Ball { radius: 1.0 },
                ..Default::default()
            },
            Transform::default(),
            ExternalImpulse {
                impulse: Vec3::new(1.0, 0.0, 0.0),
                torque_impulse: Vec3::new(0.0, 1.0, 0.0),
            },
        ));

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
