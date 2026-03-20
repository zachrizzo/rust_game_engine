//! Outliner panel — UE5-style compact entity tree with search, type icons,
//! visibility toggles, and context menus.

use std::collections::HashSet;

use crate::panels::scene_hierarchy::EntityPreset;
use crate::selection::SelectionState;
use crate::theme;
use forge_ecs::{Entity, QueryState, World};
use forge_physics::{CharacterController, RigidBody, SpawnPoint};
use forge_renderer::{Camera, DirectionalLight, MeshRenderer, PointLight, SpotLight};
use forge_scene::EntityName;
use forge_scripting::Script;

/// State for the UE5-style outliner panel.
pub struct OutlinerPanel {
    /// Text filter for searching entities by name.
    pub search_filter: String,
    /// Entities whose visibility has been toggled off in the editor.
    pub hidden_entities: HashSet<Entity>,
    /// If set, spawn this preset entity type.
    pub add_preset: Option<EntityPreset>,
    /// Whether the user requested deleting the current selection.
    pub delete_selection_requested: bool,
    /// Whether the user requested deleting a specific entity.
    pub delete_entity_requested: Option<Entity>,
}

impl Default for OutlinerPanel {
    fn default() -> Self {
        Self {
            search_filter: String::new(),
            hidden_entities: HashSet::new(),
            add_preset: None,
            delete_selection_requested: false,
            delete_entity_requested: None,
        }
    }
}

