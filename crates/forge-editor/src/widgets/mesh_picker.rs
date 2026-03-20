//! Searchable mesh picker widget.

/// Render a mesh picker dropdown. Returns `true` if the selection changed.
pub fn mesh_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    current_value: &mut String,
) -> bool {
    let original = current_value.clone();

    let built_in = ["cube", "sphere", "plane", "capsule"];

    let combo = egui::ComboBox::from_id_salt(id_salt)
        .selected_text(if current_value.is_empty() {
            "None"
        } else {
            current_value.as_str()
        })
        .width(ui.available_width().min(200.0));

    combo.show_ui(ui, |ui| {
        for mesh in &built_in {
            if ui
                .selectable_label(*current_value == *mesh, *mesh)
                .clicked()
            {
                *current_value = mesh.to_string();
            }
        }
        ui.separator();
        ui.label("Custom:");
        ui.text_edit_singleline(current_value);
    });

    *current_value != original
}
