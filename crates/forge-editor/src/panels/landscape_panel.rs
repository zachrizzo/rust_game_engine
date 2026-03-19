//! Landscape panel — terrain sculpting tools and generation settings.

use crate::theme;
use crate::widgets::material_picker::{material_id_picker, MaterialEntry};
use forge_terrain::voxel::config::{BiomeConfig, MeshingMode, OreConfig};
use forge_terrain::voxel::tree::{TreeConfig, TreeSpecies};
use forge_terrain::{VoxelMaterial, VoxelMaterialId, VoxelWorldSettings};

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
        self.settings
            .materials
            .iter()
            .map(|m| MaterialEntry {
                name: m.name.clone(),
                color: m.color,
                id: m.id.0,
            })
            .collect()
    }

    // ── Tool Selection ──────────────────────────────────────────────

    fn tool_selection(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Sculpt Tools").color(theme::TEXT_PRIMARY));
        ui.add_space(2.0);

        ui.horizontal_wrapped(|ui| {
            for tool in SculptTool::all() {
                let is_active = self.active_tool == *tool;
                let text = egui::RichText::new(tool.label());

                let button = if is_active {
                    egui::Button::new(text).fill(theme::ACCENT)
                } else {
                    egui::Button::new(text).fill(theme::BG_CARD)
                };

                if ui.add(button).clicked() {
                    self.active_tool = *tool;
                }
            }
        });
    }

    // ── Brush Settings ──────────────────────────────────────────────

    fn brush_settings(&mut self, ui: &mut egui::Ui) {
        ui.label(egui::RichText::new("Brush Settings").color(theme::TEXT_PRIMARY));
        ui.add_space(2.0);

        ui.horizontal(|ui| {
            ui.label("Size");
            ui.add(egui::Slider::new(&mut self.brush_size, 1.0..=50.0));
        });
        ui.horizontal(|ui| {
            ui.label("Strength");
            ui.add(egui::Slider::new(&mut self.brush_strength, 0.01..=1.0));
        });

        // Paint material selector — shown when the Paint tool is active.
        if self.active_tool == SculptTool::Paint && !self.settings.materials.is_empty() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Paint Material").color(theme::TEXT_PRIMARY));

            let mat_entries = self.material_entries();

            // Convert index-based selection to id-based for the picker.
            let mut current_id = self
                .settings
                .materials
                .get(self.paint_material_index)
                .map(|m| m.id.0)
                .unwrap_or(0);

            if material_id_picker(ui, "landscape_paint_material", &mut current_id, &mat_entries) {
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
        let header = egui::CollapsingHeader::new(
            egui::RichText::new("Terrain Generation").color(theme::TEXT_PRIMARY),
        )
        .default_open(false);

        header.show(ui, |ui| {
            // ── Voxel Settings ──────────────────────────────────────
            ui.label("Voxel Settings");
            ui.horizontal(|ui| {
                ui.label("Meshing");
                egui::ComboBox::from_id_salt("landscape_meshing_mode")
                    .selected_text(match self.settings.meshing_mode {
                        MeshingMode::Blocky => "Blocks",
                        MeshingMode::MarchingCubes => "Marching Cubes",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.settings.meshing_mode,
                            MeshingMode::Blocky,
                            "Blocks",
                        );
                        ui.selectable_value(
                            &mut self.settings.meshing_mode,
                            MeshingMode::MarchingCubes,
                            "Marching Cubes",
                        );
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Smoothness");
                ui.add(egui::Slider::new(&mut self.settings.smoothness, 0.0..=1.0));
            });
            ui.horizontal(|ui| {
                ui.label("Render Radius");
                ui.add(
                    egui::DragValue::new(&mut self.settings.chunk_load_radius)
                        .range(0..=32)
                        .suffix(" chunks"),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Voxel Size");
                ui.add(egui::Slider::new(&mut self.settings.voxel_size, 0.1..=2.0));
            });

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
            ui.horizontal(|ui| {
                ui.label("Sea Level");
                ui.add(egui::DragValue::new(&mut self.settings.world_gen.sea_level));
            });
            ui.horizontal(|ui| {
                ui.label("Base Height");
                ui.add(egui::Slider::new(
                    &mut self.settings.world_gen.base_height,
                    0..=256,
                ));
            });
            ui.horizontal(|ui| {
                ui.label("Height Amplitude");
                ui.add(egui::Slider::new(
                    &mut self.settings.world_gen.height_amplitude,
                    0..=128,
                ));
            });
            ui.horizontal(|ui| {
                ui.label("Terrain Frequency");
                ui.add(
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_frequency)
                        .speed(0.001)
                        .range(0.001..=1.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Terrain Octaves");
                ui.add(
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_octaves)
                        .range(1..=12),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Lacunarity");
                ui.add(
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_lacunarity)
                        .speed(0.05)
                        .range(1.0..=6.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Persistence");
                ui.add(
                    egui::DragValue::new(&mut self.settings.world_gen.terrain_persistence)
                        .speed(0.01)
                        .range(0.0..=1.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Cave Frequency");
                ui.add(
                    egui::DragValue::new(&mut self.settings.world_gen.cave_frequency)
                        .speed(0.001)
                        .range(0.0..=1.0),
                );
            });
            ui.horizontal(|ui| {
                ui.label("Cave Threshold");
                ui.add(egui::Slider::new(
                    &mut self.settings.world_gen.cave_threshold,
                    0.0..=1.0,
                ));
            });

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
        egui::CollapsingHeader::new(
            egui::RichText::new("Biomes").color(theme::TEXT_PRIMARY),
        )
        .id_salt("landscape_biomes")
        .default_open(false)
        .show(ui, |ui| {
            // Build material entries before mutably iterating biomes to avoid
            // borrow conflicts (materials and biomes are different fields).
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
                        ui.horizontal(|ui| {
                            ui.label("Surface Material");
                        });
                        material_id_picker(
                            ui,
                            &format!("landscape_biome_{}_surface", index),
                            &mut biome.surface_material,
                            &mat_entries,
                        );
                        ui.horizontal(|ui| {
                            ui.label("Sub Surface Material");
                        });
                        material_id_picker(
                            ui,
                            &format!("landscape_biome_{}_sub_surface", index),
                            &mut biome.sub_surface_material,
                            &mat_entries,
                        );
                        ui.horizontal(|ui| {
                            ui.label("Tree Density");
                            ui.add(egui::Slider::new(&mut biome.tree_density, 0.0..=1.0));
                        });

                        // ── Tree Settings ───────────────────────────
                        egui::CollapsingHeader::new("Tree Settings")
                            .id_salt(("landscape_tree_settings", index))
                            .default_open(false)
                            .show(ui, |ui| {
                                let tree_config = biome
                                    .tree_config
                                    .get_or_insert_with(TreeConfig::default);

                                // Species dropdown
                                ui.horizontal(|ui| {
                                    ui.label("Species");
                                    egui::ComboBox::from_id_salt((
                                        "landscape_tree_species",
                                        index,
                                    ))
                                    .selected_text(format!("{:?}", tree_config.species))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut tree_config.species,
                                            TreeSpecies::Oak,
                                            "Oak",
                                        );
                                        ui.selectable_value(
                                            &mut tree_config.species,
                                            TreeSpecies::Pine,
                                            "Pine",
                                        );
                                        ui.selectable_value(
                                            &mut tree_config.species,
                                            TreeSpecies::Birch,
                                            "Birch",
                                        );
                                        ui.selectable_value(
                                            &mut tree_config.species,
                                            TreeSpecies::Willow,
                                            "Willow",
                                        );
                                        ui.selectable_value(
                                            &mut tree_config.species,
                                            TreeSpecies::Custom,
                                            "Custom",
                                        );
                                    });
                                });

                                // Trunk sliders
                                ui.horizontal(|ui| {
                                    ui.label("Trunk Height");
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.trunk_height[0],
                                        )
                                        .speed(0.1)
                                        .prefix("min: "),
                                    );
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.trunk_height[1],
                                        )
                                        .speed(0.1)
                                        .prefix("max: "),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Trunk Base Radius");
                                    ui.add(egui::Slider::new(
                                        &mut tree_config.trunk_base_radius,
                                        0.1..=2.0,
                                    ));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Root Flare");
                                    ui.add(egui::Slider::new(
                                        &mut tree_config.root_flare_radius,
                                        0.0..=1.0,
                                    ));
                                });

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
                                ui.horizontal(|ui| {
                                    ui.label("Branch Angle");
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.branch_angle[0],
                                        )
                                        .speed(1.0)
                                        .prefix("min: ")
                                        .suffix("\u{00b0}"),
                                    );
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.branch_angle[1],
                                        )
                                        .speed(1.0)
                                        .prefix("max: ")
                                        .suffix("\u{00b0}"),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Branch Length");
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.branch_length[0],
                                        )
                                        .speed(0.1)
                                        .prefix("min: "),
                                    );
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.branch_length[1],
                                        )
                                        .speed(0.1)
                                        .prefix("max: "),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Max Branch Depth");
                                    ui.add(egui::Slider::new(
                                        &mut tree_config.max_branch_depth,
                                        0..=4,
                                    ));
                                });

                                // Leaf sliders
                                ui.horizontal(|ui| {
                                    ui.label("Leaf Cluster Radius");
                                    ui.add(egui::Slider::new(
                                        &mut tree_config.leaf_cluster_radius,
                                        0.1..=4.0,
                                    ));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Leaf Voxel Scale");
                                    ui.add(egui::Slider::new(
                                        &mut tree_config.leaf_voxel_scale,
                                        0.1..=1.0,
                                    ));
                                });
                                ui.horizontal(|ui| {
                                    ui.label("Scale Range");
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.scale_range[0],
                                        )
                                        .speed(0.05)
                                        .prefix("min: "),
                                    );
                                    ui.add(
                                        egui::DragValue::new(
                                            &mut tree_config.scale_range[1],
                                        )
                                        .speed(0.05)
                                        .prefix("max: "),
                                    );
                                });
                            });

                        ui.horizontal(|ui| {
                            ui.label("Min Height");
                            ui.add(egui::Slider::new(&mut biome.min_height, 0.0..=1.0));
                        });
                        ui.horizontal(|ui| {
                            ui.label("Max Height");
                            ui.add(egui::Slider::new(&mut biome.max_height, 0.0..=1.0));
                        });
                        if ui.button("Delete Biome").clicked() {
                            delete_index = Some(index);
                        }
                    });
                });
            }
            if let Some(index) = delete_index {
                self.settings.world_gen.biomes.remove(index);
            }
            if ui.button("Add Biome").clicked() {
                self.settings.world_gen.biomes.push(BiomeConfig::default());
            }
        });
    }

    // ── Ores ────────────────────────────────────────────────────────

    fn ores_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(
            egui::RichText::new("Ores").color(theme::TEXT_PRIMARY),
        )
        .id_salt("landscape_ores")
        .default_open(false)
        .show(ui, |ui| {
            // Build material entries before mutably iterating ores.
            let mat_entries = self.material_entries();

            let mut delete_index = None;
            for (index, ore) in self.settings.world_gen.ores.iter_mut().enumerate() {
                ui.push_id(("landscape_ore", index), |ui| {
                    egui::CollapsingHeader::new(format!("Ore {}", index + 1))
                        .id_salt(("landscape_ore_header", index))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label("Material");
                            });
                            material_id_picker(
                                ui,
                                &format!("landscape_ore_{}_material", index),
                                &mut ore.material_id,
                                &mat_entries,
                            );
                            ui.horizontal(|ui| {
                                ui.label("Min Depth");
                                ui.add(egui::DragValue::new(&mut ore.min_depth));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Max Depth");
                                ui.add(egui::DragValue::new(&mut ore.max_depth));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Vein Size");
                                ui.add(
                                    egui::DragValue::new(&mut ore.vein_size)
                                        .speed(0.01)
                                        .range(0.0..=1.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label("Frequency");
                                ui.add(
                                    egui::DragValue::new(&mut ore.frequency)
                                        .speed(0.01)
                                        .range(0.0..=2.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label("Threshold");
                                ui.add(egui::Slider::new(&mut ore.threshold, 0.0..=1.0));
                            });
                            if ui.button("Delete Ore").clicked() {
                                delete_index = Some(index);
                            }
                        });
                });
            }
            if let Some(index) = delete_index {
                self.settings.world_gen.ores.remove(index);
            }
            if ui.button("Add Ore").clicked() {
                self.settings.world_gen.ores.push(OreConfig {
                    material_id: VoxelMaterialId::STONE.0,
                    min_depth: 0,
                    max_depth: 32,
                    vein_size: 0.05,
                    frequency: 0.1,
                    threshold: 0.75,
                });
            }
        });
    }

    // ── Materials ───────────────────────────────────────────────────

    fn materials_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(
            egui::RichText::new("Materials").color(theme::TEXT_PRIMARY),
        )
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
                            ui.horizontal(|ui| {
                                ui.label("Color");
                                ui.color_edit_button_rgb(&mut material.color);
                            });
                            ui.horizontal(|ui| {
                                ui.label("Hardness");
                                ui.add(
                                    egui::DragValue::new(&mut material.hardness)
                                        .speed(0.1)
                                        .range(0.0..=10.0),
                                );
                            });
                            ui.horizontal(|ui| {
                                ui.label("Rarity");
                                ui.add(egui::Slider::new(&mut material.rarity, 0.0..=1.0));
                            });
                            ui.checkbox(&mut material.emissive, "Emissive");
                            ui.checkbox(&mut material.transparent, "Transparent");

                            ui.separator();
                            ui.label("PBR Properties");

                            ui.horizontal(|ui| {
                                ui.label("Roughness");
                                ui.add(egui::Slider::new(
                                    &mut material.roughness,
                                    0.0..=1.0,
                                ));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Metallic");
                                ui.add(egui::Slider::new(
                                    &mut material.metallic,
                                    0.0..=1.0,
                                ));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Texture Scale");
                                ui.add(
                                    egui::DragValue::new(&mut material.texture_scale)
                                        .speed(0.1)
                                        .range(0.01..=10.0),
                                );
                            });

                            if ui.button("Delete Material").clicked() {
                                delete_index = Some(index);
                            }
                        });
                });
            }

            if let Some(index) = delete_index {
                self.settings.materials.remove(index);
            }

            ui.separator();
            ui.label("Add Material");
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut self.add_material_name);
            });
            ui.horizontal(|ui| {
                ui.label("Color");
                ui.color_edit_button_rgb(&mut self.add_material_color);
            });
            if ui.button("Add Material").clicked() && !self.add_material_name.trim().is_empty() {
                let next_id = self
                    .settings
                    .materials
                    .iter()
                    .map(|material| material.id.0)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
                self.settings.materials.push(VoxelMaterial {
                    id: VoxelMaterialId(next_id),
                    name: self.add_material_name.trim().to_string(),
                    color: self.add_material_color,
                    hardness: 1.0,
                    rarity: 0.0,
                    emissive: false,
                    transparent: false,
                    albedo_texture: None,
                    normal_texture: None,
                    roughness_metallic_texture: None,
                    texture_scale: 1.0,
                    roughness: 0.8,
                    metallic: 0.0,
                    detail_fade_start: 32.0,
                    detail_fade_end: 64.0,
                });
                self.add_material_name.clear();
                self.add_material_color = [0.5, 0.5, 0.5];
            }
        });
    }

    // ── Voxel Physics ───────────────────────────────────────────────

    fn voxel_physics_section(&mut self, ui: &mut egui::Ui) {
        egui::CollapsingHeader::new(
            egui::RichText::new("Voxel Physics").color(theme::TEXT_PRIMARY),
        )
        .id_salt("landscape_voxel_physics")
        .default_open(false)
        .show(ui, |ui| {
            ui.checkbox(&mut self.settings.physics.enabled, "Enable Physics");

            if self.settings.physics.enabled {
                ui.horizontal(|ui| {
                    ui.label("Max Evaluations/Tick");
                    ui.add(egui::Slider::new(
                        &mut self.settings.physics.max_evaluations_per_tick,
                        64..=4096,
                    ));
                });
                ui.horizontal(|ui| {
                    ui.label("Max Collapses/Tick");
                    ui.add(egui::Slider::new(
                        &mut self.settings.physics.max_collapses_per_tick,
                        8..=512,
                    ));
                });
                ui.horizontal(|ui| {
                    ui.label("Tick Interval");
                    ui.add(egui::Slider::new(
                        &mut self.settings.physics.tick_interval,
                        1..=10,
                    ));
                });
                ui.checkbox(
                    &mut self.settings.physics.validate_tree_placement,
                    "Validate Tree Placement",
                );
            }
        });
    }
}
