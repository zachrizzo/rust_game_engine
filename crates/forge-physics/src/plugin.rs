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

    /// Runs the physics tick: insert new bodies, step simulation, sync transforms.
    pub fn update(&self, world: &mut World) {
        crate::systems::insert_physics_bodies(world);
        crate::systems::step_physics(world);
        crate::systems::sync_physics_to_transforms(world);
    }
}
