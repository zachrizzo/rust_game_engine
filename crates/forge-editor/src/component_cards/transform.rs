//! Transform component card (NOT removable).

use crate::command::{TransformCommand, UndoStack};
use crate::component_cards::{card_frame, vec3_row_with_commit};
use crate::theme::COMP_TRANSFORM;
use forge_ecs::{Entity, World};
use forge_math::Transform;

/// Render the Transform component card for the given entity.
///
/// Live-applies position/rotation/scale edits while the user drags each axis
/// so the viewport stays in sync, and pushes a single [`TransformCommand`]
/// onto `undo_stack` when the drag commits (pointer release or text-field
/// focus loss). That gives one undo entry per user-visible edit instead of
/// one per frame.
pub fn transform_card_ui(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    undo_stack: &mut UndoStack,
    edit_snapshot: &mut Option<(Entity, Transform)>,
) {
    let mut pos = [0.0f32; 3];
    let mut rot = [0.0f32; 3];
    let mut scl = [1.0f32; 3];

    let current_transform = world.get::<Transform>(entity).copied();

    if let Some(t) = current_transform {
        pos = [t.translation.x, t.translation.y, t.translation.z];
        let euler = t.rotation.to_euler(forge_math::EulerRot::XYZ);
        rot = [
            euler.0.to_degrees(),
            euler.1.to_degrees(),
            euler.2.to_degrees(),
        ];
        scl = [t.scale.x, t.scale.y, t.scale.z];
    }

    let mut started = false;
    let mut committed = false;
    let result = card_frame(
        ui,
        world.has::<Transform>(entity),
        "card_transform",
        "Transform",
        COMP_TRANSFORM,
        false,
        |ui| {
            let rows = [
                vec3_row_with_commit(ui, "Position", &mut pos, 0.01),
                vec3_row_with_commit(ui, "Rotation", &mut rot, 0.5),
                vec3_row_with_commit(ui, "Scale   ", &mut scl, 0.01),
            ];
            started = rows.iter().any(|r| r.started);
            committed = rows.iter().any(|r| r.committed);
            rows.iter().any(|r| r.changed)
        },
    );

    // Capture a pre-edit snapshot the first time this entity starts an edit
    // (subsequent `started` events within the same drag keep the original).
    if started {
        let already_snapshotted = matches!(edit_snapshot, Some((e, _)) if *e == entity);
        if !already_snapshotted {
            if let Some(transform) = current_transform {
                *edit_snapshot = Some((entity, transform));
            }
        }
    }

    if result.changed {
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

    // Record the edit on commit so undo collapses an entire drag into one step.
    if committed {
        let old_transform = edit_snapshot
            .take()
            .filter(|(e, _)| *e == entity)
            .map(|(_, t)| t)
            .or(current_transform);
        if let (Some(old), Some(new)) = (old_transform, world.get::<Transform>(entity).copied()) {
            if old != new {
                undo_stack.push_executed(Box::new(
                    TransformCommand::new(entity, old, new).with_description("Edit transform"),
                ));
            }
        }
    }
}
