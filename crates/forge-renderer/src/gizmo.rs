//! Transform gizmo system — translate, rotate, and scale handles for the editor.
//!
//! Renders colored axis handles (red=X, green=Y, blue=Z) and provides
//! hit testing and drag computation for interactive manipulation.

use crate::editor_camera::Ray;
use crate::picking::RAY_EPSILON;
use forge_math::Transform;
use glam::Vec3;

/// Which transform operation the gizmo performs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GizmoMode {
    Translate,
    Rotate,
    Scale,
}

/// Which axis is being manipulated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GizmoAxis {
    X,
    Y,
    Z,
}

impl GizmoAxis {
    /// Unit direction vector for this axis.
    pub fn direction(self) -> Vec3 {
        match self {
            GizmoAxis::X => Vec3::X,
            GizmoAxis::Y => Vec3::Y,
            GizmoAxis::Z => Vec3::Z,
        }
    }

    /// Color for this axis handle.
    pub fn color(self) -> [f32; 4] {
        match self {
            GizmoAxis::X => [0.9, 0.2, 0.2, 1.0],
            GizmoAxis::Y => [0.2, 0.9, 0.2, 1.0],
            GizmoAxis::Z => [0.2, 0.2, 0.9, 1.0],
        }
    }

    /// Highlighted color when this axis is active.
    pub fn highlight_color(self) -> [f32; 4] {
        [1.0, 1.0, 0.0, 1.0]
    }
}

const ALL_AXES: [GizmoAxis; 3] = [GizmoAxis::X, GizmoAxis::Y, GizmoAxis::Z];

/// Return a vector perpendicular to `dir` that avoids degeneracy.
/// Picks X or Y as the seed axis depending on whether `dir` is close to Y.
fn perpendicular_to(dir: Vec3) -> Vec3 {
    let seed = if dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
    dir.cross(seed).normalize()
}

/// A colored line segment for gizmo rendering.
#[derive(Debug, Clone, Copy)]
pub struct GizmoLine {
    pub start: Vec3,
    pub end: Vec3,
    pub color: [f32; 4],
}

/// Persistent gizmo interaction state.
pub struct GizmoState {
    pub mode: GizmoMode,
    pub active_axis: Option<GizmoAxis>,
    pub is_dragging: bool,
    /// The point on the axis where the drag started.
    drag_start: Vec3,
}

impl GizmoState {
    pub fn new() -> Self {
        Self {
            mode: GizmoMode::Translate,
            active_axis: None,
            is_dragging: false,
            drag_start: Vec3::ZERO,
        }
    }

    /// Generate line geometry for the gizmo at the given transform.
    /// `scale_factor` should be `camera_distance * 0.15` for constant screen size.
    pub fn generate_lines(&self, transform: &Transform, scale_factor: f32) -> Vec<GizmoLine> {
        let origin = transform.translation;
        match self.mode {
            GizmoMode::Translate => self.generate_translate_lines(origin, scale_factor),
            GizmoMode::Rotate => self.generate_rotate_lines(origin, scale_factor),
            GizmoMode::Scale => self.generate_scale_lines(origin, scale_factor),
        }
    }

    fn axis_color(&self, axis: GizmoAxis) -> [f32; 4] {
        if self.active_axis == Some(axis) {
            axis.highlight_color()
        } else {
            axis.color()
        }
    }

    /// Push a shaft line (origin to tip) for each axis, returning the per-axis
    /// (direction, color, tip) data for callers to append endpoint decorations.
    fn push_axis_shafts(
        &self,
        lines: &mut Vec<GizmoLine>,
        origin: Vec3,
        s: f32,
    ) -> [(Vec3, [f32; 4], Vec3); 3] {
        let mut axis_data = [(Vec3::ZERO, [0.0f32; 4], Vec3::ZERO); 3];
        for (i, axis) in ALL_AXES.iter().enumerate() {
            let dir = axis.direction();
            let color = self.axis_color(*axis);
            let tip = origin + dir * s;
            lines.push(GizmoLine {
                start: origin,
                end: tip,
                color,
            });
            axis_data[i] = (dir, color, tip);
        }
        axis_data
    }

    fn generate_translate_lines(&self, origin: Vec3, s: f32) -> Vec<GizmoLine> {
        let mut lines = Vec::with_capacity(9);
        let axis_data = self.push_axis_shafts(&mut lines, origin, s);

        for (dir, color, tip) in &axis_data {
            // Arrowhead (two angled lines)
            let arrow_len = s * 0.15;
            let side = perpendicular_to(*dir) * arrow_len;
            lines.push(GizmoLine {
                start: *tip,
                end: *tip - *dir * arrow_len + side,
                color: *color,
            });
            lines.push(GizmoLine {
                start: *tip,
                end: *tip - *dir * arrow_len - side,
                color: *color,
            });
        }

        lines
    }

    fn generate_rotate_lines(&self, origin: Vec3, s: f32) -> Vec<GizmoLine> {
        let segments = 32;
        let mut lines = Vec::with_capacity(segments * 3);

        for axis in &ALL_AXES {
            let color = self.axis_color(*axis);

            let (u, v) = match axis {
                GizmoAxis::X => (Vec3::Y, Vec3::Z),
                GizmoAxis::Y => (Vec3::Z, Vec3::X),
                GizmoAxis::Z => (Vec3::X, Vec3::Y),
            };

            for i in 0..segments {
                let a0 = std::f32::consts::TAU * (i as f32 / segments as f32);
                let a1 = std::f32::consts::TAU * ((i + 1) as f32 / segments as f32);
                let p0 = origin + (u * a0.cos() + v * a0.sin()) * s;
                let p1 = origin + (u * a1.cos() + v * a1.sin()) * s;
                lines.push(GizmoLine {
                    start: p0,
                    end: p1,
                    color,
                });
            }
        }

        lines
    }

