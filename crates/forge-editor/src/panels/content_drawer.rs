//! Content Browser — persistent bottom panel for browsing and managing project assets.
//!
//! UE5-style layout: Import/Folder toolbar | Sources panel (left) | Asset grid/list (right).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::panels::helpers::{FilterTab, filter_tabs};
use crate::theme::{
    ACCENT, ACCENT_ACTIVE, BG_CARD, BG_HOVER, BORDER, CARD_RADIUS, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::widgets::material_editor::{self, MaterialEditorAction, MaterialEditorState};
use crate::widgets::ui as ui_helpers;

// ---------------------------------------------------------------------------
// Asset type
// ---------------------------------------------------------------------------

/// A single entry in the content browser.
pub struct AssetEntry {
    pub name: String,
    pub path: PathBuf,
    pub asset_type: AssetType,
    pub is_directory: bool,
}

/// Known asset types, derived from file extension.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AssetType {
    Directory,
    Scene,
    Material,
    Texture,
    Mesh,
    Script,
    Sound,
    Unknown,
}

impl AssetType {
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Directory => "\u{1F4C1}",
            Self::Scene => "\u{1F3AC}",
            Self::Material => "\u{1F3A8}",
            Self::Texture => "\u{1F5BC}",
            Self::Mesh => "\u{25B3}",
            Self::Script => "\u{1F4DC}",
            Self::Sound => "\u{1F50A}",
            Self::Unknown => "\u{1F4C4}",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Directory => "Folder",
            Self::Scene => "Scene",
            Self::Material => "Material",
            Self::Texture => "Texture",
            Self::Mesh => "Mesh",
            Self::Script => "Script",
            Self::Sound => "Sound",
            Self::Unknown => "File",
        }
    }

    /// Short uppercase tag used on asset-tile badges (≤ 4 chars).
    pub fn short_tag(&self) -> &'static str {
        match self {
            Self::Directory => "DIR",
            Self::Scene => "SCENE",
            Self::Material => "MAT",
            Self::Texture => "TEX",
            Self::Mesh => "MESH",
            Self::Script => "SCPT",
            Self::Sound => "SND",
            Self::Unknown => "FILE",
        }
    }

    /// Colored icon tint for visual variety.
    pub fn color(&self) -> egui::Color32 {
        use crate::theme;
        match self {
            Self::Directory => theme::ASSET_DIRECTORY,
            Self::Scene => theme::ASSET_SCENE,
            Self::Material => theme::ASSET_MATERIAL,
            Self::Texture => theme::ASSET_TEXTURE,
            Self::Mesh => theme::ASSET_MESH,
            Self::Script => theme::ASSET_SCRIPT,
            Self::Sound => theme::ASSET_SOUND,
            Self::Unknown => TEXT_SECONDARY,
        }
    }
}

fn asset_type_from_path(path: &Path) -> AssetType {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    if name.ends_with(".scene.ron") {
        return AssetType::Scene;
    }
    if name.ends_with(".material.ron") {
        return AssetType::Material;
    }

    match path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .as_deref()
    {
        Some("png" | "jpg" | "jpeg" | "bmp" | "tga" | "hdr") => AssetType::Texture,
        Some("glb" | "gltf" | "obj" | "fbx") => AssetType::Mesh,
        Some("rhai") => AssetType::Script,
        Some("ogg" | "wav" | "mp3" | "flac") => AssetType::Sound,
        Some("ron") => AssetType::Scene,
        _ => AssetType::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Content filter tabs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ContentFilter {
    All,
    Materials,
    Scenes,
    Textures,
    Meshes,
    Scripts,
}

impl ContentFilter {
    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Materials => "Materials",
            Self::Scenes => "Scenes",
            Self::Textures => "Textures",
            Self::Meshes => "Meshes",
            Self::Scripts => "Scripts",
        }
    }

    pub fn all() -> &'static [ContentFilter] {
        &[
            Self::All,
            Self::Materials,
            Self::Scenes,
            Self::Textures,
            Self::Meshes,
            Self::Scripts,
        ]
    }

    fn matches_asset_type(&self, t: AssetType) -> bool {
        match self {
            Self::All => true,
            Self::Materials => t == AssetType::Material,
            Self::Scenes => t == AssetType::Scene,
            Self::Textures => t == AssetType::Texture,
            Self::Meshes => t == AssetType::Mesh,
            Self::Scripts => t == AssetType::Script,
        }
    }
}

impl FilterTab for ContentFilter {
    fn label(&self) -> &'static str {
        ContentFilter::label(self)
    }
}

// ---------------------------------------------------------------------------
// Material entries (kept for terrain material editor)
// ---------------------------------------------------------------------------

pub struct MaterialDisplayEntry {
    pub name: String,
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: bool,
    pub id: u16,
}

#[derive(Clone)]
pub struct MaterialEditEntry {
    pub name: String,
    pub color: [f32; 3],
    pub hardness: f32,
    pub rarity: f32,
    pub emissive: bool,
    pub transparent: bool,
    pub albedo_texture: String,
    pub normal_texture: String,
    pub roughness_metallic_texture: String,
    pub texture_scale: f32,
    pub roughness: f32,
    pub metallic: f32,
    pub detail_fade_start: f32,
    pub detail_fade_end: f32,
    pub id: u16,
    pub dirty: bool,
}

// ---------------------------------------------------------------------------
// Inline rename state
// ---------------------------------------------------------------------------

struct RenameState {
    path: PathBuf,
    buffer: String,
    /// Request focus on the first frame the TextEdit is shown.
    first_frame: bool,
}

// ---------------------------------------------------------------------------
// ContentDrawer
// ---------------------------------------------------------------------------

pub struct ContentDrawer {
    pub is_open: bool,
    /// Retained for backward compat with update_animation caller.
    pub anim_progress: f32,

    /// Root of the project asset directory.
    pub asset_root: PathBuf,
    /// Currently-browsed directory.
    pub current_path: PathBuf,

    pub search_filter: String,
    pub grid_view: bool,
    pub entries: Vec<AssetEntry>,
    pub needs_refresh: bool,
    pub active_filter: ContentFilter,

    // Material editor state (terrain workflow).
    pub material_entries: Vec<MaterialDisplayEntry>,
    pub selected_material: Option<usize>,
    pub edit_entries: Vec<MaterialEditEntry>,

    /// State for the inline material editor widget.
    pub editor_state: MaterialEditorState,
    /// Set to `true` when the user clicks "New Material" — handled by `editor_app.rs`.
    pub new_material_requested: bool,

