//! Camera component — perspective and orthographic projection.

use forge_ecs::Component;
use glam::{Mat4, Vec3};
use serde::{Deserialize, Serialize};

/// Projection mode for a camera.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Projection {
    Perspective {
        /// Vertical field of view in radians.
        fov_y: f32,
        /// Aspect ratio (width / height).
        aspect_ratio: f32,
        /// Near clipping plane distance.
        near: f32,
        /// Far clipping plane distance.
        far: f32,
    },
    Orthographic {
        /// Half-width of the orthographic view.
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
            fov_y: std::f32::consts::FRAC_PI_4, // 45 degrees
            aspect_ratio: 16.0 / 9.0,
            near: 0.1,
            far: 1000.0,
        }
    }
}

impl Projection {
    /// Build the projection matrix.
    pub fn matrix(&self) -> Mat4 {
        match *self {
            Self::Perspective {
                fov_y,
                aspect_ratio,
                near,
                far,
            } => Mat4::perspective_rh(fov_y, aspect_ratio, near, far),
            Self::Orthographic {
                left,
                right,
                bottom,
                top,
                near,
                far,
            } => Mat4::orthographic_rh(left, right, bottom, top, near, far),
        }
    }

    /// Returns the near clipping plane distance.
    pub fn near(&self) -> f32 {
        match *self {
            Self::Perspective { near, .. } | Self::Orthographic { near, .. } => near,
        }
    }

    /// Returns the far clipping plane distance.
    pub fn far(&self) -> f32 {
        match *self {
            Self::Perspective { far, .. } | Self::Orthographic { far, .. } => far,
        }
    }
}

/// Camera component attached to an entity with a Transform.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Camera {
    /// The projection mode.
    pub projection: Projection,
    /// Render priority — cameras with lower priority render first.
    pub priority: i32,
    /// Whether this camera is active.
    pub active: bool,
    /// Clear color for this camera's render target.
    pub clear_color: [f32; 4],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            projection: Projection::default(),
            priority: 0,
            active: true,
            clear_color: [0.1, 0.1, 0.1, 1.0],
        }
    }
}

impl Component for Camera {}

impl Camera {
    /// Create a perspective camera with the given FOV (in radians) and aspect ratio.
    pub fn perspective(fov_y: f32, aspect_ratio: f32, near: f32, far: f32) -> Self {
        Self {
            projection: Projection::Perspective {
                fov_y,
                aspect_ratio,
                near,
                far,
            },
            ..Default::default()
        }
    }

    /// Create an orthographic camera.
    pub fn orthographic(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Self {
        Self {
            projection: Projection::Orthographic {
                left,
                right,
                bottom,
                top,
                near,
                far,
            },
            ..Default::default()
        }
    }

    /// Build the projection matrix.
    pub fn projection_matrix(&self) -> Mat4 {
        self.projection.matrix()
    }

    /// Build the view matrix from a camera's world-space position, forward, and up vectors.
    pub fn view_matrix(eye: Vec3, forward: Vec3, up: Vec3) -> Mat4 {
        Mat4::look_to_rh(eye, forward, up)
    }

    /// Build the combined view-projection matrix.
    pub fn view_projection_matrix(eye: Vec3, forward: Vec3, up: Vec3, projection: &Projection) -> Mat4 {
        projection.matrix() * Self::view_matrix(eye, forward, up)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_camera_is_perspective() {
        let cam = Camera::default();
        assert!(matches!(cam.projection, Projection::Perspective { .. }));
        assert!(cam.active);
        assert_eq!(cam.priority, 0);
    }

    #[test]
    fn perspective_projection_matrix() {
        let proj = Projection::Perspective {
            fov_y: std::f32::consts::FRAC_PI_4,
            aspect_ratio: 16.0 / 9.0,
            near: 0.1,
            far: 1000.0,
        };
        let mat = proj.matrix();
        // Projection matrix should not be identity
        assert_ne!(mat, Mat4::IDENTITY);
        // Near/far accessors
        assert!((proj.near() - 0.1).abs() < 1e-6);
        assert!((proj.far() - 1000.0).abs() < 1e-6);
    }

    #[test]
    fn orthographic_projection_matrix() {
        let cam = Camera::orthographic(-10.0, 10.0, -10.0, 10.0, 0.1, 100.0);
        assert!(matches!(cam.projection, Projection::Orthographic { .. }));
        let mat = cam.projection_matrix();
        assert_ne!(mat, Mat4::IDENTITY);
    }

    #[test]
    fn view_matrix_look_forward() {
        let eye = Vec3::new(0.0, 0.0, 5.0);
        let forward = Vec3::NEG_Z;
        let up = Vec3::Y;
        let view = Camera::view_matrix(eye, forward, up);
        // The view matrix should translate the eye to the origin
        let transformed = view * glam::Vec4::new(0.0, 0.0, 5.0, 1.0);
        assert!((transformed.x).abs() < 1e-5);
        assert!((transformed.y).abs() < 1e-5);
        assert!((transformed.z).abs() < 1e-5);
    }

    #[test]
    fn camera_serialization_roundtrip() {
        let cam = Camera::perspective(1.0, 1.5, 0.5, 500.0);
        let json = serde_json::to_string(&cam).unwrap();
        let deserialized: Camera = serde_json::from_str(&json).unwrap();
        assert_eq!(cam, deserialized);
    }
}
