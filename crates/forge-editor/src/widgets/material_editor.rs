//! Full-featured material editor widget with PBR preview, AI-powered generation,
//! and organized property editing via tabs.
//!
//! This module provides a standalone material editor that can be embedded anywhere
//! in the editor UI. It replaces the simple property grid with a rich editing
//! experience including a live PBR sphere preview, tabbed property editing, and
//! an AI material generator backed by keyword-to-PBR mapping.

use crate::panels::content_drawer::MaterialEditEntry;
use crate::theme::{
    ACCENT, ACCENT_ACTIVE, BG_CARD, CHANNEL_B, CHANNEL_G, CHANNEL_R, CORNER_RADIUS, TEXT_DISABLED,
    TEXT_PRIMARY, TEXT_SECONDARY,
};
use super::{
    color32_from_rgb, file_browse_row, mat_checkbox_row, mat_drag_row, mat_slider_row,
    preset_button_row, rgb_channel_drag, section_header, slider_with_hints,
};

// ---------------------------------------------------------------------------
// State types
// ---------------------------------------------------------------------------

/// Persistent state for the material editor widget.
pub struct MaterialEditorState {
    /// AI generation prompt text.
    pub ai_prompt: String,
    /// Whether AI generation is in progress (for UI feedback).
    pub ai_generating: bool,
    /// Active editor tab.
    pub active_tab: MaterialEditorTab,
    /// Preview rotation angle (for sphere preview).
    pub preview_rotation: f32,
    /// Whether the AI section is collapsed.
    pub ai_section_open: bool,
}

impl Default for MaterialEditorState {
    fn default() -> Self {
        Self {
            ai_prompt: String::new(),
            ai_generating: false,
            active_tab: MaterialEditorTab::Properties,
            preview_rotation: 0.0,
            ai_section_open: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MaterialEditorTab {
    Properties,
    Textures,
    Advanced,
}

impl MaterialEditorTab {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Properties => "Properties",
            Self::Textures => "Textures",
            Self::Advanced => "Advanced",
        }
    }

    pub fn all() -> &'static [MaterialEditorTab] {
        &[Self::Properties, Self::Textures, Self::Advanced]
    }
}

// ---------------------------------------------------------------------------
// AI material generation (rule-based keyword mapping)
// ---------------------------------------------------------------------------

/// Intermediate properties produced by the AI generator.
struct MaterialProperties {
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
    emissive: bool,
    transparent: bool,
    hardness: f32,
}

