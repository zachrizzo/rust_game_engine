//! Utility for spawning a player entity from a PlayerClass configuration.

use forge_ecs::{Entity, World};
use forge_math::Transform;

use crate::components::{Collider, ColliderShape, RigidBody, RigidBodyType};
use crate::game_mode::PlayerClass;

/// Options for spawning a player entity.
#[derive(Debug, Clone)]
pub struct SpawnPlayerOpts {
    /// Initial yaw (horizontal facing angle in radians).
    pub yaw: f32,
}

impl Default for SpawnPlayerOpts {
    fn default() -> Self {
        Self { yaw: 0.0 }
    }
}

/// Spawn a player entity configured from `player_class` at `position`.
///
/// Inserts: `Transform`, `CharacterController`, `RigidBody`, `Collider`.
/// The caller is responsible for adding `EntityName`, `MeshRenderer`, etc.
///
/// Returns the spawned `Entity`.
pub fn spawn_player_entity(
    world: &mut World,
    position: glam::Vec3,
    player_class: &PlayerClass,
    opts: &SpawnPlayerOpts,
) -> Entity {
    let entity = world.spawn_empty();
    world.insert(entity, Transform::from_translation(position));
    world.insert(
        entity,
        player_class.to_character_controller(opts.yaw, None),
    );
    world.insert(
        entity,
        RigidBody {
            body_type: RigidBodyType::Dynamic,
            mass: player_class.mass,
            linear_damping: 0.5,
            angular_damping: 1.0,
            gravity_scale: 1.0,
        },
    );
    world.insert(
        entity,
        Collider {
            shape: ColliderShape::Capsule {
                half_height: player_class.collider_half_height,
                radius: player_class.collider_radius,
            },
            ..Default::default()
        },
    );
    entity
}
