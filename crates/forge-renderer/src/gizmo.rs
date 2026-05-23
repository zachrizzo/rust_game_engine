//! Transform gizmo system — translate, rotate, and scale handles for the editor.
//!
//! Renders colored axis handles (red=X, green=Y, blue=Z) and provides
//! hit testing and drag computation for interactive manipulation.

use crate::editor_camera::Ray;
use crate::picking::RAY_EPSILON;
use forge_math::Transform;
use glam::{Quat, Vec3};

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
    /// The point on the active axis where the drag started.
    drag_start: Vec3,
    /// Basis applied to axis directions during the active drag. `Quat::IDENTITY`
    /// = world-aligned axes; the entity's rotation = local-aligned axes.
    /// Recorded at `begin_drag` so the same basis is used through to `end_drag`
    /// even if the entity rotates mid-drag (which would otherwise reverse the
    /// effective drag direction).
    drag_basis: Quat,
    /// Translation snap step applied during a translate drag, in world units.
    /// `0.0` (the default) means no snapping. Snap is applied along the axis
    /// to the drag delta, not the entity position, so a translate from a
    /// non-aligned starting point still produces aligned increments.
    drag_snap_step: f32,
}

impl GizmoState {
    pub fn new() -> Self {
        Self {
            mode: GizmoMode::Translate,
            active_axis: None,
            is_dragging: false,
            drag_start: Vec3::ZERO,
            drag_basis: Quat::IDENTITY,
            drag_snap_step: 0.0,
        }
    }

    /// World-space direction of `axis`, optionally rotated by `basis` (e.g. the
    /// selected entity's rotation for local-space gizmo).
    pub fn axis_world_direction(axis: GizmoAxis, basis: Quat) -> Vec3 {
        (basis * axis.direction()).normalize_or_zero()
    }

