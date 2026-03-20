//! Placement panel — entity preset browser for spawning into the scene.

use crate::panels::scene_hierarchy::EntityPreset;
use crate::theme;

/// Placement category filter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlacementCategory {
    All,
    Primitives,
    Lights,
    Gameplay,
    Environment,
}

impl PlacementCategory {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Primitives => "Primitives",
            Self::Lights => "Lights",
            Self::Gameplay => "Gameplay",
            Self::Environment => "Environment",
        }
    }

    pub fn color(&self) -> egui::Color32 {
        match self {
            Self::All => theme::TEXT_SECONDARY,
            Self::Primitives => theme::COMP_MESH,
            Self::Lights => theme::COMP_LIGHT,
            Self::Gameplay => theme::COMP_CHARACTER,
            Self::Environment => theme::STATUS_SUCCESS,
        }
    }

    pub fn all() -> &'static [PlacementCategory] {
        &[
            Self::All,
            Self::Primitives,
            Self::Lights,
            Self::Gameplay,
            Self::Environment,
        ]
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
        ui.label(
            egui::RichText::new("Place Actors")
                .size(14.0)
                .color(theme::TEXT_PRIMARY)
                .strong(),
        );
        ui.add_space(4.0);

        self.category_tabs(ui);
        ui.add_space(6.0);

        ui.add(
            egui::TextEdit::singleline(&mut self.search_filter)
                .hint_text("Search...")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);

        egui::ScrollArea::vertical()
            .id_salt("placement_scroll")
            .show(ui, |ui| {
                self.preset_list(ui);
            });
    }

    fn category_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for category in PlacementCategory::all() {
                let is_active = self.selected_category == *category;
                let text_color = if is_active {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_SECONDARY
                };
                let bg = if is_active {
                    theme::ACCENT
                } else {
                    egui::Color32::TRANSPARENT
                };

                let button = egui::Button::new(
                    egui::RichText::new(category.label())
                        .size(11.0)
                        .color(text_color),
                )
                .fill(bg)
                .corner_radius(theme::CORNER_RADIUS)
                .min_size(egui::vec2(0.0, 22.0));

                if ui.add(button).clicked() {
                    self.selected_category = *category;
                }
            }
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
                        .size(10.0)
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

            // Start drag-and-drop on drag detection
            if response.inner.drag_started() {
                self.drag_started = Some(*preset);
            }

            // Click-to-spawn for simple clicks (no drag)
            if response.inner.clicked() {
                self.spawn_preset = Some(*preset);
            }
        }
    }

    fn filtered_presets(&self) -> Vec<(EntityPreset, &'static str, PlacementCategory)> {
        let all_presets: &[(EntityPreset, &str, PlacementCategory)] = &[
            // Primitives
            (EntityPreset::Empty, "Empty Actor", PlacementCategory::Primitives),
            (EntityPreset::Cube, "Cube", PlacementCategory::Primitives),
            (EntityPreset::Sphere, "Sphere", PlacementCategory::Primitives),
            (EntityPreset::Plane, "Plane", PlacementCategory::Primitives),
            // Lights
            (EntityPreset::DirectionalLight, "Directional Light", PlacementCategory::Lights),
            (EntityPreset::PointLight, "Point Light", PlacementCategory::Lights),
            (EntityPreset::SpotLight, "Spot Light", PlacementCategory::Lights),
            // Gameplay
            (EntityPreset::Camera, "Camera", PlacementCategory::Gameplay),
            (EntityPreset::Player, "Player", PlacementCategory::Gameplay),
            (EntityPreset::SpawnPoint, "Player Start", PlacementCategory::Gameplay),
            (EntityPreset::PhysicsCube, "Physics Cube", PlacementCategory::Gameplay),
            // Environment
            (EntityPreset::Terrain, "Terrain", PlacementCategory::Environment),
            (EntityPreset::Water, "Water", PlacementCategory::Environment),
            (EntityPreset::Sky, "Sky", PlacementCategory::Environment),
        ];

        let filter_lower = self.search_filter.to_lowercase();

        all_presets
            .iter()
            .filter(|(_, name, category)| {
                let cat_match = self.selected_category == PlacementCategory::All
                    || *category == self.selected_category;
                let search_match =
                    filter_lower.is_empty() || name.to_lowercase().contains(&filter_lower);
                cat_match && search_match
            })
            .map(|(preset, name, cat)| (*preset, *name, *cat))
            .collect()
    }
}
