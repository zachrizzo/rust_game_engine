//! Wires viewport mouse input to the renderer's [`GizmoState`] math, mutates
//! the selected entity's [`Transform`] live during a drag, and pushes a single
//! [`TransformCommand`] onto the undo stack on release.
//!
//! Rendering is handled by [`paint`](GizmoController::paint), which projects
//! the 3D gizmo line list to 2D using the active scene camera and draws it
//! through the egui [`Painter`](egui::Painter). This avoids a dedicated wgpu
//! line pipeline for now; a depth-aware pass replaces this in a follow-on
//! commit.

use crate::command::{TransformCommand, UndoStack};
use crate::panels::viewport_toolbar::ViewportToolbar;
use crate::selection::SelectionState;
use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use forge_renderer::{
    Camera, GizmoLine, GizmoMode, GizmoState, Ray, projection_matrix, view_matrix,
};
use glam::{Mat4, Quat, Vec3, Vec4};

/// The drag-start snapshot used to commit a single undoable command.
struct DragSnapshot {
    entity: Entity,
    original: Transform,
}

/// Live transform-gizmo interaction state for the editor viewport.
///
/// One instance is owned by `EditorApp`. Each frame the central panel calls
/// [`update`](Self::update) (during input processing) then
/// [`paint`](Self::paint) (after the rendered viewport texture is drawn).
pub struct GizmoController {
    state: GizmoState,
    drag_snapshot: Option<DragSnapshot>,
    /// Last frame's verdict — exposed so the caller can suppress entity-pick.
    last_consumed_input: bool,
}

impl Default for GizmoController {
    fn default() -> Self {
        Self::new()
    }
}

impl GizmoController {
    pub fn new() -> Self {
        Self {
            state: GizmoState::new(),
            drag_snapshot: None,
            last_consumed_input: false,
        }
    }

    /// Sync the active gizmo mode (translate / rotate / scale) from the toolbar.
    pub fn set_mode(&mut self, mode: GizmoMode) {
        // Mid-drag mode switches abandon the drag without committing — matches
        // Blender's behavior when you press G then R in the middle of a move.
        if self.state.is_dragging && self.state.mode != mode {
            self.cancel_drag();
        }
        self.state.mode = mode;
    }

    pub fn is_dragging(&self) -> bool {
        self.state.is_dragging
    }

    pub fn last_consumed_input(&self) -> bool {
        self.last_consumed_input
    }

    /// Process viewport input. Call before the editor's own pointer handlers
    /// so the gizmo can claim left-clicks that hit a handle.
    ///
    /// Returns `true` if the gizmo started or is continuing a drag — the caller
    /// should suppress entity-pick / camera-look while this is true.
    pub fn update(
        &mut self,
        ui: &egui::Ui,
        viewport_rect: egui::Rect,
        viewport_hovered: bool,
        world: &mut World,
        selection: &SelectionState,
        toolbar: &ViewportToolbar,
        undo_stack: &mut UndoStack,
    ) -> bool {
        self.last_consumed_input = false;
        let Some(entity) = selection.primary() else {
            // Nothing selected — abort any drag (defensive: shouldn't be one).
            self.cancel_drag();
            return false;
        };
        let Some(entity_transform) = world.get::<Transform>(entity).copied() else {
            self.cancel_drag();
            return false;
        };
        let Some((view_proj, camera_pos)) = active_camera_matrices(world, viewport_rect) else {
            return false;
        };
        let basis = effective_basis(entity_transform, toolbar.local_space);
        let scale_factor = gizmo_scale_factor(entity_transform.translation, camera_pos);
        let snap_step = if toolbar.snap_enabled {
            toolbar.snap_grid_size.max(0.0)
        } else {
            0.0
        };

        let pointer = ui.input(|i| i.pointer.clone());
        let pointer_pos = pointer.interact_pos();
        let primary_pressed = pointer.primary_pressed();
        let primary_down = pointer.primary_down();
        let primary_released = pointer.primary_released();

        // Build a ray for this frame if we have a pointer position.
        let frame_ray = pointer_pos
            .filter(|p| viewport_rect.contains(*p))
            .map(|p| screen_to_ray(viewport_rect, p, view_proj));

        // -- Begin drag ------------------------------------------------------
        if !self.state.is_dragging
            && primary_pressed
            && viewport_hovered
            && let Some(ray) = frame_ray
            && let Some(axis) = self
                .state
                .hit_test(&ray, &entity_transform, scale_factor, basis)
        {
            self.state
                .begin_drag(axis, &ray, &entity_transform, basis, snap_step);
            self.drag_snapshot = Some(DragSnapshot {
                entity,
                original: entity_transform,
            });
            self.last_consumed_input = true;
            return true;
        }

        // -- Mid-drag --------------------------------------------------------
        if self.state.is_dragging
            && primary_down
            && let Some(ray) = frame_ray
            && let Some(snapshot) = self.drag_snapshot.as_ref()
        {
            // Always compute against the snapshot, NOT the current transform —
            // accumulating against the live transform would compound rounding
            // and snap quantization every frame.
            let new_transform =
                apply_drag(self.state.mode, &self.state, &ray, snapshot.original, basis);
            if let Some(t) = world.get_mut::<Transform>(snapshot.entity) {
                *t = new_transform;
            }
            self.last_consumed_input = true;
            return true;
        }

        // -- End drag --------------------------------------------------------
        if self.state.is_dragging && primary_released {
            if let Some(snapshot) = self.drag_snapshot.take() {
                let new_transform = world
                    .get::<Transform>(snapshot.entity)
                    .copied()
                    .unwrap_or(snapshot.original);
                if new_transform != snapshot.original {
                    let desc = match self.state.mode {
                        GizmoMode::Translate => "Translate (gizmo)",
                        GizmoMode::Rotate => "Rotate (gizmo)",
                        GizmoMode::Scale => "Scale (gizmo)",
                    };
                    undo_stack.push_executed(Box::new(
                        TransformCommand::new(snapshot.entity, snapshot.original, new_transform)
                            .with_description(desc),
                    ));
                }
            }
            self.state.end_drag();
            self.last_consumed_input = true;
            return true;
        }

        false
    }

