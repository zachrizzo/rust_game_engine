//! Camera component — perspective and orthographic projection.

use forge_ecs::Component;
use forge_math::Transform;
use glam::{Mat3, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};

/// Default near clipping plane distance for perspective cameras.
pub const DEFAULT_NEAR_PLANE: f32 = 0.1;
/// Default far clipping plane distance for perspective cameras.
pub const DEFAULT_FAR_PLANE: f32 = 1000.0;
/// Default camera clear color (dark gray, fully opaque).
pub const DEFAULT_CLEAR_COLOR: [f32; 4] = [0.1, 0.1, 0.1, 1.0];

/// Projection mode for a camera.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Projection {
    Perspective {
        /// Vertical field of view in radians.
        fov: f32,
        /// Near clipping plane distance.
        near: f32,
        /// Far clipping plane distance.
        far: f32,
    },
    Orthographic {
        left: f32,
        right: f32,
        bottom: f32,
        top: f32,
        near: f32,
        far: f32,
    },
}

impl Default for Projection {
    fn default() -> Self {
        Self::Perspective {
            fov: std::f32::consts::FRAC_PI_4, // 45 degrees
            near: DEFAULT_NEAR_PLANE,
            far: DEFAULT_FAR_PLANE,
        }
    }
}

/// Camera component attached to an entity with a Transform.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Camera {
    pub projection: Projection,
    pub is_active: bool,
    pub clear_color: [f32; 4],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            projection: Projection::default(),
            is_active: true,
            clear_color: DEFAULT_CLEAR_COLOR,
        }
    }
}

impl Component for Camera {}

/// Build the view matrix from the camera entity's transform.
pub fn view_matrix(transform: &Transform) -> Mat4 {
    let forward = transform.forward();
    let up = transform.up();
    Mat4::look_to_rh(transform.translation, forward, up)
}

/// Build the projection matrix from a projection mode and viewport aspect ratio.
pub fn projection_matrix(projection: &Projection, aspect: f32) -> Mat4 {
    match *projection {
        Projection::Perspective { fov, near, far } => Mat4::perspective_rh(fov, aspect, near, far),
        Projection::Orthographic {
            left,
            right,
            bottom,
            top,
            near,
            far,
        } => Mat4::orthographic_rh(left, right, bottom, top, near, far),
    }
}

/// Compute a normalized forward direction vector from yaw (horizontal) and
/// pitch (vertical) angles, using Y-up convention.
pub fn forward_from_yaw_pitch(yaw: f32, pitch: f32) -> glam::Vec3 {
    Vec3::new(
        yaw.cos() * pitch.cos(),
        pitch.sin(),
        yaw.sin() * pitch.cos(),
    )
    .normalize()
}

