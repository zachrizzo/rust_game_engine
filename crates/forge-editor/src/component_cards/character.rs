//! CharacterController component card (removable).

use crate::component_cards::{card_body, card_header, CardAction};
use crate::theme::COMP_CHARACTER;
use forge_ecs::{Entity, World};
use forge_physics::{CharacterController, character_controller::CameraMode};

/// Render the CharacterController component card for the given entity.
pub fn character_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<CharacterController>(entity) {
        return;
    }

    let mut move_speed = 6.0f32;
    let mut sprint_multiplier = 1.8f32;
    let mut crouch_multiplier = 0.4f32;
    let mut jump_force = 8.0f32;
    let mut air_control = 0.3f32;
    let mut ground_ray_length = 0.15f32;
    let mut max_slope_angle = 45.0f32;
    let mut camera_mode_idx: usize = 0; // 0 = FirstPerson, 1 = ThirdPerson
    let mut mouse_sensitivity = 0.003f32;
    let mut pitch_min_deg = -89.0f32;
    let mut pitch_max_deg = 89.0f32;
    let mut camera_distance = 5.0f32;
    let mut camera_height_offset = 1.5f32;

    if let Some(cc) = world.get::<CharacterController>(entity) {
        move_speed = cc.move_speed;
        sprint_multiplier = cc.sprint_multiplier;
        crouch_multiplier = cc.crouch_multiplier;
        jump_force = cc.jump_force;
        air_control = cc.air_control;
        ground_ray_length = cc.ground_ray_length;
        max_slope_angle = cc.max_slope_angle;
        camera_mode_idx = match cc.camera_mode {
            CameraMode::FirstPerson => 0,
            CameraMode::ThirdPerson => 1,
        };
        mouse_sensitivity = cc.mouse_sensitivity;
        pitch_min_deg = cc.pitch_min.to_degrees();
        pitch_max_deg = cc.pitch_max.to_degrees();
        camera_distance = cc.camera_distance;
        camera_height_offset = cc.camera_height_offset;
    }

    let (is_open, action) = card_header(
        ui,
        "card_character",
        "CharacterController",
        COMP_CHARACTER,
        true,
    );

    if is_open {
        let mut cc_changed = false;
        card_body(ui, |ui| {
            // -- Movement --
            ui.label("Movement");
            ui.horizontal(|ui| {
                ui.label("Move Speed");
                cc_changed |= ui
                    .add(
                        egui::Slider::new(&mut move_speed, 0.1..=50.0)
                            .logarithmic(true),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Sprint Multiplier");
                cc_changed |= ui
                    .add(
                        egui::DragValue::new(&mut sprint_multiplier)
                            .speed(0.01)
                            .range(1.0..=5.0),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Crouch Multiplier");
                cc_changed |= ui
                    .add(
                        egui::DragValue::new(&mut crouch_multiplier)
                            .speed(0.01)
                            .range(0.01..=1.0),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Jump Force");
                cc_changed |= ui
                    .add(egui::Slider::new(&mut jump_force, 0.0..=30.0))
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Air Control");
                cc_changed |= ui
                    .add(egui::Slider::new(&mut air_control, 0.0..=1.0))
                    .changed();
            });

            ui.separator();

            // -- Ground Detection --
            ui.label("Ground Detection");
            ui.horizontal(|ui| {
                ui.label("Ground Ray Length");
                cc_changed |= ui
                    .add(
                        egui::DragValue::new(&mut ground_ray_length)
                            .speed(0.01)
                            .range(0.01..=2.0),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Max Slope Angle");
                cc_changed |= ui
                    .add(
                        egui::Slider::new(&mut max_slope_angle, 0.0..=90.0)
                            .suffix(" deg"),
                    )
                    .changed();
            });

            ui.separator();

            // -- Camera --
            ui.label("Camera");
            let cam_mode_label = match camera_mode_idx {
                0 => "FirstPerson",
                _ => "ThirdPerson",
            };
            ui.horizontal(|ui| {
                ui.label("Camera Mode");
                egui::ComboBox::from_id_salt("card_cc_camera_mode")
                    .selected_text(cam_mode_label)
                    .show_ui(ui, |ui| {
                        cc_changed |= ui
                            .selectable_value(&mut camera_mode_idx, 0, "FirstPerson")
                            .changed();
                        cc_changed |= ui
                            .selectable_value(&mut camera_mode_idx, 1, "ThirdPerson")
                            .changed();
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Mouse Sensitivity");
                cc_changed |= ui
                    .add(
                        egui::DragValue::new(&mut mouse_sensitivity)
                            .speed(0.0001)
                            .range(0.0001..=0.05),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Pitch Min");
                cc_changed |= ui
                    .add(
                        egui::DragValue::new(&mut pitch_min_deg)
                            .speed(0.5)
                            .range(-90.0..=0.0)
                            .suffix(" deg"),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Pitch Max");
                cc_changed |= ui
                    .add(
                        egui::DragValue::new(&mut pitch_max_deg)
                            .speed(0.5)
                            .range(0.0..=90.0)
                            .suffix(" deg"),
                    )
                    .changed();
            });

            // Third-person specific fields
            if camera_mode_idx == 1 {
                ui.horizontal(|ui| {
                    ui.label("Camera Distance");
                    cc_changed |= ui
                        .add(egui::Slider::new(&mut camera_distance, 1.0..=20.0))
                        .changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Camera Height Offset");
                    cc_changed |= ui
                        .add(
                            egui::DragValue::new(&mut camera_height_offset)
                                .speed(0.05)
                                .range(0.0..=5.0),
                        )
                        .changed();
                });
            }

            // Runtime state (read-only)
            if let Some(cc) = world.get::<CharacterController>(entity) {
                ui.separator();
                ui.label("Runtime State (read-only)");
                ui.horizontal(|ui| {
                    ui.label("Grounded:");
                    ui.label(if cc.is_grounded { "Yes" } else { "No" });
                });
                ui.horizontal(|ui| {
                    ui.label("Sprinting:");
                    ui.label(if cc.is_sprinting { "Yes" } else { "No" });
                });
                ui.horizontal(|ui| {
                    ui.label("Crouching:");
                    ui.label(if cc.is_crouching { "Yes" } else { "No" });
                });
            }
        });

        if cc_changed {
            if let Some(cc) = world.get_mut::<CharacterController>(entity) {
                cc.move_speed = move_speed;
                cc.sprint_multiplier = sprint_multiplier;
                cc.crouch_multiplier = crouch_multiplier;
                cc.jump_force = jump_force;
                cc.air_control = air_control;
                cc.ground_ray_length = ground_ray_length;
                cc.max_slope_angle = max_slope_angle;
                cc.camera_mode = match camera_mode_idx {
                    0 => CameraMode::FirstPerson,
                    _ => CameraMode::ThirdPerson,
                };
                cc.mouse_sensitivity = mouse_sensitivity;
                cc.pitch_min = pitch_min_deg.to_radians();
                cc.pitch_max = pitch_max_deg.to_radians();
                cc.camera_distance = camera_distance;
                cc.camera_height_offset = camera_height_offset;
            }
        }
    }

    if action == CardAction::Remove {
        world.remove::<CharacterController>(entity);
    }

    ui.add_space(4.0);
}