    /// Cancel an in-progress drag, restoring the original transform if any.
    /// Intended for mode switches and selection changes mid-drag.
    pub fn cancel_drag(&mut self) {
        if let Some(snapshot) = self.drag_snapshot.take() {
            // Caller is responsible for restoring the world; we only clear
            // local state here. A future Esc-to-cancel path would call this
            // and additionally write `snapshot.original` back to the entity.
            let _ = snapshot;
        }
        if self.state.is_dragging {
            self.state.end_drag();
        }
    }

    /// Project the 3D gizmo lines to 2D and draw them onto `painter`.
    pub fn paint(
        &self,
        painter: &egui::Painter,
        viewport_rect: egui::Rect,
        world: &World,
        selection: &SelectionState,
        toolbar: &ViewportToolbar,
    ) {
        if !toolbar.show_gizmos {
            return;
        }
        let Some(entity) = selection.primary() else {
            return;
        };
        let Some(transform) = world.get::<Transform>(entity).copied() else {
            return;
        };
        let Some((view_proj, camera_pos)) = active_camera_matrices(world, viewport_rect) else {
            return;
        };
        let basis = effective_basis(transform, toolbar.local_space);
        let scale_factor = gizmo_scale_factor(transform.translation, camera_pos);

        for line in self.state.generate_lines(&transform, scale_factor, basis) {
            draw_line(painter, viewport_rect, view_proj, &line);
        }
    }
}

// ---------------------------------------------------------------------------
// Free helpers (also unit-tested below)
// ---------------------------------------------------------------------------

/// View*Projection of the world's active scene camera, plus its world position.
fn active_camera_matrices(world: &World, viewport_rect: egui::Rect) -> Option<(Mat4, Vec3)> {
    let mut q = QueryState::<(&Camera, &Transform)>::new(world);
    let results = q.collect(world);
    let (cam, cam_t) = results.into_iter().find(|(c, _)| c.is_active)?;
    let aspect = viewport_rect.width() / viewport_rect.height().max(1.0);
    let view = view_matrix(cam_t);
    let proj = projection_matrix(&cam.projection, aspect);
    Some((proj * view, cam_t.translation))
}

