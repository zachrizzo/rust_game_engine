//! Placement panel — entity preset browser for spawning into the scene.

use crate::panels::helpers::{FilterTab, filter_tabs, matches_search};
use crate::panels::presets::{EntityPreset, PlacementCategory, preset_entries};
use crate::theme;
use crate::widgets::ui::{
    empty_state, paint_hover_background, panel_title, persisted_collapsing, search_box,
    subcard_frame,
};

impl FilterTab for PlacementCategory {
    fn label(&self) -> &'static str {
        PlacementCategory::label(self)
    }
}

/// Placement panel state — shown when Place mode is active.
pub struct PlacementPanel {
    pub search_filter: String,
    pub selected_category: PlacementCategory,
    pub spawn_preset: Option<EntityPreset>,
    /// Set when a drag begins on a preset button (for drag-and-drop placement).
    pub drag_started: Option<EntityPreset>,
}

impl Default for PlacementPanel {
    fn default() -> Self {
        Self {
            search_filter: String::new(),
            selected_category: PlacementCategory::All,
            spawn_preset: None,
            drag_started: None,
        }
    }
}

impl PlacementPanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        panel_title(ui, "Placement");

        filter_tabs(ui, PlacementCategory::all(), &mut self.selected_category);
        ui.add_space(6.0);

        search_box(ui, &mut self.search_filter, "Search...");
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("placement_scroll")
            .show(ui, |ui| {
                self.preset_list(ui);
            });
    }

    fn preset_list(&mut self, ui: &mut egui::Ui) {
        let presets = self.filtered_presets();

        if presets.is_empty() {
            empty_state(ui, "🔍", "No matching presets", None);
            return;
        }

        // When "All" is selected, group presets into persisted collapsing
        // sections by category so the user can collapse noisy groups.
        if self.selected_category == PlacementCategory::All {
            let categories = [
                PlacementCategory::Primitives,
                PlacementCategory::Lights,
                PlacementCategory::Gameplay,
                PlacementCategory::Environment,
            ];

            for cat in categories {
                let items: Vec<_> = presets
                    .iter()
                    .filter(|(_, _, c)| *c == cat)
                    .cloned()
                    .collect();
                if items.is_empty() {
                    continue;
                }

                let mut spawn: Option<EntityPreset> = None;
                let mut drag: Option<EntityPreset> = None;

                persisted_collapsing(
                    ui,
                    ("placement_cat", cat.label()),
                    cat.label(),
                    None,
                    true,
                    |ui| {
                        for (preset, name, category) in &items {
                            let (s, d) = Self::preset_tile(ui, *preset, name, *category);
                            if s {
                                spawn = Some(*preset);
                            }
                            if d {
                                drag = Some(*preset);
                            }
                        }
                    },
                );

                if let Some(p) = spawn {
                    self.spawn_preset = Some(p);
                }
                if let Some(p) = drag {
                    self.drag_started = Some(p);
                }
            }
        } else {
            for (preset, name, category) in &presets {
                let (spawn, drag) = Self::preset_tile(ui, *preset, name, *category);
                if spawn {
                    self.spawn_preset = Some(*preset);
                }
                if drag {
                    self.drag_started = Some(*preset);
                }
            }
        }
    }

    /// Render a single preset as a small card-like tile with hover feedback.
    ///
    /// Returns `(clicked, drag_started)`.
    fn preset_tile(
        ui: &mut egui::Ui,
        _preset: EntityPreset,
        name: &str,
        category: PlacementCategory,
    ) -> (bool, bool) {
        let cat_color = category.color();
        let mut clicked = false;
        let mut drag_started = false;

        let frame_resp = subcard_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                // Category color indicator
                let (dot_rect, _) =
                    ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.0, cat_color);

                // Clickable + draggable button spanning the rest of the row.
                let btn = egui::Button::new(
                    egui::RichText::new(name)
                        .size(12.0)
                        .color(theme::TEXT_PRIMARY),
                )
                .fill(egui::Color32::TRANSPARENT)
                .corner_radius(theme::CORNER_RADIUS)
                .min_size(egui::vec2(ui.available_width(), 22.0))
                .sense(egui::Sense::click_and_drag());

                let r = ui.add(btn);
                if r.drag_started() {
                    drag_started = true;
                }
                if r.clicked() {
                    clicked = true;
                }
            });
        });

        // Hover feedback on the tile itself.
        paint_hover_background(ui, &frame_resp.response);
        ui.add_space(2.0);

        (clicked, drag_started)
    }

    fn filtered_presets(&self) -> Vec<(EntityPreset, &'static str, PlacementCategory)> {
        let filter_lower = self.search_filter.to_lowercase();

        preset_entries()
            .iter()
            .filter(|entry| {
                let cat_match = self.selected_category == PlacementCategory::All
                    || entry.category == self.selected_category;
                let search_match = matches_search(entry.list_label, &filter_lower);
                cat_match && search_match
            })
            .map(|entry| (entry.preset, entry.list_label, entry.category))
            .collect()
    }
}
