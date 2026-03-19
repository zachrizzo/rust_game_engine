//! Content Drawer — sliding asset browser that appears from the bottom on Ctrl+Space.

use std::path::PathBuf;

use crate::theme::{
    BG_CARD, BG_HOVER, BG_PANEL, BORDER, CARD_RADIUS, CONTENT_DRAWER_HEIGHT_FRAC, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
#[allow(unused_imports)]
use crate::theme::ACCENT;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A single entry in the content drawer's file listing.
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
    /// Short emoji/text icon for the asset type.
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Directory => "\u{1F4C1}", // folder
            Self::Scene => "\u{1F3AC}",     // clapper board
            Self::Material => "\u{1F3A8}",  // palette
            Self::Texture => "\u{1F5BC}",   // framed picture
            Self::Mesh => "\u{25B3}",       // triangle
            Self::Script => "\u{1F4DC}",    // scroll
            Self::Sound => "\u{1F50A}",     // speaker
            Self::Unknown => "\u{1F4C4}",   // page
        }
    }

    /// Human-readable label.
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
}

/// Detect [`AssetType`] from a file path's extension(s).
fn asset_type_from_path(path: &std::path::Path) -> AssetType {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    // Check compound extensions first.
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
        Some("png") | Some("jpg") | Some("jpeg") | Some("bmp") | Some("tga") | Some("hdr") => {
            AssetType::Texture
        }
        Some("glb") | Some("gltf") | Some("obj") | Some("fbx") => AssetType::Mesh,
        Some("rhai") => AssetType::Script,
        Some("ogg") | Some("wav") | Some("mp3") | Some("flac") => AssetType::Sound,
        Some("ron") => AssetType::Scene, // generic .ron fallback
        _ => AssetType::Unknown,
    }
}

// ---------------------------------------------------------------------------
// ContentDrawer
// ---------------------------------------------------------------------------

/// Type filter for the content drawer.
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

/// A cached material entry for the Materials view.
pub struct MaterialDisplayEntry {
    pub name: String,
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: bool,
    pub id: u16,
}

/// A bottom panel that lets the user browse project assets and materials.
pub struct ContentDrawer {
    /// Whether the drawer is expanded.
    pub is_open: bool,
    /// Current animation progress (kept for compatibility).
    pub anim_progress: f32,
    /// Directory currently being displayed.
    pub current_path: PathBuf,
    /// Text filter typed into the search box.
    pub search_filter: String,
    /// Show a grid of cards when `true`, otherwise show a list.
    pub grid_view: bool,
    /// Cached directory listing.
    pub entries: Vec<AssetEntry>,
    /// Set to `true` when the listing needs to be re-read from disk.
    pub needs_refresh: bool,
    /// Active type filter.
    pub active_filter: ContentFilter,
    /// Cached material entries (synced from VoxelWorldSettings).
    pub material_entries: Vec<MaterialDisplayEntry>,
}

impl Default for ContentDrawer {
    fn default() -> Self {
        Self {
            is_open: false,
            anim_progress: 0.0,
            current_path: PathBuf::from("assets"),
            search_filter: String::new(),
            grid_view: true,
            entries: Vec::new(),
            needs_refresh: true,
            active_filter: ContentFilter::All,
            material_entries: Vec::new(),
        }
    }
}

