//! Scene Hierarchy panel — tree view of entities.

use crate::selection::SelectionState;
use forge_ecs::Entity;

/// State for the scene hierarchy panel.
pub struct SceneHierarchyPanel {
    /// Search filter text.
    pub filter: String,
}

impl Default for SceneHierarchyPanel {
    fn default() -> Self {
        Self {
            filter: String::new(),
        }
    }
}

impl SceneHierarchyPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the scene hierarchy into the given egui area.
    ///
    /// Takes a list of (entity, name) pairs and the selection state.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        entities: &[(Entity, String)],
        selection: &mut SelectionState,
    ) {
        ui.label("Scene Hierarchy");
        ui.separator();

        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.text_edit_singleline(&mut self.filter);
        });

        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for (entity, name) in entities {
                if !self.filter.is_empty()
                    && !name.to_lowercase().contains(&self.filter.to_lowercase())
                {
                    continue;
                }

                let is_selected = selection.is_selected(*entity);
                let label = if name.is_empty() {
                    format!("Entity {:?}", entity)
                } else {
                    name.clone()
                };

                if ui.selectable_label(is_selected, &label).clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        selection.toggle(*entity);
                    } else {
                        selection.select(*entity);
                    }
                }
            }
        });
    }
}
