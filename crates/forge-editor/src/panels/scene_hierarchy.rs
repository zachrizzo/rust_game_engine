//! Scene Hierarchy panel — tree view of entities with preset spawning.

use crate::selection::SelectionState;
use forge_ecs::{Entity, QueryState, World};
use forge_scene::EntityName;

/// Preset entity types for quick spawning.
#[derive(Debug, Clone, Copy)]
pub enum EntityPreset {
    Empty,
    Cube,
    Sphere,
    Plane,
    DirectionalLight,
    PointLight,
    SpotLight,
    Camera,
    PhysicsCube,
    Player,
    SpawnPoint,
    Terrain,
    Water,
    Sky,
}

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
    /// If set, spawn this preset entity type.
    pub add_preset: Option<EntityPreset>,
}

impl Default for SceneHierarchyPanel {
    fn default() -> Self {
        Self {
            filter: String::new(),
            add_entity_requested: false,
            delete_selection_requested: false,
            delete_entity_requested: None,
            add_preset: None,
        }
    }
}

impl SceneHierarchyPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn add_entity_menu_ui(&mut self, ui: &mut egui::Ui) {
        ui.label("PRIMITIVES");
        if ui.button("Empty").clicked() {
            self.add_preset = Some(EntityPreset::Empty);
            ui.close();
        }
        if ui.button("Cube").clicked() {
            self.add_preset = Some(EntityPreset::Cube);
            ui.close();
        }
        if ui.button("Sphere").clicked() {
            self.add_preset = Some(EntityPreset::Sphere);
            ui.close();
        }
        if ui.button("Plane").clicked() {
            self.add_preset = Some(EntityPreset::Plane);
            ui.close();
        }

        ui.separator();
        ui.label("LIGHTS");
        if ui.button("Directional Light").clicked() {
            self.add_preset = Some(EntityPreset::DirectionalLight);
            ui.close();
        }
        if ui.button("Point Light").clicked() {
            self.add_preset = Some(EntityPreset::PointLight);
            ui.close();
        }
        if ui.button("Spot Light").clicked() {
            self.add_preset = Some(EntityPreset::SpotLight);
            ui.close();
        }

        ui.separator();
        ui.label("ENVIRONMENT");
        if ui.button("Terrain").clicked() {
            self.add_preset = Some(EntityPreset::Terrain);
            ui.close();
        }
        if ui.button("Water").clicked() {
            self.add_preset = Some(EntityPreset::Water);
            ui.close();
        }
        if ui.button("Sky").clicked() {
            self.add_preset = Some(EntityPreset::Sky);
            ui.close();
        }

        ui.separator();
        ui.label("GAMEPLAY");
        if ui.button("Camera").clicked() {
            self.add_preset = Some(EntityPreset::Camera);
            ui.close();
        }
        if ui.button("Player").clicked() {
            self.add_preset = Some(EntityPreset::Player);
            ui.close();
        }
        if ui.button("Spawn Point").clicked() {
            self.add_preset = Some(EntityPreset::SpawnPoint);
            ui.close();
        }
        if ui.button("Physics Cube").clicked() {
            self.add_preset = Some(EntityPreset::PhysicsCube);
            ui.close();
        }
    }

    /// Render the scene hierarchy into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui, world: &World, selection: &mut SelectionState) {
        // Query world for all named entities.
        let mut query = QueryState::<(Entity, &EntityName)>::new(world);
        let entities: Vec<(Entity, String)> = query
            .collect(world)
            .into_iter()
            .map(|(e, name)| (e, name.0.clone()))
            .collect();

        ui.horizontal(|ui| {
            ui.heading("World Outliner");
            ui.separator();
            ui.label(format!("{} actors", entities.len()));
            if selection.count() > 0 {
                ui.separator();
                ui.label(format!("{} selected", selection.count()));
            }
        });
        ui.add_space(4.0);

        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Search actors")
                .desired_width(f32::INFINITY),
        );

        ui.separator();

        ui.horizontal_wrapped(|ui| {
            ui.menu_button("Add Actor", |ui| {
                self.add_entity_menu_ui(ui);
            });

            if ui.button("Clear Selection").clicked() {
                selection.clear();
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
                ui.colored_label(egui::Color32::GRAY, "(scene is empty)");
            }
        });
    }
}
