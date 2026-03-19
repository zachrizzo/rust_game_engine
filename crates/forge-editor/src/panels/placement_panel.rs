//! Placement panel — grid of entity presets to spawn.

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
}

impl Default for PlacementPanel {
    fn default() -> Self {
        Self {
            search_filter: String::new(),
            selected_category: PlacementCategory::All,
            spawn_preset: None,
        }
    }
}

impl PlacementPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the placement panel UI.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.category_tabs(ui);
            ui.add_space(4.0);
            self.search_bar(ui);
            ui.add_space(4.0);
            self.preset_grid(ui);
        });
    }

    // ── Category Tabs ───────────────────────────────────────────────

    fn category_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for category in PlacementCategory::all() {
                let is_active = self.selected_category == *category;
                let text = egui::RichText::new(category.label());

                let button = if is_active {
                    egui::Button::new(text).fill(theme::ACCENT)
                } else {
                    egui::Button::new(text).fill(theme::BG_CARD)
                };

                if ui.add(button).clicked() {
                    self.selected_category = *category;
                }
            }
        });
    }

    // ── Search Bar ──────────────────────────────────────────────────

    fn search_bar(&mut self, ui: &mut egui::Ui) {
        ui.add(
            egui::TextEdit::singleline(&mut self.search_filter)
                .hint_text("Search presets...")
                .desired_width(f32::INFINITY),
        );
    }

    // ── Preset Grid ─────────────────────────────────────────────────

    fn preset_grid(&mut self, ui: &mut egui::Ui) {
        let presets = self.filtered_presets();

        if presets.is_empty() {
            ui.colored_label(theme::TEXT_SECONDARY, "(no matching presets)");
            return;
        }

        let available_width = ui.available_width();
        let button_width = 90.0_f32;
        let columns = ((available_width / button_width) as usize).max(1);

        egui::Grid::new("placement_preset_grid")
            .num_columns(columns)
            .spacing([4.0, 4.0])
            .show(ui, |ui| {
                for (i, (preset, icon, name)) in presets.iter().enumerate() {
                    let label = format!("{}\n{}", icon, name);
                    let button = egui::Button::new(
                        egui::RichText::new(&label).size(12.0),
                    )
                    .fill(theme::BG_CARD)
                    .min_size(egui::vec2(button_width - 8.0, 48.0));

                    if ui.add(button).clicked() {
                        self.spawn_preset = Some(*preset);
                    }

                    if (i + 1) % columns == 0 {
                        ui.end_row();
                    }
                }
            });
    }

    /// Return the presets filtered by category and search text.
    fn filtered_presets(&self) -> Vec<(EntityPreset, &'static str, &'static str)> {
        let all_presets: &[(EntityPreset, &str, &str, PlacementCategory)] = &[
            // Primitives
            (EntityPreset::Cube, "[]", "Cube", PlacementCategory::Primitives),
            (EntityPreset::Sphere, "()", "Sphere", PlacementCategory::Primitives),
            (EntityPreset::Plane, "--", "Plane", PlacementCategory::Primitives),
            // Lights
            (EntityPreset::DirectionalLight, "*", "Dir Light", PlacementCategory::Lights),
            (EntityPreset::PointLight, "o", "Point Light", PlacementCategory::Lights),
            (EntityPreset::SpotLight, ">", "Spot Light", PlacementCategory::Lights),
            // Gameplay
            (EntityPreset::Camera, "[o]", "Camera", PlacementCategory::Gameplay),
            (EntityPreset::Player, "@", "Player", PlacementCategory::Gameplay),
            (EntityPreset::SpawnPoint, "+", "Spawn Point", PlacementCategory::Gameplay),
            (EntityPreset::PhysicsCube, "#", "Physics Cube", PlacementCategory::Gameplay),
            // Environment
            (EntityPreset::Terrain, "^", "Terrain", PlacementCategory::Environment),
            (EntityPreset::Water, "~", "Water", PlacementCategory::Environment),
            (EntityPreset::Sky, ".", "Sky", PlacementCategory::Environment),
        ];

        let filter_lower = self.search_filter.to_lowercase();

        all_presets
            .iter()
            .filter(|(_, _, name, category)| {
                // Category filter
                let cat_match = self.selected_category == PlacementCategory::All
                    || *category == self.selected_category;

                // Search filter
                let search_match =
                    filter_lower.is_empty() || name.to_lowercase().contains(&filter_lower);

                cat_match && search_match
            })
            .map(|(preset, icon, name, _)| (*preset, *icon, *name))
            .collect()
    }
}
