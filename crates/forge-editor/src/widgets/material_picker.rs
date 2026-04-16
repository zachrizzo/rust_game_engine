//! Searchable material picker widget (UE5-style).
//!
//! Provides both a name-based picker ([`material_picker`]) and an ID-based
//! picker ([`material_id_picker`]) that render a colored swatch next to a
//! searchable combo-box of available materials.

use crate::theme;
use super::color32_from_rgb;

/// Information about an available material for the picker.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MaterialEntry {
    pub name: String,
    pub color: [f32; 3],
    pub id: u16,
}

fn render_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    display_text: &str,
    current_color: egui::Color32,
    materials: &[MaterialEntry],
    include_none: bool,
    none_selected: bool,
    mut is_selected: impl FnMut(&MaterialEntry) -> bool,
    mut on_select: impl FnMut(Option<&MaterialEntry>),
) {
    ui.horizontal(|ui| {
        // Color swatch preview
        let (swatch_rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(swatch_rect, egui::CornerRadius::same(2), current_color);

        // Combo box with material list
        let combo = egui::ComboBox::from_id_salt(id_salt)
            .selected_text(display_text)
            .width(ui.available_width().min(200.0));

        combo.show_ui(ui, |ui| {
            if include_none {
                // "None" option
                if ui.selectable_label(none_selected, "None").clicked() {
                    on_select(None);
                }

                ui.separator();
            }

            for mat in materials {
                let selected = is_selected(mat);
                let color = color32_from_rgb(mat.color);

                let response = ui.horizontal(|ui| {
                    // Color swatch
                    let (r, _) =
                        ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                    ui.painter()
                        .rect_filled(r, egui::CornerRadius::same(2), color);

                    ui.selectable_label(selected, &mat.name)
                });

                if response.inner.clicked() {
                    on_select(Some(mat));
                }
            }
        });
    });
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
    let original = current_value.clone();

    let display_text: &str = if original.is_empty() {
        "None"
    } else {
        &original
    };

    // Find the color of the current material for the preview swatch.
    let current_color = materials
        .iter()
        .find(|m| m.name == original)
        .map(|m| color32_from_rgb(m.color))
        .unwrap_or(theme::TEXT_SECONDARY);

    render_picker(
        ui,
        id_salt,
        display_text,
        current_color,
        materials,
        true,
        original.is_empty(),
        |mat| original == mat.name,
        |selection| {
            if let Some(mat) = selection {
                *current_value = mat.name.clone();
            } else {
                current_value.clear();
            }
        },
    );

    *current_value != original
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
    let original = *current_id;

    let current_entry = materials.iter().find(|m| m.id == original);
    let current_name = current_entry.map(|m| m.name.as_str()).unwrap_or("Unknown");
    let current_color = current_entry
        .map(|m| color32_from_rgb(m.color))
        .unwrap_or(theme::TEXT_SECONDARY);

    render_picker(
        ui,
        id_salt,
        current_name,
        current_color,
        materials,
        false,
        false,
        |mat| original == mat.id,
        |selection| {
            if let Some(mat) = selection {
                *current_id = mat.id;
            }
        },
    );

    *current_id != original
}
