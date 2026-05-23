//! Third-person controller. Filled in by workstream W3.
//! Will implement camera-relative movement and spring-damped follow-cam.

use forge_ecs::Component;
use serde::{Deserialize, Serialize};

/// Third-person character controller component.
///
/// Attach alongside a [`forge_physics::CharacterController`] for camera-relative
/// movement with a spring-damped follow camera orbiting the player.
///
/// Full implementation is deferred to workstream W3.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThirdPersonController {
    pub move_speed: f32,
    pub camera_distance: f32,
    pub camera_height: f32,
    pub orbit_sensitivity: f32,
}

impl Component for ThirdPersonController {}

impl Default for ThirdPersonController {
    fn default() -> Self {
        Self {
            move_speed: 5.0,
            camera_distance: 5.0,
            camera_height: 1.8,
            orbit_sensitivity: 0.005,
        }
    }
}
