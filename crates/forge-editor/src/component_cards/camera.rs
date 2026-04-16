//! Camera component card (removable).

use crate::component_cards::{
    card_frame, checkbox_row, color_row, drag_value_row, drag_value_pair, enum_combo_row,
    slider_row, RANGE_POSITIVE_NONZERO,
};
use crate::theme::COMP_CAMERA;
use forge_ecs::{Entity, World};
use forge_renderer::{Camera, DEFAULT_CLEAR_COLOR, DEFAULT_FAR_PLANE, DEFAULT_NEAR_PLANE, Projection};

/// Default FOV in degrees for the camera card UI fallback.
const DEFAULT_FOV_DEG: f32 = 45.0;

const PROJECTION_VARIANTS: &[&str] = &["Perspective", "Orthographic"];

/// Render the Camera component card for the given entity.
pub fn camera_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    let mut proj_type_idx: usize = 0;
    let mut fov_deg = DEFAULT_FOV_DEG;
    let mut near = DEFAULT_NEAR_PLANE;
    let mut far = DEFAULT_FAR_PLANE;
    let mut is_active = true;
    let mut clear_color = [DEFAULT_CLEAR_COLOR[0], DEFAULT_CLEAR_COLOR[1], DEFAULT_CLEAR_COLOR[2]];
    let mut clear_alpha = DEFAULT_CLEAR_COLOR[3];
    let mut ortho_left = -10.0f32;
    let mut ortho_right = 10.0f32;
    let mut ortho_bottom = -10.0f32;
    let mut ortho_top = 10.0f32;

    if let Some(cam) = world.get::<Camera>(entity) {
        is_active = cam.is_active;
        clear_color = [cam.clear_color[0], cam.clear_color[1], cam.clear_color[2]];
        clear_alpha = cam.clear_color[3];
        match cam.projection {
            Projection::Perspective {
                fov,
                near: n,
                far: f,
            } => {
                proj_type_idx = 0;
                fov_deg = fov.to_degrees();
                near = n;
                far = f;
            }
            Projection::Orthographic {
                left: l,
                right: r,
                bottom: b,
                top: t,
                near: n,
                far: f,
            } => {
                proj_type_idx = 1;
                ortho_left = l;
                ortho_right = r;
                ortho_bottom = b;
                ortho_top = t;
                near = n;
                far = f;
            }
        }
    }

    let result = card_frame(
        ui,
        world.has::<Camera>(entity),
        "card_camera",
        "Camera",
        COMP_CAMERA,
        true,
        |ui| {
            let mut changed = false;

            changed |= checkbox_row(ui, "Active", &mut is_active);
            changed |= enum_combo_row(
                ui,
                "Projection",
                "card_cam_proj_type",
                PROJECTION_VARIANTS,
                &mut proj_type_idx,
            );

            if proj_type_idx == 0 {
                changed |= slider_row(
                    ui,
                    "FOV",
                    egui::Slider::new(&mut fov_deg, 10.0..=120.0).suffix("deg"),
                );
            } else {
                changed |= drag_value_pair(
                    ui, "Left", &mut ortho_left, "Right", &mut ortho_right, 0.1,
                );
                changed |= drag_value_pair(
                    ui, "Bottom", &mut ortho_bottom, "Top", &mut ortho_top, 0.1,
                );
            }

            changed |=
                drag_value_row(ui, "Near", &mut near, 0.01, RANGE_POSITIVE_NONZERO, None);
            changed |= drag_value_row(ui, "Far", &mut far, 1.0, Some(0.01..=f32::MAX), None);
            changed |= color_row(ui, "Clear Color", &mut clear_color);
            changed |= drag_value_row(
                ui,
                "Clear Alpha",
                &mut clear_alpha,
                0.01,
                Some(0.0..=1.0),
                None,
            );

            changed
        },
    );

    if result.removed {
        world.remove::<Camera>(entity);
    }
    if result.changed {
        if let Some(cam) = world.get_mut::<Camera>(entity) {
            cam.is_active = is_active;
            cam.clear_color = [clear_color[0], clear_color[1], clear_color[2], clear_alpha];
            cam.projection = if proj_type_idx == 0 {
                Projection::Perspective {
                    fov: fov_deg.to_radians(),
                    near,
                    far,
                }
            } else {
                Projection::Orthographic {
                    left: ortho_left,
                    right: ortho_right,
                    bottom: ortho_bottom,
                    top: ortho_top,
                    near,
                    far,
                }
            };
        }
    }
}