/// Generate PBR material properties from a natural-language prompt using
/// keyword matching. This provides instant feedback without needing an
/// external API call.
fn generate_material_from_prompt(prompt: &str) -> MaterialProperties {
    let prompt_lower = prompt.to_lowercase();

    // Start with defaults
    let mut props = MaterialProperties {
        color: [0.5, 0.5, 0.5],
        roughness: 0.5,
        metallic: 0.0,
        emissive: false,
        transparent: false,
        hardness: 5.0,
    };

    // --- Color keywords ---
    if prompt_lower.contains("red") {
        props.color = [0.8, 0.1, 0.1];
    } else if prompt_lower.contains("blue") {
        props.color = [0.1, 0.2, 0.8];
    } else if prompt_lower.contains("green") {
        props.color = [0.1, 0.7, 0.1];
    } else if prompt_lower.contains("white") {
        props.color = [0.95, 0.95, 0.95];
    } else if prompt_lower.contains("black") {
        props.color = [0.05, 0.05, 0.05];
    } else if prompt_lower.contains("yellow") {
        props.color = [0.9, 0.8, 0.1];
    } else if prompt_lower.contains("orange") {
        props.color = [0.9, 0.5, 0.1];
    } else if prompt_lower.contains("purple") {
        props.color = [0.5, 0.1, 0.7];
    } else if prompt_lower.contains("pink") {
        props.color = [0.9, 0.4, 0.6];
    } else if prompt_lower.contains("brown") {
        props.color = [0.4, 0.25, 0.1];
    } else if prompt_lower.contains("gray") || prompt_lower.contains("grey") {
        props.color = [0.5, 0.5, 0.5];
    }

    // --- Metal keywords (override color + PBR) ---
    if prompt_lower.contains("gold") {
        props.color = [1.0, 0.76, 0.33];
        props.metallic = 1.0;
        props.roughness = 0.2;
        props.hardness = 3.0;
    } else if prompt_lower.contains("silver") {
        props.color = [0.97, 0.96, 0.91];
        props.metallic = 1.0;
        props.roughness = 0.15;
        props.hardness = 3.0;
    } else if prompt_lower.contains("copper") {
        props.color = [0.95, 0.64, 0.54];
        props.metallic = 1.0;
        props.roughness = 0.25;
        props.hardness = 3.5;
    } else if prompt_lower.contains("iron") || prompt_lower.contains("steel") {
        props.color = [0.56, 0.57, 0.58];
        props.metallic = 1.0;
        props.roughness = 0.3;
        props.hardness = 7.0;
    } else if prompt_lower.contains("rust") {
        props.color = [0.6, 0.25, 0.1];
        props.metallic = 0.3;
        props.roughness = 0.9;
        props.hardness = 4.0;
    } else if prompt_lower.contains("chrome") {
        props.color = [0.9, 0.9, 0.92];
        props.metallic = 1.0;
        props.roughness = 0.05;
        props.hardness = 6.0;
    } else if prompt_lower.contains("bronze") {
        props.color = [0.8, 0.5, 0.2];
        props.metallic = 1.0;
        props.roughness = 0.35;
        props.hardness = 4.0;
    }

    // --- Wood keywords ---
    if prompt_lower.contains("wood") || prompt_lower.contains("timber") {
        props.color = [0.45, 0.3, 0.15];
        props.metallic = 0.0;
        props.roughness = 0.7;
        props.hardness = 4.0;
    } else if prompt_lower.contains("oak") {
        props.color = [0.55, 0.35, 0.15];
        props.metallic = 0.0;
        props.roughness = 0.65;
        props.hardness = 5.0;
    } else if prompt_lower.contains("pine") {
        props.color = [0.7, 0.55, 0.3];
        props.metallic = 0.0;
        props.roughness = 0.75;
        props.hardness = 3.0;
    } else if prompt_lower.contains("mahogany") {
        props.color = [0.35, 0.15, 0.1];
        props.metallic = 0.0;
        props.roughness = 0.5;
        props.hardness = 6.0;
    }

    // --- Stone keywords ---
    if prompt_lower.contains("stone") || prompt_lower.contains("rock") {
        props.color = [0.5, 0.48, 0.45];
        props.metallic = 0.0;
        props.roughness = 0.85;
        props.hardness = 8.0;
    } else if prompt_lower.contains("marble") {
        props.color = [0.95, 0.93, 0.9];
        props.metallic = 0.0;
        props.roughness = 0.15;
        props.hardness = 6.0;
    } else if prompt_lower.contains("granite") {
        props.color = [0.45, 0.42, 0.4];
        props.metallic = 0.0;
        props.roughness = 0.6;
        props.hardness = 9.0;
    } else if prompt_lower.contains("slate") {
        props.color = [0.3, 0.33, 0.35];
        props.metallic = 0.0;
        props.roughness = 0.5;
        props.hardness = 7.0;
    }

    // --- Glass / crystal ---
    if prompt_lower.contains("glass") || prompt_lower.contains("crystal") {
        props.color = [0.9, 0.95, 1.0];
        props.metallic = 0.0;
        props.roughness = 0.05;
        props.transparent = true;
        props.hardness = 5.5;
    }

    // --- Construction ---
    if prompt_lower.contains("concrete") || prompt_lower.contains("cement") {
        props.color = [0.6, 0.58, 0.55];
        props.metallic = 0.0;
        props.roughness = 0.95;
        props.hardness = 7.0;
    } else if prompt_lower.contains("brick") {
        props.color = [0.65, 0.25, 0.15];
        props.metallic = 0.0;
        props.roughness = 0.85;
        props.hardness = 6.0;
    }

    // --- Natural ---
    if prompt_lower.contains("grass") || prompt_lower.contains("lawn") {
        props.color = [0.2, 0.55, 0.1];
        props.metallic = 0.0;
        props.roughness = 0.9;
        props.hardness = 1.0;
    } else if prompt_lower.contains("dirt")
        || prompt_lower.contains("soil")
        || prompt_lower.contains("earth")
    {
        props.color = [0.35, 0.25, 0.15];
        props.metallic = 0.0;
        props.roughness = 0.95;
        props.hardness = 2.0;
    } else if prompt_lower.contains("sand") {
        props.color = [0.85, 0.75, 0.55];
        props.metallic = 0.0;
        props.roughness = 0.8;
        props.hardness = 2.0;
    } else if prompt_lower.contains("snow") || prompt_lower.contains("ice") {
        props.color = [0.92, 0.95, 1.0];
        props.metallic = 0.0;
        props.roughness = 0.3;
        props.hardness = 3.0;
    }

    // --- Special ---
    if prompt_lower.contains("lava") || prompt_lower.contains("magma") {
        props.color = [0.95, 0.3, 0.05];
        props.metallic = 0.0;
        props.roughness = 0.8;
        props.emissive = true;
        props.hardness = 9.0;
    } else if prompt_lower.contains("neon") || prompt_lower.contains("glow") {
        props.emissive = true;
    }

    if prompt_lower.contains("water") || prompt_lower.contains("liquid") {
        props.color = [0.1, 0.3, 0.6];
        props.metallic = 0.0;
        props.roughness = 0.05;
        props.transparent = true;
        props.hardness = 0.0;
    }

    // --- Fabrics / soft ---
    if prompt_lower.contains("fabric")
        || prompt_lower.contains("cloth")
        || prompt_lower.contains("cotton")
    {
        props.roughness = 0.95;
        props.metallic = 0.0;
        props.hardness = 1.0;
    } else if prompt_lower.contains("leather") {
        props.color = [0.4, 0.25, 0.15];
        props.roughness = 0.7;
        props.metallic = 0.0;
        props.hardness = 3.0;
    } else if prompt_lower.contains("rubber") || prompt_lower.contains("plastic") {
        props.roughness = 0.5;
        props.metallic = 0.0;
        props.hardness = 2.0;
    }

    // --- Modifiers (applied last) ---
    if prompt_lower.contains("shiny")
        || prompt_lower.contains("polished")
        || prompt_lower.contains("glossy")
    {
        props.roughness = (props.roughness * 0.3).min(0.15);
    }
    if prompt_lower.contains("rough")
        || prompt_lower.contains("matte")
        || prompt_lower.contains("worn")
    {
        props.roughness = (props.roughness + 0.3).min(1.0);
    }
    if prompt_lower.contains("dark") {
        props.color = [
            props.color[0] * 0.4,
            props.color[1] * 0.4,
            props.color[2] * 0.4,
        ];
    }
    if prompt_lower.contains("light") || prompt_lower.contains("pale") {
        props.color = [
            (props.color[0] + 0.4).min(1.0),
            (props.color[1] + 0.4).min(1.0),
            (props.color[2] + 0.4).min(1.0),
        ];
    }
    if prompt_lower.contains("metallic") || prompt_lower.contains("metal") {
        props.metallic = (props.metallic + 0.5).min(1.0);
    }

    props
}

