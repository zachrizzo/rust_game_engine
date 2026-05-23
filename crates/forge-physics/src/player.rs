//! Player marker component and shared spawn helper.

use forge_ecs::{Component, Entity, World};
use forge_math::Transform;
use forge_observe::system::PlayerMarker;
use forge_renderer::{Camera, MeshRenderer};
use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::character_controller::CameraMode;
use crate::components::Velocity;
use crate::game_mode::PlayerClass;

/// Marker component that identifies the local player entity.
///
/// Use this to distinguish the player from NPCs that might also
/// have a [`CharacterController`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Player;

impl Component for Player {}

/// Options for customising the spawned player beyond what [`PlayerClass`] provides.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpawnPlayerOpts {
    /// Override the camera mode from the player class.
    pub camera_mode_override: Option<CameraMode>,
    /// Initial yaw (radians). Defaults to 0.
    pub yaw: f32,
}

/// Spawn a fully-equipped player entity in the world and return it.
///
/// The entity gets **all** standard player components:
/// [`Player`], [`Transform`], [`CharacterController`], [`RigidBody`],
/// [`Collider`], [`Velocity`], [`MeshRenderer`], and [`Camera`].
///
/// The caller is responsible for adding an `EntityName` (from `forge-scene`)
/// if desired — `forge-physics` cannot depend on `forge-scene`.
pub fn spawn_player_entity(
    world: &mut World,
    position: Vec3,
    player_class: &PlayerClass,
    opts: &SpawnPlayerOpts,
) -> Entity {
    let controller = player_class.to_character_controller(opts.yaw, opts.camera_mode_override);

    // Treat `position` as where the player's feet should land. The capsule's
    // origin is its center, so offset up by (half_height + radius) — otherwise
    // a SpawnPoint dropped on terrain sinks the player half a body underground.
    // A 0.05 extra clearance prevents floating-point penetration on the first
    // physics tick; gravity settles the player to the surface.
    const SPAWN_CLEARANCE: f32 = 0.05;
    let feet_offset = player_class.collider_half_height + player_class.collider_radius;
    let center_pos = position + Vec3::Y * (feet_offset + SPAWN_CLEARANCE);

    let components = (
        Player,
        // PlayerMarker allows the forge-observe system to locate this entity in the ECS
        // without needing a forge-physics ↔ forge-observe circular dependency.
        PlayerMarker,
        Transform::from_translation(center_pos),
        controller,
        player_class.to_rigid_body(),
        player_class.to_collider(),
        Velocity::default(),
        MeshRenderer::new(&player_class.mesh),
        Camera::default(),
    );

    world.spawn(components)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_marker_default() {
        let _p = Player::default();
    }

    #[test]
    fn player_ron_roundtrip() {
        let p = Player;
        let ron_str = ron::ser::to_string(&p).unwrap();
        let _p2: Player = ron::from_str(&ron_str).unwrap();
    }
}