    fn generate_scale_lines(&self, origin: Vec3, s: f32) -> Vec<GizmoLine> {
        let mut lines = Vec::with_capacity(9);
        let axis_data = self.push_axis_shafts(&mut lines, origin, s);

        for (dir, color, tip) in &axis_data {
            // Cube endpoint: small cross at tip
            let cube_size = s * 0.08;
            let perp1 = perpendicular_to(*dir);
            let perp2 = dir.cross(perp1).normalize();
            lines.push(GizmoLine {
                start: *tip - perp1 * cube_size,
                end: *tip + perp1 * cube_size,
                color: *color,
            });
            lines.push(GizmoLine {
                start: *tip - perp2 * cube_size,
                end: *tip + perp2 * cube_size,
                color: *color,
            });
        }

        lines
    }

    /// Test if a ray hits a gizmo axis handle. Returns which axis is hit.
    /// `scale_factor` should be `camera_distance * 0.15` for consistent sizing.
    pub fn hit_test(
        &self,
        ray: &Ray,
        transform: &Transform,
        scale_factor: f32,
    ) -> Option<GizmoAxis> {
        let origin = transform.translation;
        let threshold = scale_factor * 0.1;
        let mut best_axis: Option<GizmoAxis> = None;
        let mut best_dist = f32::MAX;

        match self.mode {
            GizmoMode::Translate | GizmoMode::Scale => {
                for axis in &ALL_AXES {
                    let dir = axis.direction();
                    let seg_start = origin;
                    let seg_end = origin + dir * scale_factor;
                    let dist = ray_segment_distance(ray, seg_start, seg_end);
                    if dist < threshold && dist < best_dist {
                        best_dist = dist;
                        best_axis = Some(*axis);
                    }
                }
            }
            GizmoMode::Rotate => {
                for axis in &ALL_AXES {
                    let normal = axis.direction();
                    let denom = ray.direction.dot(normal);
                    if denom.abs() < 1e-6 {
                        continue;
                    }
                    let t = (origin - ray.origin).dot(normal) / denom;
                    if t < 0.0 {
                        continue;
                    }
                    let hit = ray.point_at(t);
                    let ring_dist = ((hit - origin).length() - scale_factor).abs();
                    if ring_dist < threshold && ring_dist < best_dist {
                        best_dist = ring_dist;
                        best_axis = Some(*axis);
                    }
                }
            }
        }

        best_axis
    }

    /// Begin a drag operation on the given axis.
    pub fn begin_drag(&mut self, axis: GizmoAxis, ray: &Ray, transform: &Transform) {
        self.active_axis = Some(axis);
        self.is_dragging = true;
        self.drag_start = closest_point_on_axis(ray, transform.translation, axis.direction());
    }

    /// Compute translation delta from a drag on an axis.
    /// Projects the ray onto the active axis line and returns the displacement vector.
    pub fn compute_drag_delta(&self, axis: GizmoAxis, ray: &Ray, transform: &Transform) -> Vec3 {
        let axis_dir = axis.direction();
        let current = closest_point_on_axis(ray, transform.translation, axis_dir);
        let delta = current - self.drag_start;
        axis_dir * delta.dot(axis_dir)
    }

    /// End the drag operation.
    pub fn end_drag(&mut self) {
        self.is_dragging = false;
        self.active_axis = None;
    }
}

/// Compute the closest distance between a ray and a line segment.
fn ray_segment_distance(ray: &Ray, seg_start: Vec3, seg_end: Vec3) -> f32 {
    let seg_dir = seg_end - seg_start;
    let seg_len = seg_dir.length();
    if seg_len < RAY_EPSILON {
        return (seg_start - ray.origin).cross(ray.direction).length();
    }
    let seg_unit = seg_dir / seg_len;

    let w0 = ray.origin - seg_start;
    let a = ray.direction.dot(ray.direction);
    let b = ray.direction.dot(seg_unit);
    let c = seg_unit.dot(seg_unit);
    let d = ray.direction.dot(w0);
    let e = seg_unit.dot(w0);

    let denom = a * c - b * b;
    if denom.abs() < RAY_EPSILON {
        return w0.cross(ray.direction).length() / ray.direction.length();
    }

    let t_ray = (b * e - c * d) / denom;
    let t_seg = (a * e - b * d) / denom;

    let t_seg = t_seg.clamp(0.0, seg_len);
    let t_ray = t_ray.max(0.0);

    let closest_ray = ray.origin + ray.direction * t_ray;
    let closest_seg = seg_start + seg_unit * t_seg;

    (closest_ray - closest_seg).length()
}

/// Find the closest point on an infinite axis line to a ray.
fn closest_point_on_axis(ray: &Ray, axis_origin: Vec3, axis_dir: Vec3) -> Vec3 {
    let w0 = ray.origin - axis_origin;
    let a = ray.direction.dot(ray.direction);
    let b = ray.direction.dot(axis_dir);
    let c = axis_dir.dot(axis_dir);
    let d = ray.direction.dot(w0);
    let e = axis_dir.dot(w0);

    let denom = a * c - b * b;
    if denom.abs() < RAY_EPSILON {
        return axis_origin;
    }

    let t_axis = (a * e - b * d) / denom;
    axis_origin + axis_dir * t_axis
}