/// Apply generated properties to a material edit entry.
fn apply_generated_props(entry: &mut MaterialEditEntry, props: &MaterialProperties) {
    entry.color = props.color;
    entry.roughness = props.roughness;
    entry.metallic = props.metallic;
    entry.emissive = props.emissive;
    entry.transparent = props.transparent;
    entry.hardness = props.hardness;
    entry.dirty = true;
}

// ---------------------------------------------------------------------------
// PBR sphere preview
// ---------------------------------------------------------------------------

/// Draw an approximate PBR sphere preview using egui's painter.
///
/// Renders concentric circles with brightness gradients to simulate
/// diffuse lighting and specular highlights. Not physically accurate,
/// but provides a useful visual approximation of the material appearance.
fn draw_material_preview(
    ui: &mut egui::Ui,
    color: [f32; 3],
    roughness: f32,
    metallic: f32,
    emissive: bool,
) {
    let size = 100.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let center = rect.center();
    let radius = size * 0.45;

    let painter = ui.painter();

    // Dark background circle
    painter.circle_filled(center, radius + 2.0, egui::Color32::from_rgb(20, 20, 20));

    // Draw sphere with simple lighting simulation.
    // Paint concentric circles from outside to inside (largest first).
    let steps = 20u32;
    for i in (0..steps).rev() {
        let t = i as f32 / steps as f32; // 0 = center, 1 = edge

        // Diffuse: darker at edges (Lambert cosine law approximation)
        let ndotl = (1.0 - t * t).sqrt();
        // Specular: concentrated highlight based on roughness
        let spec_power = (1.0 - roughness) * 64.0 + 2.0;
        let spec = ndotl.powf(spec_power) * (1.0 - roughness) * 0.8;

        // Metallic affects specular color:
        //   metallic = specular is tinted by base color
        //   non-metallic = specular is white
        let spec_r = if metallic > 0.5 {
            color[0] * spec
        } else {
            spec
        };
        let spec_g = if metallic > 0.5 {
            color[1] * spec
        } else {
            spec
        };
        let spec_b = if metallic > 0.5 {
            color[2] * spec
        } else {
            spec
        };

        let diffuse = ndotl * 0.7 + 0.3; // ambient floor
        let final_r = (color[0] * diffuse + spec_r).min(1.0);
        let final_g = (color[1] * diffuse + spec_g).min(1.0);
        let final_b = (color[2] * diffuse + spec_b).min(1.0);

        let c = egui::Color32::from_rgb(
            (final_r * 255.0) as u8,
            (final_g * 255.0) as u8,
            (final_b * 255.0) as u8,
        );

        // Draw from largest to smallest radius
        let ring_radius = radius * (1.0 - t);
        if ring_radius > 0.5 {
            painter.circle_filled(center, ring_radius, c);
        }
    }

    // Emissive glow ring
    if emissive {
        painter.circle_stroke(
            center,
            radius + 3.0,
            egui::Stroke::new(
                2.0,
                egui::Color32::from_rgba_premultiplied(
                    (color[0] * 200.0) as u8,
                    (color[1] * 200.0) as u8,
                    (color[2] * 200.0) as u8,
                    100,
                ),
            ),
        );
    }
}

