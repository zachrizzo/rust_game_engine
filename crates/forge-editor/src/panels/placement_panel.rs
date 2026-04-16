//! Placement panel — entity preset browser for spawning into the scene.

use crate::panels::helpers::{FilterTab, filter_tabs, matches_search, panel_title, search_bar};
use crate::panels::presets::{EntityPreset, PlacementCategory, preset_entries};
use crate::theme;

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
        panel_title(ui, "Place Actors", 14.0);
        ui.add_space(4.0);

        filter_tabs(ui, PlacementCategory::all(), &mut self.selected_category);
        ui.add_space(6.0);

        search_bar(ui, &mut self.search_filter, "Search...");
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
            ui.colored_label(theme::TEXT_SECONDARY, "No matching presets");
            return;
        }

        let mut current_category: Option<PlacementCategory> = None;

        for (preset, name, category) in &presets {
            // Section header when category changes
            if self.selected_category == PlacementCategory::All
                && current_category != Some(*category)
            {
                if current_category.is_some() {
                    ui.add_space(6.0);
                }
                ui.label(
                    egui::RichText::new(category.label())
                        .size(theme::FONT_SMALL)
                        .color(theme::TEXT_SECONDARY)
                        .strong(),
                );
                ui.add_space(2.0);
                current_category = Some(*category);
            }

            // Preset row: colored dot + name
            let cat_color = category.color();
            let response = ui.horizontal(|ui| {
                // Category color indicator
                let (dot_rect, _) =
                    ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.0, cat_color);

                // Clickable + draggable button spanning the rest
                let btn = egui::Button::new(
                    egui::RichText::new(*name)
                        .size(12.0)
                        .color(theme::TEXT_PRIMARY),
                )
                .fill(theme::BG_CARD)
                .corner_radius(theme::CORNER_RADIUS)
                .min_size(egui::vec2(ui.available_width(), 26.0))
                .sense(egui::Sense::click_and_drag());

                ui.add(btn)
            });

            if response.inner.drag_started() {
                self.drag_started = Some(*preset);
            }

            if response.inner.clicked() {
                self.spawn_preset = Some(*preset);
            }
        }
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
