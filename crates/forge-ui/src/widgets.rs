//! egui rendering helpers for HUD elements.
//!
//! This module is intentionally free of direct GPU / wgpu dependencies. The
//! caller is responsible for providing an active `egui::Context` and calling
//! `render_hud` once per frame.

use egui::{Align2, Color32, FontId, Id, LayerId, Order, Painter, Pos2, Rect, Stroke, Vec2};

use crate::hud::{Crosshair, HudElement, HudState};

// ── colour conversion ───────────────────────────────────────────────────────

fn to_color32(rgba: [u8; 4]) -> Color32 {
    Color32::from_rgba_premultiplied(rgba[0], rgba[1], rgba[2], rgba[3])
}

// ── per-element painters ────────────────────────────────────────────────────

fn paint_text(ctx: &egui::Context, el: &crate::hud::HudText) {
    let painter = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::new("forge_hud_elements"),
    ));
    painter.text(
        Pos2::new(el.x, el.y),
        Align2::LEFT_TOP,
        &el.text,
        FontId::proportional(el.size),
        to_color32(el.color),
    );
}

fn paint_bar(ctx: &egui::Context, el: &crate::hud::HudBar) {
    let painter = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::new("forge_hud_elements"),
    ));
    let rect = Rect::from_min_size(Pos2::new(el.x, el.y), Vec2::new(el.width, el.height));

    painter.rect_filled(rect, 2.0, to_color32(el.background));

    let fraction = if el.max > 0.0 {
        (el.value / el.max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let filled = Rect::from_min_size(rect.min, Vec2::new(el.width * fraction, el.height));
    painter.rect_filled(filled, 2.0, to_color32(el.color));
}

fn paint_image(ctx: &egui::Context, el: &crate::hud::HudImage) {
    // Image loading requires the asset system; we render a placeholder rect
    // annotated with the asset path until the caller wires an egui TextureId.
    let painter = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::new("forge_hud_elements"),
    ));
    let rect = Rect::from_min_size(Pos2::new(el.x, el.y), Vec2::new(el.width, el.height));
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.0, Color32::GRAY),
        egui::StrokeKind::Outside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        &el.asset,
        FontId::proportional(10.0),
        Color32::GRAY,
    );
}

fn paint_crosshair(painter: &Painter, crosshair: &Crosshair) {
    if !crosshair.enabled {
        return;
    }
    let center = painter.clip_rect().center();
    let color = to_color32(crosshair.color);
    let s = crosshair.size;
    let stroke = Stroke::new(1.5, color);
    // Horizontal arm
    painter.line_segment(
        [
            Pos2::new(center.x - s, center.y),
            Pos2::new(center.x + s, center.y),
        ],
        stroke,
    );
    // Vertical arm
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - s),
            Pos2::new(center.x, center.y + s),
        ],
        stroke,
    );
}

// ── public API ──────────────────────────────────────────────────────────────

/// Paint all HUD elements in `state` onto the given egui context.
///
/// Call this **once per frame** after the world render, passing the active
/// `egui::Context`. The function does not flush or end the frame — that is the
/// caller's responsibility.
///
/// # Integration
/// Consumers that drive their own egui render loop (game application, test
/// harness, etc.) should call this at the top of their per-frame UI pass:
///
/// ```rust,ignore
/// render_hud(&egui_ctx, &hud_state);
/// // ... then render game-specific UI panels ...
/// ```
pub fn render_hud(ctx: &egui::Context, state: &HudState) {
    for element in &state.elements {
        match element {
            HudElement::Text(t) => paint_text(ctx, t),
            HudElement::Bar(b) => paint_bar(ctx, b),
            HudElement::Image(i) => paint_image(ctx, i),
        }
    }

    // Crosshair is painted on a dedicated foreground layer.
    let painter = ctx.layer_painter(LayerId::new(
        Order::Foreground,
        Id::new("forge_hud_crosshair"),
    ));
    paint_crosshair(&painter, &state.crosshair);
}