// ---------------------------------------------------------------------------
// Main material editor UI
// ---------------------------------------------------------------------------

/// Action returned from the material editor so the caller can handle
/// operations that require access to the full entry list.
pub enum MaterialEditorAction {
    /// No action needed.
    None,
    /// The user requested to duplicate the material at the given index.
    Duplicate(usize),
    /// The user requested to delete the material at the given index.
    Delete(usize),
}

/// Render the full material editor for the given `MaterialEditEntry`.
///
/// Returns `(changed, action)`:
/// - `changed`: whether any property was modified (caller should mark dirty)
/// - `action`: any high-level action that requires caller coordination
pub fn material_editor_ui(
    ui: &mut egui::Ui,
    entry: &mut MaterialEditEntry,
    entry_index: usize,
    state: &mut MaterialEditorState,
) -> (bool, MaterialEditorAction) {
    let mut changed = false;
    let mut action = MaterialEditorAction::None;

    egui::ScrollArea::vertical()
        .id_salt("material_editor_scroll")
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            // ── 1. Header Bar ──────────────────────────────────────────
            ui.horizontal(|ui| {
                ui.strong(
                    egui::RichText::new("Material Editor")
                        .size(14.0)
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(8.0);
                // Material ID badge
                ui.label(
                    egui::RichText::new(format!("ID: {}", entry.id))
                        .size(10.0)
                        .color(TEXT_DISABLED)
                        .background_color(BG_CARD),
                );
            });
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                // Editable name
                ui.label(
                    egui::RichText::new("Name:")
                        .size(11.0)
                        .color(TEXT_SECONDARY),
                );
                let name_resp = ui.add(
                    egui::TextEdit::singleline(&mut entry.name)
                        .desired_width(180.0)
                        .font(egui::FontId::proportional(13.0)),
                );
                if name_resp.changed() {
                    changed = true;
                }

                ui.add_space(8.0);

                // Duplicate button
                let dup_btn = egui::Button::new(
                    egui::RichText::new("Duplicate")
                        .size(10.0)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_CARD)
                .corner_radius(CORNER_RADIUS);
                if ui
                    .add(dup_btn)
                    .on_hover_text("Create a copy of this material")
                    .clicked()
                {
                    action = MaterialEditorAction::Duplicate(entry_index);
                }

                // Delete button
                let del_btn = egui::Button::new(
                    egui::RichText::new("Delete")
                        .size(10.0)
                        .color(egui::Color32::from_rgb(220, 80, 80)),
                )
                .fill(BG_CARD)
                .corner_radius(CORNER_RADIUS);
                if ui
                    .add(del_btn)
                    .on_hover_text("Delete this material")
                    .clicked()
                {
                    action = MaterialEditorAction::Delete(entry_index);
                }
            });
            ui.add_space(4.0);
            ui.separator();

            // ── 2. Material Preview ────────────────────────────────────
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                // Sphere preview
                draw_material_preview(
                    ui,
                    entry.color,
                    entry.roughness,
                    entry.metallic,
                    entry.emissive,
                );

                ui.add_space(8.0);

                // Quick info next to sphere
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    let base_col = color32_from_rgb(entry.color);
                    let [cr, cg, cb, _] = base_col.to_array();
                    ui.label(
                        egui::RichText::new(&entry.name)
                            .size(13.0)
                            .color(TEXT_PRIMARY)
                            .strong(),
                    );
                    ui.horizontal(|ui| {
                        // Color swatch
                        let (swatch_rect, _) =
                            ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            swatch_rect,
                            egui::CornerRadius::same(3),
                            base_col,
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "#{:02X}{:02X}{:02X}", cr, cg, cb,
                            ))
                            .size(10.0)
                            .color(TEXT_SECONDARY),
                        );
                    });
                    ui.label(
                        egui::RichText::new(format!(
                            "Roughness: {:.2}  Metallic: {:.2}",
                            entry.roughness, entry.metallic
                        ))
                        .size(10.0)
                        .color(TEXT_SECONDARY),
                    );
                    let mut flags = Vec::new();
                    if entry.emissive {
                        flags.push("Emissive");
                    }
                    if entry.transparent {
                        flags.push("Transparent");
                    }
                    if !flags.is_empty() {
                        ui.label(
                            egui::RichText::new(flags.join(", "))
                                .size(10.0)
                                .color(egui::Color32::from_rgb(255, 200, 80)),
                        );
                    }
                });
            });

            // Color swatch bar
            ui.add_space(2.0);
            let base_col = color32_from_rgb(entry.color);
            let (bar_rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width().min(320.0), 16.0),
                egui::Sense::hover(),
            );
            ui.painter()
                .rect_filled(bar_rect, egui::CornerRadius::same(3), base_col);

            ui.add_space(6.0);

            // ── 3. Tab Bar ─────────────────────────────────────────────
            ui.horizontal(|ui| {
                for tab in MaterialEditorTab::all() {
                    let is_active = state.active_tab == *tab;
                    let text_color = if is_active {
                        TEXT_PRIMARY
                    } else {
                        TEXT_SECONDARY
                    };
                    let bg = if is_active {
                        ACCENT
                    } else {
                        egui::Color32::TRANSPARENT
                    };
                    let btn = egui::Button::new(
                        egui::RichText::new(tab.label())
                            .size(11.0)
                            .color(text_color),
                    )
                    .fill(bg)
                    .corner_radius(CORNER_RADIUS)
                    .min_size(egui::vec2(70.0, 22.0));
                    if ui.add(btn).clicked() {
                        state.active_tab = *tab;
                    }
                }
            });
            ui.separator();

            // ── 4. Tab Content ─────────────────────────────────────────
            match state.active_tab {
                MaterialEditorTab::Properties => {
                    changed |= properties_tab(ui, entry);
                }
                MaterialEditorTab::Textures => {
                    changed |= textures_tab(ui, entry);
                }
                MaterialEditorTab::Advanced => {
                    changed |= advanced_tab(ui, entry);
                }
            }

            ui.add_space(8.0);

            // ── 5. AI Generation Section ───────────────────────────────
            let header_id = ui.make_persistent_id("ai_gen_section");
            egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                header_id,
                state.ai_section_open,
            )
            .show_header(ui, |ui| {
                ui.strong(
                    egui::RichText::new("AI Material Generator")
                        .size(12.0)
                        .color(TEXT_PRIMARY),
                );
            })
            .body(|ui| {
                changed |= ai_generation_section(ui, entry, state);
            });
        });

    (changed, action)
}

