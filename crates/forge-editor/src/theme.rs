//! Centralized UE5-style dark theme for the Forge Editor.
//!
//! All color constants, sizing values, and the [`apply_theme`] function live here
//! so every panel shares a single visual language.

use egui::{Color32, CornerRadius, Stroke};

// ---------------------------------------------------------------------------
// Background colors
// ---------------------------------------------------------------------------

/// Main window / root background.
pub const BG_WINDOW: Color32 = Color32::from_rgb(26, 26, 26);
/// Side-panel & docked-panel background.
pub const BG_PANEL: Color32 = Color32::from_rgb(36, 36, 36);
/// Card / section background inside a panel.
pub const BG_CARD: Color32 = Color32::from_rgb(42, 42, 42);
/// Top toolbar -- slightly transparent so the viewport peeks through.
pub const BG_TOOLBAR: Color32 = Color32::from_rgba_premultiplied(20, 22, 27, 217);
/// Text-input / combo-box background.
pub const BG_INPUT: Color32 = Color32::from_rgb(30, 30, 30);
/// Hovered widget background.
pub const BG_HOVER: Color32 = Color32::from_rgb(50, 50, 50);

// ---------------------------------------------------------------------------
// Accent colors
// ---------------------------------------------------------------------------

/// Primary accent (buttons, selection highlight, links).
pub const ACCENT: Color32 = Color32::from_rgb(0, 122, 204);
/// Hovered accent.
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(30, 144, 220);
/// Active / pressed accent.
pub const ACCENT_ACTIVE: Color32 = Color32::from_rgb(0, 100, 180);

// ---------------------------------------------------------------------------
// Text colors
// ---------------------------------------------------------------------------

/// Primary (body) text.
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(220, 220, 220);
/// Secondary / dimmed labels.
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(140, 140, 140);
/// Disabled / placeholder text.
pub const TEXT_DISABLED: Color32 = Color32::from_rgb(90, 90, 90);

// ---------------------------------------------------------------------------
// Borders
// ---------------------------------------------------------------------------

/// Default border / separator.
pub const BORDER: Color32 = Color32::from_rgb(55, 55, 55);
/// Lighter border (used for hover outlines, subtle dividers).
pub const BORDER_LIGHT: Color32 = Color32::from_rgb(65, 65, 65);

// ---------------------------------------------------------------------------
// Status colors
// ---------------------------------------------------------------------------

pub const STATUS_ERROR: Color32 = Color32::from_rgb(220, 50, 50);
pub const STATUS_WARNING: Color32 = Color32::from_rgb(220, 180, 50);
pub const STATUS_SUCCESS: Color32 = Color32::from_rgb(50, 180, 80);
pub const STATUS_INFO: Color32 = Color32::from_rgb(79, 140, 255);

// ---------------------------------------------------------------------------
// Axis colors (transform gizmo / inspector)
// ---------------------------------------------------------------------------

/// X-axis red.
pub const AXIS_X: Color32 = Color32::from_rgb(220, 60, 60);
/// Y-axis green.
pub const AXIS_Y: Color32 = Color32::from_rgb(60, 200, 60);
/// Z-axis blue.
pub const AXIS_Z: Color32 = Color32::from_rgb(60, 100, 220);

// ---------------------------------------------------------------------------
// Component badge colors
// ---------------------------------------------------------------------------

pub const COMP_TRANSFORM: Color32 = Color32::from_rgb(86, 156, 214);
pub const COMP_LIGHT: Color32 = Color32::from_rgb(220, 200, 80);
pub const COMP_PHYSICS: Color32 = Color32::from_rgb(180, 100, 220);
pub const COMP_SCRIPT: Color32 = Color32::from_rgb(100, 200, 150);
pub const COMP_CAMERA: Color32 = Color32::from_rgb(200, 120, 80);
pub const COMP_MESH: Color32 = Color32::from_rgb(120, 180, 220);
pub const COMP_CHARACTER: Color32 = Color32::from_rgb(220, 140, 100);

// ---------------------------------------------------------------------------
// RGB channel label colors (material editor sliders)
// ---------------------------------------------------------------------------

/// Red channel label color.
pub const CHANNEL_R: Color32 = Color32::from_rgb(220, 100, 100);
/// Green channel label color.
pub const CHANNEL_G: Color32 = Color32::from_rgb(100, 200, 100);
/// Blue channel label color.
pub const CHANNEL_B: Color32 = Color32::from_rgb(100, 130, 220);

