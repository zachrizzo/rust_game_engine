//! Asset Browser panel — file browser for project assets.

use std::path::PathBuf;

/// State for the asset browser panel.
pub struct AssetBrowserPanel {
    /// Current directory being browsed.
    pub current_dir: PathBuf,
    /// Search filter.
    pub filter: String,
}

impl Default for AssetBrowserPanel {
    fn default() -> Self {
        Self {
            current_dir: PathBuf::from("assets"),
            filter: String::new(),
        }
    }
}

impl AssetBrowserPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the asset browser into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        ui.label("Asset Browser");
        ui.separator();

        ui.horizontal(|ui| {
            if ui.button("^").clicked() {
                if let Some(parent) = self.current_dir.parent() {
                    self.current_dir = parent.to_path_buf();
                }
            }
            ui.label(self.current_dir.display().to_string());
        });

        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.text_edit_singleline(&mut self.filter);
        });

        ui.separator();

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label("(asset directory listing not yet implemented)");
        });
    }
}
