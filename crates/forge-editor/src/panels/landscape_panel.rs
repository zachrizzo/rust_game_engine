//! Landscape panel — terrain sculpting tools and generation settings.

use crate::panels::helpers::{
    apply_deferred_delete, labeled_color_row, labeled_drag_row, labeled_slider_row,
    range_drag_row, selectable_enum_combo, themed_collapsing_header,
};
use crate::theme;
use crate::widgets::material_picker::{MaterialEntry, material_id_picker};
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
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.tool_selection(ui);
            ui.add_space(4.0);
            self.brush_settings(ui);
            ui.add_space(4.0);
            self.terrain_generation(ui);
            ui.add_space(4.0);
            self.biomes_section(ui);
            ui.add_space(4.0);
            self.ores_section(ui);
            ui.add_space(4.0);
            self.materials_section(ui);
            ui.add_space(4.0);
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
        crate::panels::helpers::panel_title(ui, "Sculpt Tools", 12.0);
        ui.add_space(2.0);

        ui.horizontal_wrapped(|ui| {
            for tool in SculptTool::all() {
                let is_active = self.active_tool == *tool;
                if crate::panels::helpers::active_toggle_button(
                    ui,
                    tool.label(),
                    is_active,
                    egui::vec2(0.0, 0.0),
                    None,
                ) {
                    self.active_tool = *tool;
                }
            }
        });
    }

    // ── Brush Settings ──────────────────────────────────────────────

    fn brush_settings(&mut self, ui: &mut egui::Ui) {
        crate::panels::helpers::panel_title(ui, "Brush Settings", 12.0);
        ui.add_space(2.0);

        labeled_slider_row(ui, "Size", egui::Slider::new(&mut self.brush_size, 1.0..=50.0));
        labeled_slider_row(
            ui,
            "Strength",
            egui::Slider::new(&mut self.brush_strength, 0.01..=1.0),
        );

        // Paint material selector — shown when the Paint tool is active.
        if self.active_tool == SculptTool::Paint && !self.settings.materials.is_empty() {
            ui.add_space(4.0);
            crate::panels::helpers::panel_title(ui, "Paint Material", 12.0);

            let mat_entries = self.material_entries();

            // Convert index-based selection to id-based for the picker.
            let mut current_id = self
                .settings
                .materials
                .get(self.paint_material_index)
                .map(|m| m.id.0)
                .unwrap_or(0);

            if material_id_picker(
                ui,
                "landscape_paint_material",
                &mut current_id,
                &mat_entries,
            ) {
                // Map the selected id back to an index.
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
    }

    // ── Terrain Generation ──────────────────────────────────────────

    fn terrain_generation(&mut self, ui: &mut egui::Ui) {
        themed_collapsing_header("Terrain Generation")
            .default_open(false)
            .show(ui, |ui| {
                // ── Voxel Settings ──────────────────────────────────────
                ui.label("Voxel Settings");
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

                ui.separator();

                // ── Generation Parameters ───────────────────────────────
                ui.label("Generation");
                ui.horizontal(|ui| {
                    ui.label("Seed");
                    let mut seed_i64 = self.settings.world_gen.seed as i64;
                    if ui
                        .add(egui::DragValue::new(&mut seed_i64).speed(1.0))
                        .changed()
                    {
                        self.settings.world_gen.seed = seed_i64.max(0) as u64;
                    }
                    if ui.button("Random").clicked() {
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

            ui.add_space(8.0);

            // ── Derived Info ────────────────────────────────────────
            egui::CollapsingHeader::new("Derived Info")
                .id_salt("landscape_derived_info")
                .default_open(false)
                .show(ui, |ui| {
                    ui.label(format!("Chunk Span: {:.1} units", 16.0));
                    ui.label(format!(
                        "Chunk Resolution: {} samples",
                        self.settings.chunk_resolution()
                    ));
                    ui.label(format!(
                        "Effective Voxel Size: {:.3}",
                        self.settings.effective_voxel_scale()
                    ));
                    ui.label(format!(
                        "Vertical Chunks: {}",
                        self.settings.vertical_chunk_count()
                    ));
                    ui.label(format!(
                        "Estimated Chunk Count: {}",
                        self.settings.estimated_chunk_count()
                    ));
                });

            ui.add_space(8.0);

            // Generate button
            let button = egui::Button::new(
                egui::RichText::new("Generate Terrain").color(theme::TEXT_PRIMARY),
            )
            .fill(theme::ACCENT);

            if ui.add_sized([ui.available_width(), 28.0], button).clicked() {
                self.generate_requested = true;
            }
        });
    }

    // ── Biomes ──────────────────────────────────────────────────────

    fn biomes_section(&mut self, ui: &mut egui::Ui) {
        themed_collapsing_header("Biomes")
            .id_salt("landscape_biomes")
            .default_open(false)
            .show(ui, |ui| {
                let mat_entries = self.material_entries();

                let mut delete_index = None;
                for (index, biome) in self.settings.world_gen.biomes.iter_mut().enumerate() {
                    ui.push_id(("landscape_biome", index), |ui| {
                        egui::CollapsingHeader::new(format!(
                            "Biome {}: {}",
                            index + 1,
                            if biome.name.is_empty() {
                                "Unnamed"
                            } else {
                                &biome.name
                            }
                        ))
                        .id_salt(("landscape_biome_header", index))
                        .default_open(index == 0)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Name");
                                ui.text_edit_singleline(&mut biome.name);
                            });
                            ui.label("Surface Material");
                            material_id_picker(
                                ui,
                                &format!("landscape_biome_{}_surface", index),
                                &mut biome.surface_material,
                                &mat_entries,
                            );
                            ui.label("Sub Surface Material");
                            material_id_picker(
                                ui,
                                &format!("landscape_biome_{}_sub_surface", index),
                                &mut biome.sub_surface_material,
                                &mat_entries,
                            );
                            labeled_slider_row(
                                ui,
                                "Tree Density",
                                egui::Slider::new(&mut biome.tree_density, 0.0..=1.0),
                            );

                            // ── Tree Settings ───────────────────────────
                            egui::CollapsingHeader::new("Tree Settings")
                                .id_salt(("landscape_tree_settings", index))
                                .default_open(false)
                                .show(ui, |ui| {
                                    let tree_config =
                                        biome.tree_config.get_or_insert_with(TreeConfig::default);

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
                                        "Trunk Base Radius",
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
                                    ui.horizontal(|ui| {
                                        ui.label("Branch Count");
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
                                        "Max Branch Depth",
                                        egui::Slider::new(
                                            &mut tree_config.max_branch_depth,
                                            0..=4,
                                        ),
                                    );

                                    // Leaf sliders
                                    labeled_slider_row(
                                        ui,
                                        "Leaf Cluster Radius",
                                        egui::Slider::new(
                                            &mut tree_config.leaf_cluster_radius,
                                            0.1..=4.0,
                                        ),
                                    );
                                    labeled_slider_row(
                                        ui,
                                        "Leaf Voxel Scale",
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
                                });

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
                        });
                    });
                }
                apply_deferred_delete(&mut self.settings.world_gen.biomes, delete_index);
                if ui.button("Add Biome").clicked() {
                    self.settings.world_gen.biomes.push(BiomeConfig::default());
                }
            });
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
                labeled_drag_row(
                    ui,
                    "Min Depth",
                    egui::DragValue::new(&mut ore.min_depth),
                );
                labeled_drag_row(
                    ui,
                    "Max Depth",
                    egui::DragValue::new(&mut ore.max_depth),
                );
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
        themed_collapsing_header("Materials")
            .id_salt("landscape_materials")
            .default_open(false)
            .show(ui, |ui| {
                let mut delete_index = None;
                for (index, material) in self.settings.materials.iter_mut().enumerate() {
                    ui.push_id(("landscape_material", index), |ui| {
                        egui::CollapsingHeader::new(material.name.clone())
                            .id_salt(("landscape_material_header", index))
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label("Name");
                                    ui.text_edit_singleline(&mut material.name);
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

                                ui.separator();
                                ui.label("PBR Properties");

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
                            });
                    });
                }

                apply_deferred_delete(&mut self.settings.materials, delete_index);

                ui.separator();
                ui.label("Add Material");
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.text_edit_singleline(&mut self.add_material_name);
                });
                labeled_color_row(ui, "Color", &mut self.add_material_color);
                if ui.button("Add Material").clicked() && !self.add_material_name.trim().is_empty()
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
            });
    }

    // ── Voxel Physics ───────────────────────────────────────────────

    fn voxel_physics_section(&mut self, ui: &mut egui::Ui) {
        themed_collapsing_header("Voxel Physics")
            .id_salt("landscape_voxel_physics")
            .default_open(false)
            .show(ui, |ui| {
                ui.checkbox(&mut self.settings.physics.enabled, "Enable Physics");

                if self.settings.physics.enabled {
                    labeled_slider_row(
                        ui,
                        "Max Evaluations/Tick",
                        egui::Slider::new(
                            &mut self.settings.physics.max_evaluations_per_tick,
                            64..=4096,
                        ),
                    );
                    labeled_slider_row(
                        ui,
                        "Max Collapses/Tick",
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
            });
    }
}