// ---------------------------------------------------------------------------
// Properties tab
// ---------------------------------------------------------------------------

fn properties_tab(ui: &mut egui::Ui, entry: &mut MaterialEditEntry) -> bool {
    let mut changed = false;

    // ── Base Color ──
    section_header(ui, "BASE COLOR");

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Color:")
                .size(11.0)
                .color(TEXT_SECONDARY),
        );
        if ui.color_edit_button_rgb(&mut entry.color).changed() {
            changed = true;
        }
    });

    // RGB sliders (Fix #3: extracted rgb_channel_drag)
    ui.horizontal(|ui| {
        changed |= rgb_channel_drag(
            ui,
            "R:",
            CHANNEL_R,
            &mut entry.color[0],
        );
        changed |= rgb_channel_drag(
            ui,
            "G:",
            CHANNEL_G,
            &mut entry.color[1],
        );
        changed |= rgb_channel_drag(
            ui,
            "B:",
            CHANNEL_B,
            &mut entry.color[2],
        );
    });

    // Hex color input
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Hex:").size(10.0).color(TEXT_SECONDARY));
        let [r, g, b, _] = color32_from_rgb(entry.color).to_array();
        let mut hex = format!("#{:02X}{:02X}{:02X}", r, g, b);
        let resp = ui.add(
            egui::TextEdit::singleline(&mut hex)
                .desired_width(80.0)
                .font(egui::FontId::monospace(11.0)),
        );
        if resp.changed() {
            if let Some(parsed) = parse_hex_color(&hex) {
                entry.color = parsed;
                changed = true;
            }
        }
    });

    // ── Surface ── (Fix #5: extracted slider_with_hints)
    section_header(ui, "SURFACE");

    changed |= slider_with_hints(
        ui,
        "Roughness:",
        &mut entry.roughness,
        0.0..=1.0,
        2,
        2,
        "smooth",
        "rough",
    );

    changed |= slider_with_hints(
        ui,
        "Metallic:",
        &mut entry.metallic,
        0.0..=1.0,
        2,
        2,
        "dielectric",
        "metal",
    );

    // ── Flags ── (Fix #4: extracted mat_checkbox_row)
    section_header(ui, "FLAGS");

    changed |= mat_checkbox_row(ui, "Emissive", &mut entry.emissive);
    // Note: emission strength could be added later when VoxelMaterial supports it
    changed |= mat_checkbox_row(ui, "Transparent", &mut entry.transparent);

    // Fix #2: extracted mat_slider_row for hardness
    changed |= mat_slider_row(ui, "Hardness:", &mut entry.hardness, 0.0..=10.0, 1, 1, "");

    changed
}

