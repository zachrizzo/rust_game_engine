//! Shared test utilities for the physics crate.

use forge_ecs::{Entity, World};
use forge_math::{Transform, Vec3};

use crate::components::{Collider, RigidBody};
use crate::physics_world::PhysicsWorld;
use crate::systems::PhysicsActive;

/// Create a `World` with a default-gravity `PhysicsWorld` resource.
pub(crate) fn world_with_physics() -> World {
    let mut world = World::new();
    world.insert_resource(PhysicsWorld::with_default_gravity());
    world
}

/// Create a `World` with a default-gravity `PhysicsWorld` resource
/// and the `PhysicsActive` marker that enables simulation.
pub(crate) fn world_with_active_physics() -> World {
    let mut world = world_with_physics();
    world.insert_resource(PhysicsActive);
    world
}

/// Spawn a dynamic rigid-body entity with a unit-ball collider at the given
/// position. Returns the spawned entity.
pub(crate) fn spawn_dynamic_ball(world: &mut World, position: Vec3) -> Entity {
    world.spawn((
        RigidBody::default(),
        Collider::unit_ball(),
        Transform {
            translation: position,
            ..Default::default()
        },
    ))
}
