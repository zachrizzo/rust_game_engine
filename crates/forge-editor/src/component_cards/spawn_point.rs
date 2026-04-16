//! Spawn Point component card for the details panel.

use crate::component_cards::{card_frame, checkbox_row, label_row};
use crate::theme;
use crate::widgets::ui as forge_ui;
use forge_ecs::{Entity, World};
use forge_physics::SpawnPoint;

/// Render the SpawnPoint component card.
pub fn spawn_point_card_ui(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    player_classes: &[String],
) {
    let mut sp = match world.get::<SpawnPoint>(entity).cloned() {
        Some(sp) => sp,
        None => return,
    };

    let mut changed = false;

    let result = card_frame(
        ui,
        true, // already checked above via early return
        "card_spawn_point",
        "Spawn Point",
        theme::STATUS_SUCCESS,
        true,
        |ui| {
            changed |= checkbox_row(ui, "Is Default", &mut sp.is_default);
            changed |= label_row(ui, "Label", |ui| {
                ui.text_edit_singleline(&mut sp.label).changed()
            });

            // Player Class dropdown
            let class_is_invalid = !sp.player_class.is_empty()
                && !player_classes.iter().any(|n| n == &sp.player_class);

            forge_ui::labeled_row(ui, "Player Class", |ui| {
                let selected_text = if sp.player_class.is_empty() {
                    "(Game Mode Default)".to_string()
                } else {
                    sp.player_class.clone()
                };
                egui::ComboBox::from_id_salt("spawn_point_player_class")
                    .selected_text(&selected_text)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_label(sp.player_class.is_empty(), "(Game Mode Default)")
                            .clicked()
                        {
                            sp.player_class = String::new();
                            changed = true;
                        }
                        for name in player_classes {
                            if ui
                                .selectable_label(sp.player_class == *name, name)
                                .clicked()
                            {
                                sp.player_class = name.clone();
                                changed = true;
                            }
                        }
                    });
            });

            if class_is_invalid {
                forge_ui::hint(
                    ui,
                    &format!(
                        "Warning: player class '{}' not found",
                        sp.player_class
                    ),
                );
            }

            changed
        },
    );

    if result.removed {
        world.remove::<SpawnPoint>(entity);
        return;
    }

    if changed {
        world.insert(entity, sp);
    }
}
