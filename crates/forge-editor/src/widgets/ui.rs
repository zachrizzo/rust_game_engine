//! Shared UI primitives used across every editor panel.
//!
//! This module centralizes the "look and feel" building blocks — card frames,
//! section headers, empty-state placeholders, persisted collapsibles, and
//! labeled rows — so every panel shares the same visual language.
//!
//! Prefer these helpers over open-coding `egui::Frame` / `ui.horizontal` etc.
//! where you want the standard editor styling.

use egui::{Color32, CornerRadius, Frame, Margin, Response, RichText, Stroke, Ui};

use crate::theme::{
    ACCENT, BG_CARD, BG_HOVER, BG_PANEL, BORDER, BORDER_LIGHT, CARD_GAP, CARD_PADDING,
    CARD_ROUNDING, FONT_BODY, FONT_CAPTION, FONT_HEADING, FONT_SMALL, FONT_SUBHEADING,
    TEXT_DISABLED, TEXT_PRIMARY, TEXT_SECONDARY,
};

// ---------------------------------------------------------------------------
// Card frame
// ---------------------------------------------------------------------------

/// Standard card frame: `BG_CARD` fill, `BORDER` stroke, rounded corners,
/// consistent inner padding.
///
/// Use inside scrollable sections where you want to visually group related
/// controls (e.g. a component in the Details panel, a settings group in the
/// Settings panel).
pub fn card_frame() -> Frame {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CARD_ROUNDING)
        .inner_margin(Margin::same(CARD_PADDING))
}

/// A flatter variant with no border — use for sub-cards nested inside a
/// card, or for hover-able rows.
pub fn subcard_frame() -> Frame {
    Frame::new()
        .fill(BG_CARD.linear_multiply(1.15))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 6))
}

/// Wrap `body` in a [`card_frame`] with a small bottom gap so stacked cards
/// don't touch.
pub fn card<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let r = card_frame().show(ui, body).inner;
    ui.add_space(CARD_GAP);
    r
}

// ---------------------------------------------------------------------------
// Section headers
// ---------------------------------------------------------------------------

/// Large panel title shown at the top of a panel (bigger than a section
/// header). Uses [`FONT_HEADING`] in the primary text color.
pub fn panel_title(ui: &mut Ui, label: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(label)
            .size(FONT_HEADING)
            .color(TEXT_PRIMARY)
            .strong(),
    );
    ui.add_space(4.0);
}

/// Section header with an optional leading icon/emoji.
///
/// Renders as: `[icon] LABEL` with a thin divider underneath. Use inside
/// cards and settings groups to label sub-sections.
pub fn section_header(ui: &mut Ui, label: &str, icon: Option<&str>) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        if let Some(ic) = icon {
            ui.label(RichText::new(ic).size(FONT_SUBHEADING).color(TEXT_SECONDARY));
        }
        ui.label(
            RichText::new(label.to_uppercase())
                .size(FONT_SMALL)
                .color(TEXT_SECONDARY)
                .strong(),
        );
    });
    ui.add(egui::Separator::default().spacing(4.0));
}

/// A muted hint label — used for secondary text below a control.
pub fn hint(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .size(FONT_CAPTION)
            .color(TEXT_DISABLED),
    );
}

// ---------------------------------------------------------------------------
// Labeled rows
// ---------------------------------------------------------------------------

/// Width reserved for the left-hand label column in `labeled_row`. Panels
/// that want a narrower/wider column can call `labeled_row_with_width`.
pub const LABEL_COL_WIDTH: f32 = 110.0;

/// Render a label + control pair with the label right-aligned in a fixed
/// column so controls align vertically across rows.
///
/// The closure receives a `Ui` whose horizontal region is what remains after
/// the label column.
pub fn labeled_row<R>(ui: &mut Ui, label: &str, add_control: impl FnOnce(&mut Ui) -> R) -> R {
    labeled_row_with_width(ui, label, LABEL_COL_WIDTH, add_control)
}

/// Like [`labeled_row`] but with a caller-provided label column width.
pub fn labeled_row_with_width<R>(
    ui: &mut Ui,
    label: &str,
    label_width: f32,
    add_control: impl FnOnce(&mut Ui) -> R,
) -> R {
    let mut ret = None;
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(label_width, ui.spacing().interact_size.y),
            egui::Sense::hover(),
        );
        ui.painter().text(
            rect.right_center() - egui::vec2(4.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            label,
            egui::FontId::proportional(FONT_BODY),
            TEXT_SECONDARY,
        );
        ret = Some(add_control(ui));
    });
    ret.expect("horizontal closure always runs")
}

// ---------------------------------------------------------------------------
// Empty-state placeholder
// ---------------------------------------------------------------------------

/// Render a centered empty-state placeholder — an icon/emoji, a primary
/// message, and an optional secondary hint.
///
/// Consumes the remaining vertical space so the placeholder is vertically
/// centered in the panel.
pub fn empty_state(ui: &mut Ui, icon: &str, message: &str, hint_text: Option<&str>) {
    let total = ui.available_height();
    ui.vertical_centered(|ui| {
        ui.add_space((total * 0.35).max(20.0));
        ui.label(RichText::new(icon).size(32.0).color(TEXT_DISABLED));
        ui.add_space(8.0);
        ui.label(
            RichText::new(message)
                .size(FONT_BODY)
                .color(TEXT_SECONDARY),
        );
        if let Some(h) = hint_text {
            ui.add_space(4.0);
            ui.label(RichText::new(h).size(FONT_CAPTION).color(TEXT_DISABLED));
        }
    });
}

