//! Outliner panel — UE5-style compact entity tree with search, type icons,
//! visibility toggles, and context menus.

use std::collections::HashSet;

use crate::panels::helpers::{entity_display_name, entity_type_icon, matches_search};
use crate::panels::presets::{EntityPreset, add_entity_menu_ui};
use crate::selection::SelectionState;
use crate::theme;
use crate::widgets::ui::{
    badge, empty_state, paint_hover_background, panel_title, search_box, tooltip_with_shortcut,
};
use forge_ecs::{Entity, World};
use forge_scene::EntityName;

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

    pub(crate) fn add_entity_menu_ui(&mut self, ui: &mut egui::Ui) {
        add_entity_menu_ui(ui, &mut self.add_preset);
    }

    /// Render the outliner into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui, world: &World, selection: &mut SelectionState) {
        let entities = EntityName::collect_all(world);

        // --- Panel title ---
        panel_title(ui, "Outliner");

        // --- Count / selection summary ---
        ui.horizontal(|ui| {
            ui.colored_label(theme::TEXT_SECONDARY, format!("{} actors", entities.len()));
            if selection.count() > 0 {
                ui.separator();
                ui.colored_label(theme::ACCENT, format!("{} selected", selection.count()));
            }
        });
        ui.add_space(4.0);

        // --- Search bar ---
        search_box(ui, &mut self.search_filter, "Search entities...");
        ui.add_space(4.0);

        // --- Action bar ---
        ui.horizontal(|ui| {
            ui.menu_button("+ Add", |ui| {
                self.add_entity_menu_ui(ui);
            });

            if ui.button("Clear").clicked() {
                selection.clear();
            }

            if ui
                .add_enabled(selection.primary().is_some(), egui::Button::new("Delete"))
                .clicked()
            {
                self.delete_selection_requested = true;
            }
        });

        ui.separator();

        // --- Empty scene state ---
        if entities.is_empty() {
            empty_state(
                ui,
                "📦",
                "Scene is empty",
                Some("Drag an entity from the Content Drawer to begin"),
            );
            return;
        }

        // --- Entity list ---
        egui::ScrollArea::vertical()
            .id_salt("outliner_entity_list")
            .show(ui, |ui| {
                let filter_lower = self.search_filter.to_lowercase();
                let mut any_visible = false;

                for (entity, name) in &entities {
                    if !matches_search(name, &filter_lower) {
                        continue;
                    }
                    any_visible = true;

                    let is_selected = selection.is_selected(*entity);
                    let is_hidden = self.hidden_entities.contains(entity);

                    let display_name = entity_display_name(name, *entity);

                    let (icon, icon_color) = entity_type_icon(world, *entity);

                    // Row layout: icon | name | type badge | visibility toggle
                    let row_response = ui.horizontal(|ui| {
                        ui.colored_label(icon_color, icon);

                        let label_text = if is_selected {
                            egui::RichText::new(&display_name).color(theme::TEXT_PRIMARY)
                        } else {
                            egui::RichText::new(&display_name).color(theme::TEXT_SECONDARY)
                        };

                        let name_response = ui.selectable_label(is_selected, label_text);

                        let name_response = tooltip_with_shortcut(
                            name_response,
                            "Click to select • Double-click to focus",
                            "F to frame",
                        );

                        if name_response.clicked() {
                            if ui.input(|i| i.modifiers.shift) {
                                selection.toggle(*entity);
                            } else {
                                selection.select(*entity);
                            }
                        }

                        name_response.context_menu(|ui| {
                            if ui.add_enabled(false, egui::Button::new("Rename")).clicked() {
                                ui.close();
                            }
                            if ui
                                .add_enabled(false, egui::Button::new("Duplicate"))
                                .clicked()
                            {
                                ui.close();
                            }
                            if ui.button("Delete").clicked() {
                                self.delete_entity_requested = Some(*entity);
                                ui.close();
                            }
                            if ui.add_enabled(false, egui::Button::new("Focus")).clicked() {
                                ui.close();
                            }
                        });

                        // Type badge using component theme color.
                        badge(ui, icon, icon_color);

                        // Visibility toggle (right-aligned).
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let eye_label = if is_hidden { "o" } else { "E" };
                            let eye_color = if is_hidden {
                                theme::TEXT_DISABLED
                            } else {
                                theme::TEXT_SECONDARY
                            };
                            let tooltip = if is_hidden {
                                "Show entity"
                            } else {
                                "Hide entity"
                            };
                            let eye_btn = ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(eye_label).color(eye_color),
                                    )
                                    .frame(false),
                                )
                                .on_hover_text(tooltip);
                            if eye_btn.clicked() {
                                if is_hidden {
                                    self.hidden_entities.remove(entity);
                                } else {
                                    self.hidden_entities.insert(*entity);
                                }
                            }
                        });
                    });

                    // Hover highlight using the shared helper.
                    paint_hover_background(ui, &row_response.response);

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

                // No-match state (filter excluded everything).
                if !any_visible && !self.search_filter.is_empty() {
                    empty_state(ui, "🔍", "No matching entities", None);
                }
            });
    }
}
