//! Third-person controller — camera-relative movement + orbit camera support.
//!
//! # Systems (call in this order)
//! 1. [`tps_orbit_input_system`]       — mouse drag / scroll → [`TpsCameraOrbit`] resource.
//! 2. [`third_person_movement_system`] — camera-relative WASD → Velocity + Transform.
//!
//! The renderer camera is NOT updated here because `forge-gameplay` does not
//! depend on `forge-renderer` (avoids circular deps). Instead the demo/app
//! reads `TpsCameraOrbit` + `ThirdPersonController` + player `Transform` and
//! writes `GameCameraState` itself (see `tps_demo::sync_tps_camera_state`).
//!
//! # Camera-relative movement convention
//! `W` always moves the character *in the direction the camera is facing*,
//! projected onto the XZ plane:
//! ```text
//! move2d  = Vec2(strafe_right − strafe_left, forward − back)
//! world_x = move2d.x * cos(yaw) + move2d.y * sin(yaw)
//! world_z = move2d.y * cos(yaw) − move2d.x * sin(yaw)
//! ```
//! At `yaw = 0` and `W` pressed (`move2d.y = 1`), the result is `(0, +1)` —
//! i.e. **+Z is "world forward"** in this engine's XYZ basis.

use forge_ecs::{Component, QueryState, World};
use forge_math::Transform;
use forge_physics::Velocity;
use serde::{Deserialize, Serialize};
use tracing::debug;

// ── Component ────────────────────────────────────────────────────────────────

/// Third-person character controller component.
///
/// Attach to an entity alongside [`forge_physics::RigidBody`],
/// [`forge_physics::Collider`] (capsule), and [`forge_renderer::Camera`].
/// The two TPS systems below drive movement and orbit state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThirdPersonController {
    /// Horizontal movement speed (m/s).
    pub move_speed: f32,
    /// Desired camera distance behind the pivot (m).
    pub camera_distance: f32,
    /// Camera pivot height above entity origin (m).
    pub camera_height: f32,
    /// Mouse pixels → radians conversion for orbit drag.
    pub orbit_sensitivity: f32,
    /// Target facing yaw derived from movement intent (rad). Runtime only.
    pub target_yaw: f32,
    /// Current character facing yaw, lerped toward `target_yaw` (rad). Runtime only.
    pub current_yaw: f32,
}

impl Component for ThirdPersonController {}

impl Default for ThirdPersonController {
    fn default() -> Self {
        Self {
            move_speed: 5.0,
            camera_distance: 5.0,
            camera_height: 1.8,
            orbit_sensitivity: 0.005,
            target_yaw: 0.0,
            current_yaw: 0.0,
        }
    }
}

// ── Resource ─────────────────────────────────────────────────────────────────

/// Camera orbit angles. Updated by [`tps_orbit_input_system`].
/// Read by the demo's `sync_tps_camera_state` to fill `GameCameraState`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TpsCameraOrbit {
    /// Yaw around the player (radians). 0 = camera behind player on +Z.
    pub yaw: f32,
    /// Pitch (radians). 0 = level; negative = looking down at the player.
    pub pitch: f32,
}

// ── Constants ────────────────────────────────────────────────────────────────

const MIN_PITCH: f32 = -1.2;   // ~69° down
const MAX_PITCH: f32 = 0.4;    // ~23° up
const MIN_DISTANCE: f32 = 1.5;
const MAX_DISTANCE: f32 = 20.0;
const SCROLL_ZOOM_SPEED: f32 = 0.5;

// ── System: orbit input ───────────────────────────────────────────────────────

