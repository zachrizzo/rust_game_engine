//! Editor camera with UE5-style fly/orbit/pan controls for the scene viewport.

use glam::{Mat4, Vec3, Vec4};
use std::collections::HashSet;

use crate::camera::{DEFAULT_FAR_PLANE, DEFAULT_NEAR_PLANE};

/// Small offset from exactly +-90 degrees to prevent gimbal lock in pitch clamping.
const PITCH_CLAMP_EPSILON: f32 = 0.01;
/// Scroll-zoom speed relative to the base camera speed.
const ZOOM_SPEED_FACTOR: f32 = 0.1;
/// Pan speed relative to the base camera speed.
const PAN_SPEED_FACTOR: f32 = 0.01;
/// Minimum orbit/zoom distance to prevent the camera from clipping through the focus.
const MIN_ORBIT_DISTANCE: f32 = 0.5;

/// A ray in 3D space.
#[derive(Debug, Clone, Copy)]
pub struct Ray {
    pub origin: Vec3,
    pub direction: Vec3,
}

impl Ray {
    pub fn point_at(&self, t: f32) -> Vec3 {
        self.origin + self.direction * t
    }
}

/// Mouse button constants.
const LMB: u8 = 0;
const RMB: u8 = 1;
const MMB: u8 = 2;

/// Editor camera with UE5-style controls:
/// - RMB + WASD: fly mode
/// - Alt + LMB: orbit around focus
/// - MMB drag: pan
/// - Scroll: zoom
/// - F: focus on selection
pub struct EditorCamera {
    pub position: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub focus: Vec3,
    pub distance: f32,
    pub fov: f32,
    pub near: f32,
    pub far: f32,
    pub speed: f32,
    pub sensitivity: f32,
}

impl Default for EditorCamera {
    fn default() -> Self {
        Self {
            position: Vec3::new(0.0, 5.0, 10.0),
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch: -0.3,
            focus: Vec3::ZERO,
            distance: 10.0,
            fov: std::f32::consts::FRAC_PI_4,
            near: DEFAULT_NEAR_PLANE,
            far: DEFAULT_FAR_PLANE,
            speed: 10.0,
            sensitivity: 0.005,
        }
    }
}

impl EditorCamera {
    pub fn view_matrix(&self) -> Mat4 {
        Mat4::look_at_rh(self.position, self.focus, Vec3::Y)
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        Mat4::perspective_rh(self.fov, aspect, self.near, self.far)
    }

    /// Returns the forward direction vector from yaw/pitch.
    fn forward(&self) -> Vec3 {
        crate::camera::forward_from_yaw_pitch(self.yaw, self.pitch)
    }

    /// Returns the right vector (perpendicular to forward and world up).
    fn right(&self) -> Vec3 {
        self.forward().cross(Vec3::Y).normalize()
    }

    /// Returns the camera's local up vector.
    fn up(&self) -> Vec3 {
        self.right().cross(self.forward()).normalize()
    }

    /// Apply mouse rotation delta to yaw/pitch with clamped pitch.
    fn apply_mouse_rotation(&mut self, mouse_delta: (f32, f32)) {
        self.yaw += mouse_delta.0 * self.sensitivity;
        self.pitch -= mouse_delta.1 * self.sensitivity;
        self.pitch = self.pitch.clamp(
            -std::f32::consts::FRAC_PI_2 + PITCH_CLAMP_EPSILON,
            std::f32::consts::FRAC_PI_2 - PITCH_CLAMP_EPSILON,
        );
    }

    /// Recompute position from focus + yaw/pitch/distance (orbit mode).
    fn recompute_position_from_focus(&mut self) {
        let back = -self.forward();
        self.position = self.focus + back * self.distance;
    }