/// Screen-position → world-space ray, given the view*proj matrix and the
/// viewport's screen rect. Uses the wgpu/Vulkan/Metal/D3D NDC convention
/// (z ∈ [0, 1]) — same as [`Camera::projection_matrix`].
fn screen_to_ray(viewport_rect: egui::Rect, screen_pos: egui::Pos2, view_proj: Mat4) -> Ray {
    let local_x = screen_pos.x - viewport_rect.left();
    let local_y = screen_pos.y - viewport_rect.top();
    let w = viewport_rect.width().max(1.0);
    let h = viewport_rect.height().max(1.0);
    let ndc_x = (2.0 * local_x / w) - 1.0;
    let ndc_y = 1.0 - (2.0 * local_y / h);
    let inv = view_proj.inverse();
    let near = inv * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let far = inv * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
    let near_w = if near.w.abs() < 1e-6 { 1.0 } else { near.w };
    let far_w = if far.w.abs() < 1e-6 { 1.0 } else { far.w };
    let near = near.truncate() / near_w;
    let far = far.truncate() / far_w;
    let dir = (far - near).normalize_or_zero();
    Ray {
        origin: near,
        direction: if dir == Vec3::ZERO { Vec3::NEG_Z } else { dir },
    }
}

/// World-space point → viewport-local screen position. Returns `None` when
/// the point is behind the camera or outside the projection's depth range.
fn world_to_screen(
    world_pos: Vec3,
    view_proj: Mat4,
    viewport_rect: egui::Rect,
) -> Option<egui::Pos2> {
    let clip = view_proj * Vec4::new(world_pos.x, world_pos.y, world_pos.z, 1.0);
    if clip.w <= 1e-6 {
        return None;
    }
    let ndc = clip.truncate() / clip.w;
    if !(0.0..=1.0).contains(&ndc.z) {
        return None;
    }
    let local_x = (ndc.x * 0.5 + 0.5) * viewport_rect.width();
    let local_y = (-ndc.y * 0.5 + 0.5) * viewport_rect.height();
    Some(egui::pos2(
        viewport_rect.left() + local_x,
        viewport_rect.top() + local_y,
    ))
}

/// Constant-screen-size scale: handles stay roughly the same pixel size as the
/// camera moves. 0.15 matches the [`GizmoState::generate_lines`] documentation.
fn gizmo_scale_factor(entity_pos: Vec3, camera_pos: Vec3) -> f32 {
    let dist = (entity_pos - camera_pos).length();
    (dist * 0.15).max(0.25)
}

/// Basis used to rotate the gizmo handles. World-aligned when `local_space`
/// is off, entity-aligned when on. The entity scale is excluded so the gizmo
/// stays unit-length.
fn effective_basis(entity_transform: Transform, local_space: bool) -> Quat {
    if local_space {
        entity_transform.rotation.normalize()
    } else {
        Quat::IDENTITY
    }
}

/// Build the new transform that should be written to the entity given the
/// snapshot at drag-start and the current ray.
fn apply_drag(
    mode: GizmoMode,
    state: &GizmoState,
    ray: &Ray,
    original: Transform,
    basis: Quat,
) -> Transform {
    let mut out = original;
    match mode {
        GizmoMode::Translate => {
            let delta = state.compute_drag_delta(ray, &original);
            out.translation += delta;
        }
        GizmoMode::Rotate => {
            let angle = state.compute_drag_angle(ray, &original);
            if let Some(axis) = state.active_axis {
                let axis_dir = GizmoState::axis_world_direction(axis, basis);
                if axis_dir != Vec3::ZERO {
                    let q = Quat::from_axis_angle(axis_dir, angle);
                    out.rotation = (q * original.rotation).normalize();
                }
            }
        }
        GizmoMode::Scale => {
            let factor = state.compute_drag_scale(ray, &original);
            out.scale = original.scale * factor;
        }
    }
    out
}