/// Updates [`TpsCameraOrbit`] from right-mouse-drag and scroll-wheel.
/// Must run **before** [`third_person_movement_system`].
pub fn tps_orbit_input_system(world: &mut World) {
    // Snapshot: mouse delta, scroll, right-mouse state.
    let (mouse_dx, mouse_dy, scroll_y, rmb_held) = {
        let Some(input) = world.resource::<forge_input::InputState>() else {
            return;
        };
        let (dx, dy) = input.mouse_delta();
        let (_, sy) = input.scroll_delta();
        let rmb = input.mouse_pressed(forge_input::MouseButton::Right);
        (dx as f32, dy as f32, sy as f32, rmb)
    };

    // Read per-entity orbit sensitivity (use first TPS controller found).
    let sensitivity: f32 = {
        let mut q = QueryState::<&ThirdPersonController>::new(world);
        let mut s = 0.005_f32;
        q.for_each(world, |ctrl| s = ctrl.orbit_sensitivity);
        s
    };

    // Update orbit resource.
    if let Some(orbit) = world.resource_mut::<TpsCameraOrbit>() {
        if rmb_held {
            orbit.yaw += mouse_dx * sensitivity;
            orbit.pitch -= mouse_dy * sensitivity;
            orbit.pitch = orbit.pitch.clamp(MIN_PITCH, MAX_PITCH);
        }
    }

    // Zoom: mutate camera_distance on every TPS controller entity.
    if scroll_y.abs() > 0.0 {
        let entities: Vec<forge_ecs::Entity> = {
            let mut q = QueryState::<(forge_ecs::Entity, &ThirdPersonController)>::new(world);
            let mut ids = Vec::new();
            q.for_each(world, |(e, _)| ids.push(e));
            ids
        };
        for e in entities {
            if let Some(ctrl) = world.get_mut::<ThirdPersonController>(e) {
                ctrl.camera_distance =
                    (ctrl.camera_distance - scroll_y * SCROLL_ZOOM_SPEED)
                        .clamp(MIN_DISTANCE, MAX_DISTANCE);
            }
        }
    }
}

// ── System: camera-relative movement ─────────────────────────────────────────

/// Translates TPS input actions into camera-relative horizontal velocity
/// and integrates position directly into `Transform`.
///
/// **Input axes read (bind these in your `InputMap`):**
/// - `tps.move_forward`  / `tps.move_back`   (W / S)
/// - `tps.strafe_right`  / `tps.strafe_left`  (D / A)
/// - `tps.jump` (Space, action)
pub fn third_person_movement_system(world: &mut World) {
    // Snapshot input.
    let (fwd, back, s_right, s_left, jump_just) = {
        let Some(map) = world.resource::<forge_input::InputMap>() else {
            return;
        };
        (
            map.axis_value("tps.move_forward"),
            map.axis_value("tps.move_back"),
            map.axis_value("tps.strafe_right"),
            map.axis_value("tps.strafe_left"),
            map.action_just_pressed("tps.jump"),
        )
    };

    let dt = world
        .resource::<forge_core::Time>()
        .map(|t| t.delta_seconds())
        .unwrap_or(1.0 / 60.0);

    let cam_yaw = world
        .resource::<TpsCameraOrbit>()
        .map(|o| o.yaw)
        .unwrap_or(0.0);

    // Camera-relative world direction (XZ plane).
    let move_x = s_right - s_left;
    let move_z = fwd - back;
    let world_x = move_x * cam_yaw.cos() + move_z * cam_yaw.sin();
    let world_z = move_z * cam_yaw.cos() - move_x * cam_yaw.sin();
    let raw = glam::Vec2::new(world_x, world_z);
    let raw_len = raw.length();
    let world_dir = if raw_len > 1e-4 { raw / raw_len } else { glam::Vec2::ZERO };

    if (fwd + back + s_left + s_right).abs() > 0.01 {
        debug!(fwd, back, s_right, s_left, cam_yaw, "tps movement input");
    }

    // Collect entity IDs.
    let entities: Vec<forge_ecs::Entity> = {
        let mut q = QueryState::<(forge_ecs::Entity, &ThirdPersonController)>::new(world);
        let mut ids = Vec::new();
        q.for_each(world, |(e, _)| ids.push(e));
        ids
    };

    for entity in entities {
        let move_speed = world
            .get::<ThirdPersonController>(entity)
            .map(|c| c.move_speed)
            .unwrap_or(5.0);

        // Horizontal velocity (smoothed).
        if let Some(velocity) = world.get_mut::<Velocity>(entity) {
            let target_x = world_dir.x * move_speed;
            let target_z = world_dir.y * move_speed;
            let blend = (20.0_f32 * dt).min(1.0);
            velocity.linear.x += (target_x - velocity.linear.x) * blend;
            velocity.linear.z += (target_z - velocity.linear.z) * blend;
        }

        // Gravity accumulation.
        if let Some(velocity) = world.get_mut::<Velocity>(entity) {
            if velocity.linear.y > -20.0 {
                velocity.linear.y -= 9.81 * dt;
            }
        }

        // Jump impulse (only when near ground).
        if jump_just {
            let on_ground = world
                .get::<Transform>(entity)
                .map(|t| t.translation.y <= 0.05)
                .unwrap_or(false);
            if on_ground {
                if let Some(velocity) = world.get_mut::<Velocity>(entity) {
                    velocity.linear.y = 6.0;
                }
            }
        }

        // Integrate position.
        let vel = world
            .get::<Velocity>(entity)
            .map(|v| v.linear)
            .unwrap_or_default();

        if let Some(transform) = world.get_mut::<Transform>(entity) {
            transform.translation += vel * dt;
            // Simple ground clamp (y >= 0).
            if transform.translation.y < 0.0 {
                transform.translation.y = 0.0;
            }
        }

        // Cancel downward velocity when grounded.
        let on_ground = world
            .get::<Transform>(entity)
            .map(|t| t.translation.y <= 0.0)
            .unwrap_or(false);
        if on_ground {
            if let Some(velocity) = world.get_mut::<Velocity>(entity) {
                if velocity.linear.y < 0.0 {
                    velocity.linear.y = 0.0;
                }
            }
        }

        // Face movement direction (character rotation — yaw only).
        if world_dir.length() > 0.1 {
            // atan2(x, z) gives the yaw angle toward the motion direction.
            let facing_yaw = world_dir.x.atan2(world_dir.y);
            if let Some(ctrl) = world.get_mut::<ThirdPersonController>(entity) {
                ctrl.target_yaw = facing_yaw;
                let diff = angle_diff(ctrl.target_yaw, ctrl.current_yaw);
                ctrl.current_yaw += diff * (10.0 * dt).min(1.0);
            }
            let yaw = world
                .get::<ThirdPersonController>(entity)
                .map(|c| c.current_yaw)
                .unwrap_or(0.0);
            if let Some(transform) = world.get_mut::<Transform>(entity) {
                transform.rotation = glam::Quat::from_rotation_y(yaw);
            }
        }
    }
}