// ---------------------------------------------------------------------------
// Textures tab
// ---------------------------------------------------------------------------

fn textures_tab(ui: &mut egui::Ui, entry: &mut MaterialEditEntry) -> bool {
    let mut changed = false;

    section_header(ui, "TEXTURE MAPS");

    let image_extensions: &[&str] = &["png", "jpg", "jpeg", "bmp", "tga", "hdr"];

    changed |= file_browse_row(
        ui,
        "Albedo:",
        &mut entry.albedo_texture,
        "Select Albedo Texture",
        "path/to/albedo.png",
        image_extensions,
        200.0,
    );
    ui.add_space(4.0);

    changed |= file_browse_row(
        ui,
        "Normal:",
        &mut entry.normal_texture,
        "Select Normal Map",
        "path/to/normal.png",
        image_extensions,
        200.0,
    );
    ui.add_space(4.0);

    changed |= file_browse_row(
        ui,
        "Rough/Metal:",
        &mut entry.roughness_metallic_texture,
        "Select Roughness/Metallic Map",
        "path/to/roughness_metallic.png",
        image_extensions,
        180.0,
    );

    section_header(ui, "TEXTURE SETTINGS");

    // Texture scale (Fix #9: extracted mat_drag_row)
    changed |= mat_drag_row(
        ui,
        "Texture Scale:",
        &mut entry.texture_scale,
        0.05,
        0.01..=100.0,
        2,
        2,
    );

    // Detail fade (Fix #2: extracted mat_slider_row)
    changed |= mat_slider_row(
        ui,
        "Detail Fade Start:",
        &mut entry.detail_fade_start,
        0.0..=256.0,
        0,
        0,
        "m",
    );

    changed |= mat_slider_row(
        ui,
        "Detail Fade End:",
        &mut entry.detail_fade_end,
        0.0..=256.0,
        0,
        0,
        "m",
    );

    changed
}

// ---------------------------------------------------------------------------
// Advanced tab
// ---------------------------------------------------------------------------

