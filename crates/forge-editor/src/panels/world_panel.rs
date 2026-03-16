//! World panel — terrain editing interface for heightmap and voxel worlds.

/// The type of world being edited.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WorldType {
    Heightmap,
    Voxel,
}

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

/// Meshing algorithm selection for the UI.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MeshingModeUI {
    Blocky,
    MarchingCubes,
    SurfaceNets,
}

impl MeshingModeUI {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Blocky => "Blocky",
            Self::MarchingCubes => "Marching Cubes",
            Self::SurfaceNets => "Surface Nets",
        }
    }

    pub fn all() -> &'static [MeshingModeUI] {
        &[Self::Blocky, Self::MarchingCubes, Self::SurfaceNets]
    }
}

/// A material entry in the world panel's material list.
pub struct MaterialEntry {
    pub name: String,
    pub color: [f32; 3],
    pub hardness: f32,
    pub rarity: f32,
    pub emissive: bool,
    pub transparent: bool,
}

/// World editor panel state — main terrain editing interface.
pub struct WorldPanel {
    // World type
    pub world_type: WorldType,

    // Voxel settings
    pub meshing_mode: MeshingModeUI,
    pub smoothness: f32,
    pub render_distance: u32,
    pub voxel_size: f32,

    // Generation
    pub seed: u64,
    pub terrain_height: f32,
    pub terrain_amplitude: f32,
    pub cave_density: f32,
    pub tree_density: f32,
    pub generate_requested: bool,

    // Sculpt
    pub active_tool: Option<SculptTool>,
    pub brush_size: f32,
    pub brush_strength: f32,
    pub paint_material_index: usize,

    // Materials list
    pub materials: Vec<MaterialEntry>,
    pub add_material_name: String,
    pub add_material_color: [f32; 3],
}

impl WorldPanel {
    pub fn new() -> Self {
        Self {
            world_type: WorldType::Voxel,
            meshing_mode: MeshingModeUI::MarchingCubes,
            smoothness: 0.5,
            render_distance: 8,
            voxel_size: 1.0,
            seed: 42,
            terrain_height: 64.0,
            terrain_amplitude: 32.0,
            cave_density: 0.3,
            tree_density: 0.1,
            generate_requested: false,
            active_tool: None,
            brush_size: 3.0,
            brush_strength: 0.5,
            paint_material_index: 0,
            materials: default_materials(),
            add_material_name: String::new(),
            add_material_color: [0.5, 0.5, 0.5],
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("World");
        ui.separator();

        // ── World Type ──
        egui::CollapsingHeader::new("World Type")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Type");
                    egui::ComboBox::from_id_salt("world_type")
                        .selected_text(match self.world_type {
                            WorldType::Heightmap => "Heightmap",
                            WorldType::Voxel => "Voxel",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.world_type, WorldType::Heightmap, "Heightmap");
                            ui.selectable_value(&mut self.world_type, WorldType::Voxel, "Voxel");
                        });
                });
            });

        ui.separator();

        // ── Voxel Settings ──
        if self.world_type == WorldType::Voxel {
            egui::CollapsingHeader::new("Voxel Settings")
                .default_open(true)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Meshing Mode");
                        egui::ComboBox::from_id_salt("meshing_mode")
                            .selected_text(self.meshing_mode.label())
                            .show_ui(ui, |ui| {
                                for mode in MeshingModeUI::all() {
                                    ui.selectable_value(&mut self.meshing_mode, *mode, mode.label());
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        ui.label("Smoothness");
                        ui.add(egui::Slider::new(&mut self.smoothness, 0.0..=1.0));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Render Distance");
                        ui.add(
                            egui::DragValue::new(&mut self.render_distance)
                                .range(1..=32)
                                .suffix(" chunks"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Voxel Size");
                        ui.add(egui::Slider::new(&mut self.voxel_size, 0.25..=2.0).text("smaller = smoother"));
                    });
                });

            ui.separator();
        }

        // ── Generation ──
        egui::CollapsingHeader::new("Generation")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Seed");
                    let mut seed_i64 = self.seed as i64;
                    if ui.add(egui::DragValue::new(&mut seed_i64).speed(1.0)).changed() {
                        self.seed = seed_i64 as u64;
                    }
                    if ui.button("Random").clicked() {
                        // Simple pseudo-random seed from system time.
                        self.seed = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_nanos() as u64 % 999_999)
                            .unwrap_or(12345);
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Terrain Height");
                    ui.add(
                        egui::Slider::new(&mut self.terrain_height, 1.0..=256.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Amplitude");
                    ui.add(
                        egui::Slider::new(&mut self.terrain_amplitude, 0.0..=128.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Cave Density");
                    ui.add(egui::Slider::new(&mut self.cave_density, 0.0..=1.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Tree Density");
                    ui.add(egui::Slider::new(&mut self.tree_density, 0.0..=1.0));
                });
                ui.add_space(4.0);
                if ui.button("Generate World").clicked() {
                    self.generate_requested = true;
                }
            });

        ui.separator();

        // ── Sculpt Tools ──
        egui::CollapsingHeader::new("Sculpt Tools")
            .default_open(true)
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for tool in SculptTool::all() {
                        let selected = self.active_tool == Some(*tool);
                        if ui.selectable_label(selected, tool.label()).clicked() {
                            if selected {
                                self.active_tool = None;
                            } else {
                                self.active_tool = Some(*tool);
                            }
                        }
                    }
                });

                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label("Brush Size");
                    ui.add(egui::Slider::new(&mut self.brush_size, 0.5..=20.0));
                });
                ui.horizontal(|ui| {
                    ui.label("Brush Strength");
                    ui.add(egui::Slider::new(&mut self.brush_strength, 0.01..=1.0));
                });

                if self.active_tool == Some(SculptTool::Paint) && !self.materials.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("Paint Material");
                        let current_name = self
                            .materials
                            .get(self.paint_material_index)
                            .map(|m| m.name.as_str())
                            .unwrap_or("None");
                        egui::ComboBox::from_id_salt("paint_material")
                            .selected_text(current_name)
                            .show_ui(ui, |ui| {
                                for (i, mat) in self.materials.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut self.paint_material_index,
                                        i,
                                        &mat.name,
                                    );
                                }
                            });
                    });
                }
            });

        ui.separator();

        // ── Materials ──
        egui::CollapsingHeader::new("Materials")
            .default_open(true)
            .show(ui, |ui| {
                let mut delete_index = None;

                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (i, mat) in self.materials.iter_mut().enumerate() {
                            ui.push_id(i, |ui| {
                                egui::CollapsingHeader::new(&mat.name)
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label("Color");
                                            ui.color_edit_button_rgb(&mut mat.color);
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Hardness");
                                            ui.add(
                                                egui::DragValue::new(&mut mat.hardness)
                                                    .speed(0.01)
                                                    .range(0.0..=10.0),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label("Rarity");
                                            ui.add(
                                                egui::DragValue::new(&mut mat.rarity)
                                                    .speed(0.01)
                                                    .range(0.0..=1.0),
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut mat.emissive, "Emissive");
                                        });
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut mat.transparent, "Transparent");
                                        });
                                        if ui.button("Delete").clicked() {
                                            delete_index = Some(i);
                                        }
                                    });
                            });
                        }
                    });

                if let Some(idx) = delete_index {
                    self.materials.remove(idx);
                    if self.paint_material_index >= self.materials.len() && !self.materials.is_empty()
                    {
                        self.paint_material_index = self.materials.len() - 1;
                    }
                }

                ui.add_space(4.0);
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
                if ui.button("Add Material").clicked() && !self.add_material_name.is_empty() {
                    self.materials.push(MaterialEntry {
                        name: self.add_material_name.clone(),
                        color: self.add_material_color,
                        hardness: 1.0,
                        rarity: 0.5,
                        emissive: false,
                        transparent: false,
                    });
                    self.add_material_name.clear();
                    self.add_material_color = [0.5, 0.5, 0.5];
                }
            });
    }
}