    /// Update the camera based on input. Returns true if the camera changed.
    ///
    /// - RMB + WASD: fly mode (translate position + focus)
    /// - Alt + LMB: orbit around focus point
    /// - MMB drag: pan (translate on camera-local XY plane)
    /// - Scroll: zoom (move along forward axis)
    pub fn update(
        &mut self,
        dt: f32,
        keys_pressed: &HashSet<&str>,
        mouse_delta: (f32, f32),
        mouse_buttons: &HashSet<u8>,
        scroll: f32,
        viewport_hovered: bool,
    ) -> bool {
        if !viewport_hovered {
            return false;
        }

        let mut changed = false;
        let rmb_held = mouse_buttons.contains(&RMB);
        let lmb_held = mouse_buttons.contains(&LMB);
        let mmb_held = mouse_buttons.contains(&MMB);
        let alt_held = keys_pressed.contains("Alt");

        // Alt + LMB: orbit around focus
        if alt_held && lmb_held && (mouse_delta.0 != 0.0 || mouse_delta.1 != 0.0) {
            self.apply_mouse_rotation(mouse_delta);
            self.recompute_position_from_focus();
            changed = true;
        }
        // RMB + WASD: fly mode
        else if rmb_held {
            // Rotate based on mouse delta
            if mouse_delta.0 != 0.0 || mouse_delta.1 != 0.0 {
                self.apply_mouse_rotation(mouse_delta);
                changed = true;
            }

            let forward = self.forward();
            let right = forward.cross(Vec3::Y).normalize();
            let move_speed = self.speed * dt;

            let mut movement = Vec3::ZERO;
            if keys_pressed.contains("W") {
                movement += forward;
            }
            if keys_pressed.contains("S") {
                movement -= forward;
            }
            if keys_pressed.contains("A") {
                movement -= right;
            }
            if keys_pressed.contains("D") {
                movement += right;
            }

            if movement != Vec3::ZERO {
                let delta = movement.normalize() * move_speed;
                self.position += delta;
                self.focus += delta;
                changed = true;
            }

            if changed {
                self.focus = self.position + self.forward() * self.distance;
            }
        }
        // MMB drag: pan on camera-local XY plane
        else if mmb_held && (mouse_delta.0 != 0.0 || mouse_delta.1 != 0.0) {
            let right = self.right();
            let up = self.up();
            let pan_speed = self.speed * PAN_SPEED_FACTOR;
            let delta = -right * mouse_delta.0 * pan_speed + up * mouse_delta.1 * pan_speed;
            self.position += delta;
            self.focus += delta;
            changed = true;
        }

        // Scroll: zoom along forward axis
        if scroll != 0.0 {
            let forward = self.forward();
            let zoom_delta = forward * scroll * self.speed * ZOOM_SPEED_FACTOR;
            self.position += zoom_delta;
            self.distance =
                (self.distance - scroll * self.speed * ZOOM_SPEED_FACTOR).max(MIN_ORBIT_DISTANCE);
            self.focus = self.position + forward * self.distance;
            changed = true;
        }

        changed
    }

    /// Focus the camera on a specific world point.
    pub fn focus_on(&mut self, point: Vec3) {
        self.focus = point;
        let dir = point - self.position;
        self.distance = dir.length().max(MIN_ORBIT_DISTANCE);
        if self.distance > 0.01 {
            let dir_n = dir.normalize();
            self.yaw = dir_n.z.atan2(dir_n.x);
            self.pitch = dir_n.y.asin();
        }
    }

    /// Convert screen coordinates to a world-space ray.
    pub fn screen_to_ray(
        &self,
        screen_x: f32,
        screen_y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> Ray {
        let ndc_x = (2.0 * screen_x / viewport_w) - 1.0;
        let ndc_y = 1.0 - (2.0 * screen_y / viewport_h);

        let aspect = viewport_w / viewport_h;
        let proj = self.projection_matrix(aspect);
        let view = self.view_matrix();
        let inv_vp = (proj * view).inverse();

        let near_point = inv_vp * Vec4::new(ndc_x, ndc_y, -1.0, 1.0);
        let far_point = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);

        let near_point = near_point.truncate() / near_point.w;
        let far_point = far_point.truncate() / far_point.w;

        let direction = (far_point - near_point).normalize();

        Ray {
            origin: near_point,
            direction,
        }
    }
}