/// Build a stable camera rotation from yaw/pitch.
///
/// Forge gameplay uses `+X` as yaw-zero forward, while camera-local forward is
/// `-Z`. This rotation maps local `-Z` to [`forward_from_yaw_pitch`] and keeps
/// a deterministic up/right basis derived from yaw, avoiding the roll flips that
/// occur when using `Quat::from_rotation_arc` with only a forward vector.
pub fn rotation_from_yaw_pitch(yaw: f32, pitch: f32) -> Quat {
    let forward = forward_from_yaw_pitch(yaw, pitch);
    let horizontal_forward = Vec3::new(yaw.cos(), 0.0, yaw.sin()).normalize_or_zero();
    let right = horizontal_forward.cross(Vec3::Y).normalize_or_zero();
    let right = if right.length_squared() > 0.0 {
        right
    } else {
        Vec3::X
    };
    let up = right.cross(forward).normalize_or_zero();
    let up = if up.length_squared() > 0.0 {
        up
    } else {
        Vec3::Y
    };
    Quat::from_mat3(&Mat3::from_cols(right, up, -forward)).normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn default_camera_is_perspective() {
        let cam = Camera::default();
        assert!(matches!(cam.projection, Projection::Perspective { .. }));
        assert!(cam.is_active);
    }

    #[test]
    fn perspective_projection_matrix_not_identity() {
        let proj = Projection::Perspective {
            fov: std::f32::consts::FRAC_PI_4,
            near: DEFAULT_NEAR_PLANE,
            far: DEFAULT_FAR_PLANE,
        };
        let mat = projection_matrix(&proj, 16.0 / 9.0);
        assert_ne!(mat, Mat4::IDENTITY);
    }

    #[test]
    fn orthographic_projection_matrix_not_identity() {
        let proj = Projection::Orthographic {
            left: -10.0,
            right: 10.0,
            bottom: -10.0,
            top: 10.0,
            near: 0.1,
            far: 100.0,
        };
        let mat = projection_matrix(&proj, 1.0);
        assert_ne!(mat, Mat4::IDENTITY);
    }

    #[test]
    fn view_matrix_translates_eye_to_origin() {
        use crate::test_utils::assert_f32_near;
        let transform = Transform::from_translation(Vec3::new(0.0, 0.0, 5.0));
        let view = view_matrix(&transform);
        let transformed = view * glam::Vec4::new(0.0, 0.0, 5.0, 1.0);
        assert_f32_near!(transformed.x, 0.0);
        assert_f32_near!(transformed.y, 0.0);
        assert_f32_near!(transformed.z, 0.0);
    }

    #[test]
    fn perspective_fov_affects_matrix() {
        let narrow = projection_matrix(
            &Projection::Perspective {
                fov: 0.5,
                near: 0.1,
                far: 100.0,
            },
            1.0,
        );
        let wide = projection_matrix(
            &Projection::Perspective {
                fov: 1.5,
                near: 0.1,
                far: 100.0,
            },
            1.0,
        );
        assert_ne!(narrow, wide);
    }

    #[test]
    fn camera_serde_roundtrip() {
        use crate::test_utils::assert_json_roundtrip;
        assert_json_roundtrip!(
            Camera {
                projection: Projection::Perspective {
                    fov: 1.0,
                    near: 0.5,
                    far: 500.0,
                },
                is_active: true,
                clear_color: [0.2, 0.3, 0.4, 1.0],
            },
            Camera
        );
    }

    #[test]
    fn yaw_pitch_rotation_preserves_forward() {
        for (yaw, pitch) in [
            (0.0, 0.0),
            (std::f32::consts::FRAC_PI_2, 0.0),
            (std::f32::consts::PI, 0.0),
            (0.7, -0.4),
        ] {
            let rotation = rotation_from_yaw_pitch(yaw, pitch);
            let actual = rotation * Vec3::NEG_Z;
            let expected = forward_from_yaw_pitch(yaw, pitch);
            assert!(
                actual.distance(expected) < 1e-5,
                "yaw={yaw} pitch={pitch}: actual={actual:?} expected={expected:?}"
            );
        }
    }

    #[test]
    fn yaw_pitch_rotation_keeps_horizon_upright() {
        for yaw in [
            0.0,
            std::f32::consts::FRAC_PI_2,
            std::f32::consts::PI,
            -std::f32::consts::FRAC_PI_2,
        ] {
            let rotation = rotation_from_yaw_pitch(yaw, 0.0);
            let up = rotation * Vec3::Y;
            assert!(
                up.dot(Vec3::Y) > 0.999,
                "camera rolled at yaw={yaw}: up={up:?}"
            );
        }
    }

    #[test]
    fn yaw_pitch_rotation_handles_straight_down_topdown() {
        let rotation = rotation_from_yaw_pitch(0.0, -std::f32::consts::FRAC_PI_2);
        let forward = rotation * Vec3::NEG_Z;
        assert!(forward.distance(Vec3::NEG_Y) < 1e-5);
        let right = rotation * Vec3::X;
        let up = rotation * Vec3::Y;
        assert!(right.is_finite());
        assert!(up.is_finite());
        assert!((right.length() - 1.0).abs() < 1e-5);
        assert!((up.length() - 1.0).abs() < 1e-5);
    }
}