impl Default for WorldPanel {
    fn default() -> Self {
        Self::new()
    }
}

fn default_materials() -> Vec<MaterialEntry> {
    vec![
        MaterialEntry {
            name: "Air".into(),
            color: [0.0, 0.0, 0.0],
            hardness: 0.0,
            rarity: 0.0,
            emissive: false,
            transparent: true,
        },
        MaterialEntry {
            name: "Stone".into(),
            color: [0.5, 0.5, 0.5],
            hardness: 5.0,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Dirt".into(),
            color: [0.45, 0.3, 0.15],
            hardness: 1.0,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Grass".into(),
            color: [0.2, 0.6, 0.15],
            hardness: 1.0,
            rarity: 0.0,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Sand".into(),
            color: [0.85, 0.8, 0.55],
            hardness: 0.5,
            rarity: 0.1,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Water".into(),
            color: [0.1, 0.3, 0.8],
            hardness: 0.0,
            rarity: 0.0,
            emissive: false,
            transparent: true,
        },
        MaterialEntry {
            name: "Iron Ore".into(),
            color: [0.6, 0.45, 0.35],
            hardness: 6.0,
            rarity: 0.3,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Gold Ore".into(),
            color: [0.9, 0.75, 0.2],
            hardness: 4.0,
            rarity: 0.6,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Diamond".into(),
            color: [0.6, 0.9, 0.95],
            hardness: 10.0,
            rarity: 0.9,
            emissive: false,
            transparent: true,
        },
        MaterialEntry {
            name: "Wood".into(),
            color: [0.55, 0.35, 0.15],
            hardness: 2.0,
            rarity: 0.05,
            emissive: false,
            transparent: false,
        },
        MaterialEntry {
            name: "Leaves".into(),
            color: [0.15, 0.5, 0.1],
            hardness: 0.3,
            rarity: 0.05,
            emissive: false,
            transparent: true,
        },
        MaterialEntry {
            name: "Lava".into(),
            color: [0.95, 0.3, 0.05],
            hardness: 0.0,
            rarity: 0.4,
            emissive: true,
            transparent: false,
        },
    ]
}