// ---------------------------------------------------------------------------
// Persisted collapsing section
// ---------------------------------------------------------------------------

/// Collapsing section whose open/closed state is persisted via egui's memory
/// store (by `id`). Styled as a card with a clickable header row.
///
/// Returns the user's control response & the body's return value.
pub fn persisted_collapsing<R>(
    ui: &mut Ui,
    id: impl std::hash::Hash,
    title: &str,
    icon: Option<&str>,
    default_open: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<R> {
    let id = ui.make_persistent_id(id);
    let mut open = ui
        .ctx()
        .data_mut(|d| d.get_persisted::<bool>(id))
        .unwrap_or(default_open);

    let mut ret = None;
    card_frame()
        .show(ui, |ui| {
            let header = ui
                .horizontal(|ui| {
                    let arrow = if open { "▾" } else { "▸" };
                    ui.label(RichText::new(arrow).size(FONT_BODY).color(TEXT_SECONDARY));
                    if let Some(ic) = icon {
                        ui.label(
                            RichText::new(ic)
                                .size(FONT_SUBHEADING)
                                .color(TEXT_PRIMARY),
                        );
                    }
                    ui.label(
                        RichText::new(title)
                            .size(FONT_BODY)
                            .color(TEXT_PRIMARY)
                            .strong(),
                    );
                })
                .response
                .interact(egui::Sense::click());
            if header.clicked() {
                open = !open;
                ui.ctx().data_mut(|d| d.insert_persisted(id, open));
            }
            if open {
                ui.add_space(6.0);
                ret = Some(body(ui));
            }
        });
    ui.add_space(CARD_GAP);
    ret
}

// ---------------------------------------------------------------------------
// Tooltip with shortcut hint
// ---------------------------------------------------------------------------

/// Attach a hover tooltip that shows `description` on one line and `shortcut`
/// dimmed on a second line. Works on any `egui::Response`.
pub fn tooltip_with_shortcut(resp: Response, description: &str, shortcut: &str) -> Response {
    resp.on_hover_ui(|ui| {
        ui.label(RichText::new(description).color(TEXT_PRIMARY));
        if !shortcut.is_empty() {
            ui.label(
                RichText::new(shortcut)
                    .size(FONT_CAPTION)
                    .color(TEXT_SECONDARY),
            );
        }
    })
}

// ---------------------------------------------------------------------------
// Pill / badge
// ---------------------------------------------------------------------------

/// Render a small colored pill/badge, e.g. for component type labels.
pub fn badge(ui: &mut Ui, label: &str, fill: Color32) {
    let text = RichText::new(label)
        .size(FONT_CAPTION)
        .color(Color32::BLACK)
        .strong();
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(3))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(text);
        });
}

// ---------------------------------------------------------------------------
// Divider
// ---------------------------------------------------------------------------

/// Thin horizontal divider with surrounding vertical padding.
pub fn divider(ui: &mut Ui) {
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), 1.0),
        egui::Sense::hover(),
    );
    ui.painter().hline(rect.x_range(), rect.center().y, Stroke::new(1.0, BORDER));
    ui.add_space(4.0);
}

// ---------------------------------------------------------------------------
// Accent ghost button
// ---------------------------------------------------------------------------

/// An outlined/ghost button with accent text — use for secondary CTAs like
/// "+ Add Component" or "Reset to defaults".
pub fn ghost_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(RichText::new(label).color(ACCENT).size(FONT_BODY))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(1.0, ACCENT.linear_multiply(0.6)));
    ui.add(btn)
}

/// Filled primary button.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let btn = egui::Button::new(
        RichText::new(label)
            .color(Color32::WHITE)
            .size(FONT_BODY)
            .strong(),
    )
    .fill(ACCENT);
    ui.add(btn)
}

// ---------------------------------------------------------------------------
// Search box
// ---------------------------------------------------------------------------

/// Render a search box with a leading 🔍 glyph, consistent width, and hint
/// text. Returns `true` if the text changed this frame.
pub fn search_box(ui: &mut Ui, buffer: &mut String, hint_text: &str) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(BG_PANEL)
        .stroke(Stroke::new(1.0, BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("🔍").size(FONT_CAPTION).color(TEXT_SECONDARY));
                let resp = ui.add(
                    egui::TextEdit::singleline(buffer)
                        .hint_text(hint_text)
                        .frame(false)
                        .desired_width(f32::INFINITY),
                );
                if resp.changed() {
                    changed = true;
                }
                if !buffer.is_empty() {
                    if ui
                        .small_button(RichText::new("✕").size(FONT_CAPTION))
                        .clicked()
                    {
                        buffer.clear();
                        changed = true;
                    }
                }
            });
        });
    changed
}

// ---------------------------------------------------------------------------
// Hover-row highlight wrapper
// ---------------------------------------------------------------------------

/// Visually highlight the given rect on hover (useful for list rows). Call
/// after you've drawn the row's contents — pass the `Response` from
/// `ui.horizontal(...).response`.
pub fn paint_hover_background(ui: &Ui, resp: &Response) {
    if resp.hovered() {
        ui.painter().rect_filled(
            resp.rect.expand(2.0),
            CornerRadius::same(3),
            BG_HOVER.linear_multiply(0.5),
        );
    }
}
