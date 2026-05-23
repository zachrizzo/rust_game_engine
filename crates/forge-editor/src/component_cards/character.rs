//! CharacterController component card (removable).

use crate::component_cards::{
    card_frame, card_section, drag_value_row, read_only_bool_row, slider_row,
};
use crate::panels::helpers::selectable_enum_combo;
use crate::theme::COMP_CHARACTER;
use forge_ecs::{Entity, World};
use forge_physics::game_mode::PlayerClass;
use forge_physics::{CharacterController, character_controller::CameraMode};

/// Render the CharacterController component card for the given entity.
pub fn character_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    // Seed with defaults; overwrite from the live component if present.
    let mut move_speed = PlayerClass::DEFAULT_MOVE_SPEED;
    let mut sprint_multiplier = PlayerClass::DEFAULT_SPRINT_MULTIPLIER;
    let mut crouch_multiplier = PlayerClass::DEFAULT_CROUCH_MULTIPLIER;
    let mut jump_force = PlayerClass::DEFAULT_JUMP_FORCE;
    let mut air_control = CharacterController::DEFAULT_AIR_CONTROL;
    let mut ground_ray_length = CharacterController::DEFAULT_GROUND_RAY_LENGTH;
    let mut max_slope_angle = CharacterController::DEFAULT_MAX_SLOPE_ANGLE;
    let mut camera_mode = CameraMode::FirstPerson;
    let mut mouse_sensitivity = PlayerClass::DEFAULT_MOUSE_SENSITIVITY;
    let mut pitch_min_deg = -CharacterController::DEFAULT_PITCH_LIMIT_DEG;
    let mut pitch_max_deg = CharacterController::DEFAULT_PITCH_LIMIT_DEG;
    let mut camera_distance = PlayerClass::DEFAULT_CAMERA_DISTANCE;
    let mut camera_height_offset = CharacterController::DEFAULT_CAMERA_HEIGHT_OFFSET;

    // Runtime state for read-only display.
    let mut is_grounded = false;
    let mut is_sprinting = false;
    let mut is_crouching = false;

    if let Some(cc) = world.get::<CharacterController>(entity) {
        move_speed = cc.move_speed;
        sprint_multiplier = cc.sprint_multiplier;
        crouch_multiplier = cc.crouch_multiplier;
        jump_force = cc.jump_force;
        air_control = cc.air_control;
        ground_ray_length = cc.ground_ray_length;
        max_slope_angle = cc.max_slope_angle;
        camera_mode = cc.camera_mode;
        mouse_sensitivity = cc.mouse_sensitivity;
        pitch_min_deg = cc.pitch_min.to_degrees();
        pitch_max_deg = cc.pitch_max.to_degrees();
        camera_distance = cc.camera_distance;
        camera_height_offset = cc.camera_height_offset;
        is_grounded = cc.is_grounded;
        is_sprinting = cc.is_sprinting;
        is_crouching = cc.is_crouching;
    }

    let result = card_frame(
        ui,
        world.has::<CharacterController>(entity),
        "card_character",
        "CharacterController",
        COMP_CHARACTER,
        true,
        |ui| {
            let mut changed = false;

            // -- Movement --
            ui.label("Movement");
            changed |= slider_row(
                ui,
                "Move Speed",
                egui::Slider::new(&mut move_speed, 0.1..=50.0).logarithmic(true),
            );
            changed |= drag_value_row(
                ui,
                "Sprint Multiplier",
                &mut sprint_multiplier,
                0.01,
                Some(1.0..=5.0),
                None,
            );
            changed |= drag_value_row(
                ui,
                "Crouch Multiplier",
                &mut crouch_multiplier,
                0.01,
                Some(0.01..=1.0),
                None,
            );
            changed |= slider_row(
                ui,
                "Jump Force",
                egui::Slider::new(&mut jump_force, 0.0..=30.0),
            );
            changed |= slider_row(
                ui,
                "Air Control",
                egui::Slider::new(&mut air_control, 0.0..=1.0),
            );

            // -- Ground Detection --
            card_section(ui, "Ground Detection");
            changed |= drag_value_row(
                ui,
                "Ground Ray Length",
                &mut ground_ray_length,
                0.01,
                Some(0.01..=2.0),
                None,
            );
            changed |= slider_row(
                ui,
                "Max Slope Angle",
                egui::Slider::new(&mut max_slope_angle, 0.0..=90.0).suffix(" deg"),
            );

            // -- Camera --
            card_section(ui, "Camera");
            changed |= selectable_enum_combo(
                ui,
                "Camera Mode",
                "card_cc_camera_mode",
                &mut camera_mode,
                &[
                    (CameraMode::FirstPerson, "FirstPerson"),
                    (CameraMode::ThirdPerson, "ThirdPerson"),
                    (CameraMode::TopDown, "TopDown"),
                ],
            );
            changed |= drag_value_row(
                ui,
                "Mouse Sensitivity",
                &mut mouse_sensitivity,
                0.0001,
                Some(0.0001..=0.05),
                None,
            );
            changed |= drag_value_row(
                ui,
                "Pitch Min",
                &mut pitch_min_deg,
                0.5,
                Some(-90.0..=0.0),
                Some(" deg"),
            );
            changed |= drag_value_row(
                ui,
                "Pitch Max",
                &mut pitch_max_deg,
                0.5,
                Some(0.0..=90.0),
                Some(" deg"),
            );

            if camera_mode == CameraMode::ThirdPerson {
                changed |= slider_row(
                    ui,
                    "Camera Distance",
                    egui::Slider::new(&mut camera_distance, 1.0..=20.0),
                );
                changed |= drag_value_row(
                    ui,
                    "Camera Height Offset",
                    &mut camera_height_offset,
                    0.05,
                    Some(0.0..=5.0),
                    None,
                );
            }

            // -- Runtime State (read-only) --
            card_section(ui, "Runtime State (read-only)");
            read_only_bool_row(ui, "Grounded:", is_grounded);
            read_only_bool_row(ui, "Sprinting:", is_sprinting);
            read_only_bool_row(ui, "Crouching:", is_crouching);

            changed
        },
    );

    if result.removed {
        world.remove::<CharacterController>(entity);
    }
    if result.changed {
        if let Some(cc) = world.get_mut::<CharacterController>(entity) {
            cc.move_speed = move_speed;
            cc.sprint_multiplier = sprint_multiplier;
            cc.crouch_multiplier = crouch_multiplier;
            cc.jump_force = jump_force;
            cc.air_control = air_control;
            cc.ground_ray_length = ground_ray_length;
            cc.max_slope_angle = max_slope_angle;
            cc.camera_mode = camera_mode;
            cc.mouse_sensitivity = mouse_sensitivity;
            cc.pitch_min = pitch_min_deg.to_radians();
            cc.pitch_max = pitch_max_deg.to_radians();
            cc.camera_distance = camera_distance;
            cc.camera_height_offset = camera_height_offset;
        }
    }
}
