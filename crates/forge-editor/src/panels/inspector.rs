//! Inspector panel — property editor for the selected entity.

use crate::selection::SelectionState;

/// State for the inspector panel.
pub struct InspectorPanel {
    _private: (),
}

impl Default for InspectorPanel {
    fn default() -> Self {
        Self { _private: () }
    }
}

impl InspectorPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the inspector panel into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui, selection: &SelectionState) {
        ui.label("Inspector");
        ui.separator();

        match selection.primary() {
            Some(entity) => {
                ui.label(format!("Entity: {:?}", entity));
                ui.separator();

                // Component list stub — will be populated when the reflection
                // system is available.
                ui.collapsing("Transform", |ui| {
                    ui.label("Position: (0.0, 0.0, 0.0)");
                    ui.label("Rotation: (0.0, 0.0, 0.0)");
                    ui.label("Scale: (1.0, 1.0, 1.0)");
                });

                ui.collapsing("Components", |ui| {
                    ui.label("(component reflection not yet implemented)");
                });

                ui.separator();
                if ui.button("Add Component").clicked() {
                    // TODO: open component picker popup
                }
            }
            None => {
                ui.centered_and_justified(|ui| {
                    ui.label("No entity selected");
                });
            }
        }
    }
}
