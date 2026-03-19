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

/// A cached material entry for the Materials view (used by material_picker widget).
pub struct MaterialDisplayEntry {
    pub name: String,
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: bool,
    pub id: u16,
}

/// Full editable material entry for the material editor panel.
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
    /// Set to true when any field was modified this frame.
    pub dirty: bool,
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
    /// Cached material entries (synced from VoxelWorldSettings) — display-only subset.
    pub material_entries: Vec<MaterialDisplayEntry>,
    /// Index of the currently selected material for editing (None = no selection).
    pub selected_material: Option<usize>,
    /// Full editable material entries for the material editor panel.
    pub edit_entries: Vec<MaterialEditEntry>,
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
            selected_material: None,
            edit_entries: Vec::new(),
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

        // Rebuild edit entries if count changed. Don't overwrite dirty entries.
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
        // Keep selected_material in range
        if let Some(sel) = self.selected_material {
            if sel >= self.edit_entries.len() {
                self.selected_material = None;
            }
        }
    }

    /// Returns indices of edited materials that are dirty, consuming the dirty flags.
    /// Also syncs dirty edits back to the display entries.
    pub fn take_dirty_material_indices(&mut self) -> Vec<usize> {
        let mut dirty_indices = Vec::new();
        for (i, entry) in self.edit_entries.iter_mut().enumerate() {
            if entry.dirty {
                entry.dirty = false;
                dirty_indices.push(i);
                // Also update the display entries to keep them in sync.
                if let Some(display) = self.material_entries.get_mut(i) {
                    display.name = entry.name.clone();
                    display.color = entry.color;
                    display.roughness = entry.roughness;
                    display.metallic = entry.metallic;
                    display.emissive = entry.emissive;
                }
            }
        }
        dirty_indices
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

    /// Render the materials grid view, optionally with an editor panel on the right.
    fn materials_view(&mut self, ui: &mut egui::Ui) {
        let has_selection = self.selected_material.is_some();
        let available = ui.available_rect_before_wrap();
        let editor_width = if has_selection { 280.0 } else { 0.0 };
        let grid_width = (available.width() - editor_width - if has_selection { 8.0 } else { 0.0 })
            .max(100.0);

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(grid_width, available.height()),
                egui::Layout::top_down(egui::Align::LEFT),
                |ui| {
                    self.materials_grid(ui);
                },
            );
            if has_selection {
                ui.separator();
                ui.allocate_ui_with_layout(
                    egui::vec2(editor_width, available.height()),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        self.material_editor(ui);
                    },
                );
            }
        });
    }

    /// Render the clickable material swatch grid.
    fn materials_grid(&mut self, ui: &mut egui::Ui) {
        let filter = self.search_filter.to_lowercase();
        let selected = self.selected_material;

        egui::ScrollArea::vertical()
            .id_salt("content_materials_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let available_width = ui.available_width();
                let card_w: f32 = 100.0;
                let spacing: f32 = 6.0;
                let cols = ((available_width / (card_w + spacing)) as usize).max(1);
                let mut col = 0;
                let mut clicked_index: Option<usize> = None;

                ui.horizontal_wrapped(|ui| {
                    for (index, mat) in self.material_entries.iter().enumerate() {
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

                        let is_selected = selected == Some(index);

                        let response = ui.vertical(|ui| {
                            // Color swatch (large) — clickable
                            let (rect, resp) = ui.allocate_exact_size(
                                egui::vec2(card_w, 50.0),
                                egui::Sense::click(),
                            );
                            ui.painter().rect_filled(
                                rect,
                                egui::CornerRadius::same(CARD_RADIUS),
                                color,
                            );

                            // Border: accent if selected, normal otherwise
                            let border_color = if is_selected {
                                crate::theme::ACCENT
                            } else {
                                BORDER
                            };
                            let border_width = if is_selected { 2.0 } else { 1.0 };
                            ui.painter().rect_stroke(
                                rect,
                                egui::CornerRadius::same(CARD_RADIUS),
                                egui::Stroke::new(border_width, border_color),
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

                            resp
                        });

                        if response.inner.clicked() {
                            clicked_index = Some(index);
                        }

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

                // Apply click after iteration to avoid borrow issues
                if let Some(idx) = clicked_index {
                    if self.selected_material == Some(idx) {
                        // Clicking the already-selected material deselects it
                        self.selected_material = None;
                    } else {
                        self.selected_material = Some(idx);
                    }
                }
            });
    }

    /// Render the material property editor for the selected material.
    fn material_editor(&mut self, ui: &mut egui::Ui) {
        let idx = match self.selected_material {
            Some(i) if i < self.edit_entries.len() => i,
            _ => {
                ui.colored_label(TEXT_SECONDARY, "No material selected.");
                return;
            }
        };

        egui::ScrollArea::vertical()
            .id_salt("material_editor_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // Close button
                ui.horizontal(|ui| {
                    ui.strong(
                        egui::RichText::new("Material Editor")
                            .color(TEXT_PRIMARY)
                            .size(12.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("X").clicked() {
                            self.selected_material = None;
                        }
                    });
                });
                ui.separator();

                // We need to work with the entry via index to satisfy the borrow checker.
                let entry = &mut self.edit_entries[idx];

                // Header: editable name
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Name")
                            .size(10.0)
                            .color(TEXT_SECONDARY),
                    );
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut entry.name)
                                .desired_width(180.0)
                                .id(egui::Id::new("mat_editor_name")),
                        )
                        .changed()
                    {
                        entry.dirty = true;
                    }
                });

                ui.add_space(4.0);

                // Large color swatch preview
                let preview_color = egui::Color32::from_rgb(
                    (entry.color[0] * 255.0) as u8,
                    (entry.color[1] * 255.0) as u8,
                    (entry.color[2] * 255.0) as u8,
                );
                let (preview_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width().min(260.0), 40.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(
                    preview_rect,
                    egui::CornerRadius::same(CARD_RADIUS),
                    preview_color,
                );
                ui.painter().rect_stroke(
                    preview_rect,
                    egui::CornerRadius::same(CARD_RADIUS),
                    egui::Stroke::new(1.0, BORDER),
                    egui::StrokeKind::Inside,
                );

                ui.add_space(4.0);

                // Color editor
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Color")
                            .size(10.0)
                            .color(TEXT_SECONDARY),
                    );
                    if ui
                        .color_edit_button_rgb(&mut entry.color)
                        .changed()
                    {
                        entry.dirty = true;
                    }
                });

                ui.add_space(6.0);

                // ── Properties section ──
                ui.label(
                    egui::RichText::new("Properties")
                        .size(11.0)
                        .color(TEXT_PRIMARY)
                        .strong(),
                );
                ui.separator();

                egui::Grid::new("mat_editor_props")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Hardness")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::DragValue::new(&mut entry.hardness)
                                    .range(0.0..=10.0)
                                    .speed(0.05),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Rarity")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(egui::Slider::new(&mut entry.rarity, 0.0..=1.0))
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Emissive")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui.checkbox(&mut entry.emissive, "").changed() {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Transparent")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui.checkbox(&mut entry.transparent, "").changed() {
                            entry.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(6.0);

                // ── PBR section ──
                ui.label(
                    egui::RichText::new("PBR")
                        .size(11.0)
                        .color(TEXT_PRIMARY)
                        .strong(),
                );
                ui.separator();

                egui::Grid::new("mat_editor_pbr")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Roughness")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(egui::Slider::new(&mut entry.roughness, 0.0..=1.0))
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Metallic")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(egui::Slider::new(&mut entry.metallic, 0.0..=1.0))
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Texture Scale")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::DragValue::new(&mut entry.texture_scale)
                                    .range(0.01..=10.0)
                                    .speed(0.01),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(6.0);

                // ── Textures section ──
                ui.label(
                    egui::RichText::new("Textures")
                        .size(11.0)
                        .color(TEXT_PRIMARY)
                        .strong(),
                );
                ui.separator();

                egui::Grid::new("mat_editor_textures")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Albedo")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut entry.albedo_texture)
                                    .desired_width(160.0)
                                    .hint_text("(none)")
                                    .id(egui::Id::new("mat_editor_albedo_tex")),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Normal")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut entry.normal_texture)
                                    .desired_width(160.0)
                                    .hint_text("(none)")
                                    .id(egui::Id::new("mat_editor_normal_tex")),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Rough/Metal")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(
                                    &mut entry.roughness_metallic_texture,
                                )
                                .desired_width(160.0)
                                .hint_text("(none)")
                                .id(egui::Id::new("mat_editor_rm_tex")),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(6.0);

                // ── Detail section ──
                ui.label(
                    egui::RichText::new("Detail")
                        .size(11.0)
                        .color(TEXT_PRIMARY)
                        .strong(),
                );
                ui.separator();

                egui::Grid::new("mat_editor_detail")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Fade Start")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::DragValue::new(&mut entry.detail_fade_start)
                                    .range(0.0..=256.0)
                                    .speed(0.5),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();

                        ui.label(
                            egui::RichText::new("Fade End")
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::DragValue::new(&mut entry.detail_fade_end)
                                    .range(0.0..=256.0)
                                    .speed(0.5),
                            )
                            .changed()
                        {
                            entry.dirty = true;
                        }
                        ui.end_row();
                    });

                ui.add_space(4.0);

                // Material ID (read-only)
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("ID: {}", entry.id))
                            .size(9.0)
                            .color(TEXT_SECONDARY),
                    );
                });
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