fn advanced_tab(ui: &mut egui::Ui, entry: &mut MaterialEditEntry) -> bool {
    let mut changed = false;

    section_header(ui, "METADATA");

    // Fix #2: extracted mat_slider_row for rarity
    changed |= mat_slider_row(ui, "Rarity:", &mut entry.rarity, 0.0..=1.0, 2, 2, "");

    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new("Material ID:")
                .size(11.0)
                .color(TEXT_SECONDARY),
        );
        ui.label(
            egui::RichText::new(format!("{}", entry.id))
                .size(11.0)
                .color(TEXT_DISABLED),
        );
    });

    section_header(ui, "MATERIAL DATA (READ-ONLY)");

    // Build a RON-like preview of the material
    let preview = format!(
        "VoxelMaterial {{\n\
         \x20 id: {},\n\
         \x20 name: \"{}\",\n\
         \x20 color: [{:.3}, {:.3}, {:.3}],\n\
         \x20 roughness: {:.3},\n\
         \x20 metallic: {:.3},\n\
         \x20 hardness: {:.1},\n\
         \x20 rarity: {:.3},\n\
         \x20 emissive: {},\n\
         \x20 transparent: {},\n\
         \x20 albedo_texture: \"{}\",\n\
         \x20 normal_texture: \"{}\",\n\
         \x20 roughness_metallic_texture: \"{}\",\n\
         \x20 texture_scale: {:.2},\n\
         \x20 detail_fade_start: {:.0},\n\
         \x20 detail_fade_end: {:.0},\n\
         }}",
        entry.id,
        entry.name,
        entry.color[0],
        entry.color[1],
        entry.color[2],
        entry.roughness,
        entry.metallic,
        entry.hardness,
        entry.rarity,
        entry.emissive,
        entry.transparent,
        entry.albedo_texture,
        entry.normal_texture,
        entry.roughness_metallic_texture,
        entry.texture_scale,
        entry.detail_fade_start,
        entry.detail_fade_end,
    );

    let mut preview_text = preview;
    ui.add(
        egui::TextEdit::multiline(&mut preview_text)
            .font(egui::FontId::monospace(10.0))
            .desired_width(ui.available_width().min(400.0))
            .desired_rows(18)
            .interactive(false),
    );

    changed
}

// ---------------------------------------------------------------------------
// AI generation section
// ---------------------------------------------------------------------------

fn ai_generation_section(
    ui: &mut egui::Ui,
    entry: &mut MaterialEditEntry,
    state: &mut MaterialEditorState,
) -> bool {
    let mut changed = false;

    ui.add_space(4.0);
    ui.label(
        egui::RichText::new("Describe the material you want:")
            .size(11.0)
            .color(TEXT_SECONDARY),
    );

    let prompt_resp = ui.add(
        egui::TextEdit::singleline(&mut state.ai_prompt)
            .desired_width(ui.available_width().min(350.0))
            .hint_text("e.g. polished dark marble, rusty iron, glowing lava...")
            .font(egui::FontId::proportional(11.0)),
    );

    // Generate on Enter or button click
    let enter_pressed = prompt_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

    ui.horizontal(|ui| {
        let gen_btn = egui::Button::new(
            egui::RichText::new("  Generate Material  ")
                .size(11.0)
                .color(TEXT_PRIMARY),
        )
        .fill(ACCENT_ACTIVE)
        .corner_radius(CORNER_RADIUS);

        let generate_clicked = ui
            .add(gen_btn)
            .on_hover_text("Generate PBR properties from the description")
            .clicked();

        if (generate_clicked || enter_pressed) && !state.ai_prompt.is_empty() {
            let props = generate_material_from_prompt(&state.ai_prompt);
            apply_generated_props(entry, &props);
            changed = true;
        }
    });

    ui.add_space(6.0);
    ui.label(
        egui::RichText::new("Quick Presets:")
            .size(10.0)
            .color(TEXT_SECONDARY),
    );

    let preset_rows: &[&[&str]] = &[
        &["Metal", "Wood", "Stone", "Glass", "Fabric"],
        &["Rust", "Gold", "Marble", "Concrete", "Ice"],
        &["Lava", "Water", "Grass", "Sand", "Brick"],
    ];
    for row in preset_rows {
        changed |= preset_button_row(ui, row, |name| {
            let props = generate_material_from_prompt(name);
            apply_generated_props(entry, &props);
            entry.name = name.to_string();
        });
    }

    changed
}

// ---------------------------------------------------------------------------
// Hex color parser
// ---------------------------------------------------------------------------

/// Parse a hex color string like `#FF00AA` or `FF00AA` into `[f32; 3]`.
fn parse_hex_color(hex: &str) -> Option<[f32; 3]> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some([r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0])
}
