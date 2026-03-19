//! Asset Browser panel — browse project files on disk.

use std::path::{Path, PathBuf};

/// A single file or directory entry.
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub extension: Option<String>,
}

impl FileEntry {
    /// Returns a text label based on the file extension.
    fn type_label(&self) -> &'static str {
        if self.is_dir {
            return "[DIR]";
        }
        match self.extension.as_deref() {
            Some("scene" | "ron") => "[SCN]",
            Some("rhai") => "[RSH]",
            Some("png" | "jpg" | "jpeg" | "bmp" | "tga") => "[IMG]",
            Some("glb" | "gltf" | "obj" | "fbx") => "[MDL]",
            Some("wav" | "ogg" | "mp3") => "[SND]",
            Some("toml" | "json" | "yaml" | "yml") => "[CFG]",
            Some("rs") => "[SRC]",
            _ => "[FIL]",
        }
    }
}

/// State for the asset browser panel.
pub struct AssetBrowserPanel {
    /// Root directory for asset browsing.
    asset_root: PathBuf,
    /// Current directory being browsed.
    pub current_path: PathBuf,
    /// Cached directory entries.
    pub entries: Vec<FileEntry>,
    /// Currently selected file.
    pub selected_file: Option<PathBuf>,
}

impl Default for AssetBrowserPanel {
    fn default() -> Self {
        let asset_root = PathBuf::from("assets");
        let mut panel = Self {
            asset_root: asset_root.clone(),
            current_path: asset_root,
            entries: Vec::new(),
            selected_file: None,
        };
        panel.refresh();
        panel
    }
}

impl AssetBrowserPanel {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    fn with_root(asset_root: PathBuf) -> Self {
        let mut panel = Self {
            current_path: asset_root.clone(),
            asset_root,
            entries: Vec::new(),
            selected_file: None,
        };
        panel.refresh();
        panel
    }

    fn is_within_asset_root(&self, path: &Path) -> bool {
        path == self.asset_root || path.starts_with(&self.asset_root)
    }

