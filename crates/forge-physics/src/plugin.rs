//! Physics plugin for Forge Engine.

use forge_ecs::World;

use crate::physics_world::PhysicsWorld;

/// Plugin that initializes physics resources and registers physics systems.
pub struct PhysicsPlugin;

impl PhysicsPlugin {
    /// Initializes the physics world resource with default gravity.
    pub fn build(&self, world: &mut World) {
        if !world.has_resource::<PhysicsWorld>() {
            world.insert_resource(PhysicsWorld::with_default_gravity());
        }
    }

    /// Runs the physics tick through the same gated fixed-step path used by apps.
    pub fn update(&self, world: &mut World) {
        crate::systems::physics_update_system(world);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Collider, PhysicsWorld, RigidBody, RigidBodyType, Velocity};
    use forge_math::Transform;
    use glam::Vec3;

    #[test]
    fn update_pushes_velocity_to_kinematic_bodies() {
        let plugin = PhysicsPlugin;
        let mut world = World::new();
        world.insert_resource(PhysicsWorld::with_default_gravity());
        world.insert_resource(crate::systems::PhysicsActive);

        let entity = world.spawn((
            RigidBody {
                body_type: RigidBodyType::KinematicVelocityBased,
                ..Default::default()
            },
            Collider::default(),
            Transform::default(),
            Velocity::from_linear(Vec3::new(10.0, 0.0, 0.0)),
        ));

        plugin.update(&mut world);

        let transform = world.get::<Transform>(entity).unwrap();
        assert!(
            transform.translation.x > 0.0,
            "kinematic velocity should move through PhysicsPlugin::update"
        );
    }
}
