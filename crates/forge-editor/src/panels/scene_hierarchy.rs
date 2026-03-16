//! Scene Hierarchy panel — tree view of entities.

use crate::selection::SelectionState;
use forge_ecs::{Entity, QueryState, World};
use forge_scene::EntityName;

/// State for the scene hierarchy panel.
pub struct SceneHierarchyPanel {
    /// Search filter text.
    pub filter: String,
    /// Whether the user requested a new entity from the hierarchy UI.
    pub add_entity_requested: bool,
    /// Whether the user requested deleting the current selection.
    pub delete_selection_requested: bool,
    /// Whether the user requested deleting a specific entity.
    pub delete_entity_requested: Option<Entity>,
}

impl Default for SceneHierarchyPanel {
    fn default() -> Self {
        Self {
            filter: String::new(),
            add_entity_requested: false,
            delete_selection_requested: false,
            delete_entity_requested: None,
        }
    }
}

impl SceneHierarchyPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the scene hierarchy into the given egui area.
    ///
    /// Queries the World for all entities with `EntityName` and displays them
    /// as a selectable list.
    pub fn ui(&mut self, ui: &mut egui::Ui, world: &World, selection: &mut SelectionState) {
        ui.horizontal(|ui| {
            ui.label("Filter:");
            ui.text_edit_singleline(&mut self.filter);
        });

        ui.separator();

        // Query world for all named entities.
        let mut query = QueryState::<(Entity, &EntityName)>::new(world);
        let entities: Vec<(Entity, String)> = query
            .collect(world)
            .into_iter()
            .map(|(e, name)| (e, name.0.clone()))
            .collect();

        // Primary actions.
        ui.horizontal(|ui| {
            if ui.button("+ Add Entity").clicked() {
                self.add_entity_requested = true;
            }
            if ui
                .add_enabled(
                    selection.primary().is_some(),
                    egui::Button::new("Delete Selected"),
                )
                .clicked()
            {
                self.delete_selection_requested = true;
            }
        });

        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            for (entity, name) in &entities {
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

                let response = ui.selectable_label(is_selected, &label);
                if response.clicked() {
                    if ui.input(|i| i.modifiers.shift) {
                        selection.toggle(*entity);
                    } else {
                        selection.select(*entity);
                    }
                }

                // Right-click context menu per entity.
                response.context_menu(|ui| {
                    if ui.button("Delete").clicked() {
                        self.delete_entity_requested = Some(*entity);
                        ui.close();
                    }
                });
            }

            if ui.rect_contains_pointer(ui.max_rect())
                && selection.primary().is_some()
                && !ui.ctx().wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Delete))
            {
                self.delete_selection_requested = true;
            }

            if entities.is_empty() {
                ui.colored_label(egui::Color32::GRAY, "(no entities in scene)");
            }
        });
    }
}