    /// Generate line geometry for the gizmo at the given transform.
    ///
    /// `scale_factor` should be `camera_distance * 0.15` so handles stay a
    /// constant screen size as the camera moves. `basis` rotates the handle
    /// axes (`Quat::IDENTITY` = world-aligned, entity rotation = local-aligned).
    pub fn generate_lines(
        &self,
        transform: &Transform,
        scale_factor: f32,
        basis: Quat,
    ) -> Vec<GizmoLine> {
        let origin = transform.translation;
        match self.mode {
            GizmoMode::Translate => self.generate_translate_lines(origin, scale_factor, basis),
            GizmoMode::Rotate => self.generate_rotate_lines(origin, scale_factor, basis),
            GizmoMode::Scale => self.generate_scale_lines(origin, scale_factor, basis),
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
        basis: Quat,
    ) -> [(Vec3, [f32; 4], Vec3); 3] {
        let mut axis_data = [(Vec3::ZERO, [0.0f32; 4], Vec3::ZERO); 3];
        for (i, axis) in ALL_AXES.iter().enumerate() {
            let dir = Self::axis_world_direction(*axis, basis);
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

    fn generate_translate_lines(&self, origin: Vec3, s: f32, basis: Quat) -> Vec<GizmoLine> {
        let mut lines = Vec::with_capacity(9);
        let axis_data = self.push_axis_shafts(&mut lines, origin, s, basis);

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

    fn generate_rotate_lines(&self, origin: Vec3, s: f32, basis: Quat) -> Vec<GizmoLine> {
        let segments = 32;
        let mut lines = Vec::with_capacity(segments * 3);

        for axis in &ALL_AXES {
            let color = self.axis_color(*axis);

            // Two in-plane vectors perpendicular to the axis. We start from
            // the world-space pair and rotate by `basis` so local-space rings
            // tilt with the entity, matching the local-aligned shaft handles.
            let (u_world, v_world) = match axis {
                GizmoAxis::X => (Vec3::Y, Vec3::Z),
                GizmoAxis::Y => (Vec3::Z, Vec3::X),
                GizmoAxis::Z => (Vec3::X, Vec3::Y),
            };
            let u = (basis * u_world).normalize_or_zero();
            let v = (basis * v_world).normalize_or_zero();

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

    fn generate_scale_lines(&self, origin: Vec3, s: f32, basis: Quat) -> Vec<GizmoLine> {
        let mut lines = Vec::with_capacity(9);
        let axis_data = self.push_axis_shafts(&mut lines, origin, s, basis);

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
    ///
    /// `scale_factor` should be `camera_distance * 0.15` for consistent
    /// screen size. `basis` rotates the axes (`Quat::IDENTITY` = world space).
    pub fn hit_test(
        &self,
        ray: &Ray,
        transform: &Transform,
        scale_factor: f32,
        basis: Quat,
    ) -> Option<GizmoAxis> {
        let origin = transform.translation;
        let threshold = scale_factor * 0.1;
        let mut best_axis: Option<GizmoAxis> = None;
        let mut best_dist = f32::MAX;

        match self.mode {
            GizmoMode::Translate | GizmoMode::Scale => {
                for axis in &ALL_AXES {
                    let dir = Self::axis_world_direction(*axis, basis);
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
                    let normal = Self::axis_world_direction(*axis, basis);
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

    /// Begin a drag on `axis` with handle directions rotated by `basis`. The
    /// basis is captured here and reused by `compute_drag_delta` / `compute_drag_angle` /
    /// `compute_drag_scale` so a mid-drag rotation of the entity won't flip
    /// the effective axis direction.
    pub fn begin_drag(
        &mut self,
        axis: GizmoAxis,
        ray: &Ray,
        transform: &Transform,
        basis: Quat,
        snap_step: f32,
    ) {
        let dir = Self::axis_world_direction(axis, basis);
        self.active_axis = Some(axis);
        self.is_dragging = true;
        self.drag_start = closest_point_on_axis(ray, transform.translation, dir);
        self.drag_basis = basis;
        self.drag_snap_step = snap_step.max(0.0);

        // For rotate, the drag-start is *on the rotation plane*, not on an
        // axis line. Re-derive it as the ray's intersection with the plane
        // through the entity origin with `dir` as normal.
        if self.mode == GizmoMode::Rotate {
            if let Some(p) = ray_plane_hit(ray, transform.translation, dir) {
                self.drag_start = p;
            }
        }
    }

    /// Translation delta along the active axis (returns `Vec3::ZERO` if not
    /// dragging or active mode is not Translate). Snap is applied along the
    /// axis if a non-zero `snap_step` was passed to `begin_drag`.
    pub fn compute_drag_delta(&self, ray: &Ray, transform: &Transform) -> Vec3 {
        if !self.is_dragging || self.mode != GizmoMode::Translate {
            return Vec3::ZERO;
        }
        let Some(axis) = self.active_axis else {
            return Vec3::ZERO;
        };
        let dir = Self::axis_world_direction(axis, self.drag_basis);
        let current = closest_point_on_axis(ray, transform.translation, dir);
        let mut along = (current - self.drag_start).dot(dir);
        if self.drag_snap_step > 0.0 {
            along = (along / self.drag_snap_step).round() * self.drag_snap_step;
        }
        dir * along
    }

    /// Rotation angle (radians) about the active axis since `begin_drag`. Sign
    /// follows the right-hand rule about the basis-rotated axis. Returns 0.0
    /// if not dragging or mode is not Rotate. Snap rounds to the nearest
    /// multiple of `snap_step` radians.
    pub fn compute_drag_angle(&self, ray: &Ray, transform: &Transform) -> f32 {
        if !self.is_dragging || self.mode != GizmoMode::Rotate {
            return 0.0;
        }
        let Some(axis) = self.active_axis else {
            return 0.0;
        };
        let normal = Self::axis_world_direction(axis, self.drag_basis);
        let Some(current) = ray_plane_hit(ray, transform.translation, normal) else {
            return 0.0;
        };
        let v0 = (self.drag_start - transform.translation).normalize_or_zero();
        let v1 = (current - transform.translation).normalize_or_zero();
        if v0 == Vec3::ZERO || v1 == Vec3::ZERO {
            return 0.0;
        }
        // Signed angle around `normal`: atan2(dot(cross, normal), dot).
        let cross = v0.cross(v1);
        let mut angle = cross.dot(normal).atan2(v0.dot(v1));
        if self.drag_snap_step > 0.0 {
            angle = (angle / self.drag_snap_step).round() * self.drag_snap_step;
        }
        angle
    }

    /// Per-axis scale multiplier for the active drag. Returns `Vec3::ONE` when
    /// not dragging or mode is not Scale. The factor for the inactive axes is
    /// always `1.0` (single-axis scale only). Snap rounds to multiples of
    /// `snap_step`.
    pub fn compute_drag_scale(&self, ray: &Ray, transform: &Transform) -> Vec3 {
        if !self.is_dragging || self.mode != GizmoMode::Scale {
            return Vec3::ONE;
        }
        let Some(axis) = self.active_axis else {
            return Vec3::ONE;
        };
        let dir = Self::axis_world_direction(axis, self.drag_basis);
        let start_along = (self.drag_start - transform.translation).dot(dir);
        if start_along.abs() < 1e-4 {
            return Vec3::ONE;
        }
        let current = closest_point_on_axis(ray, transform.translation, dir);
        let now_along = (current - transform.translation).dot(dir);
        let mut factor = now_along / start_along;
        if self.drag_snap_step > 0.0 {
            factor = (factor / self.drag_snap_step).round() * self.drag_snap_step;
        }
        // Map back to per-axis multipliers.
        let mut out = Vec3::ONE;
        match axis {
            GizmoAxis::X => out.x = factor,
            GizmoAxis::Y => out.y = factor,
            GizmoAxis::Z => out.z = factor,
        }
        out
    }

    /// End the drag operation.
    pub fn end_drag(&mut self) {
        self.is_dragging = false;
        self.active_axis = None;
        self.drag_basis = Quat::IDENTITY;
        self.drag_snap_step = 0.0;
    }
}

/// Intersect `ray` with the plane through `point` with `normal`, returning the
/// hit point or `None` if the ray is parallel / behind the camera.
fn ray_plane_hit(ray: &Ray, point: Vec3, normal: Vec3) -> Option<Vec3> {
    let denom = ray.direction.dot(normal);
    if denom.abs() < RAY_EPSILON {
        return None;
    }
    let t = (point - ray.origin).dot(normal) / denom;
    if t < 0.0 {
        return None;
    }
    Some(ray.point_at(t))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ray(origin: Vec3, direction: Vec3) -> Ray {
        Ray {
            origin,
            direction: direction.normalize(),
        }
    }

    fn t_at(translation: Vec3) -> Transform {
        Transform::from_translation(translation)
    }

    #[test]
    fn world_basis_axis_directions_are_canonical() {
        assert_eq!(
            GizmoState::axis_world_direction(GizmoAxis::X, Quat::IDENTITY),
            Vec3::X
        );
        assert_eq!(
            GizmoState::axis_world_direction(GizmoAxis::Y, Quat::IDENTITY),
            Vec3::Y
        );
        assert_eq!(
            GizmoState::axis_world_direction(GizmoAxis::Z, Quat::IDENTITY),
            Vec3::Z
        );
    }

    #[test]
    fn local_basis_rotates_axes_with_entity() {
        // Rotate the entity 90° about Y. Local X should now point along world -Z.
        let basis = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let dir = GizmoState::axis_world_direction(GizmoAxis::X, basis);
        assert!((dir - Vec3::NEG_Z).length() < 1e-5, "got {:?}", dir);
    }

    #[test]
    fn translate_drag_along_x_returns_axis_aligned_delta() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Translate;
        let entity_t = t_at(Vec3::ZERO);

        // Camera looking down -Z from above; ray hits world origin going -Y.
        let down_at_origin = ray(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(
            GizmoAxis::X,
            &down_at_origin,
            &entity_t,
            Quat::IDENTITY,
            0.0,
        );

        // Now the cursor moves 3 units along world +X.
        let down_at_x3 = ray(Vec3::new(3.0, 5.0, 0.0), Vec3::NEG_Y);
        let delta = gizmo.compute_drag_delta(&down_at_x3, &entity_t);
        assert!(
            (delta - Vec3::new(3.0, 0.0, 0.0)).length() < 1e-4,
            "{:?}",
            delta
        );
    }

    #[test]
    fn translate_drag_in_local_space_uses_entity_basis() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Translate;
        let entity_t = t_at(Vec3::ZERO);
        // Local X = world -Z after a 90° Y rotation.
        let basis = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);

        let down_at_origin = ray(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(GizmoAxis::X, &down_at_origin, &entity_t, basis, 0.0);

        // Cursor moves 2 units along world -Z (which is the local +X axis).
        let down_at_neg_z2 = ray(Vec3::new(0.0, 5.0, -2.0), Vec3::NEG_Y);
        let delta = gizmo.compute_drag_delta(&down_at_neg_z2, &entity_t);
        assert!(
            (delta - Vec3::new(0.0, 0.0, -2.0)).length() < 1e-4,
            "{:?}",
            delta
        );
    }

    #[test]
    fn translate_snap_rounds_to_grid_step() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Translate;
        let entity_t = t_at(Vec3::ZERO);

        let down_at_origin = ray(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(
            GizmoAxis::X,
            &down_at_origin,
            &entity_t,
            Quat::IDENTITY,
            1.0,
        );

        // Cursor at x=2.7 → should snap to 3.0.
        let down_at_x27 = ray(Vec3::new(2.7, 5.0, 0.0), Vec3::NEG_Y);
        let delta = gizmo.compute_drag_delta(&down_at_x27, &entity_t);
        assert!((delta.x - 3.0).abs() < 1e-4, "got {}", delta.x);

        // Cursor at x=2.3 → should snap to 2.0.
        let down_at_x23 = ray(Vec3::new(2.3, 5.0, 0.0), Vec3::NEG_Y);
        let delta = gizmo.compute_drag_delta(&down_at_x23, &entity_t);
        assert!((delta.x - 2.0).abs() < 1e-4, "got {}", delta.x);
    }

    #[test]
    fn compute_delta_returns_zero_when_not_dragging() {
        let gizmo = GizmoState::new();
        let entity_t = t_at(Vec3::ZERO);
        let r = ray(Vec3::new(1.0, 5.0, 0.0), Vec3::NEG_Y);
        assert_eq!(gizmo.compute_drag_delta(&r, &entity_t), Vec3::ZERO);
    }

    #[test]
    fn compute_delta_returns_zero_when_mode_is_not_translate() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Translate;
        let entity_t = t_at(Vec3::ZERO);
        let r0 = ray(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(GizmoAxis::X, &r0, &entity_t, Quat::IDENTITY, 0.0);
        // Switch mode mid-drag (the controller does this on E/R press).
        gizmo.mode = GizmoMode::Rotate;
        let r1 = ray(Vec3::new(2.0, 5.0, 0.0), Vec3::NEG_Y);
        assert_eq!(gizmo.compute_drag_delta(&r1, &entity_t), Vec3::ZERO);
    }

    #[test]
    fn rotate_drag_returns_signed_angle_about_axis() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Rotate;
        let entity_t = t_at(Vec3::ZERO);

        // Drag in the XZ plane around Y. Ray from above going -Y always hits
        // the plane. begin_drag at (1,5,0) → drag-start = (1,0,0).
        let r0 = ray(Vec3::new(1.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(GizmoAxis::Y, &r0, &entity_t, Quat::IDENTITY, 0.0);

        // Cursor moves to (0,5,1) → hit (0,0,1). v0 = +X, v1 = +Z. Right-hand
        // rule: curling fingers from +X to +Z points the thumb to -Y, so the
        // angle around +Y is NEGATIVE. cross(v0,v1)=(0,-1,0), dot(.,+Y)=-1,
        // dot(v0,v1)=0, atan2(-1,0)=-π/2.
        let r1 = ray(Vec3::new(0.0, 5.0, 1.0), Vec3::NEG_Y);
        let angle = gizmo.compute_drag_angle(&r1, &entity_t);
        assert!(
            (angle + std::f32::consts::FRAC_PI_2).abs() < 1e-3,
            "got {}",
            angle
        );

        // Sanity-check the opposite direction: drag to -Z should give +π/2.
        let r2 = ray(Vec3::new(0.0, 5.0, -1.0), Vec3::NEG_Y);
        let angle2 = gizmo.compute_drag_angle(&r2, &entity_t);
        assert!(
            (angle2 - std::f32::consts::FRAC_PI_2).abs() < 1e-3,
            "got {}",
            angle2
        );
    }

    #[test]
    fn scale_drag_returns_axis_factor() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Scale;
        let entity_t = t_at(Vec3::ZERO);

        let r0 = ray(Vec3::new(1.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(GizmoAxis::X, &r0, &entity_t, Quat::IDENTITY, 0.0);

        // Cursor moves to x=2 → factor = 2.0.
        let r1 = ray(Vec3::new(2.0, 5.0, 0.0), Vec3::NEG_Y);
        let s = gizmo.compute_drag_scale(&r1, &entity_t);
        assert!((s.x - 2.0).abs() < 1e-3, "got {}", s.x);
        assert!((s.y - 1.0).abs() < 1e-5);
        assert!((s.z - 1.0).abs() < 1e-5);
    }

    #[test]
    fn end_drag_clears_state() {
        let mut gizmo = GizmoState::new();
        gizmo.mode = GizmoMode::Translate;
        let entity_t = t_at(Vec3::ZERO);
        let r0 = ray(Vec3::new(0.0, 5.0, 0.0), Vec3::NEG_Y);
        gizmo.begin_drag(GizmoAxis::X, &r0, &entity_t, Quat::IDENTITY, 1.5);
        assert!(gizmo.is_dragging);
        gizmo.end_drag();
        assert!(!gizmo.is_dragging);
        assert_eq!(gizmo.active_axis, None);
        assert_eq!(gizmo.drag_basis, Quat::IDENTITY);
        assert_eq!(gizmo.drag_snap_step, 0.0);
    }

    #[test]
    fn hit_test_picks_x_axis_for_ray_along_x_handle() {
        let gizmo = GizmoState::new();
        let entity_t = t_at(Vec3::ZERO);
        // Ray crossing right next to the +X handle (0..1 along world X).
        let r = ray(Vec3::new(0.5, 0.05, -5.0), Vec3::Z);
        let hit = gizmo.hit_test(&r, &entity_t, 1.0, Quat::IDENTITY);
        assert_eq!(hit, Some(GizmoAxis::X));
    }

    #[test]
    fn hit_test_misses_when_ray_far_from_handles() {
        let gizmo = GizmoState::new();
        let entity_t = t_at(Vec3::ZERO);
        let r = ray(Vec3::new(50.0, 50.0, -5.0), Vec3::Z);
        assert_eq!(gizmo.hit_test(&r, &entity_t, 1.0, Quat::IDENTITY), None);
    }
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
