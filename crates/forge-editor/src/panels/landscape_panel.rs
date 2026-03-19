//! Landscape panel — terrain sculpting tools and generation settings.

use crate::theme;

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

    // ── Generation ──────────────────────────────────────────────────
    pub world_width: u32,
    pub world_height: u32,
    pub world_depth: u32,
    pub voxel_size: f32,
    pub meshing_mode: u32, // 0=Blocks, 1=MarchingCubes
    pub generate_requested: bool,

    // ── Material ────────────────────────────────────────────────────
    pub selected_material: u32,
    pub paint_material_id: u32,
}

impl Default for LandscapePanel {
    fn default() -> Self {
        Self {
            active_tool: SculptTool::Raise,
            brush_size: 3.0,
            brush_strength: 0.5,

            world_width: 256,
            world_height: 128,
            world_depth: 256,
            voxel_size: 1.0,
            meshing_mode: 0,
            generate_requested: false,

            selected_material: 0,
            paint_material_id: 0,
        }
    }
}

impl LandscapePanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the landscape panel UI.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            self.tool_selection(ui);
            ui.add_space(4.0);
            self.brush_settings(ui);
            ui.add_space(4.0);
            self.terrain_generation(ui);
        });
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
    }

    // ── Terrain Generation ──────────────────────────────────────────

    fn terrain_generation(&mut self, ui: &mut egui::Ui) {
        let header = egui::CollapsingHeader::new(
            egui::RichText::new("Terrain Generation").color(theme::TEXT_PRIMARY),
        )
        .default_open(false);

        header.show(ui, |ui| {
            // World Size
            ui.label("World Size");
            ui.horizontal(|ui| {
                ui.label("Width:");
                ui.add(egui::DragValue::new(&mut self.world_width).range(16..=2048));
                ui.label("Height:");
                ui.add(egui::DragValue::new(&mut self.world_height).range(16..=512));
                ui.label("Depth:");
                ui.add(egui::DragValue::new(&mut self.world_depth).range(16..=2048));
            });

            ui.separator();

            // Voxel Size
            ui.horizontal(|ui| {
                ui.label("Voxel Size");
                ui.add(egui::Slider::new(&mut self.voxel_size, 0.1..=2.0));
            });

            // Meshing Mode
            ui.horizontal(|ui| {
                ui.label("Meshing Mode");
                egui::ComboBox::from_id_salt("landscape_meshing_mode")
                    .selected_text(match self.meshing_mode {
                        0 => "Blocks",
                        _ => "Marching Cubes",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.meshing_mode, 0, "Blocks");
                        ui.selectable_value(&mut self.meshing_mode, 1, "Marching Cubes");
                    });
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
}