    fn asset_root_label(&self) -> String {
        self.asset_root
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| self.asset_root.display().to_string())
    }

    fn breadcrumbs(&self) -> Vec<(String, PathBuf)> {
        let mut breadcrumbs = vec![(self.asset_root_label(), self.asset_root.clone())];

        if let Ok(relative) = self.current_path.strip_prefix(&self.asset_root) {
            let mut accumulated = self.asset_root.clone();
            for component in relative.components() {
                accumulated.push(component.as_os_str());
                breadcrumbs.push((
                    component.as_os_str().to_string_lossy().to_string(),
                    accumulated.clone(),
                ));
            }
        }

        breadcrumbs
    }

    /// Re-read the current directory and update entries.
    pub fn refresh(&mut self) {
        if !self.is_within_asset_root(&self.current_path) || !self.current_path.exists() {
            self.current_path = self.asset_root.clone();
        }
        if self
            .selected_file
            .as_ref()
            .is_some_and(|path| !path.exists() || !self.is_within_asset_root(path))
        {
            self.selected_file = None;
        }

        self.entries.clear();

        let read_dir = match std::fs::read_dir(&self.current_path) {
            Ok(rd) => rd,
            Err(_) => return,
        };

        let mut dirs = Vec::new();
        let mut files = Vec::new();

        for entry in read_dir.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            // Skip hidden files.
            if name.starts_with('.') {
                continue;
            }
            let is_dir = path.is_dir();
            let extension = path.extension().map(|e| e.to_string_lossy().to_string());

            let file_entry = FileEntry {
                name,
                path,
                is_dir,
                extension,
            };

            if is_dir {
                dirs.push(file_entry);
            } else {
                files.push(file_entry);
            }
        }

        // Sort directories first, then files, both alphabetically.
        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));

        self.entries.extend(dirs);
        self.entries.extend(files);
    }

    /// Navigate into a subdirectory.
    fn navigate_to(&mut self, path: PathBuf) {
        if !path.is_dir() || !self.is_within_asset_root(&path) {
            return;
        }
        self.current_path = path;
        self.selected_file = None;
        self.refresh();
    }

    /// Navigate up to the parent directory.
    fn navigate_up(&mut self) {
        if self.current_path == self.asset_root {
            return;
        }

        if let Some(parent) = self.current_path.parent() {
            if self.is_within_asset_root(parent) {
                self.current_path = parent.to_path_buf();
                self.selected_file = None;
                self.refresh();
            }
        }
    }

    fn clear_deleted_selection(&mut self, deleted_path: &Path) {
        if self
            .selected_file
            .as_ref()
            .is_some_and(|selected| selected == deleted_path || selected.starts_with(deleted_path))
        {
            self.selected_file = None;
        }
    }

    fn can_delete_path(&self, path: &Path) -> bool {
        self.is_within_asset_root(path) && path != self.asset_root
    }

    fn delete_path(&mut self, path: &Path) -> std::io::Result<()> {
        if !self.can_delete_path(path) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("refusing to delete '{}'", path.display()),
            ));
        }

        let metadata = std::fs::symlink_metadata(path)?;
        if metadata.is_dir() {
            std::fs::remove_dir_all(path)?;
        } else {
            std::fs::remove_file(path)?;
        }

        self.clear_deleted_selection(path);

        if self.current_path == path || !self.current_path.exists() {
            self.current_path = path
                .parent()
                .filter(|parent| self.is_within_asset_root(parent))
                .unwrap_or(&self.asset_root)
                .to_path_buf();
        }

        self.refresh();
        Ok(())
    }

    fn delete_selected(&mut self) -> std::io::Result<()> {
        if let Some(path) = self.selected_file.clone() {
            self.delete_path(&path)?;
        }
        Ok(())
    }

    /// Render the asset browser into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let breadcrumbs = self.breadcrumbs();
        let selected_label = self.selected_file.as_ref().and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().to_string())
        });

        ui.horizontal(|ui| {
            ui.heading("Content Browser");
            ui.separator();
            ui.label(
                self.current_path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .filter(|name| !name.is_empty())
                    .unwrap_or_else(|| self.asset_root_label()),
            );
            if let Some(label) = selected_label {
                ui.separator();
                ui.label(format!("Selected: {}", label));
            }
        });

        ui.add_space(4.0);

        // Breadcrumb path bar.
        let mut nav_target: Option<PathBuf> = None;
        let mut delete_target: Option<PathBuf> = None;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.current_path != self.asset_root,
                    egui::Button::new("Up"),
                )
                .clicked()
            {
                self.navigate_up();
            }

            for (i, (label, path)) in breadcrumbs.iter().enumerate() {
                if i > 0 {
                    ui.label("/");
                }
                if ui.button(label).clicked() {
                    nav_target = Some(path.clone());
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Refresh").clicked() {
                    self.refresh();
                }
                if ui
                    .add_enabled(self.selected_file.is_some(), egui::Button::new("Delete"))
                    .clicked()
                {
                    delete_target = self.selected_file.clone();
                }
            });
        });

        if let Some(target) = nav_target {
            self.navigate_to(target);
        }
        if let Some(target) = delete_target.take() {
            if let Err(error) = self.delete_path(&target) {
                tracing::error!("Failed to delete asset '{}': {}", target.display(), error);
            }
        }

        ui.separator();

        // File listing.
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.entries.is_empty() {
                ui.colored_label(egui::Color32::GRAY, "(empty directory)");
                return;
            }

            let mut navigate_target: Option<PathBuf> = None;
            let mut delete_target: Option<PathBuf> = None;

            for entry in &self.entries {
                let is_selected = self.selected_file.as_ref() == Some(&entry.path);

                let label_text = format!("{} {}", entry.type_label(), entry.name);

                let label_color = if entry.is_dir {
                    egui::Color32::from_rgb(120, 180, 255)
                } else {
                    egui::Color32::WHITE
                };

                let response = ui.selectable_label(
                    is_selected,
                    egui::RichText::new(&label_text).color(label_color),
                );

                if response.clicked() {
                    self.selected_file = Some(entry.path.clone());
                }

                if response.double_clicked() {
                    if entry.is_dir {
                        navigate_target = Some(entry.path.clone());
                    }
                    // Double-click on a file could trigger a load action.
                }

                response.context_menu(|ui| {
                    if ui.button("Delete").clicked() {
                        delete_target = Some(entry.path.clone());
                        ui.close();
                    }
                });
            }

            if ui.rect_contains_pointer(ui.max_rect())
                && self.selected_file.is_some()
                && !ui.ctx().wants_keyboard_input()
                && ui.input(|i| i.key_pressed(egui::Key::Delete))
            {
                if let Err(error) = self.delete_selected() {
                    tracing::error!("Failed to delete selected asset: {}", error);
                }
            }

            // Deferred navigation to avoid borrow conflict.
            if let Some(target) = navigate_target {
                self.navigate_to(target);
            }
            if let Some(target) = delete_target {
                if let Err(error) = self.delete_path(&target) {
                    tracing::error!("Failed to delete asset '{}': {}", target.display(), error);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::AssetBrowserPanel;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT_TEST_DIR_ID: AtomicU64 = AtomicU64::new(1);

    struct TestDir {
        path: PathBuf,
    }

    impl TestDir {
        fn new() -> Self {
            let unique = format!(
                "forge_editor_asset_browser_{}_{}_{}",
                std::process::id(),
                NEXT_TEST_DIR_ID.fetch_add(1, Ordering::Relaxed),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            );
            let path = std::env::temp_dir().join(unique);
            std::fs::create_dir_all(&path).unwrap();
            Self { path }
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn navigate_up_stays_inside_asset_root() {
        let tmp = TestDir::new();
        let asset_root = tmp.path.join("assets");
        let nested = asset_root.join("textures").join("ui");
        std::fs::create_dir_all(&nested).unwrap();

        let mut panel = AssetBrowserPanel::with_root(asset_root.clone());
        panel.navigate_to(nested.clone());
        panel.navigate_up();
        assert_eq!(panel.current_path, asset_root.join("textures"));

        panel.navigate_up();
        assert_eq!(panel.current_path, asset_root);

        panel.navigate_up();
        assert_eq!(panel.current_path, asset_root);
    }

    #[test]
    fn delete_selected_file_removes_it_and_clears_selection() {
        let tmp = TestDir::new();
        let asset_root = tmp.path.join("assets");
        std::fs::create_dir_all(&asset_root).unwrap();
        let file_path = asset_root.join("player.scene.ron");
        std::fs::write(&file_path, "scene").unwrap();

        let mut panel = AssetBrowserPanel::with_root(asset_root);
        panel.selected_file = Some(file_path.clone());

        panel.delete_selected().unwrap();

        assert!(!file_path.exists());
        assert!(panel.selected_file.is_none());
    }

    #[test]
    fn delete_directory_removes_children() {
        let tmp = TestDir::new();
        let asset_root = tmp.path.join("assets");
        let dir_path = asset_root.join("models");
        std::fs::create_dir_all(&dir_path).unwrap();
        std::fs::write(dir_path.join("ship.glb"), "mesh").unwrap();

        let mut panel = AssetBrowserPanel::with_root(asset_root);
        panel.delete_path(&dir_path).unwrap();

        assert!(!dir_path.exists());
    }

    #[test]
    fn delete_root_is_rejected() {
        let tmp = TestDir::new();
        let asset_root = tmp.path.join("assets");
        std::fs::create_dir_all(&asset_root).unwrap();

        let mut panel = AssetBrowserPanel::with_root(asset_root.clone());
        let error = panel.delete_path(&asset_root).unwrap_err();

        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(asset_root.exists());
    }
}