    // ── New state ──────────────────────────────────────────────────────────
    /// Currently-selected asset path (for keyboard ops, context menus).
    pub selected_path: Option<PathBuf>,
    /// Whether the left Sources / folder-tree panel is visible.
    pub show_sources_panel: bool,
    /// Width of the Sources tree pane when visible.
    pub sources_panel_width: f32,
    /// Width of the left material swatch pane in the Materials view.
    pub material_panel_width: f32,
    /// Folders manually expanded in the folder tree.
    folder_expanded: HashSet<PathBuf>,
    /// Active inline rename operation.
    renaming: Option<RenameState>,
    /// Whether the new-folder input row is visible.
    creating_folder: bool,
    new_folder_name: String,

    // ── Script editor signals ───────────────────────────────────────────────
    /// Set when the user selects "Edit Script" on a `.rhai` file.
    /// `editor_app.rs` drains this each frame to open the in-editor script editor.
    pub open_script_path: Option<PathBuf>,
    /// Set when the user double-clicks a `.rhai` file or selects
    /// "Open in New Window" from the context menu.
    /// `forge-editor-bin` drains this each frame to launch the file externally.
    pub open_external_script_path: Option<PathBuf>,
    /// Set when the user opens a scene asset from the browser.
    /// `editor_app.rs` drains this each frame to load the selected scene.
    pub open_scene_path: Option<PathBuf>,
    /// Set when the user opens a non-scene asset via the OS/default app.
    /// `forge-editor-bin` drains this each frame to launch the file externally.
    pub open_external_asset_path: Option<PathBuf>,
    /// Set when the user selects "New Script" from the context menu.
    /// Contains the directory in which to create the new script.
    pub new_script_dir: Option<PathBuf>,
}

impl Default for ContentDrawer {
    fn default() -> Self {
        let asset_root = PathBuf::from("assets");
        // Best-effort: make sure the root exists so the browser opens immediately.
        let _ = std::fs::create_dir_all(&asset_root);
        Self {
            is_open: false,
            anim_progress: 0.0,
            current_path: asset_root.clone(),
            asset_root,
            search_filter: String::new(),
            grid_view: true,
            entries: Vec::new(),
            needs_refresh: true,
            active_filter: ContentFilter::All,
            material_entries: Vec::new(),
            selected_material: None,
            edit_entries: Vec::new(),
            editor_state: MaterialEditorState::default(),
            new_material_requested: false,
            selected_path: None,
            show_sources_panel: true,
            sources_panel_width: 200.0,
            material_panel_width: 200.0,
            folder_expanded: HashSet::new(),
            renaming: None,
            creating_folder: false,
            new_folder_name: String::new(),
            open_script_path: None,
            open_external_script_path: None,
            open_scene_path: None,
            open_external_asset_path: None,
            new_script_dir: None,
        }
    }
}

