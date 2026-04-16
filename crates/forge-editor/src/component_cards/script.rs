//! Script component card (removable).

use crate::component_cards::card_frame;
use crate::theme::COMP_SCRIPT;
use crate::widgets::ui as forge_ui;
use forge_ecs::{Entity, World};
use forge_scripting::Script;

/// Render the Script component card for the given entity.
pub fn script_card_ui(ui: &mut egui::Ui, world: &mut World, entity: Entity) {
    let mut script_path = String::new();
    if let Some(script) = world.get::<Script>(entity) {
        script_path = script.path.clone();
    }

    let result = card_frame(
        ui,
        world.has::<Script>(entity),
        "card_script",
        "Script",
        COMP_SCRIPT,
        true,
        |ui| {
            let mut changed = false;
            forge_ui::labeled_row(ui, "Path", |ui| {
                changed |= ui.text_edit_singleline(&mut script_path).changed();
                if ui.small_button("Browse...").clicked() {
                    // TODO: Open file dialog to pick .rhai script
                }
            });
            changed
        },
    );

    if result.removed {
        world.remove::<Script>(entity);
    }
    if result.changed {
        if let Some(script) = world.get_mut::<Script>(entity) {
            script.path = script_path;
        }
    }
}
