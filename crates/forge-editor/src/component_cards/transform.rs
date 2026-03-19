//! Transform component card (NOT removable).

use crate::component_cards::{card_body, card_header, vec3_row};
use crate::theme::COMP_TRANSFORM;
use forge_ecs::{Entity, World};
use forge_math::Transform;

/// Render the Transform component card for the given entity.
pub fn transform_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<Transform>(entity) {
        return;
    }

    // Read current values
    let mut pos = [0.0f32; 3];
    let mut rot = [0.0f32; 3];
    let mut scl = [1.0f32; 3];

    if let Some(t) = world.get::<Transform>(entity) {
        pos = [t.translation.x, t.translation.y, t.translation.z];
        let euler = t.rotation.to_euler(forge_math::EulerRot::XYZ);
        rot = [
            euler.0.to_degrees(),
            euler.1.to_degrees(),
            euler.2.to_degrees(),
        ];
        scl = [t.scale.x, t.scale.y, t.scale.z];
    }

    // Header (not removable)
    let (is_open, _action) = card_header(ui, "card_transform", "Transform", COMP_TRANSFORM, false);

    if is_open {
        let mut changed = false;
        card_body(ui, |ui| {
            changed |= vec3_row(ui, "Position", &mut pos, 0.01);
            changed |= vec3_row(ui, "Rotation", &mut rot, 0.5);
            changed |= vec3_row(ui, "Scale   ", &mut scl, 0.01);
        });

        if changed {
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.translation = forge_math::Vec3::new(pos[0], pos[1], pos[2]);
                t.rotation = forge_math::Quat::from_euler(
                    forge_math::EulerRot::XYZ,
                    rot[0].to_radians(),
                    rot[1].to_radians(),
                    rot[2].to_radians(),
                );
                t.scale = forge_math::Vec3::new(scl[0], scl[1], scl[2]);
            }
        }
    }

    ui.add_space(4.0);
}