// ---------------------------------------------------------------------------
// Asset type colors (content browser)
// ---------------------------------------------------------------------------

pub const ASSET_DIRECTORY: Color32 = Color32::from_rgb(255, 210, 100);
pub const ASSET_SCENE: Color32 = Color32::from_rgb(120, 200, 255);
pub const ASSET_MATERIAL: Color32 = Color32::from_rgb(255, 140, 80);
pub const ASSET_TEXTURE: Color32 = Color32::from_rgb(100, 220, 140);
pub const ASSET_MESH: Color32 = Color32::from_rgb(160, 130, 255);
pub const ASSET_SCRIPT: Color32 = Color32::from_rgb(255, 200, 80);
pub const ASSET_SOUND: Color32 = Color32::from_rgb(80, 200, 220);

// ---------------------------------------------------------------------------
// Viewport overlay colors
// ---------------------------------------------------------------------------

/// Viewport placeholder background.
pub const VIEWPORT_PLACEHOLDER_BG: Color32 = Color32::from_rgb(30, 30, 30);
/// Play-mode viewport border (green).
pub const VIEWPORT_PLAY_BORDER: Color32 = Color32::from_rgb(0, 200, 0);
/// Viewport hint text color (controls overlay).
pub const VIEWPORT_HINT_TEXT: Color32 = Color32::from_rgb(145, 145, 160);

// ---------------------------------------------------------------------------
// Sizing constants
// ---------------------------------------------------------------------------

/// Default corner rounding for buttons, inputs, etc. (used with egui's `CornerRadius`).
pub const CORNER_RADIUS: u8 = 4;
/// Larger rounding for card-style containers.
pub const CARD_RADIUS: u8 = 8;
/// Pre-built `CornerRadius` for buttons and inputs.
pub const CORNER_ROUNDING: CornerRadius = CornerRadius::same(CORNER_RADIUS);
/// Pre-built `CornerRadius` for card-style containers.
pub const CARD_ROUNDING: CornerRadius = CornerRadius::same(CARD_RADIUS);
/// Width of the left-hand mode-selection bar (icon rail).
pub const MODE_BAR_WIDTH: f32 = 72.0;
/// Height of the top toolbar.
pub const TOOLBAR_HEIGHT: f32 = 36.0;
/// Height of the bottom status bar.
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
/// Default padding inside panels.
pub const PANEL_PADDING: i8 = 10;
/// Spacing between items in a toolbar row.
pub const TOOLBAR_ITEM_SPACING: f32 = 6.0;
/// Fraction of available height used by the content drawer when fully open.
pub const CONTENT_DRAWER_HEIGHT_FRAC: f32 = 0.35;
/// Inner padding used by card-style containers (`card_frame`).
pub const CARD_PADDING: i8 = 10;
/// Gap between stacked cards inside a scrollable section.
pub const CARD_GAP: f32 = 6.0;

// ---------------------------------------------------------------------------
// Font size constants
// ---------------------------------------------------------------------------

/// Large section heading (e.g. panel titles, Details entity name).
pub const FONT_HEADING: f32 = 15.0;
/// Sub-section heading inside a card.
pub const FONT_SUBHEADING: f32 = 13.0;
/// Standard body / label text size.
pub const FONT_BODY: f32 = 13.0;
/// Small caption text size (breadcrumbs, source labels, arrows).
pub const FONT_CAPTION: f32 = 11.0;
/// Small detail text size (category headers, palette items).
pub const FONT_SMALL: f32 = 12.0;

// ---------------------------------------------------------------------------
// apply_theme
// ---------------------------------------------------------------------------