impl ContentDrawer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Toggle the drawer open / closed.
    pub fn toggle(&mut self) {
        self.is_open = !self.is_open;
    }

    /// Sync cached material list from voxel world materials.
    pub fn sync_materials(&mut self, materials: &[forge_terrain::VoxelMaterial]) {
        // Only rebuild if count changed (cheap check to avoid per-frame allocs).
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
    }

    /// Render the content drawer as a proper bottom panel (called when expanded).
    pub fn panel_ui(&mut self, ui: &mut egui::Ui) {
        if self.needs_refresh {
            self.refresh_entries();
        }

        // Header: title, type filter tabs, search, collapse button
        ui.horizontal(|ui| {
            ui.strong(egui::RichText::new("Content Browser").color(TEXT_PRIMARY).size(13.0));
            ui.separator();

            // Type filter tabs
            for filter in ContentFilter::all() {
                let is_active = self.active_filter == *filter;
                let text_color = if is_active { TEXT_PRIMARY } else { TEXT_SECONDARY };
                let bg = if is_active {
                    crate::theme::ACCENT
                } else {
                    egui::Color32::TRANSPARENT
                };
                let btn = egui::Button::new(
                    egui::RichText::new(filter.label()).size(10.0).color(text_color),
                )
                .fill(bg)
                .corner_radius(crate::theme::CORNER_RADIUS)
                .min_size(egui::vec2(0.0, 20.0));
                if ui.add(btn).clicked() {
                    self.active_filter = *filter;
                }
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // Collapse button
                if ui.small_button("Collapse").clicked() {
                    self.is_open = false;
                }
                // View toggle
                let view_label = if self.grid_view { "Grid" } else { "List" };
                if ui.small_button(view_label).clicked() {
                    self.grid_view = !self.grid_view;
                }
                // Search
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_filter)
                        .hint_text("Search...")
                        .desired_width(160.0),
                );
            });
        });

        ui.separator();

        // Content area based on active filter
        if self.active_filter == ContentFilter::Materials {
            self.materials_view(ui);
        } else {
            // Breadcrumb for file browsing
            self.breadcrumb_ui(ui);
            ui.add_space(2.0);
            if self.grid_view {
                self.filtered_grid_ui(ui);
            } else {
                self.filtered_list_ui(ui);
            }
        }
    }

    /// Render the materials grid view.
    fn materials_view(&self, ui: &mut egui::Ui) {
        let filter = self.search_filter.to_lowercase();

        egui::ScrollArea::vertical()
            .id_salt("content_materials_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let available_width = ui.available_width();
                let card_w: f32 = 100.0;
                let spacing: f32 = 6.0;
                let cols = ((available_width / (card_w + spacing)) as usize).max(1);
                let mut col = 0;

                ui.horizontal_wrapped(|ui| {
                    for mat in &self.material_entries {
                        if !filter.is_empty()
                            && !mat.name.to_lowercase().contains(&filter)
                        {
                            continue;
                        }

                        let color = egui::Color32::from_rgb(
                            (mat.color[0] * 255.0) as u8,
                            (mat.color[1] * 255.0) as u8,
                            (mat.color[2] * 255.0) as u8,
                        );

                        ui.vertical(|ui| {
                            // Color swatch (large)
                            let (rect, _) = ui.allocate_exact_size(
                                egui::vec2(card_w, 50.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(CARD_RADIUS),
                                color,
                            );
                            ui.painter().rect_stroke(
                                rect,
                                egui::CornerRadius::same(CARD_RADIUS),
                                egui::Stroke::new(1.0, BORDER),
                                egui::StrokeKind::Inside,
                            );

                            // PBR info overlay on swatch
                            let info = format!(
                                "R:{:.1} M:{:.1}",
                                mat.roughness, mat.metallic
                            );
                            ui.painter().text(
                                rect.right_bottom() + egui::vec2(-4.0, -2.0),
                                egui::Align2::RIGHT_BOTTOM,
                                &info,
                                egui::FontId::proportional(9.0),
                                egui::Color32::from_rgba_premultiplied(0, 0, 0, 180),
                            );

                            if mat.emissive {
                                ui.painter().text(
                                    rect.left_top() + egui::vec2(4.0, 2.0),
                                    egui::Align2::LEFT_TOP,
                                    "E",
                                    egui::FontId::proportional(10.0),
                                    egui::Color32::YELLOW,
                                );
                            }

                            // Name below
                            ui.label(
                                egui::RichText::new(&mat.name)
                                    .size(10.0)
                                    .color(TEXT_PRIMARY),
                            );
                        });

                        col += 1;
                        if col >= cols {
                            col = 0;
                        }
                    }
                });

                if self.material_entries.is_empty() {
                    ui.colored_label(
                        TEXT_SECONDARY,
                        "No materials. Generate terrain or add materials in Landscape mode.",
                    );
                }
            });
    }

    /// Grid view filtered by the active content filter.
    fn filtered_grid_ui(&mut self, ui: &mut egui::Ui) {
        let filter_lower = self.search_filter.to_lowercase();
        let type_filter = self.active_filter;
        let mut navigate_to: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .id_salt("content_files_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let available_width = ui.available_width();
                let card_width: f32 = 80.0;
                let spacing: f32 = 6.0;
                let cols = ((available_width / (card_width + spacing)) as usize).max(1);
                let mut col = 0;

                ui.horizontal_wrapped(|ui| {
                    for entry in &self.entries {
                        // Search filter
                        if !filter_lower.is_empty()
                            && !entry.name.to_lowercase().contains(&filter_lower)
                        {
                            continue;
                        }
                        // Type filter (directories always shown)
                        if !entry.is_directory && !type_filter.matches_asset_type(entry.asset_type) {
                            continue;
                        }

                        let label = format!("{}\n{}", entry.asset_type.icon(), entry.name);
                        let bg = if entry.is_directory { BG_CARD } else { BG_CARD };
                        let btn = egui::Button::new(
                            egui::RichText::new(&label).size(10.0).color(TEXT_PRIMARY),
                        )
                        .fill(bg)
                        .corner_radius(crate::theme::CORNER_RADIUS)
                        .min_size(egui::vec2(card_width, 60.0));

                        if ui.add(btn).double_clicked() && entry.is_directory {
                            navigate_to = Some(entry.path.clone());
                        }

                        col += 1;
                        if col >= cols {
                            col = 0;
                        }
                    }
                });

                if self.entries.is_empty() {
                    ui.colored_label(TEXT_SECONDARY, "(empty directory)");
                }
            });

        if let Some(path) = navigate_to {
            self.current_path = path;
            self.needs_refresh = true;
        }
    }

    /// List view filtered by the active content filter.
    fn filtered_list_ui(&mut self, ui: &mut egui::Ui) {
        let filter_lower = self.search_filter.to_lowercase();
        let type_filter = self.active_filter;
        let mut navigate_to: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .id_salt("content_files_list_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for entry in &self.entries {
                    if !filter_lower.is_empty()
                        && !entry.name.to_lowercase().contains(&filter_lower)
                    {
                        continue;
                    }
                    if !entry.is_directory && !type_filter.matches_asset_type(entry.asset_type) {
                        continue;
                    }

                    let label = format!("{} {}", entry.asset_type.icon(), entry.name);
                    if ui
                        .selectable_label(false, &label)
                        .double_clicked()
                        && entry.is_directory
                    {
                        navigate_to = Some(entry.path.clone());
                    }
                }

                if self.entries.is_empty() {
                    ui.colored_label(TEXT_SECONDARY, "(empty directory)");
                }
            });

        if let Some(path) = navigate_to {
            self.current_path = path;
            self.needs_refresh = true;
        }
    }

    /// Smoothly animate `anim_progress` toward the target (`is_open`).
    ///
    /// Returns `true` if the animation is still in progress (caller should
    /// request a repaint).
    pub fn update_animation(&mut self, dt: f32) -> bool {
        let target = if self.is_open { 1.0 } else { 0.0 };
        let speed = dt * 6.0;
        self.anim_progress += (target - self.anim_progress) * speed.min(1.0);

        // Snap when close enough.
        if (self.anim_progress - target).abs() < 0.001 {
            self.anim_progress = target;
            false
        } else {
            true
        }
    }

    /// Scan `current_path` and populate `entries`.
    ///
    /// Directories come first (sorted), then files (sorted). Hidden entries
    /// (names starting with `.`) are excluded.
    pub fn refresh_entries(&mut self) {
        self.entries.clear();
        self.needs_refresh = false;

        let read_dir = match std::fs::read_dir(&self.current_path) {
            Ok(rd) => rd,
            Err(_) => return,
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

        self.entries.append(&mut dirs);
        self.entries.append(&mut files);
    }

    // -----------------------------------------------------------------------
    // UI
    // -----------------------------------------------------------------------

    /// Render the content drawer at the bottom of `available_rect`.
    pub fn ui(&mut self, ui: &mut egui::Ui, available_rect: egui::Rect) {
        if self.needs_refresh {
            self.refresh_entries();
        }

        let height = available_rect.height() * CONTENT_DRAWER_HEIGHT_FRAC * self.anim_progress;
        if height < 1.0 {
            return;
        }

        let drawer_rect = egui::Rect::from_min_size(
            egui::pos2(available_rect.left(), available_rect.bottom() - height),
            egui::vec2(available_rect.width(), height),
        );

        // Background.
        ui.painter().rect_filled(
            drawer_rect,
            egui::CornerRadius::same(0),
            BG_PANEL,
        );

        // Top border line.
        ui.painter().line_segment(
            [drawer_rect.left_top(), drawer_rect.right_top()],
            egui::Stroke::new(1.0, BORDER),
        );

        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(drawer_rect));
        child_ui.set_clip_rect(drawer_rect);

        child_ui.vertical(|ui| {
            ui.add_space(4.0);
            self.header_ui(ui);
            ui.add_space(2.0);
            ui.separator();

            if self.grid_view {
                self.grid_ui(ui);
            } else {
                self.list_ui(ui);
            }
        });
    }

    /// Render the header bar: title, breadcrumb, search, view toggle.
    fn header_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.colored_label(TEXT_PRIMARY, egui::RichText::new("Content Drawer").strong());
            ui.separator();

            // Breadcrumb navigation.
            self.breadcrumb_ui(ui);

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // View toggle.
                let view_label = if self.grid_view { "Grid" } else { "List" };
                if ui.button(view_label).clicked() {
                    self.grid_view = !self.grid_view;
                }

                // Search box.
                ui.add(
                    egui::TextEdit::singleline(&mut self.search_filter)
                        .hint_text("Search...")
                        .desired_width(160.0),
                );
            });
        });
    }

    /// Clickable breadcrumb showing the current path.
    fn breadcrumb_ui(&mut self, ui: &mut egui::Ui) {
        let components: Vec<String> = self
            .current_path
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect();

        let mut navigate_to: Option<PathBuf> = None;

        // Up button.
        if components.len() > 1 {
            if ui.small_button("\u{2B06} Up").clicked() {
                if let Some(parent) = self.current_path.parent() {
                    navigate_to = Some(parent.to_path_buf());
                }
            }
            ui.separator();
        }

        for (i, comp) in components.iter().enumerate() {
            if i > 0 {
                ui.colored_label(TEXT_SECONDARY, "/");
            }
            let crumb = egui::Label::new(
                egui::RichText::new(comp).color(TEXT_PRIMARY),
            )
            .sense(egui::Sense::click());
            if ui.add(crumb).clicked() {
                let path: PathBuf = components[..=i].iter().collect();
                navigate_to = Some(path);
            }
        }

        if let Some(path) = navigate_to {
            self.current_path = path;
            self.needs_refresh = true;
        }
    }

    /// Grid view: cards of ~80x90 px each.
    fn grid_ui(&mut self, ui: &mut egui::Ui) {
        let filter = self.search_filter.to_lowercase();
        let mut navigate_to: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let available_width = ui.available_width();
                let card_width: f32 = 80.0;
                let card_height: f32 = 90.0;
                let spacing: f32 = 6.0;
                let cols = ((available_width + spacing) / (card_width + spacing))
                    .floor()
                    .max(1.0) as usize;

                let filtered: Vec<usize> = (0..self.entries.len())
                    .filter(|&i| {
                        filter.is_empty()
                            || self.entries[i].name.to_lowercase().contains(&filter)
                    })
                    .collect();

                egui::Grid::new("content_drawer_grid")
                    .spacing([spacing, spacing])
                    .min_col_width(card_width)
                    .max_col_width(card_width)
                    .show(ui, |ui| {
                        for (idx, &entry_i) in filtered.iter().enumerate() {
                            let entry = &self.entries[entry_i];
                            let icon = entry.asset_type.icon();
                            let name = &entry.name;

                            let (rect, response) = ui.allocate_exact_size(
                                egui::vec2(card_width, card_height),
                                egui::Sense::click(),
                            );

                            // Card background.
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

                            // Icon.
                            let icon_pos = egui::pos2(
                                rect.center().x,
                                rect.top() + card_height * 0.35,
                            );
                            ui.painter().text(
                                icon_pos,
                                egui::Align2::CENTER_CENTER,
                                icon,
                                egui::FontId::proportional(24.0),
                                TEXT_PRIMARY,
                            );

                            // Name (truncated).
                            let name_pos = egui::pos2(
                                rect.center().x,
                                rect.bottom() - 14.0,
                            );
                            let truncated = if name.len() > 12 {
                                format!("{}...", &name[..9])
                            } else {
                                name.clone()
                            };
                            ui.painter().text(
                                name_pos,
                                egui::Align2::CENTER_CENTER,
                                &truncated,
                                egui::FontId::proportional(10.0),
                                TEXT_SECONDARY,
                            );

                            if response.clicked() && entry.is_directory {
                                navigate_to = Some(entry.path.clone());
                            }

                            // End row.
                            if (idx + 1) % cols == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });

        if let Some(path) = navigate_to {
            self.current_path = path;
            self.needs_refresh = true;
        }
    }

    /// List view: single row per entry.
    fn list_ui(&mut self, ui: &mut egui::Ui) {
        let filter = self.search_filter.to_lowercase();
        let mut navigate_to: Option<PathBuf> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for entry in &self.entries {
                    if !filter.is_empty()
                        && !entry.name.to_lowercase().contains(&filter)
                    {
                        continue;
                    }

                    let response = ui.horizontal(|ui| {
                        ui.colored_label(TEXT_SECONDARY, entry.asset_type.icon());
                        ui.colored_label(
                            TEXT_SECONDARY,
                            egui::RichText::new(entry.asset_type.label())
                                .small(),
                        );
                        let label = egui::Label::new(
                            egui::RichText::new(&entry.name).color(TEXT_PRIMARY),
                        )
                        .sense(egui::Sense::click());
                        ui.add(label)
                    });

                    if response.inner.clicked() && entry.is_directory {
                        navigate_to = Some(entry.path.clone());
                    }
                }
            });

        if let Some(path) = navigate_to {
            self.current_path = path;
            self.needs_refresh = true;
        }
    }
}