impl OutlinerPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reuse the add-entity menu from `SceneHierarchyPanel` style, but on our own state.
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

    /// Render the outliner into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui, world: &World, selection: &mut SelectionState) {
        // Query world for all named entities.
        let mut query = QueryState::<(Entity, &EntityName)>::new(world);
        let entities: Vec<(Entity, String)> = query
            .collect(world)
            .into_iter()
            .map(|(e, name)| (e, name.0.clone()))
            .collect();

        // --- Header ---
        ui.horizontal(|ui| {
            ui.colored_label(theme::TEXT_PRIMARY, "World Outliner");
            ui.separator();
            ui.colored_label(
                theme::TEXT_SECONDARY,
                format!("{} actors", entities.len()),
            );
            if selection.count() > 0 {
                ui.separator();
                ui.colored_label(
                    theme::ACCENT,
                    format!("{} selected", selection.count()),
                );
            }
        });
        ui.add_space(4.0);

        // --- Search bar ---
        let search_response = ui.add(
            egui::TextEdit::singleline(&mut self.search_filter)
                .hint_text("Search entities...")
                .desired_width(f32::INFINITY),
        );
        let _search_has_focus = search_response.has_focus();
        ui.add_space(2.0);

        // --- Action bar ---
        ui.horizontal(|ui| {
            ui.menu_button("+ Add", |ui| {
                self.add_entity_menu_ui(ui);
            });

            if ui.button("Clear").clicked() {
                selection.clear();
            }

            if ui
                .add_enabled(
                    selection.primary().is_some(),
                    egui::Button::new("Delete"),
                )
                .clicked()
            {
                self.delete_selection_requested = true;
            }
        });

        ui.separator();

        // --- Entity list ---
        egui::ScrollArea::vertical().id_salt("outliner_entity_list").show(ui, |ui| {
            let filter_lower = self.search_filter.to_lowercase();

            for (entity, name) in &entities {
                // Apply search filter.
                if !filter_lower.is_empty()
                    && !name.to_lowercase().contains(&filter_lower)
                {
                    continue;
                }

                let is_selected = selection.is_selected(*entity);
                let is_hidden = self.hidden_entities.contains(entity);

                let display_name = if name.is_empty() {
                    format!("Entity {:?}", entity)
                } else {
                    name.clone()
                };

                // Determine type icon and color based on components.
                let (icon, icon_color) = entity_type_icon(world, *entity);

                // Row layout: icon | name | visibility toggle
                let row_response = ui.horizontal(|ui| {
                    // Type icon
                    ui.colored_label(icon_color, icon);

                    // Entity name — selectable
                    let label_text = if is_selected {
                        egui::RichText::new(&display_name).color(theme::TEXT_PRIMARY)
                    } else {
                        egui::RichText::new(&display_name).color(theme::TEXT_SECONDARY)
                    };

                    let name_response = ui.selectable_label(is_selected, label_text);

                    if name_response.clicked() {
                        if ui.input(|i| i.modifiers.shift) {
                            selection.toggle(*entity);
                        } else {
                            selection.select(*entity);
                        }
                    }

                    // Right-click context menu.
                    name_response.context_menu(|ui| {
                        if ui
                            .add_enabled(false, egui::Button::new("Rename"))
                            .clicked()
                        {
                            // TODO: Inline rename
                            ui.close();
                        }
                        if ui
                            .add_enabled(false, egui::Button::new("Duplicate"))
                            .clicked()
                        {
                            // TODO: Duplicate entity
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            self.delete_entity_requested = Some(*entity);
                            ui.close();
                        }
                        if ui
                            .add_enabled(false, egui::Button::new("Focus"))
                            .clicked()
                        {
                            // TODO: Focus camera on entity
                            ui.close();
                        }
                    });

                    // Spacer to push visibility toggle to the right.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let eye_label = if is_hidden { "o" } else { "E" };
                        let eye_color = if is_hidden {
                            theme::TEXT_DISABLED
                        } else {
                            theme::TEXT_SECONDARY
                        };
                        let eye_btn = ui.add(
                            egui::Button::new(
                                egui::RichText::new(eye_label).color(eye_color),
                            )
                            .frame(false),
                        );
                        if eye_btn.clicked() {
                            if is_hidden {
                                self.hidden_entities.remove(entity);
                            } else {
                                self.hidden_entities.insert(*entity);
                            }
                        }
                        if eye_btn.hovered() {
                            eye_btn.on_hover_text(if is_hidden {
                                "Show entity"
                            } else {
                                "Hide entity"
                            });
                        }
                    });
                });

                // Highlight selected row background.
                if is_selected {
                    let rect = row_response.response.rect;
                    ui.painter().rect_filled(
                        rect,
                        egui::CornerRadius::same(theme::CORNER_RADIUS),
                        theme::ACCENT.linear_multiply(0.15),
                    );
                }
            }

            // Delete key support.
            if ui.rect_contains_pointer(ui.max_rect())
                && selection.primary().is_some()
                && !ui.ctx().wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Delete))
            {
                self.delete_selection_requested = true;
            }

            if entities.is_empty() {
                ui.add_space(16.0);
                ui.colored_label(theme::TEXT_DISABLED, "(scene is empty)");
            }
        });
    }
}

/// Determine the type icon and color for an entity based on its components.
fn entity_type_icon(world: &World, entity: Entity) -> (&'static str, egui::Color32) {
    // Check lights first (most visually distinct).
    if world.has::<DirectionalLight>(entity)
        || world.has::<PointLight>(entity)
        || world.has::<SpotLight>(entity)
    {
        return ("L", theme::COMP_LIGHT);
    }
    if world.has::<Camera>(entity) {
        return ("C", theme::COMP_CAMERA);
    }
    if world.has::<SpawnPoint>(entity) {
        return ("S", theme::STATUS_SUCCESS); // green "S" for Player Start
    }
    if world.has::<CharacterController>(entity) {
        return ("P", theme::COMP_CHARACTER);
    }
    if world.has::<Script>(entity) {
        return ("S", theme::COMP_SCRIPT);
    }
    if world.has::<MeshRenderer>(entity) {
        return ("M", theme::COMP_MESH);
    }
    if world.has::<RigidBody>(entity) {
        return ("R", theme::COMP_PHYSICS);
    }
    // Fallback
    ("o", theme::TEXT_SECONDARY)
}
