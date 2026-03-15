//! Asset Browser panel — browse project files on disk.

use std::path::PathBuf;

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
    /// Current directory being browsed.
    pub current_path: PathBuf,
    /// Cached directory entries.
    pub entries: Vec<FileEntry>,
    /// Currently selected file.
    pub selected_file: Option<PathBuf>,
}

impl Default for AssetBrowserPanel {
    fn default() -> Self {
        let current_path = PathBuf::from("assets");
        let mut panel = Self {
            current_path,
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

    /// Re-read the current directory and update entries.
    pub fn refresh(&mut self) {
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
            let extension = path
                .extension()
                .map(|e| e.to_string_lossy().to_string());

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
        self.current_path = path;
        self.refresh();
    }

    /// Navigate up to the parent directory.
    fn navigate_up(&mut self) {
        if let Some(parent) = self.current_path.parent() {
            self.current_path = parent.to_path_buf();
            self.refresh();
        }
    }

    /// Render the asset browser into the given egui area.
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        // Build breadcrumb data before borrowing self mutably.
        let breadcrumbs: Vec<(String, PathBuf)> = {
            let mut accumulated = PathBuf::new();
            self.current_path
                .components()
                .map(|c| {
                    accumulated.push(c);
                    (c.as_os_str().to_string_lossy().to_string(), accumulated.clone())
                })
                .collect()
        };

        // Breadcrumb path bar.
        let mut nav_target: Option<PathBuf> = None;
        ui.horizontal(|ui| {
            if ui.button("^").clicked() {
                if let Some(parent) = self.current_path.parent() {
                    nav_target = Some(parent.to_path_buf());
                }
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
            });
        });

        if let Some(target) = nav_target {
            self.navigate_to(target);
        }

        ui.separator();

        // File listing.
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.entries.is_empty() {
                ui.colored_label(egui::Color32::GRAY, "(empty directory)");
                return;
            }

            let mut navigate_target: Option<PathBuf> = None;

            for entry in &self.entries {
                let is_selected = self.selected_file.as_ref() == Some(&entry.path);

                let label_text = format!("{} {}", entry.type_label(), entry.name);

                let label_color = if entry.is_dir {
                    egui::Color32::from_rgb(120, 180, 255)
                } else {
                    egui::Color32::WHITE
                };

                let response = ui.selectable_label(is_selected, egui::RichText::new(&label_text).color(label_color));

                if response.clicked() {
                    self.selected_file = Some(entry.path.clone());
                }

                if response.double_clicked() {
                    if entry.is_dir {
                        navigate_target = Some(entry.path.clone());
                    }
                    // Double-click on a file could trigger a load action.
                }
            }

            // Deferred navigation to avoid borrow conflict.
            if let Some(target) = navigate_target {
                self.navigate_to(target);
            }
        });
    }
}