// ── Helper ────────────────────────────────────────────────────────────────────

/// Shortest signed angle from `from` to `to` (radians, in [−π, +π]).
fn angle_diff(to: f32, from: f32) -> f32 {
    let mut d = to - from;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

// ── Unit tests ────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Pure math helper: compute camera-relative direction.
    fn cam_rel_dir(move_x: f32, move_z: f32, cam_yaw: f32) -> glam::Vec2 {
        let world_x = move_x * cam_yaw.cos() + move_z * cam_yaw.sin();
        let world_z = move_z * cam_yaw.cos() - move_x * cam_yaw.sin();
        let raw = glam::Vec2::new(world_x, world_z);
        let len = raw.length();
        if len > 1e-4 { raw / len } else { glam::Vec2::ZERO }
    }

    /// W key (move_z = +1) at yaw = 0 → world direction = +Z (0, +1 in XZ vec2).
    #[test]
    fn camera_yaw_zero_w_pressed_moves_world_z() {
        let dir = cam_rel_dir(0.0, 1.0, 0.0);
        assert!(
            dir.x.abs() < 1e-5,
            "no X component at yaw=0, got {}",
            dir.x
        );
        assert!(
            (dir.y - 1.0).abs() < 1e-5,
            "+Z direction expected, got {:?}",
            dir
        );
    }

    /// W key at yaw = π/2 (camera facing world +X) → direction = +X (1, 0).
    #[test]
    fn camera_yaw_pi_half_w_pressed_moves_world_x() {
        let yaw = std::f32::consts::FRAC_PI_2;
        let dir = cam_rel_dir(0.0, 1.0, yaw);
        assert!(
            (dir.x - 1.0).abs() < 1e-5,
            "+X direction expected at yaw=π/2, got {:?}",
            dir
        );
        assert!(dir.y.abs() < 1e-5, "no Z component, got {}", dir.y);
    }

    /// `ThirdPersonController` serializes and deserializes without data loss.
    #[test]
    fn third_person_controller_serde_roundtrip() {
        let ctrl = ThirdPersonController {
            move_speed: 7.5,
            camera_distance: 8.0,
            camera_height: 2.0,
            orbit_sensitivity: 0.003,
            target_yaw: 0.5,
            current_yaw: 0.3,
        };
        let s = ron::to_string(&ctrl).expect("serialize");
        let back: ThirdPersonController = ron::from_str(&s).expect("deserialize");
        assert_eq!(ctrl, back);
    }

    /// `angle_diff` always returns a value in (−π, +π].
    #[test]
    fn angle_diff_returns_short_path() {
        use std::f32::consts::PI;
        let d = angle_diff(0.1, 6.2); // ~0.1 − 6.2 + 2π ≈ 0.18
        assert!(d.abs() < PI, "should take short path, got {}", d);
        assert!(
            angle_diff(PI, -PI).abs() < 1e-4
                || angle_diff(PI, -PI).abs() - 2.0 * PI < 1e-4,
            "opposite angles"
        );
    }
}
