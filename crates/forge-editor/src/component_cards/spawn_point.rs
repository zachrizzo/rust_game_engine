//! Spawn Point component card for the details panel.

use crate::component_cards::{card_body, card_header, CardAction};
use crate::theme;
use forge_ecs::{Entity, World};
use forge_physics::SpawnPoint;

/// Render the SpawnPoint component card.
pub fn spawn_point_card_ui(
    ui: &mut egui::Ui,
    world: &mut World,
    entity: Entity,
    player_classes: &[String],
) {
    let (is_open, action) = card_header(
        ui,
        "card_spawn_point",
        "Spawn Point",
        theme::STATUS_SUCCESS,
        true,
    );

    if action == CardAction::Remove {
        world.remove::<SpawnPoint>(entity);
        return;
    }

    if !is_open {
        return;
    }

    let mut sp = match world.get::<SpawnPoint>(entity).cloned() {
        Some(sp) => sp,
        None => return,
    };

    let mut changed = false;

    card_body(ui, |ui| {
        // Is Default checkbox
        if ui.checkbox(&mut sp.is_default, "Is Default").changed() {
            changed = true;
        }

        // Label text field
        ui.horizontal(|ui| {
            ui.label("Label");
            if ui.text_edit_singleline(&mut sp.label).changed() {
                changed = true;
            }
        });

        // Player Class dropdown
        ui.horizontal(|ui| {
            ui.label("Player Class");
            let selected_text = if sp.player_class.is_empty() {
                "(Game Mode Default)".to_string()
            } else {
                sp.player_class.clone()
            };
            egui::ComboBox::from_id_salt("spawn_point_player_class")
                .selected_text(&selected_text)
                .show_ui(ui, |ui| {
                    // Option: use game mode default
                    if ui
                        .selectable_label(
                            sp.player_class.is_empty(),
                            "(Game Mode Default)",
                        )
                        .clicked()
                    {
                        sp.player_class = String::new();
                        changed = true;
                    }
                    // Options: each available player class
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
    });

    if changed {
        world.insert(entity, sp);
    }
}
