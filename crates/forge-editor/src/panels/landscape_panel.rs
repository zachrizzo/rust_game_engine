//! Landscape panel — terrain sculpting tools and generation settings.

use crate::panels::helpers::{
    apply_deferred_delete, labeled_color_row, labeled_drag_row, labeled_slider_row, range_drag_row,
    selectable_enum_combo,
};
use crate::widgets::material_picker::{MaterialEntry, material_id_picker};
use crate::widgets::ui;
use forge_terrain::voxel::config::{BiomeConfig, MeshingMode, OreConfig};
use forge_terrain::voxel::tree::{TreeConfig, TreeSpecies};
use forge_terrain::{VoxelMaterialId, VoxelWorldSettings};

/// Sculpting tool selection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SculptTool {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Paint,
    Erase,
    Noise,
}

impl SculptTool {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Raise => "Raise",
            Self::Lower => "Lower",
            Self::Smooth => "Smooth",
            Self::Flatten => "Flatten",
            Self::Paint => "Paint",
            Self::Erase => "Erase",
            Self::Noise => "Noise",
        }
    }

    pub fn all() -> &'static [SculptTool] {
        &[
            Self::Raise,
            Self::Lower,
            Self::Smooth,
            Self::Flatten,
            Self::Paint,
            Self::Erase,
            Self::Noise,
        ]
    }
}

/// Landscape panel state — shown when Landscape mode is active.
pub struct LandscapePanel {
    // ── Sculpting ───────────────────────────────────────────────────
    pub active_tool: SculptTool,
    pub brush_size: f32,
    pub brush_strength: f32,
    pub paint_material_index: usize,

    // ── Generation settings (full voxel world config) ───────────────
    pub settings: VoxelWorldSettings,
    pub generate_requested: bool,

    // ── Material editor temp state ──────────────────────────────────
    add_material_name: String,
    add_material_color: [f32; 3],
}

impl Default for LandscapePanel {
    fn default() -> Self {
        Self {
            active_tool: SculptTool::Raise,
            brush_size: 3.0,
            brush_strength: 0.5,
            paint_material_index: 0,

            settings: VoxelWorldSettings::default(),
            generate_requested: false,

            add_material_name: String::new(),
            add_material_color: [0.5, 0.5, 0.5],
        }
    }
}

impl LandscapePanel {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sync_from_settings(&mut self, settings: &VoxelWorldSettings) {
        self.settings = settings.clone();
        if self.paint_material_index >= self.settings.materials.len()
            && !self.settings.materials.is_empty()
        {
            self.paint_material_index = self.settings.materials.len() - 1;
        }
    }

    pub fn snapshot_settings(&self) -> VoxelWorldSettings {
        self.settings.clone()
    }

