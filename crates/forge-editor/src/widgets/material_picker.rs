//! Searchable material picker widget (UE5-style).
//!
//! Provides both a name-based picker ([`material_picker`]) and an ID-based
//! picker ([`material_id_picker`]) that render a colored swatch next to a
//! searchable combo-box of available materials.

use crate::theme;

/// Information about an available material for the picker.
pub struct MaterialEntry {
    pub name: String,
    pub color: [f32; 3],
    pub id: u16,
}

/// Render a searchable material picker. Returns `true` if the selection changed.
///
/// - `ui`: egui UI context
/// - `id_salt`: unique ID for this picker instance
/// - `current_value`: the currently selected material name (mutated on selection)
/// - `materials`: list of available materials to choose from
pub fn material_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    current_value: &mut String,
    materials: &[MaterialEntry],
) -> bool {
    let mut changed = false;

    let display_text = if current_value.is_empty() {
        "None".to_string()
    } else {
        current_value.clone()
    };

    // Find the color of the current material for the preview swatch.
    let current_color = materials
        .iter()
        .find(|m| m.name == *current_value)
        .map(|m| {
            egui::Color32::from_rgb(
                (m.color[0] * 255.0) as u8,
                (m.color[1] * 255.0) as u8,
                (m.color[2] * 255.0) as u8,
            )
        })
        .unwrap_or(theme::TEXT_SECONDARY);

    ui.horizontal(|ui| {
        // Color swatch preview
        let (swatch_rect, _) =
            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        ui.painter().rect_filled(
            swatch_rect,
            egui::CornerRadius::same(2),
            current_color,
        );

        // Searchable combo box
        let combo = egui::ComboBox::from_id_salt(id_salt)
            .selected_text(&display_text)
            .width(ui.available_width().min(200.0));

        combo.show_ui(ui, |ui| {
            // "None" option
            if ui
                .selectable_label(current_value.is_empty(), "None")
                .clicked()
            {
                current_value.clear();
                changed = true;
            }

            ui.separator();

            for mat in materials {
                let is_selected = *current_value == mat.name;
                let color = egui::Color32::from_rgb(
                    (mat.color[0] * 255.0) as u8,
                    (mat.color[1] * 255.0) as u8,
                    (mat.color[2] * 255.0) as u8,
                );

                let response = ui.horizontal(|ui| {
                    // Color swatch
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(2), color);

                    ui.selectable_label(is_selected, &mat.name)
                });

                if response.inner.clicked() {
                    *current_value = mat.name.clone();
                    changed = true;
                }
            }
        });
    });

    changed
}

/// Render a material picker that works with material ID (`u16`) instead of name.
///
/// Used in biome config where `surface_material` and `sub_surface_material` are
/// `u16` IDs.
pub fn material_id_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    current_id: &mut u16,
    materials: &[MaterialEntry],
) -> bool {
    let mut changed = false;

    let current_name = materials
        .iter()
        .find(|m| m.id == *current_id)
        .map(|m| m.name.as_str())
        .unwrap_or("Unknown");

    let current_color = materials
        .iter()
        .find(|m| m.id == *current_id)
        .map(|m| {
            egui::Color32::from_rgb(
                (m.color[0] * 255.0) as u8,
                (m.color[1] * 255.0) as u8,
                (m.color[2] * 255.0) as u8,
            )
        })
        .unwrap_or(theme::TEXT_SECONDARY);

    ui.horizontal(|ui| {
        // Color swatch
        let (swatch_rect, _) =
            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        ui.painter().rect_filled(
            swatch_rect,
            egui::CornerRadius::same(2),
            current_color,
        );

        let combo = egui::ComboBox::from_id_salt(id_salt)
            .selected_text(current_name)
            .width(ui.available_width().min(200.0));

        combo.show_ui(ui, |ui| {
            for mat in materials {
                let is_selected = *current_id == mat.id;
                let color = egui::Color32::from_rgb(
                    (mat.color[0] * 255.0) as u8,
                    (mat.color[1] * 255.0) as u8,
                    (mat.color[2] * 255.0) as u8,
                );

                let response = ui.horizontal(|ui| {
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(2), color);
                    ui.selectable_label(is_selected, &mat.name)
                });

                if response.inner.clicked() {
                    *current_id = mat.id;
                    changed = true;
                }
            }
        });
    });

    changed
}
