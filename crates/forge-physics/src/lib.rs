//! Forge Engine physics (Rapier3D integration).
//!
//! Provides rigid body dynamics, collision detection, and raycasting
//! powered by the Rapier3D physics engine.

pub mod character_controller;
pub mod character_systems;
pub mod components;
pub mod game_mode;
pub mod physics_world;
pub mod plugin;
pub mod spawn_player;
pub mod spawn_point;
pub mod systems;

pub use character_controller::{CameraMode, CharacterController};
pub use character_systems::{character_controller_system, ground_detection_system};
pub use components::{
    Collider, ColliderShape, ExternalForce, ExternalImpulse, RigidBody, RigidBodyType, Velocity,
};
pub use game_mode::{GameModeConfig, PlayerClass, SpawnBehavior};
pub use physics_world::{PhysicsWorld, RaycastHit};
pub use plugin::PhysicsPlugin;
pub use spawn_player::{SpawnPlayerOpts, spawn_player_entity};
pub use spawn_point::SpawnPoint;
pub use systems::{PhysicsActive, physics_update_system};
