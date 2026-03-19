//! Camera component card (removable).

use crate::component_cards::{card_body, card_header, CardAction};
use crate::theme::COMP_CAMERA;
use forge_ecs::{Entity, World};
use forge_renderer::{Camera, Projection};

/// Render the Camera component card for the given entity.
pub fn camera_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<Camera>(entity) {
        return;
    }

    // Read current values
    let mut proj_type_idx: usize = 0; // 0 = Perspective, 1 = Orthographic
    let mut fov_deg = 45.0f32;
    let mut near = 0.1f32;
    let mut far = 1000.0f32;
    let mut is_active = true;
    let mut clear_color = [0.1f32, 0.1, 0.1];
    let mut clear_alpha = 1.0f32;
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

    let (is_open, action) = card_header(ui, "card_camera", "Camera", COMP_CAMERA, true);

    if is_open {
        let mut cam_changed = false;
        card_body(ui, |ui| {
            // Active toggle
            ui.horizontal(|ui| {
                ui.label("Active");
                cam_changed |= ui.checkbox(&mut is_active, "").changed();
            });

            // Projection type dropdown
            let proj_label = match proj_type_idx {
                0 => "Perspective",
                _ => "Orthographic",
            };
            ui.horizontal(|ui| {
                ui.label("Projection");
                egui::ComboBox::from_id_salt("card_cam_proj_type")
                    .selected_text(proj_label)
                    .show_ui(ui, |ui| {
                        cam_changed |= ui
                            .selectable_value(&mut proj_type_idx, 0, "Perspective")
                            .changed();
                        cam_changed |= ui
                            .selectable_value(&mut proj_type_idx, 1, "Orthographic")
                            .changed();
                    });
            });

            if proj_type_idx == 0 {
                // Perspective fields
                ui.horizontal(|ui| {
                    ui.label("FOV");
                    cam_changed |= ui
                        .add(
                            egui::Slider::new(&mut fov_deg, 10.0..=120.0).suffix("deg"),
                        )
                        .changed();
                });
            } else {
                // Orthographic fields
                ui.horizontal(|ui| {
                    ui.label("Left");
                    cam_changed |= ui
                        .add(egui::DragValue::new(&mut ortho_left).speed(0.1))
                        .changed();
                    ui.label("Right");
                    cam_changed |= ui
                        .add(egui::DragValue::new(&mut ortho_right).speed(0.1))
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Bottom");
                    cam_changed |= ui
                        .add(egui::DragValue::new(&mut ortho_bottom).speed(0.1))
                        .changed();
                    ui.label("Top");
                    cam_changed |= ui
                        .add(egui::DragValue::new(&mut ortho_top).speed(0.1))
                        .changed();
                });
            }

            ui.horizontal(|ui| {
                ui.label("Near");
                cam_changed |= ui
                    .add(
                        egui::DragValue::new(&mut near)
                            .speed(0.01)
                            .range(0.001..=f32::MAX),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Far");
                cam_changed |= ui
                    .add(
                        egui::DragValue::new(&mut far)
                            .speed(1.0)
                            .range(0.01..=f32::MAX),
                    )
                    .changed();
            });

            // Clear color
            ui.horizontal(|ui| {
                ui.label("Clear Color");
                cam_changed |= ui.color_edit_button_rgb(&mut clear_color).changed();
            });
            ui.horizontal(|ui| {
                ui.label("Clear Alpha");
                cam_changed |= ui
                    .add(
                        egui::DragValue::new(&mut clear_alpha)
                            .speed(0.01)
                            .range(0.0..=1.0),
                    )
                    .changed();
            });
        });

        if cam_changed {
            if let Some(cam) = world.get_mut::<Camera>(entity) {
                cam.is_active = is_active;
                cam.clear_color =
                    [clear_color[0], clear_color[1], clear_color[2], clear_alpha];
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

    if action == CardAction::Remove {
        world.remove::<Camera>(entity);
    }

    ui.add_space(4.0);
}
