//! RigidBody + Collider component cards (both removable).

use crate::component_cards::{card_body, card_header, vec3_row, CardAction};
use crate::theme::COMP_PHYSICS;
use forge_ecs::{Entity, World};
use forge_physics::{Collider, ColliderShape, RigidBody, RigidBodyType};

// ---------------------------------------------------------------------------
// RigidBody card
// ---------------------------------------------------------------------------

/// Render the RigidBody component card for the given entity.
pub fn rigid_body_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<RigidBody>(entity) {
        return;
    }

    let mut body_type_idx: usize = 0;
    let mut mass = 1.0f32;
    let mut linear_damping = 0.0f32;
    let mut angular_damping = 0.0f32;
    let mut gravity_scale = 1.0f32;

    if let Some(rb) = world.get::<RigidBody>(entity) {
        body_type_idx = match rb.body_type {
            RigidBodyType::Dynamic => 0,
            RigidBodyType::Fixed => 1,
            RigidBodyType::KinematicPositionBased => 2,
            RigidBodyType::KinematicVelocityBased => 3,
        };
        mass = rb.mass;
        linear_damping = rb.linear_damping;
        angular_damping = rb.angular_damping;
        gravity_scale = rb.gravity_scale;
    }

    let (is_open, action) =
        card_header(ui, "card_rigidbody", "RigidBody", COMP_PHYSICS, true);

    if is_open {
        let mut rb_changed = false;
        card_body(ui, |ui| {
            // Body type dropdown
            let body_type_label = match body_type_idx {
                0 => "Dynamic",
                1 => "Fixed",
                2 => "KinematicPosition",
                3 => "KinematicVelocity",
                _ => "Unknown",
            };
            ui.horizontal(|ui| {
                ui.label("Body Type");
                egui::ComboBox::from_id_salt("card_rb_body_type")
                    .selected_text(body_type_label)
                    .show_ui(ui, |ui| {
                        rb_changed |= ui
                            .selectable_value(&mut body_type_idx, 0, "Dynamic")
                            .changed();
                        rb_changed |= ui
                            .selectable_value(&mut body_type_idx, 1, "Fixed")
                            .changed();
                        rb_changed |= ui
                            .selectable_value(
                                &mut body_type_idx,
                                2,
                                "KinematicPosition",
                            )
                            .changed();
                        rb_changed |= ui
                            .selectable_value(
                                &mut body_type_idx,
                                3,
                                "KinematicVelocity",
                            )
                            .changed();
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Mass");
                rb_changed |= ui
                    .add(
                        egui::DragValue::new(&mut mass)
                            .speed(0.1)
                            .range(0.0..=f32::MAX),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Linear Damping");
                rb_changed |= ui
                    .add(
                        egui::DragValue::new(&mut linear_damping)
                            .speed(0.01)
                            .range(0.0..=f32::MAX),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Angular Damping");
                rb_changed |= ui
                    .add(
                        egui::DragValue::new(&mut angular_damping)
                            .speed(0.01)
                            .range(0.0..=f32::MAX),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Gravity Scale");
                rb_changed |= ui
                    .add(egui::DragValue::new(&mut gravity_scale).speed(0.01))
                    .changed();
            });
        });

        if rb_changed {
            if let Some(rb) = world.get_mut::<RigidBody>(entity) {
                rb.body_type = match body_type_idx {
                    0 => RigidBodyType::Dynamic,
                    1 => RigidBodyType::Fixed,
                    2 => RigidBodyType::KinematicPositionBased,
                    3 => RigidBodyType::KinematicVelocityBased,
                    _ => RigidBodyType::Dynamic,
                };
                rb.mass = mass;
                rb.linear_damping = linear_damping;
                rb.angular_damping = angular_damping;
                rb.gravity_scale = gravity_scale;
            }
        }
    }

    if action == CardAction::Remove {
        world.remove::<RigidBody>(entity);
    }

    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// Collider card
// ---------------------------------------------------------------------------

/// Render the Collider component card for the given entity.
pub fn collider_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<Collider>(entity) {
        return;
    }

    let mut shape_type_idx: usize = 0; // 0=Ball, 1=Box, 2=Capsule, 3=Cylinder
    let mut ball_radius = 0.5f32;
    let mut box_half = [0.5f32; 3];
    let mut capsule_half_height = 0.5f32;
    let mut capsule_radius = 0.5f32;
    let mut cylinder_half_height = 0.5f32;
    let mut cylinder_radius = 0.5f32;
    let mut friction = 0.5f32;
    let mut restitution = 0.0f32;
    let mut is_sensor = false;

    if let Some(col) = world.get::<Collider>(entity) {
        friction = col.friction;
        restitution = col.restitution;
        is_sensor = col.is_sensor;
        match &col.shape {
            ColliderShape::Ball { radius } => {
                shape_type_idx = 0;
                ball_radius = *radius;
            }
            ColliderShape::Box { half_extents } => {
                shape_type_idx = 1;
                box_half = [half_extents.x, half_extents.y, half_extents.z];
            }
            ColliderShape::Capsule {
                half_height,
                radius,
            } => {
                shape_type_idx = 2;
                capsule_half_height = *half_height;
                capsule_radius = *radius;
            }
            ColliderShape::Cylinder {
                half_height,
                radius,
            } => {
                shape_type_idx = 3;
                cylinder_half_height = *half_height;
                cylinder_radius = *radius;
            }
        }
    }

    let (is_open, action) =
        card_header(ui, "card_collider", "Collider", COMP_PHYSICS, true);

    if is_open {
        let mut col_changed = false;
        card_body(ui, |ui| {
            // Shape type dropdown
            let shape_label = match shape_type_idx {
                0 => "Ball",
                1 => "Box",
                2 => "Capsule",
                3 => "Cylinder",
                _ => "Unknown",
            };
            ui.horizontal(|ui| {
                ui.label("Shape");
                egui::ComboBox::from_id_salt("card_col_shape_type")
                    .selected_text(shape_label)
                    .show_ui(ui, |ui| {
                        col_changed |= ui
                            .selectable_value(&mut shape_type_idx, 0, "Ball")
                            .changed();
                        col_changed |= ui
                            .selectable_value(&mut shape_type_idx, 1, "Box")
                            .changed();
                        col_changed |= ui
                            .selectable_value(&mut shape_type_idx, 2, "Capsule")
                            .changed();
                        col_changed |= ui
                            .selectable_value(&mut shape_type_idx, 3, "Cylinder")
                            .changed();
                    });
            });

            // Shape-specific parameters
            match shape_type_idx {
                0 => {
                    // Ball
                    ui.horizontal(|ui| {
                        ui.label("Radius");
                        col_changed |= ui
                            .add(
                                egui::DragValue::new(&mut ball_radius)
                                    .speed(0.01)
                                    .range(0.001..=f32::MAX),
                            )
                            .changed();
                    });
                }
                1 => {
                    // Box
                    col_changed |=
                        vec3_row(ui, "Half Extents", &mut box_half, 0.01);
                }
                2 => {
                    // Capsule
                    ui.horizontal(|ui| {
                        ui.label("Half Height");
                        col_changed |= ui
                            .add(
                                egui::DragValue::new(&mut capsule_half_height)
                                    .speed(0.01)
                                    .range(0.001..=f32::MAX),
                            )
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Radius");
                        col_changed |= ui
                            .add(
                                egui::DragValue::new(&mut capsule_radius)
                                    .speed(0.01)
                                    .range(0.001..=f32::MAX),
                            )
                            .changed();
                    });
                }
                3 => {
                    // Cylinder
                    ui.horizontal(|ui| {
                        ui.label("Half Height");
                        col_changed |= ui
                            .add(
                                egui::DragValue::new(&mut cylinder_half_height)
                                    .speed(0.01)
                                    .range(0.001..=f32::MAX),
                            )
                            .changed();
                    });
                    ui.horizontal(|ui| {
                        ui.label("Radius");
                        col_changed |= ui
                            .add(
                                egui::DragValue::new(&mut cylinder_radius)
                                    .speed(0.01)
                                    .range(0.001..=f32::MAX),
                            )
                            .changed();
                    });
                }
                _ => {}
            }

            ui.horizontal(|ui| {
                ui.label("Friction");
                col_changed |= ui
                    .add(
                        egui::DragValue::new(&mut friction)
                            .speed(0.01)
                            .range(0.0..=f32::MAX),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Restitution");
                col_changed |= ui
                    .add(
                        egui::DragValue::new(&mut restitution)
                            .speed(0.01)
                            .range(0.0..=1.0),
                    )
                    .changed();
            });
            ui.horizontal(|ui| {
                ui.label("Is Sensor");
                col_changed |= ui.checkbox(&mut is_sensor, "").changed();
            });
        });

        if col_changed {
            if let Some(col) = world.get_mut::<Collider>(entity) {
                col.shape = match shape_type_idx {
                    0 => ColliderShape::Ball {
                        radius: ball_radius,
                    },
                    1 => ColliderShape::Box {
                        half_extents: forge_math::Vec3::new(
                            box_half[0],
                            box_half[1],
                            box_half[2],
                        ),
                    },
                    2 => ColliderShape::Capsule {
                        half_height: capsule_half_height,
                        radius: capsule_radius,
                    },
                    3 => ColliderShape::Cylinder {
                        half_height: cylinder_half_height,
                        radius: cylinder_radius,
                    },
                    _ => col.shape.clone(),
                };
                col.friction = friction;
                col.restitution = restitution;
                col.is_sensor = is_sensor;
            }
        }
    }

    if action == CardAction::Remove {
        world.remove::<Collider>(entity);
    }

    ui.add_space(4.0);
}