/// Apply the Forge UE5-style dark theme to an egui context.
///
/// Call this once per frame (or once at startup if the context style is not
/// reset elsewhere).
pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    // -- visuals ---------------------------------------------------------
    let vis = &mut style.visuals;
    vis.dark_mode = true;

    // Global backgrounds
    vis.panel_fill = BG_PANEL;
    vis.window_fill = BG_WINDOW;
    vis.extreme_bg_color = BG_INPUT;
    vis.faint_bg_color = BG_CARD;

    // Selection
    vis.selection.bg_fill = ACCENT.linear_multiply(0.4);
    vis.selection.stroke = Stroke::new(1.0, ACCENT);

    // Hyperlink
    vis.hyperlink_color = ACCENT;

    // Window
    vis.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    vis.window_stroke = Stroke::new(1.0, BORDER);
    vis.window_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(80),
    };

    // Widgets -- non-interactive
    vis.widgets.noninteractive.bg_fill = BG_PANEL;
    vis.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    vis.widgets.noninteractive.corner_radius = CornerRadius::same(CORNER_RADIUS);

    // Widgets -- inactive (clickable but not hovered)
    vis.widgets.inactive.bg_fill = BG_CARD;
    vis.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    vis.widgets.inactive.corner_radius = CornerRadius::same(CORNER_RADIUS);

    // Widgets -- hovered
    vis.widgets.hovered.bg_fill = BG_HOVER;
    vis.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT);
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    vis.widgets.hovered.corner_radius = CornerRadius::same(CORNER_RADIUS);

    // Widgets -- active (being clicked)
    vis.widgets.active.bg_fill = ACCENT_ACTIVE;
    vis.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    vis.widgets.active.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    vis.widgets.active.corner_radius = CornerRadius::same(CORNER_RADIUS);

    // Widgets -- open (e.g. combo-box expanded)
    vis.widgets.open.bg_fill = BG_HOVER;
    vis.widgets.open.bg_stroke = Stroke::new(1.0, ACCENT);
    vis.widgets.open.fg_stroke = Stroke::new(1.0, TEXT_PRIMARY);
    vis.widgets.open.corner_radius = CornerRadius::same(CORNER_RADIUS);

    // Override text color
    vis.override_text_color = Some(TEXT_PRIMARY);

    // -- spacing ---------------------------------------------------------
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.window_margin = egui::Margin::same(PANEL_PADDING);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.indent = 20.0;
    style.spacing.interact_size = egui::vec2(44.0, 24.0);
    style.spacing.slider_width = 160.0;
    style.spacing.scroll = egui::style::ScrollStyle {
        bar_width: 10.0,
        ..style.spacing.scroll
    };

    // -- text styles -----------------------------------------------------
    use egui::{FontFamily::Proportional, FontId, TextStyle};
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(FONT_CAPTION, Proportional));
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(FONT_BODY, Proportional));
    style
        .text_styles
        .insert(TextStyle::Button, FontId::new(FONT_BODY, Proportional));
    style
        .text_styles
        .insert(TextStyle::Heading, FontId::new(FONT_HEADING, Proportional));
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(FONT_BODY, egui::FontFamily::Monospace),
    );

    ctx.set_style(style);
}

// ---------------------------------------------------------------------------
// Style builder helpers
// ---------------------------------------------------------------------------

/// Return a `Color32` representing the FPS health: green >= 55, yellow >= 30, red below.
///
/// Used by the status bar, profiler panel, and viewport FPS overlay.
pub fn fps_color(fps: f64) -> Color32 {
    if fps >= 55.0 {
        STATUS_SUCCESS
    } else if fps >= 30.0 {
        STATUS_WARNING
    } else {
        STATUS_ERROR
    }
}

/// Build the standard panel `Frame`: `BG_PANEL` fill with the given inner margin.
///
/// Used by the mode-bar frame, viewport frame, content-drawer frame, and
/// separate-viewport wrapper.
pub fn panel_frame(inner_margin: egui::Margin) -> egui::Frame {
    egui::Frame::new().fill(BG_PANEL).inner_margin(inner_margin)
}

/// Build a `RichText` with caption styling: `FONT_CAPTION` size, `TEXT_SECONDARY` color.
pub fn caption_text(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text)
        .size(FONT_CAPTION)
        .color(TEXT_SECONDARY)
}

/// Build a `RichText` with body styling: `FONT_BODY` size, given color.
pub fn body_text(text: impl Into<String>, color: Color32) -> egui::RichText {
    egui::RichText::new(text).size(FONT_BODY).color(color)
}

/// Build a styled toolbar button with standard corner rounding and min size.
///
/// Used by the viewport toolbar for transform tools, play/stop/pause buttons,
/// and toggle switches.
pub fn toolbar_button(
    label: egui::RichText,
    fill: Color32,
    min_size: egui::Vec2,
) -> egui::Button<'static> {
    egui::Button::new(label)
        .fill(fill)
        .corner_radius(CORNER_ROUNDING)
        .min_size(min_size)
}

/// Render a "Pop Out" button in the standard editor style. Returns `true` when clicked.
pub fn pop_out_button(ui: &mut egui::Ui, tooltip: &str) -> bool {
    ui.button(body_text("Pop Out", TEXT_SECONDARY))
        .on_hover_text(tooltip)
        .clicked()
}
