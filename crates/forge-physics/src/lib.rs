//! Forge Engine physics (Rapier3D integration).
//!
//! Provides rigid body dynamics, collision detection, and raycasting
//! powered by the Rapier3D physics engine.

pub mod components;
pub mod physics_world;
pub mod plugin;
pub mod systems;

pub use components::{
    Collider, ColliderShape, ExternalForce, ExternalImpulse, RigidBody, RigidBodyType, Velocity,
};
pub use physics_world::{PhysicsWorld, RaycastHit};
pub use plugin::PhysicsPlugin;
pub use systems::{PhysicsActive, physics_update_system};