    /// Render the landscape panel UI.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui::panel_title(ui, "Landscape");
        ui::hint(
            ui,
            "Sculpt voxel terrain, tune generation parameters, and manage biomes, ores, and materials.",
        );
        ui.add_space(4.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            self.tool_selection(ui);
            self.brush_settings(ui);
            self.terrain_generation(ui);
            self.biomes_section(ui);
            self.ores_section(ui);
            self.materials_section(ui);
            self.voxel_physics_section(ui);
        });
    }

    // ── Helpers ──────────────────────────────────────────────────────

    /// Build a `Vec<MaterialEntry>` from the current settings for use in material pickers.
    fn material_entries(&self) -> Vec<MaterialEntry> {
        crate::panels::helpers::material_entries_from_settings(&self.settings)
    }

    // ── Tool Selection ──────────────────────────────────────────────

    fn tool_selection(&mut self, ui: &mut egui::Ui) {
        ui::persisted_collapsing(
            ui,
            "landscape_tools",
            "Sculpt Tools",
            Some("\u{1F58C}"),
            true,
            |ui| {
                ui::hint(ui, "Choose a brush to modify terrain in the viewport.");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for tool in SculptTool::all() {
                        if crate::panels::helpers::active_toggle_button(
                            ui,
                            tool.label(),
                            self.active_tool == *tool,
                            egui::vec2(0.0, 0.0),
                            None,
                        ) {
                            self.active_tool = *tool;
                        }
                    }
                });
            },
        );
    }

    // ── Brush Settings ──────────────────────────────────────────────

    fn brush_settings(&mut self, ui: &mut egui::Ui) {
        ui::persisted_collapsing(
            ui,
            "landscape_brush",
            "Brush Settings",
            Some("\u{1F3A8}"),
            true,
            |ui| {
                labeled_slider_row(
                    ui,
                    "Size",
                    egui::Slider::new(&mut self.brush_size, 1.0..=50.0),
                );
                labeled_slider_row(
                    ui,
                    "Strength",
                    egui::Slider::new(&mut self.brush_strength, 0.01..=1.0),
                );

                // Paint material selector — shown when the Paint tool is active.
                if self.active_tool == SculptTool::Paint && !self.settings.materials.is_empty() {
                    ui::divider(ui);
                    ui::section_header(ui, "Paint Material", Some("\u{1F58C}"));

                    let mat_entries = self.material_entries();

                    // Picker is id-based; convert to/from our index.
                    let mut current_id = self
                        .settings
                        .materials
                        .get(self.paint_material_index)
                        .map_or(0, |m| m.id.0);

                    if material_id_picker(
                        ui,
                        "landscape_paint_material",
                        &mut current_id,
                        &mat_entries,
                    ) {
                        if let Some(idx) = self
                            .settings
                            .materials
                            .iter()
                            .position(|m| m.id.0 == current_id)
                        {
                            self.paint_material_index = idx;
                        }
                    }
                }
            },
        );
    }

    // ── Terrain Generation ──────────────────────────────────────────

    fn terrain_generation(&mut self, ui: &mut egui::Ui) {
        ui::persisted_collapsing(
            ui,
            "landscape_terrain_generation",
            "Terrain Generation",
            Some("\u{1F30D}"),
            false,
            |ui| {
                // ── Voxel Settings ──────────────────────────────────────
                ui::section_header(ui, "Voxel World", Some("\u{1F9CA}"));
                ui::hint(
                    ui,
                    "Controls chunk size, meshing style, and streaming radius.",
                );
                ui.add_space(2.0);
                selectable_enum_combo(
                    ui,
                    "Meshing",
                    "landscape_meshing_mode",
                    &mut self.settings.meshing_mode,
                    &[
                        (MeshingMode::Blocky, "Blocks"),
                        (MeshingMode::MarchingCubes, "Marching Cubes"),
                    ],
                );
                labeled_slider_row(
                    ui,
                    "Smoothness",
                    egui::Slider::new(&mut self.settings.smoothness, 0.0..=1.0),
                );
                labeled_drag_row(
                    ui,
                    "Render Radius",
                    egui::DragValue::new(&mut self.settings.chunk_load_radius)
                        .range(0..=32)
                        .suffix(" chunks"),
                );
                labeled_slider_row(
                    ui,
                    "Voxel Size",
                    egui::Slider::new(&mut self.settings.voxel_size, 0.1..=2.0),
                );

                ui::divider(ui);

                // ── Generation Parameters ───────────────────────────────
                ui::section_header(ui, "Generation", Some("\u{2699}"));
                ui::hint(ui, "Noise parameters for heightmap and caves.");
                ui.add_space(2.0);
                ui::labeled_row(ui, "Seed", |ui| {
                    let mut seed_i64 = self.settings.world_gen.seed as i64;
                    if ui
                        .add(egui::DragValue::new(&mut seed_i64).speed(1.0))
                        .changed()
                    {
                        self.settings.world_gen.seed = seed_i64.max(0) as u64;
                    }
                    if ui::ghost_button(ui, "Random").clicked() {
                        self.settings.world_gen.seed = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|duration| duration.as_nanos() as u64)
                            .unwrap_or(42);
                    }
                });
                labeled_drag_row(
                    ui,
                    "Sea Level",
                    egui::DragValue::new(&mut self.settings.world_gen.sea_level),
                );
                labeled_slider_row(
                    ui,
                    "Base Height",
                    egui::Slider::new(&mut self.settings.world_gen.base_height, 0..=256),
                );
                labeled_slider_row(
                    ui,
                    "Height Amplitude",
                    egui::Slider::new(&mut self.settings.world_gen.height_amplitude, 0..=128),
                );
                labeled_drag_row(
                    ui,
                    "Terrain Frequency",
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_frequency)
                        .speed(0.001)
                        .range(0.001..=1.0),
                );
                labeled_drag_row(
                    ui,
                    "Terrain Octaves",
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_octaves)
                        .range(1..=12),
                );
                labeled_drag_row(
                    ui,
                    "Lacunarity",
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_lacunarity)
                        .speed(0.05)
                        .range(1.0..=6.0),
                );
                labeled_drag_row(
                    ui,
                    "Persistence",
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_persistence)
                        .speed(0.01)
                        .range(0.0..=1.0),
                );
                labeled_drag_row(
                    ui,
                    "Cave Frequency",
                    egui::DragValue::new(&mut self.settings.world_gen.cave_frequency)
                        .speed(0.001)
                        .range(0.0..=1.0),
                );
                labeled_slider_row(
                    ui,
                    "Cave Threshold",
                    egui::Slider::new(&mut self.settings.world_gen.cave_threshold, 0.0..=1.0),
                );

                ui.add_space(6.0);

                // ── Derived Info ────────────────────────────────────────
                ui::persisted_collapsing(
                    ui,
                    "landscape_derived_info",
                    "Derived Info",
                    Some("\u{1F4CA}"),
                    false,
                    |ui| {
                        ui::labeled_row(ui, "Chunk Span", |ui| {
                            ui.label(format!("{:.1} units", 16.0))
                        });
                        ui::labeled_row(ui, "Chunk Res", |ui| {
                            ui.label(format!("{} samples", self.settings.chunk_resolution()))
                        });
                        ui::labeled_row(ui, "Voxel Scale", |ui| {
                            ui.label(format!("{:.3}", self.settings.effective_voxel_scale()))
                        });
                        ui::labeled_row(ui, "Vertical Chunks", |ui| {
                            ui.label(format!("{}", self.settings.vertical_chunk_count()))
                        });
                        ui::labeled_row(ui, "Est. Chunk Count", |ui| {
                            ui.label(format!("{}", self.settings.estimated_chunk_count()))
                        });
                    },
                );

                ui.add_space(6.0);

                // Generate button
                ui.horizontal(|ui| {
                    let btn = ui::primary_button(ui, "Generate Terrain");
                    if btn.clicked() {
                        self.generate_requested = true;
                    }
                });
            },
        );
    }

    // ── Biomes ──────────────────────────────────────────────────────

    fn biomes_section(&mut self, ui: &mut egui::Ui) {
        ui::persisted_collapsing(
            ui,
            "landscape_biomes",
            "Biomes",
            Some("\u{1F332}"),
            false,
            |ui| {
                let mat_entries = self.material_entries();

                if self.settings.world_gen.biomes.is_empty() {
                    ui::hint(ui, "No biomes defined. Add one to vary terrain.");
                    ui.add_space(4.0);
                }

                let mut delete_index = None;
                for (index, biome) in self.settings.world_gen.biomes.iter_mut().enumerate() {
                    ui.push_id(("landscape_biome", index), |ui| {
                        let display_name = if biome.name.is_empty() {
                            "Unnamed"
                        } else {
                            &biome.name
                        };
                        let title = format!("Biome {}: {}", index + 1, display_name);
                        ui::persisted_collapsing(
                            ui,
                            ("landscape_biome_header", index),
                            &title,
                            Some("\u{1F33F}"),
                            index == 0,
                            |ui| {
                                ui::labeled_row(ui, "Name", |ui| {
                                    ui.text_edit_singleline(&mut biome.name)
                                });
                                ui::labeled_row(ui, "Surface Mat", |ui| {
                                    material_id_picker(
                                        ui,
                                        &format!("landscape_biome_{}_surface", index),
                                        &mut biome.surface_material,
                                        &mat_entries,
                                    );
                                    ui.label("")
                                });
                                ui::labeled_row(ui, "Sub-Surface Mat", |ui| {
                                    material_id_picker(
                                        ui,
                                        &format!("landscape_biome_{}_sub_surface", index),
                                        &mut biome.sub_surface_material,
                                        &mat_entries,
                                    );
                                    ui.label("")
                                });
                                labeled_slider_row(
                                    ui,
                                    "Tree Density",
                                    egui::Slider::new(&mut biome.tree_density, 0.0..=1.0),
                                );

                                // ── Tree Settings ───────────────────────────
                                ui::persisted_collapsing(
                                    ui,
                                    ("landscape_tree_settings", index),
                                    "Tree Settings",
                                    Some("\u{1F333}"),
                                    false,
                                    |ui| {
                                        let tree_config = biome
                                            .tree_config
                                            .get_or_insert_with(TreeConfig::default);

                                        // Species dropdown
                                        selectable_enum_combo(
                                            ui,
                                            "Species",
                                            &format!("landscape_tree_species_{}", index),
                                            &mut tree_config.species,
                                            &[
                                                (TreeSpecies::Oak, "Oak"),
                                                (TreeSpecies::Pine, "Pine"),
                                                (TreeSpecies::Birch, "Birch"),
                                                (TreeSpecies::Willow, "Willow"),
                                                (TreeSpecies::Custom, "Custom"),
                                            ],
                                        );

                                        // Trunk sliders
                                        range_drag_row(
                                            ui,
                                            "Trunk Height",
                                            &mut tree_config.trunk_height,
                                            0.1,
                                            None,
                                        );
                                        labeled_slider_row(
                                            ui,
                                            "Trunk Radius",
                                            egui::Slider::new(
                                                &mut tree_config.trunk_base_radius,
                                                0.1..=2.0,
                                            ),
                                        );
                                        labeled_slider_row(
                                            ui,
                                            "Root Flare",
                                            egui::Slider::new(
                                                &mut tree_config.root_flare_radius,
                                                0.0..=1.0,
                                            ),
                                        );

                                        // Branch sliders
                                        ui::labeled_row(ui, "Branch Count", |ui| {
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut tree_config.primary_branch_count[0],
                                                    )
                                                    .prefix("min: "),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut tree_config.primary_branch_count[1],
                                                    )
                                                    .prefix("max: "),
                                                );
                                            })
                                            .response
                                        });
                                        range_drag_row(
                                            ui,
                                            "Branch Angle",
                                            &mut tree_config.branch_angle,
                                            1.0,
                                            Some("\u{00b0}"),
                                        );
                                        range_drag_row(
                                            ui,
                                            "Branch Length",
                                            &mut tree_config.branch_length,
                                            0.1,
                                            None,
                                        );
                                        labeled_slider_row(
                                            ui,
                                            "Max Depth",
                                            egui::Slider::new(
                                                &mut tree_config.max_branch_depth,
                                                0..=4,
                                            ),
                                        );

                                        // Leaf sliders
                                        labeled_slider_row(
                                            ui,
                                            "Leaf Radius",
                                            egui::Slider::new(
                                                &mut tree_config.leaf_cluster_radius,
                                                0.1..=4.0,
                                            ),
                                        );
                                        labeled_slider_row(
                                            ui,
                                            "Leaf Scale",
                                            egui::Slider::new(
                                                &mut tree_config.leaf_voxel_scale,
                                                0.1..=1.0,
                                            ),
                                        );
                                        range_drag_row(
                                            ui,
                                            "Scale Range",
                                            &mut tree_config.scale_range,
                                            0.05,
                                            None,
                                        );
                                    },
                                );

                                labeled_slider_row(
                                    ui,
                                    "Min Height",
                                    egui::Slider::new(&mut biome.min_height, 0.0..=1.0),
                                );
                                labeled_slider_row(
                                    ui,
                                    "Max Height",
                                    egui::Slider::new(&mut biome.max_height, 0.0..=1.0),
                                );
                                if crate::panels::helpers::danger_button(ui, "Delete Biome") {
                                    delete_index = Some(index);
                                }
                            },
                        );
                    });
                }
                apply_deferred_delete(&mut self.settings.world_gen.biomes, delete_index);
                if ui::ghost_button(ui, "+ Add Biome").clicked() {
                    self.settings.world_gen.biomes.push(BiomeConfig::default());
                }
            },
        );
    }

    // ── Ores ────────────────────────────────────────────────────────

    fn ores_section(&mut self, ui: &mut egui::Ui) {
        let mat_entries = self.material_entries();
        crate::panels::helpers::editable_list_section(
            ui,
            "Ores",
            "landscape_ores",
            &mut self.settings.world_gen.ores,
            |index, _ore| format!("Ore {}", index + 1),
            |ui, index, ore| {
                ui.label("Material");
                material_id_picker(
                    ui,
                    &format!("landscape_ore_{}_material", index),
                    &mut ore.material_id,
                    &mat_entries,
                );
                labeled_drag_row(ui, "Min Depth", egui::DragValue::new(&mut ore.min_depth));
                labeled_drag_row(ui, "Max Depth", egui::DragValue::new(&mut ore.max_depth));
                labeled_drag_row(
                    ui,
                    "Vein Size",
                    egui::DragValue::new(&mut ore.vein_size)
                        .speed(0.01)
                        .range(0.0..=1.0),
                );
                labeled_drag_row(
                    ui,
                    "Frequency",
                    egui::DragValue::new(&mut ore.frequency)
                        .speed(0.01)
                        .range(0.0..=2.0),
                );
                labeled_slider_row(
                    ui,
                    "Threshold",
                    egui::Slider::new(&mut ore.threshold, 0.0..=1.0),
                );
            },
            "Delete Ore",
            "Add Ore",
            || OreConfig {
                material_id: VoxelMaterialId::STONE.0,
                min_depth: 0,
                max_depth: 32,
                vein_size: 0.05,
                frequency: 0.1,
                threshold: 0.75,
            },
        );
    }

    // ── Materials ───────────────────────────────────────────────────

    fn materials_section(&mut self, ui: &mut egui::Ui) {
        ui::persisted_collapsing(
            ui,
            "landscape_materials",
            "Materials",
            Some("\u{1F3AF}"),
            false,
            |ui| {
                if self.settings.materials.is_empty() {
                    ui::hint(
                        ui,
                        "No voxel materials defined yet. Add one below to start painting.",
                    );
                    ui.add_space(4.0);
                }

                let mut delete_index = None;
                for (index, material) in self.settings.materials.iter_mut().enumerate() {
                    ui.push_id(("landscape_material", index), |ui| {
                        let name = material.name.clone();
                        ui::persisted_collapsing(
                            ui,
                            ("landscape_material_header", index),
                            &name,
                            Some("\u{1F9F1}"),
                            false,
                            |ui| {
                                ui::labeled_row(ui, "Name", |ui| {
                                    ui.text_edit_singleline(&mut material.name)
                                });
                                labeled_color_row(ui, "Color", &mut material.color);
                                labeled_drag_row(
                                    ui,
                                    "Hardness",
                                    egui::DragValue::new(&mut material.hardness)
                                        .speed(0.1)
                                        .range(0.0..=10.0),
                                );
                                labeled_slider_row(
                                    ui,
                                    "Rarity",
                                    egui::Slider::new(&mut material.rarity, 0.0..=1.0),
                                );
                                ui.checkbox(&mut material.emissive, "Emissive");
                                ui.checkbox(&mut material.transparent, "Transparent");

                                ui::divider(ui);
                                ui::section_header(ui, "PBR Properties", Some("\u{2728}"));

                                labeled_slider_row(
                                    ui,
                                    "Roughness",
                                    egui::Slider::new(&mut material.roughness, 0.0..=1.0),
                                );
                                labeled_slider_row(
                                    ui,
                                    "Metallic",
                                    egui::Slider::new(&mut material.metallic, 0.0..=1.0),
                                );
                                labeled_drag_row(
                                    ui,
                                    "Texture Scale",
                                    egui::DragValue::new(&mut material.texture_scale)
                                        .speed(0.1)
                                        .range(0.01..=10.0),
                                );

                                if crate::panels::helpers::danger_button(ui, "Delete Material") {
                                    delete_index = Some(index);
                                }
                            },
                        );
                    });
                }

                apply_deferred_delete(&mut self.settings.materials, delete_index);

                ui::divider(ui);
                ui::section_header(ui, "Add Material", Some("\u{2795}"));
                ui::labeled_row(ui, "Name", |ui| {
                    ui.text_edit_singleline(&mut self.add_material_name)
                });
                labeled_color_row(ui, "Color", &mut self.add_material_color);
                if ui::ghost_button(ui, "+ Add Material").clicked()
                    && !self.add_material_name.trim().is_empty()
                {
                    let next_id =
                        crate::panels::helpers::next_material_id(&self.settings.materials);
                    let mut mat = crate::panels::helpers::default_voxel_material(next_id);
                    mat.name = self.add_material_name.trim().to_string();
                    mat.color = self.add_material_color;
                    self.settings.materials.push(mat);
                    self.add_material_name.clear();
                    self.add_material_color = [0.5, 0.5, 0.5];
                }
            },
        );
    }

    // ── Voxel Physics ───────────────────────────────────────────────

    fn voxel_physics_section(&mut self, ui: &mut egui::Ui) {
        ui::persisted_collapsing(
            ui,
            "landscape_voxel_physics",
            "Voxel Physics",
            Some("\u{1F9EA}"),
            false,
            |ui| {
                ui.checkbox(&mut self.settings.physics.enabled, "Enable Physics");

                if self.settings.physics.enabled {
                    ui::hint(ui, "Limits control simulation cost per tick.");
                    ui.add_space(2.0);
                    labeled_slider_row(
                        ui,
                        "Max Evals/Tick",
                        egui::Slider::new(
                            &mut self.settings.physics.max_evaluations_per_tick,
                            64..=4096,
                        ),
                    );
                    labeled_slider_row(
                        ui,
                        "Max Collapses",
                        egui::Slider::new(
                            &mut self.settings.physics.max_collapses_per_tick,
                            8..=512,
                        ),
                    );
                    labeled_slider_row(
                        ui,
                        "Tick Interval",
                        egui::Slider::new(&mut self.settings.physics.tick_interval, 1..=10),
                    );
                    ui.checkbox(
                        &mut self.settings.physics.validate_tree_placement,
                        "Validate Tree Placement",
                    );
                }
            },
        );
    }
}
