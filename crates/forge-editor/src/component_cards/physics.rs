//! RigidBody + Collider component cards (both removable).

use crate::component_cards::{
    card_frame, checkbox_row, drag_value_row, enum_combo_row, half_height_radius_rows, vec3_row,
    RANGE_POSITIVE, RANGE_POSITIVE_NONZERO,
};
use crate::theme::COMP_PHYSICS;
use forge_ecs::{Entity, World};
use forge_physics::{Collider, ColliderShape, RigidBody, RigidBodyType};

const BODY_TYPE_VARIANTS: &[&str] = &[
    "Dynamic",
    "Fixed",
    "KinematicPosition",
    "KinematicVelocity",
];

const COLLIDER_SHAPE_VARIANTS: &[&str] = &["Ball", "Box", "Capsule", "Cylinder"];

// ---------------------------------------------------------------------------
// RigidBody card
// ---------------------------------------------------------------------------

/// Render the RigidBody component card for the given entity.
pub fn rigid_body_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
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

    let result = card_frame(
        ui,
        world.has::<RigidBody>(entity),
        "card_rigidbody",
        "RigidBody",
        COMP_PHYSICS,
        true,
        |ui| {
            let mut changed = false;
            changed |= enum_combo_row(
                ui,
                "Body Type",
                "card_rb_body_type",
                BODY_TYPE_VARIANTS,
                &mut body_type_idx,
            );
            changed |= drag_value_row(ui, "Mass", &mut mass, 0.1, RANGE_POSITIVE, None);
            changed |= drag_value_row(
                ui,
                "Linear Damping",
                &mut linear_damping,
                0.01,
                RANGE_POSITIVE,
                None,
            );
            changed |= drag_value_row(
                ui,
                "Angular Damping",
                &mut angular_damping,
                0.01,
                RANGE_POSITIVE,
                None,
            );
            changed |= drag_value_row(ui, "Gravity Scale", &mut gravity_scale, 0.01, None, None);
            changed
        },
    );

    if result.removed {
        world.remove::<RigidBody>(entity);
    }
    if result.changed {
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

// ---------------------------------------------------------------------------
// Collider card
// ---------------------------------------------------------------------------

/// Render the Collider component card for the given entity.
pub fn collider_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    let mut shape_type_idx: usize = 0;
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

    let result = card_frame(
        ui,
        world.has::<Collider>(entity),
        "card_collider",
        "Collider",
        COMP_PHYSICS,
        true,
        |ui| {
            let mut changed = false;

            changed |= enum_combo_row(
                ui,
                "Shape",
                "card_col_shape_type",
                COLLIDER_SHAPE_VARIANTS,
                &mut shape_type_idx,
            );

            match shape_type_idx {
                0 => {
                    changed |= drag_value_row(
                        ui,
                        "Radius",
                        &mut ball_radius,
                        0.01,
                        RANGE_POSITIVE_NONZERO,
                        None,
                    );
                }
                1 => {
                    changed |= vec3_row(ui, "Half Extents", &mut box_half, 0.01);
                }
                2 => {
                    changed |=
                        half_height_radius_rows(ui, &mut capsule_half_height, &mut capsule_radius);
                }
                3 => {
                    changed |= half_height_radius_rows(
                        ui,
                        &mut cylinder_half_height,
                        &mut cylinder_radius,
                    );
                }
                _ => {}
            }

            changed |= drag_value_row(
                ui,
                "Friction",
                &mut friction,
                0.01,
                RANGE_POSITIVE,
                None,
            );
            changed |= drag_value_row(
                ui,
                "Restitution",
                &mut restitution,
                0.01,
                Some(0.0..=1.0),
                None,
            );
            changed |= checkbox_row(ui, "Is Sensor", &mut is_sensor);

            changed
        },
    );

    if result.removed {
        world.remove::<Collider>(entity);
    }
    if result.changed {
        if let Some(col) = world.get_mut::<Collider>(entity) {
            col.shape = match shape_type_idx {
                0 => ColliderShape::Ball {
                    radius: ball_radius,
                },
                1 => ColliderShape::Box {
                    half_extents: forge_math::Vec3::new(box_half[0], box_half[1], box_half[2]),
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
