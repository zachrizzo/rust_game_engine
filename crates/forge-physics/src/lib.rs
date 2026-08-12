//! Forge Engine physics (Rapier3D integration).
//!
//! Provides rigid body dynamics, collision detection, and raycasting
//! powered by the Rapier3D physics engine.

pub mod character_controller;
pub mod character_systems;
pub mod components;
pub mod game_mode;
pub mod observe_bridge;
pub mod physics_world;
pub mod player;
pub mod plugin;
pub mod spawn_point;
pub mod systems;

#[cfg(test)]
pub(crate) mod test_utils;

pub use character_controller::{CameraMode, CharacterController};
pub use observe_bridge::{camera_obs_bridge_system, character_obs_bridge_system};
pub use character_systems::ground_detection_system;
// character_controller_system has moved to forge_gameplay::controllers::fps
pub use components::{
    Collider, ColliderShape, ExternalForce, ExternalImpulse, RigidBody, RigidBodyType, Velocity,
};
pub use game_mode::{GameModeConfig, PlayerClass, PlayerClassPreset, SpawnBehavior};
pub use physics_world::{BodyState, DEFAULT_GRAVITY, PhysicsWorld, RaycastHit};
pub use player::{Player, SpawnPlayerOpts, spawn_player_entity};
pub use plugin::{PhysicsPlugin, register_physics_observers};
pub use spawn_point::SpawnPoint;
pub use systems::{PhysicsActive, physics_update_system};