impl ContentDrawer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toggle(&mut self) {
        self.is_open = !self.is_open;
    }

    // -----------------------------------------------------------------------
    // Material sync (terrain workflow — unchanged)
    // -----------------------------------------------------------------------

    pub fn sync_materials(&mut self, materials: &[forge_terrain::VoxelMaterial]) {
        if self.material_entries.len() != materials.len() {
            self.material_entries = materials
                .iter()
                .map(|m| MaterialDisplayEntry {
                    name: m.name.clone(),
                    color: m.color,
                    roughness: m.roughness,
                    metallic: m.metallic,
                    emissive: m.emissive,
                    id: m.id.0,
                })
                .collect();
        }

        let any_dirty = self.edit_entries.iter().any(|e| e.dirty);
        if self.edit_entries.len() != materials.len() && !any_dirty {
            self.edit_entries = materials
                .iter()
                .map(|m| MaterialEditEntry {
                    name: m.name.clone(),
                    color: m.color,
                    hardness: m.hardness,
                    rarity: m.rarity,
                    emissive: m.emissive,
                    transparent: m.transparent,
                    albedo_texture: m.albedo_texture.clone().unwrap_or_default(),
                    normal_texture: m.normal_texture.clone().unwrap_or_default(),
                    roughness_metallic_texture: m
                        .roughness_metallic_texture
                        .clone()
                        .unwrap_or_default(),
                    texture_scale: m.texture_scale,
                    roughness: m.roughness,
                    metallic: m.metallic,
                    detail_fade_start: m.detail_fade_start,
                    detail_fade_end: m.detail_fade_end,
                    id: m.id.0,
                    dirty: false,
                })
                .collect();
        }
        if let Some(sel) = self.selected_material {
            if sel >= self.edit_entries.len() {
                self.selected_material = None;
            }
        }
    }

    pub fn take_dirty_material_indices(&mut self) -> Vec<usize> {
        let mut dirty = Vec::new();
        for (i, entry) in self.edit_entries.iter_mut().enumerate() {
            if entry.dirty {
                entry.dirty = false;
                dirty.push(i);
                if let Some(d) = self.material_entries.get_mut(i) {
                    d.name = entry.name.clone();
                    d.color = entry.color;
                    d.roughness = entry.roughness;
                    d.metallic = entry.metallic;
                    d.emissive = entry.emissive;
                }
            }
        }
        dirty
    }

    // -----------------------------------------------------------------------
    // File-system operations
    // -----------------------------------------------------------------------

    fn is_within_root(&self, path: &Path) -> bool {
        path == self.asset_root || path.starts_with(&self.asset_root)
    }

    /// Open OS file dialog; copy chosen files into `current_path`.
    fn import_files(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .set_title("Import Assets")
            .pick_files()
        else {
            return;
        };
        for src in &paths {
            if let Some(filename) = src.file_name() {
                let dest = self.current_path.join(filename);
                match std::fs::copy(src, &dest) {
                    Ok(_) => tracing::info!("Imported '{}'", dest.display()),
                    Err(e) => tracing::error!("Import '{}' failed: {}", src.display(), e),
                }
            }
        }
        self.needs_refresh = true;
    }

    fn commit_create_folder(&mut self) {
        let name = self.new_folder_name.trim().replace(['/', '\\', ':'], "_");
        self.creating_folder = false;
        self.new_folder_name.clear();
        if name.is_empty() {
            return;
        }
        let dir = self.current_path.join(&name);
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                tracing::info!("Created folder '{}'", dir.display());
                self.needs_refresh = true;
            }
            Err(e) => tracing::error!("Create folder '{}' failed: {}", dir.display(), e),
        }
    }

    fn delete_path(&mut self, path: &Path) {
        if !self.is_within_root(path) || path == self.asset_root {
            tracing::warn!("Refusing to delete '{}'", path.display());
            return;
        }
        let result = if path.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        };
        match result {
            Ok(()) => {
                tracing::info!("Deleted '{}'", path.display());
                if self.selected_path.as_deref() == Some(path) {
                    self.selected_path = None;
                }
                self.needs_refresh = true;
            }
            Err(e) => tracing::error!("Delete '{}' failed: {}", path.display(), e),
        }
    }

    fn rename_path(&mut self, old: &Path, new_name: &str) {
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return;
        }
        let new_path = old.parent().map(|p| p.join(new_name)).unwrap_or_default();
        match std::fs::rename(old, &new_path) {
            Ok(()) => {
                if self.selected_path.as_deref() == Some(old) {
                    self.selected_path = Some(new_path);
                }
                self.needs_refresh = true;
            }
            Err(e) => tracing::error!("Rename '{}' failed: {}", old.display(), e),
        }
    }

    fn duplicate_path(&mut self, path: &Path) {
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "copy".to_string());
        let ext = path
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let parent = path.parent().unwrap_or(Path::new("."));
        let mut dest = parent.join(format!("{stem}_copy{ext}"));
        let mut n = 2u32;
        while dest.exists() {
            dest = parent.join(format!("{stem}_copy{n}{ext}"));
            n += 1;
        }
        match std::fs::copy(path, &dest) {
            Ok(_) => self.needs_refresh = true,
            Err(e) => tracing::error!("Duplicate '{}' failed: {}", path.display(), e),
        }
    }

    fn navigate_to(&mut self, path: PathBuf) {
        if path.is_dir() && self.is_within_root(&path) {
            self.current_path = path;
            self.selected_path = None;
            self.needs_refresh = true;
        }
    }

    fn queue_external_open(&mut self, path: PathBuf, asset_type: AssetType) {
        if asset_type == AssetType::Script {
            self.open_external_script_path = Some(path);
        } else {
            self.open_external_asset_path = Some(path);
        }
    }

    fn queue_asset_open(&mut self, path: PathBuf, asset_type: AssetType) {
        if asset_type == AssetType::Scene {
            self.open_scene_path = Some(path);
        } else if asset_type == AssetType::Script {
            self.open_script_path = Some(path);
        } else {
            self.queue_external_open(path, asset_type);
        }
    }

    fn open_action_label(entry: &AssetEntry) -> &'static str {
        if entry.is_directory {
            "Open Folder"
        } else if entry.asset_type == AssetType::Scene {
            "Open Scene"
        } else if entry.asset_type == AssetType::Script {
            "Open Script"
        } else {
            "Open in Default App"
        }
    }

    // -----------------------------------------------------------------------
    // Directory listing
    // -----------------------------------------------------------------------

    pub fn refresh_entries(&mut self) {
        self.entries.clear();
        self.needs_refresh = false;

        if !self.current_path.exists() {
            self.current_path = self.asset_root.clone();
        }

        let Ok(read_dir) = std::fs::read_dir(&self.current_path) else {
            return;
        };

        let mut dirs: Vec<AssetEntry> = Vec::new();
        let mut files: Vec<AssetEntry> = Vec::new();

        for entry in read_dir.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let is_dir = path.is_dir();
            let asset_type = if is_dir {
                AssetType::Directory
            } else {
                asset_type_from_path(&path)
            };
            let ae = AssetEntry {
                name,
                path,
                asset_type,
                is_directory: is_dir,
            };
            if is_dir {
                dirs.push(ae);
            } else {
                files.push(ae);
            }
        }

        dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        self.entries.extend(dirs);
        self.entries.extend(files);
    }

    // -----------------------------------------------------------------------
    // panel_ui — called every frame when the drawer is open
    // -----------------------------------------------------------------------

    pub fn panel_ui(&mut self, ui: &mut egui::Ui) {
        if self.needs_refresh {
            self.refresh_entries();
        }

        self.toolbar_ui(ui);
        ui.separator();

        let available = ui.available_size();
        let mut resized_sources_width: Option<f32> = None;
        let splitter_w = 6.0_f32;

        // When the Materials filter is active, show the voxel material editor
        // instead of the file browser.
        if self.active_filter == ContentFilter::Materials {
            ui.horizontal(|ui| {
                self.filter_tabs_ui(ui);
            });
            ui.separator();
            self.material_browser_ui(ui);
            return;
        }

        ui.horizontal(|ui| {
            if self.show_sources_panel {
                let max_sources_width = (available.x - 220.0).max(140.0);
                let sources_w = self.sources_panel_width.clamp(140.0, max_sources_width);
                ui.allocate_ui_with_layout(
                    egui::vec2(sources_w, available.y),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| self.sources_panel_ui(ui),
                );
                let (split_rect, split_resp) = ui
                    .allocate_exact_size(egui::vec2(splitter_w, available.y), egui::Sense::drag());
                if split_resp.hovered() || split_resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                }
                ui.painter()
                    .rect_filled(split_rect.shrink2(egui::vec2(2.0, 0.0)), 0.0, BORDER);
                if split_resp.dragged() {
                    let dx = ui.ctx().input(|i| i.pointer.delta().x);
                    resized_sources_width = Some((sources_w + dx).clamp(140.0, max_sources_width));
                }
            }

            ui.vertical(|ui| {
                self.filter_tabs_ui(ui);
                self.breadcrumb_ui(ui);
                ui.add_space(2.0);
                if self.grid_view {
                    self.file_grid_ui(ui);
                } else {
                    self.file_list_ui(ui);
                }
            });
        });

        if let Some(width) = resized_sources_width {
            self.sources_panel_width = width;
        }
    }

    // -----------------------------------------------------------------------
    // Toolbar
    // -----------------------------------------------------------------------

    fn toolbar_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            crate::panels::helpers::panel_title(ui, "Content Browser", 13.0);
            ui.separator();

            let import_resp = ui_helpers::primary_button(ui, "+ Import");
            let import_resp = ui_helpers::tooltip_with_shortcut(
                import_resp,
                "Import files from disk into the current folder",
                "",
            );
            if import_resp.clicked() {
                self.import_files();
            }

            let folder_btn = egui::Button::new(
                egui::RichText::new("+ Folder")
                    .color(TEXT_PRIMARY)
                    .size(11.0),
            )
            .fill(BG_CARD)
            .corner_radius(crate::theme::CORNER_RADIUS);
            let folder_resp = ui.add(folder_btn);
            let folder_resp =
                ui_helpers::tooltip_with_shortcut(folder_resp, "Create a new folder here", "");
            if folder_resp.clicked() {
                self.creating_folder = true;
                self.new_folder_name = "NewFolder".to_string();
            }

            let sources_label = if self.show_sources_panel {
                "Hide Sources"
            } else {
                "Sources"
            };
            if ui.small_button(sources_label).clicked() {
                self.show_sources_panel = !self.show_sources_panel;
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("Collapse").clicked() {
                    self.is_open = false;
                }
                let view_label = if self.grid_view {
                    "  Grid  "
                } else {
                    "  List  "
                };
                if ui.small_button(view_label).clicked() {
                    self.grid_view = !self.grid_view;
                }
                // Reserve a fixed-width slot for the search box so it sits
                // nicely next to the view-toggle in the right-to-left layout.
                ui.allocate_ui_with_layout(
                    egui::vec2(200.0, ui.available_height()),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui_helpers::search_box(ui, &mut self.search_filter, "Search assets...");
                    },
                );
            });
        });

        // Inline new-folder input row.
        if self.creating_folder {
            let mut confirmed = false;
            let mut cancelled = false;

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Folder name:")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.new_folder_name)
                        .desired_width(200.0)
                        .hint_text("NewFolder")
                        .id(egui::Id::new("new_folder_input")),
                );
                resp.request_focus();
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    confirmed = true;
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    cancelled = true;
                }
                if ui.button("Create").clicked() {
                    confirmed = true;
                }
                if ui.button("Cancel").clicked() {
                    cancelled = true;
                }
            });

            if confirmed {
                self.commit_create_folder();
            } else if cancelled {
                self.creating_folder = false;
                self.new_folder_name.clear();
            }
        }
    }

    // -----------------------------------------------------------------------
    // Filter tabs
    // -----------------------------------------------------------------------

    fn filter_tabs_ui(&mut self, ui: &mut egui::Ui) {
        filter_tabs(ui, ContentFilter::all(), &mut self.active_filter);
    }

    // -----------------------------------------------------------------------
    // Left panel: folder tree ("Sources")
    // -----------------------------------------------------------------------

    fn sources_panel_ui(&mut self, ui: &mut egui::Ui) {
        ui.label(crate::theme::caption_text("SOURCES"));
        ui.add_space(2.0);

        let root = self.asset_root.clone();
        let current = self.current_path.clone();
        let mut navigate_to: Option<PathBuf> = None;
        let mut toggle_expand: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .id_salt("sources_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                Self::folder_tree_node(
                    ui,
                    &root,
                    0,
                    &current,
                    &self.folder_expanded,
                    &mut navigate_to,
                    &mut toggle_expand,
                    true, // root is always expanded
                );
            });

        if let Some(p) = navigate_to {
            self.current_path = p;
            self.selected_path = None;
            self.needs_refresh = true;
        }
        if let Some(p) = toggle_expand {
            if self.folder_expanded.contains(&p) {
                self.folder_expanded.remove(&p);
            } else {
                self.folder_expanded.insert(p);
            }
        }
    }

    /// Recursively render one folder-tree node and its children (if expanded).
    fn folder_tree_node(
        ui: &mut egui::Ui,
        path: &Path,
        depth: usize,
        current_path: &Path,
        expanded: &HashSet<PathBuf>,
        navigate_to: &mut Option<PathBuf>,
        toggle_expand: &mut Option<PathBuf>,
        force_expanded: bool,
    ) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "assets".to_string());

        let mut subdirs: Vec<PathBuf> = std::fs::read_dir(path)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| {
                let p = e.path();
                p.is_dir() && !e.file_name().to_string_lossy().starts_with('.')
            })
            .map(|e| e.path())
            .collect();
        subdirs.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

        let has_children = !subdirs.is_empty();
        let is_expanded = force_expanded || expanded.contains(path);
        let is_selected = current_path == path;
        let indent = depth as f32 * 14.0;

        let folder_icon_color = if is_selected {
            crate::theme::ASSET_DIRECTORY
        } else {
            crate::theme::ASSET_DIRECTORY.linear_multiply(0.5)
        };
        let text_color = if is_selected {
            TEXT_PRIMARY
        } else {
            TEXT_SECONDARY
        };

        ui.horizontal(|ui| {
            ui.add_space(indent);

            // Expand/collapse arrow.
            if has_children {
                let arrow = if is_expanded { "▼" } else { "▶" };
                let arrow_btn =
                    egui::Button::new(egui::RichText::new(arrow).size(9.0).color(TEXT_SECONDARY))
                        .frame(false)
                        .min_size(egui::vec2(14.0, 14.0));
                if ui.add(arrow_btn).clicked() && !force_expanded {
                    *toggle_expand = Some(path.to_path_buf());
                }
            } else {
                ui.add_space(14.0);
            }

            ui.colored_label(folder_icon_color, "📁");

            let label = egui::Label::new(egui::RichText::new(&name).size(11.0).color(text_color))
                .sense(egui::Sense::click());
            if ui.add(label).clicked() {
                *navigate_to = Some(path.to_path_buf());
            }
        });

        if is_expanded {
            for child in &subdirs {
                Self::folder_tree_node(
                    ui,
                    child,
                    depth + 1,
                    current_path,
                    expanded,
                    navigate_to,
                    toggle_expand,
                    false,
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // Breadcrumb bar
    // -----------------------------------------------------------------------

    fn breadcrumb_ui(&mut self, ui: &mut egui::Ui) {
        let root_name = self
            .asset_root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "assets".to_string());

        let mut crumbs: Vec<(String, PathBuf)> = vec![(root_name, self.asset_root.clone())];
        if let Ok(rel) = self.current_path.strip_prefix(&self.asset_root) {
            let mut acc = self.asset_root.clone();
            for comp in rel.components() {
                acc.push(comp.as_os_str());
                crumbs.push((comp.as_os_str().to_string_lossy().to_string(), acc.clone()));
            }
        }

        let mut navigate_to: Option<PathBuf> = None;
        let crumb_count = crumbs.len();
        ui.horizontal(|ui| {
            for (i, (label, path)) in crumbs.iter().enumerate() {
                if i > 0 {
                    ui_helpers::hint(ui, "›");
                }
                // The last crumb is the current folder — show it in the
                // primary color so the user's location stands out.
                let is_last = i + 1 == crumb_count;
                let color = if is_last {
                    TEXT_PRIMARY
                } else {
                    TEXT_SECONDARY
                };
                let crumb = egui::Label::new(egui::RichText::new(label).size(11.0).color(color))
                    .sense(egui::Sense::click());
                if ui.add(crumb).clicked() {
                    navigate_to = Some(path.clone());
                }
            }
        });

        if let Some(p) = navigate_to {
            self.current_path = p;
            self.selected_path = None;
            self.needs_refresh = true;
        }
    }

    // -----------------------------------------------------------------------
    // Asset grid view
    // -----------------------------------------------------------------------

    fn file_grid_ui(&mut self, ui: &mut egui::Ui) {
        let filter_lower = self.search_filter.to_lowercase();
        let type_filter = self.active_filter;

        let mut navigate_to: Option<PathBuf> = None;
        let mut delete_path: Option<PathBuf> = None;
        let mut duplicate_path: Option<PathBuf> = None;
        let mut start_rename: Option<usize> = None;
        let mut commit_rename = false;
        let mut cancel_rename = false;
        let mut select_path: Option<Option<PathBuf>> = None; // Some(Some) = set, Some(None) = deselect
        let mut open_asset: Option<(PathBuf, AssetType)> = None;
        let mut open_script_external: Option<PathBuf> = None;
        let bg_id = ui.id().with("grid_bg");
        let bg_rect = ui.available_rect_before_wrap();
        let bg_resp = ui.interact(bg_rect, bg_id, egui::Sense::click());

        egui::ScrollArea::vertical()
            .id_salt("content_files_grid_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let card_w = 88.0_f32;
                let card_h = 88.0_f32;
                let spacing = 6.0_f32;
                let available_w = ui.available_width();
                let cols = ((available_w + spacing) / (card_w + spacing))
                    .floor()
                    .max(1.0) as usize;

                let filtered: Vec<usize> = (0..self.entries.len())
                    .filter(|&i| {
                        let e = &self.entries[i];
                        let name_ok = filter_lower.is_empty()
                            || e.name.to_lowercase().contains(&filter_lower);
                        let type_ok =
                            e.is_directory || type_filter.matches_asset_type(e.asset_type);
                        name_ok && type_ok
                    })
                    .collect();

                if filtered.is_empty() {
                    ui_helpers::empty_state(
                        ui,
                        "\u{1F4C1}",
                        "No assets here",
                        Some("Drop files into the assets/ folder"),
                    );
                    return;
                }

                // Delete key when an asset is selected.
                if self.selected_path.is_some()
                    && !ui.ctx().wants_keyboard_input()
                    && ui.input(|i| i.key_pressed(egui::Key::Delete))
                {
                    delete_path = self.selected_path.clone();
                }
                // F2 to rename selected.
                if self.selected_path.is_some()
                    && !ui.ctx().wants_keyboard_input()
                    && ui.input(|i| i.key_pressed(egui::Key::F2))
                {
                    if let Some(idx) = filtered
                        .iter()
                        .find(|&&i| self.selected_path.as_deref() == Some(&self.entries[i].path))
                    {
                        start_rename = Some(*idx);
                    }
                }

                egui::Grid::new("asset_grid")
                    .spacing([spacing, spacing])
                    .min_col_width(card_w)
                    .max_col_width(card_w)
                    .show(ui, |ui| {
                        for (grid_pos, &entry_i) in filtered.iter().enumerate() {
                            let entry = &self.entries[entry_i];
                            let is_selected = self.selected_path.as_deref() == Some(&entry.path);
                            let is_renaming =
                                self.renaming.as_ref().is_some_and(|r| r.path == entry.path);

                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(card_w, card_h),
                                egui::Sense::click(),
                            );

                            // Card background.
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(CARD_RADIUS),
                                BG_CARD,
                            );

                            // Subtle hover highlight on top of the base card.
                            ui_helpers::paint_hover_background(ui, &response);

                            // Selection border.
                            if is_selected {
                                ui.painter().rect_stroke(
                                    rect,
                                    egui::CornerRadius::same(CARD_RADIUS),
                                    egui::Stroke::new(2.0, ACCENT),
                                    egui::StrokeKind::Inside,
                                );
                            }

                            // Folder/asset icon.
                            let icon_y = rect.top() + card_h * 0.40;
                            ui.painter().text(
                                egui::pos2(rect.center().x, icon_y),
                                egui::Align2::CENTER_CENTER,
                                entry.asset_type.icon(),
                                egui::FontId::proportional(28.0),
                                entry.asset_type.color(),
                            );

                            // Asset-type badge in the top-left corner (skipped
                            // for directories — the folder icon already speaks
                            // for itself).
                            if !entry.is_directory {
                                let badge_rect = egui::Rect::from_min_size(
                                    rect.min + egui::vec2(4.0, 4.0),
                                    egui::vec2(card_w - 8.0, 16.0),
                                );
                                let mut badge_ui = ui.new_child(
                                    egui::UiBuilder::new()
                                        .max_rect(badge_rect)
                                        .layout(egui::Layout::left_to_right(egui::Align::TOP)),
                                );
                                ui_helpers::badge(
                                    &mut badge_ui,
                                    entry.asset_type.short_tag(),
                                    entry.asset_type.color(),
                                );
                            }

                            // Name — or rename TextEdit.
                            if is_renaming {
                                let name_rect = egui::Rect::from_min_size(
                                    egui::pos2(rect.left() + 2.0, rect.bottom() - 26.0),
                                    egui::vec2(card_w - 4.0, 22.0),
                                );
                                let rename = self.renaming.as_mut().unwrap();
                                let resp = ui.put(
                                    name_rect,
                                    egui::TextEdit::singleline(&mut rename.buffer)
                                        .font(egui::FontId::proportional(10.0))
                                        .id(egui::Id::new("rename_grid").with(&rename.path)),
                                );
                                if rename.first_frame {
                                    resp.request_focus();
                                    rename.first_frame = false;
                                }
                                if resp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    commit_rename = true;
                                }
                                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                    cancel_rename = true;
                                }
                            } else {
                                let truncated = truncate_name(&entry.name, 11);
                                ui.painter().text(
                                    egui::pos2(rect.center().x, rect.bottom() - 7.0),
                                    egui::Align2::CENTER_BOTTOM,
                                    &truncated,
                                    egui::FontId::proportional(10.0),
                                    TEXT_SECONDARY,
                                );
                            }

                            // Interaction.
                            if response.clicked() {
                                select_path = Some(Some(entry.path.clone()));
                            }
                            if response.double_clicked() {
                                if entry.is_directory {
                                    navigate_to = Some(entry.path.clone());
                                } else {
                                    open_asset = Some((entry.path.clone(), entry.asset_type));
                                }
                            }

                            // Context menu.
                            let entry_path = entry.path.clone();
                            let entry_asset_type = entry.asset_type;
                            let entry_is_directory = entry.is_directory;
                            let open_label = Self::open_action_label(entry);
                            response.context_menu(|ui| {
                                Self::asset_context_menu(
                                    ui,
                                    &entry_path,
                                    entry_asset_type,
                                    entry_is_directory,
                                    open_label,
                                    entry_i,
                                    &mut navigate_to,
                                    &mut open_asset,
                                    &mut open_script_external,
                                    &mut start_rename,
                                    &mut duplicate_path,
                                    &mut delete_path,
                                );
                            });

                            if (grid_pos + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
        bg_resp.context_menu(|ui| self.background_context_menu(ui));

        // Click on blank area deselects.
        if bg_resp.clicked() {
            select_path = Some(None);
        }

        // Deferred state mutations.
        self.apply_deferred_file_actions(
            select_path,
            navigate_to,
            start_rename,
            commit_rename,
            cancel_rename,
            open_asset,
            open_script_external,
            duplicate_path,
            delete_path,
        );
    }

    // -----------------------------------------------------------------------
    // Asset list view
    // -----------------------------------------------------------------------

    fn file_list_ui(&mut self, ui: &mut egui::Ui) {
        let filter_lower = self.search_filter.to_lowercase();
        let type_filter = self.active_filter;

        let mut navigate_to: Option<PathBuf> = None;
        let mut delete_path: Option<PathBuf> = None;
        let mut duplicate_path: Option<PathBuf> = None;
        let mut start_rename: Option<usize> = None;
        let mut commit_rename = false;
        let mut cancel_rename = false;
        let mut select_path: Option<Option<PathBuf>> = None;
        let mut open_asset: Option<(PathBuf, AssetType)> = None;
        let mut open_script_external: Option<PathBuf> = None;
        let bg_id = ui.id().with("list_bg");
        let bg_rect = ui.available_rect_before_wrap();
        let bg_resp = ui.interact(bg_rect, bg_id, egui::Sense::click());

        egui::ScrollArea::vertical()
            .id_salt("content_files_list_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                if self.selected_path.is_some()
                    && !ui.ctx().wants_keyboard_input()
                    && ui.input(|i| i.key_pressed(egui::Key::Delete))
                {
                    delete_path = self.selected_path.clone();
                }

                let any_visible = self.entries.iter().any(|e| {
                    let name_ok =
                        filter_lower.is_empty() || e.name.to_lowercase().contains(&filter_lower);
                    let type_ok = e.is_directory || type_filter.matches_asset_type(e.asset_type);
                    name_ok && type_ok
                });
                if !any_visible {
                    ui_helpers::empty_state(
                        ui,
                        "\u{1F4C1}",
                        "No assets here",
                        Some("Drop files into the assets/ folder"),
                    );
                    return;
                }

                for (i, entry) in self.entries.iter().enumerate() {
                    if !filter_lower.is_empty()
                        && !entry.name.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }
                    if !entry.is_directory && !type_filter.matches_asset_type(entry.asset_type) {
                        continue;
                    }

                    // Clone fields used inside closures after filtering.
                    let entry_path = entry.path.clone();
                    let entry_asset_type = entry.asset_type;
                    let entry_is_directory = entry.is_directory;
                    let open_label = Self::open_action_label(entry);

                    let is_selected = self.selected_path.as_deref() == Some(&entry.path);
                    let is_renaming = self.renaming.as_ref().is_some_and(|r| r.path == entry.path);

                    let resp = if is_renaming {
                        let rename = self.renaming.as_mut().unwrap();
                        let r = ui.horizontal(|ui| {
                            ui.colored_label(entry.asset_type.color(), entry.asset_type.icon());
                            ui.add(
                                egui::TextEdit::singleline(&mut rename.buffer)
                                    .desired_width(200.0)
                                    .id(egui::Id::new("rename_list").with(&rename.path)),
                            )
                        });
                        if rename.first_frame {
                            r.inner.request_focus();
                            rename.first_frame = false;
                        }
                        if r.inner.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            commit_rename = true;
                        }
                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            cancel_rename = true;
                        }
                        r.inner
                    } else {
                        let row = ui.horizontal(|ui| {
                            ui.colored_label(entry.asset_type.color(), entry.asset_type.icon());
                            if !entry.is_directory {
                                ui_helpers::badge(
                                    ui,
                                    entry.asset_type.short_tag(),
                                    entry.asset_type.color(),
                                );
                            }
                            let text_color = if is_selected {
                                TEXT_PRIMARY
                            } else {
                                TEXT_SECONDARY
                            };
                            ui.selectable_label(
                                is_selected,
                                egui::RichText::new(&entry.name)
                                    .color(text_color)
                                    .size(11.0),
                            )
                        });
                        // Subtle hover highlight across the full row, not just
                        // the selectable_label.
                        ui_helpers::paint_hover_background(ui, &row.response);
                        row.inner
                    };

                    if resp.clicked() {
                        select_path = Some(Some(entry_path.clone()));
                    }
                    if resp.double_clicked() {
                        if entry_is_directory {
                            navigate_to = Some(entry_path.clone());
                        } else {
                            open_asset = Some((entry_path.clone(), entry_asset_type));
                        }
                    }
                    if is_selected
                        && !ui.ctx().wants_keyboard_input()
                        && ui.input(|i| i.key_pressed(egui::Key::F2))
                    {
                        start_rename = Some(i);
                    }

                    resp.context_menu(|ui| {
                        Self::asset_context_menu(
                            ui,
                            &entry_path,
                            entry_asset_type,
                            entry_is_directory,
                            open_label,
                            i,
                            &mut navigate_to,
                            &mut open_asset,
                            &mut open_script_external,
                            &mut start_rename,
                            &mut duplicate_path,
                            &mut delete_path,
                        );
                    });
                }
            });
        bg_resp.context_menu(|ui| self.background_context_menu(ui));

        if bg_resp.clicked() {
            select_path = Some(None);
        }

        // Deferred state mutations.
        self.apply_deferred_file_actions(
            select_path,
            navigate_to,
            start_rename,
            commit_rename,
            cancel_rename,
            open_asset,
            open_script_external,
            duplicate_path,
            delete_path,
        );
    }

    // -----------------------------------------------------------------------
    // Shared context-menu helpers (DRY fix: grid + list had identical menus)
    // -----------------------------------------------------------------------

    /// Render the right-click context menu for an individual asset entry.
    ///
    /// All captured deferred-action `Option`s are written through the provided
    /// mutable references so the caller's mutation phase can process them.
    #[allow(clippy::too_many_arguments)]
    fn asset_context_menu(
        ui: &mut egui::Ui,
        entry_path: &std::path::Path,
        entry_asset_type: AssetType,
        entry_is_directory: bool,
        open_label: &str,
        entry_index: usize,
        navigate_to: &mut Option<PathBuf>,
        open_asset: &mut Option<(PathBuf, AssetType)>,
        open_script_external: &mut Option<PathBuf>,
        start_rename: &mut Option<usize>,
        duplicate_path: &mut Option<PathBuf>,
        delete_path: &mut Option<PathBuf>,
    ) {
        ui.set_min_width(160.0);
        let open_resp = ui.button(open_label);
        let open_resp =
            ui_helpers::tooltip_with_shortcut(open_resp, "Open the selected asset", "Double-click");
        if open_resp.clicked() {
            if entry_is_directory {
                *navigate_to = Some(entry_path.to_path_buf());
            } else {
                *open_asset = Some((entry_path.to_path_buf(), entry_asset_type));
            }
            ui.close();
        }
        if entry_asset_type == AssetType::Script {
            if ui.button("Open in New Window").clicked() {
                *open_script_external = Some(entry_path.to_path_buf());
                ui.close();
            }
            ui.separator();
        }
        let rename_resp = ui.button("Rename");
        let rename_resp = ui_helpers::tooltip_with_shortcut(rename_resp, "Rename this asset", "F2");
        if rename_resp.clicked() {
            *start_rename = Some(entry_index);
            ui.close();
        }
        if !entry_is_directory {
            let dup_resp = ui.button("Duplicate");
            let dup_resp = ui_helpers::tooltip_with_shortcut(
                dup_resp,
                "Create a copy alongside the original",
                "",
            );
            if dup_resp.clicked() {
                *duplicate_path = Some(entry_path.to_path_buf());
                ui.close();
            }
        }
        ui_helpers::divider(ui);
        if crate::panels::helpers::danger_button(ui, "Delete") {
            *delete_path = Some(entry_path.to_path_buf());
            ui.close();
        }
        // Danger buttons don't return a Response, so attach the shortcut hint
        // via a dedicated caption row underneath.
        ui_helpers::hint(ui, "Del");
        ui_helpers::divider(ui);
        let copy_resp = ui.button("Copy Path");
        let copy_resp = ui_helpers::tooltip_with_shortcut(
            copy_resp,
            "Copy the absolute path to the clipboard",
            "",
        );
        if copy_resp.clicked() {
            ui.ctx().copy_text(entry_path.display().to_string());
            ui.close();
        }
    }

    /// Render the right-click context menu for the empty background area.
    fn background_context_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(150.0);
        if ui.button("Import Assets...").clicked() {
            self.import_files();
            ui.close();
        }
        if ui.button("New Folder").clicked() {
            self.creating_folder = true;
            self.new_folder_name = "NewFolder".to_string();
            ui.close();
        }
        if ui.button("New Script").clicked() {
            self.new_script_dir = Some(self.current_path.clone());
            ui.close();
        }
        ui.separator();
        if ui.button("Refresh").clicked() {
            self.needs_refresh = true;
            ui.close();
        }
    }

    /// Apply deferred file-browser actions collected during grid or list rendering.
    ///
    /// This block was copy-pasted verbatim between `file_grid_ui` and `file_list_ui`.
    #[allow(clippy::too_many_arguments)]
    fn apply_deferred_file_actions(
        &mut self,
        select_path: Option<Option<PathBuf>>,
        navigate_to: Option<PathBuf>,
        start_rename: Option<usize>,
        commit_rename: bool,
        cancel_rename: bool,
        open_asset: Option<(PathBuf, AssetType)>,
        open_script_external: Option<PathBuf>,
        duplicate_path: Option<PathBuf>,
        delete_path: Option<PathBuf>,
    ) {
        if let Some(p) = select_path {
            self.selected_path = p;
        }
        if let Some(p) = navigate_to {
            self.navigate_to(p);
        }
        if let Some(i) = start_rename {
            let e = &self.entries[i];
            self.renaming = Some(RenameState {
                path: e.path.clone(),
                buffer: e.name.clone(),
                first_frame: true,
            });
        }
        if commit_rename {
            if let Some(s) = self.renaming.take() {
                self.rename_path(&s.path, &s.buffer);
            }
        } else if cancel_rename {
            self.renaming = None;
        }
        if let Some((path, asset_type)) = open_asset {
            self.queue_asset_open(path, asset_type);
        }
        if let Some(path) = open_script_external {
            self.open_external_script_path = Some(path);
        }
        if let Some(p) = duplicate_path {
            self.duplicate_path(&p);
        }
        if let Some(p) = delete_path {
            self.delete_path(&p);
        }
    }

    // -----------------------------------------------------------------------
    // Material browser — grid of material swatches + inline editor
    // -----------------------------------------------------------------------

    fn material_browser_ui(&mut self, ui: &mut egui::Ui) {
        let available = ui.available_size();
        let max_grid_width = (available.x - 240.0).max(180.0);
        let grid_width = self.material_panel_width.clamp(180.0, max_grid_width);
        let mut resized_grid_width: Option<f32> = None;

        ui.horizontal(|ui| {
            // Left side: material swatch grid
            ui.allocate_ui_with_layout(
                egui::vec2(grid_width, available.y),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    // "New Material" button
                    let new_btn = egui::Button::new(
                        egui::RichText::new("+ New Material")
                            .size(11.0)
                            .color(TEXT_PRIMARY),
                    )
                    .fill(ACCENT_ACTIVE)
                    .corner_radius(crate::theme::CORNER_RADIUS)
                    .min_size(egui::vec2(grid_width - 8.0, 22.0));
                    if ui.add(new_btn).clicked() {
                        self.new_material_requested = true;
                    }
                    ui.add_space(4.0);

                    egui::ScrollArea::vertical()
                        .id_salt("material_grid_scroll")
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            let card_w = 56.0_f32;
                            let card_h = 56.0_f32;
                            let spacing = 4.0_f32;
                            let cols = ((grid_width + spacing) / (card_w + spacing))
                                .floor()
                                .max(1.0) as usize;

                            let mut select: Option<usize> = None;

                            egui::Grid::new("mat_swatch_grid")
                                .spacing([spacing, spacing])
                                .min_col_width(card_w)
                                .max_col_width(card_w)
                                .show(ui, |ui| {
                                    for (i, entry) in self.edit_entries.iter().enumerate() {
                                        let is_selected = self.selected_material == Some(i);
                                        let (rect, response) = ui.allocate_exact_size(
                                            egui::vec2(card_w, card_h),
                                            egui::Sense::click(),
                                        );

                                        let col = crate::widgets::color32_from_rgb(entry.color);

                                        // Card background
                                        let bg = if response.hovered() {
                                            BG_HOVER
                                        } else {
                                            BG_CARD
                                        };
                                        ui.painter().rect_filled(
                                            rect,
                                            egui::CornerRadius::same(CARD_RADIUS),
                                            bg,
                                        );

                                        // Color swatch (top portion)
                                        let swatch_rect = egui::Rect::from_min_size(
                                            rect.min + egui::vec2(4.0, 4.0),
                                            egui::vec2(card_w - 8.0, card_h - 22.0),
                                        );
                                        ui.painter().rect_filled(
                                            swatch_rect,
                                            egui::CornerRadius::same(3),
                                            col,
                                        );

                                        // Emissive indicator
                                        if entry.emissive {
                                            ui.painter().circle_filled(
                                                egui::pos2(
                                                    swatch_rect.right() - 4.0,
                                                    swatch_rect.top() + 4.0,
                                                ),
                                                3.0,
                                                egui::Color32::from_rgb(255, 220, 80),
                                            );
                                        }

                                        // Selection border
                                        if is_selected {
                                            ui.painter().rect_stroke(
                                                rect,
                                                egui::CornerRadius::same(CARD_RADIUS),
                                                egui::Stroke::new(2.0, ACCENT),
                                                egui::StrokeKind::Inside,
                                            );
                                        }

                                        // Name label
                                        let name_truncated = if entry.name.len() > 8 {
                                            format!("{}...", &entry.name[..6])
                                        } else {
                                            entry.name.clone()
                                        };
                                        ui.painter().text(
                                            egui::pos2(rect.center().x, rect.bottom() - 4.0),
                                            egui::Align2::CENTER_BOTTOM,
                                            &name_truncated,
                                            egui::FontId::proportional(9.0),
                                            TEXT_SECONDARY,
                                        );

                                        if response.clicked() {
                                            select = Some(i);
                                        }

                                        // Dirty indicator
                                        if entry.dirty {
                                            ui.painter().circle_filled(
                                                egui::pos2(rect.right() - 5.0, rect.top() + 5.0),
                                                3.0,
                                                egui::Color32::from_rgb(255, 150, 50),
                                            );
                                        }

                                        if (i + 1) % cols == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });

                            if let Some(sel) = select {
                                self.selected_material = Some(sel);
                            }
                        });
                },
            );

            let (split_rect, split_resp) =
                ui.allocate_exact_size(egui::vec2(6.0, available.y), egui::Sense::drag());
            if split_resp.hovered() || split_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            ui.painter()
                .rect_filled(split_rect.shrink2(egui::vec2(2.0, 0.0)), 0.0, BORDER);
            if split_resp.dragged() {
                let dx = ui.ctx().input(|i| i.pointer.delta().x);
                resized_grid_width = Some((grid_width + dx).clamp(180.0, max_grid_width));
            }

            // Right side: material editor
            ui.vertical(|ui| {
                self.material_editor(ui);
            });
        });

        if let Some(width) = resized_grid_width {
            self.material_panel_width = width;
        }
    }

    /// Render the material editor for the currently selected material.
    fn material_editor(&mut self, ui: &mut egui::Ui) {
        let idx = match self.selected_material {
            Some(i) if i < self.edit_entries.len() => i,
            _ => {
                ui.colored_label(TEXT_SECONDARY, "No material selected.");
                ui.colored_label(
                    TEXT_SECONDARY,
                    "Select a material swatch on the left to edit it.",
                );
                return;
            }
        };

        // Split borrow: take editor_state out temporarily to avoid double-borrow.
        let mut editor_state = std::mem::take(&mut self.editor_state);
        let (mat_changed, action) = material_editor::material_editor_ui(
            ui,
            &mut self.edit_entries[idx],
            idx,
            &mut editor_state,
        );
        self.editor_state = editor_state;

        if mat_changed {
            self.edit_entries[idx].dirty = true;
        }

        // Handle actions
        match action {
            MaterialEditorAction::None => {}
            MaterialEditorAction::Duplicate(i) => {
                if let Some(src) = self.edit_entries.get(i).cloned() {
                    let new_id = self.edit_entries.iter().map(|e| e.id).max().unwrap_or(0) + 1;
                    let dup = MaterialEditEntry {
                        name: format!("{} Copy", src.name),
                        id: new_id,
                        dirty: true,
                        ..src
                    };
                    self.edit_entries.push(dup);
                    // Also add a display entry
                    let di = self.edit_entries.len() - 1;
                    let e = &self.edit_entries[di];
                    self.material_entries.push(MaterialDisplayEntry {
                        name: e.name.clone(),
                        color: e.color,
                        roughness: e.roughness,
                        metallic: e.metallic,
                        emissive: e.emissive,
                        id: e.id,
                    });
                    self.selected_material = Some(di);
                }
            }
            MaterialEditorAction::Delete(i) => {
                // Don't allow deleting Air (id=0) or if only one material left
                if i < self.edit_entries.len()
                    && self.edit_entries.len() > 1
                    && self.edit_entries[i].id != 0
                {
                    self.edit_entries.remove(i);
                    if i < self.material_entries.len() {
                        self.material_entries.remove(i);
                    }
                    if self.selected_material == Some(i) {
                        self.selected_material = if i > 0 { Some(i - 1) } else { Some(0) };
                    } else if let Some(sel) = self.selected_material {
                        if sel > i {
                            self.selected_material = Some(sel - 1);
                        }
                    }
                    // Mark all remaining as dirty to force sync
                    for e in &mut self.edit_entries {
                        e.dirty = true;
                    }
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Animation helper (kept for backward compat with editor_app.rs)
    // -----------------------------------------------------------------------

    pub fn update_animation(&mut self, dt: f32) -> bool {
        let target = if self.is_open { 1.0 } else { 0.0 };
        let speed = dt * 6.0;
        self.anim_progress += (target - self.anim_progress) * speed.min(1.0);
        if (self.anim_progress - target).abs() < 0.001 {
            self.anim_progress = target;
            false
        } else {
            true
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn truncate_name(name: &str, max_chars: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max_chars {
        name.to_string()
    } else {
        let truncated: String = chars[..max_chars.saturating_sub(2)].iter().collect();
        format!("{}…", truncated)
    }
}