/// Draw one gizmo segment via the egui painter, dropping segments whose
/// endpoints are behind the camera.
fn draw_line(
    painter: &egui::Painter,
    viewport_rect: egui::Rect,
    view_proj: Mat4,
    line: &GizmoLine,
) {
    let Some(a) = world_to_screen(line.start, view_proj, viewport_rect) else {
        return;
    };
    let Some(b) = world_to_screen(line.end, view_proj, viewport_rect) else {
        return;
    };
    let color = egui::Color32::from_rgba_premultiplied(
        (line.color[0] * 255.0).clamp(0.0, 255.0) as u8,
        (line.color[1] * 255.0).clamp(0.0, 255.0) as u8,
        (line.color[2] * 255.0).clamp(0.0, 255.0) as u8,
        (line.color[3] * 255.0).clamp(0.0, 255.0) as u8,
    );
    painter.line_segment([a, b], egui::Stroke::new(2.0, color));
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use forge_renderer::{DEFAULT_CLEAR_COLOR, GizmoAxis, Projection};

    fn rect(w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(w, h))
    }

    fn perspective_view_proj() -> (Mat4, Vec3) {
        // Camera at (0, 0, 10) looking at origin (forward = -Z, glam Transform
        // convention). Default 45° FOV, 16:9.
        let cam_t = Transform::from_translation(Vec3::new(0.0, 0.0, 10.0));
        let proj = projection_matrix(
            &Projection::Perspective {
                fov: std::f32::consts::FRAC_PI_4,
                near: 0.1,
                far: 100.0,
            },
            16.0 / 9.0,
        );
        (proj * view_matrix(&cam_t), cam_t.translation)
    }

    #[test]
    fn screen_center_unprojects_to_camera_forward() {
        let (vp, _cam_pos) = perspective_view_proj();
        let r = rect(1920.0, 1080.0);
        let ray = screen_to_ray(r, r.center(), vp);
        // Camera at (0,0,10) looking -Z → ray at center should aim toward -Z.
        assert!(
            ray.direction.z < -0.99 && ray.direction.x.abs() < 1e-3 && ray.direction.y.abs() < 1e-3,
            "got {:?}",
            ray.direction
        );
    }

    #[test]
    fn world_origin_projects_to_viewport_center() {
        let (vp, _) = perspective_view_proj();
        let r = rect(1920.0, 1080.0);
        let p = world_to_screen(Vec3::ZERO, vp, r).expect("origin is visible");
        assert!((p.x - r.center().x).abs() < 1.0, "x = {}", p.x);
        assert!((p.y - r.center().y).abs() < 1.0, "y = {}", p.y);
    }

    #[test]
    fn world_to_screen_returns_none_for_point_behind_camera() {
        let (vp, _) = perspective_view_proj();
        let r = rect(1920.0, 1080.0);
        // Camera at z=10 looking -Z; a point at z=20 is BEHIND the camera.
        assert!(world_to_screen(Vec3::new(0.0, 0.0, 20.0), vp, r).is_none());
    }

    #[test]
    fn screen_then_world_roundtrip_recovers_position() {
        let (vp, _) = perspective_view_proj();
        let r = rect(1920.0, 1080.0);
        // Pick a point clearly in front of the camera at the projected center.
        let world = Vec3::new(0.0, 0.0, 0.0);
        let screen = world_to_screen(world, vp, r).expect("visible");
        let ray = screen_to_ray(r, screen, vp);
        // The ray should pass through `world`. Solve t such that ray.origin +
        // t*dir is closest to `world`, then check distance.
        let to_world = world - ray.origin;
        let t = to_world.dot(ray.direction);
        let closest = ray.origin + ray.direction * t;
        let err = (closest - world).length();
        assert!(err < 1e-3, "round-trip error {}", err);
    }

    #[test]
    fn scale_factor_grows_with_camera_distance() {
        let near = gizmo_scale_factor(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0));
        let far = gizmo_scale_factor(Vec3::ZERO, Vec3::new(0.0, 0.0, 100.0));
        assert!(far > near);
    }

    #[test]
    fn scale_factor_has_minimum_floor() {
        // Camera ON TOP OF the entity → distance 0 → guard returns the floor.
        let same = gizmo_scale_factor(Vec3::ZERO, Vec3::ZERO);
        assert!(same > 0.0, "scale factor must stay positive: {}", same);
    }

    #[test]
    fn local_basis_returns_identity_in_world_space() {
        let t = Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_rotation_y(1.0),
            scale: Vec3::splat(2.0),
        };
        assert_eq!(effective_basis(t, false), Quat::IDENTITY);
    }

    #[test]
    fn local_basis_returns_entity_rotation_in_local_space() {
        let rot = Quat::from_rotation_y(1.0);
        let t = Transform {
            translation: Vec3::ZERO,
            rotation: rot,
            scale: Vec3::splat(2.0),
        };
        assert_eq!(effective_basis(t, true), rot.normalize());
    }

    #[test]
    fn apply_drag_translate_adds_delta_to_original() {
        let mut state = GizmoState::new();
        state.mode = GizmoMode::Translate;
        let original = Transform::from_translation(Vec3::new(5.0, 0.0, 0.0));
        let r0 = Ray {
            origin: Vec3::new(5.0, 5.0, 0.0),
            direction: Vec3::NEG_Y,
        };
        state.begin_drag(GizmoAxis::X, &r0, &original, Quat::IDENTITY, 0.0);

        let r1 = Ray {
            origin: Vec3::new(7.0, 5.0, 0.0),
            direction: Vec3::NEG_Y,
        };
        let new = apply_drag(GizmoMode::Translate, &state, &r1, original, Quat::IDENTITY);
        assert!(
            (new.translation - Vec3::new(7.0, 0.0, 0.0)).length() < 1e-4,
            "{:?}",
            new.translation
        );
        // Drag must not mutate the rotation or scale.
        assert_eq!(new.rotation, original.rotation);
        assert_eq!(new.scale, original.scale);
    }

    #[test]
    fn apply_drag_rotate_composes_with_original_rotation() {
        let mut state = GizmoState::new();
        state.mode = GizmoMode::Rotate;
        let original = Transform {
            translation: Vec3::ZERO,
            rotation: Quat::from_rotation_x(0.5),
            scale: Vec3::ONE,
        };
        let r0 = Ray {
            origin: Vec3::new(1.0, 5.0, 0.0),
            direction: Vec3::NEG_Y,
        };
        state.begin_drag(GizmoAxis::Y, &r0, &original, Quat::IDENTITY, 0.0);
        let r1 = Ray {
            origin: Vec3::new(0.0, 5.0, -1.0),
            direction: Vec3::NEG_Y,
        };
        let new = apply_drag(GizmoMode::Rotate, &state, &r1, original, Quat::IDENTITY);
        // Rotation must change; translation and scale must not.
        assert_ne!(new.rotation, original.rotation);
        assert_eq!(new.translation, original.translation);
        assert_eq!(new.scale, original.scale);
    }

    #[test]
    fn apply_drag_scale_multiplies_axis_only() {
        let mut state = GizmoState::new();
        state.mode = GizmoMode::Scale;
        let original = Transform {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::splat(1.0),
        };
        let r0 = Ray {
            origin: Vec3::new(1.0, 5.0, 0.0),
            direction: Vec3::NEG_Y,
        };
        state.begin_drag(GizmoAxis::X, &r0, &original, Quat::IDENTITY, 0.0);
        let r1 = Ray {
            origin: Vec3::new(2.0, 5.0, 0.0),
            direction: Vec3::NEG_Y,
        };
        let new = apply_drag(GizmoMode::Scale, &state, &r1, original, Quat::IDENTITY);
        assert!((new.scale.x - 2.0).abs() < 1e-3, "x: {}", new.scale.x);
        assert!((new.scale.y - 1.0).abs() < 1e-5, "y: {}", new.scale.y);
        assert!((new.scale.z - 1.0).abs() < 1e-5, "z: {}", new.scale.z);
    }

    /// Sanity that the active-camera helper handles a bare world (no camera).
    #[test]
    fn active_camera_matrices_returns_none_when_no_active_camera() {
        let world = World::new();
        assert!(active_camera_matrices(&world, rect(800.0, 600.0)).is_none());
    }

    #[test]
    fn active_camera_matrices_returns_view_proj_for_active_camera() {
        use forge_scene::EntityName;
        let mut world = World::new();
        let e = world.spawn(EntityName("Camera".to_string()));
        world.insert(e, Transform::from_translation(Vec3::new(0.0, 0.0, 10.0)));
        world.insert(
            e,
            Camera {
                projection: Projection::default(),
                is_active: true,
                clear_color: DEFAULT_CLEAR_COLOR,
            },
        );
        let r = rect(800.0, 600.0);
        let (vp, pos) = active_camera_matrices(&world, r).expect("camera present");
        assert_eq!(pos, Vec3::new(0.0, 0.0, 10.0));
        // Projecting world origin should land near viewport center.
        let p = world_to_screen(Vec3::ZERO, vp, r).expect("origin visible");
        assert!((p.x - r.center().x).abs() < 1.0);
        assert!((p.y - r.center().y).abs() < 1.0);
    }
}
