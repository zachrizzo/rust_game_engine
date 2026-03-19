//! Script component card (removable).

use crate::component_cards::{card_body, card_header, CardAction};
use crate::theme::COMP_SCRIPT;
use forge_ecs::{Entity, World};
use forge_scripting::Script;

/// Render the Script component card for the given entity.
pub fn script_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    if !world.has::<Script>(entity) {
        return;
    }

    let mut script_path = String::new();
    if let Some(script) = world.get::<Script>(entity) {
        script_path = script.path.clone();
    }

    let (is_open, action) = card_header(ui, "card_script", "Script", COMP_SCRIPT, true);

    if is_open {
        let mut script_changed = false;
        card_body(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Path");
                script_changed |= ui.text_edit_singleline(&mut script_path).changed();
                if ui.small_button("Browse...").clicked() {
                    // TODO: Open file dialog to pick .rhai script
                }
            });
        });

        if script_changed {
            if let Some(script) = world.get_mut::<Script>(entity) {
                script.path = script_path;
            }
        }
    }

    if action == CardAction::Remove {
        world.remove::<Script>(entity);
    }

    ui.add_space(4.0);
}
