//! HUD state and element types.
//!
//! `HudState` is an ECS resource. Consumers insert it via `world.insert_resource`
//! and call `render_hud(ctx, &state)` once per frame after the world render.

use serde::{Deserialize, Serialize};

/// HiDPI scale factor (pixels per logical point) used to render the HUD.
///
/// Inserted and kept up to date by the window runner from the OS scale factor;
/// read by the renderer's HUD overlay pass so HUD coordinates authored in
/// logical pixels render at the right size and position on HiDPI displays.
/// Treated as `1.0` when absent.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct UiScale(pub f32);

impl Default for UiScale {
    fn default() -> Self {
        Self(1.0)
    }
}

/// A fixed-position text label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudText {
    /// Unique element identifier — used for upsert / removal.
    pub id: String,
    /// Text to display.
    pub text: String,
    /// Horizontal position in logical pixels from the left edge.
    pub x: f32,
    /// Vertical position in logical pixels from the top edge.
    pub y: f32,
    /// Font size in points.
    pub size: f32,
    /// RGBA colour bytes.
    pub color: [u8; 4],
}

/// A horizontal progress/health bar.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudBar {
    /// Unique element identifier.
    pub id: String,
    /// Current value (clamped to `[0, max]` when rendering).
    pub value: f32,
    /// Maximum value.
    pub max: f32,
    /// Position x.
    pub x: f32,
    /// Position y.
    pub y: f32,
    /// Bar width in logical pixels.
    pub width: f32,
    /// Bar height in logical pixels.
    pub height: f32,
    /// Filled portion colour (RGBA bytes).
    pub color: [u8; 4],
    /// Background / empty portion colour (RGBA bytes).
    pub background: [u8; 4],
}

/// A positioned image (asset reference).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HudImage {
    /// Unique element identifier.
    pub id: String,
    /// Asset path (resolved by the asset system at runtime).
    pub asset: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// Crosshair singleton resource.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Crosshair {
    pub enabled: bool,
    /// Half-length of each arm of the `+` glyph in logical pixels.
    pub size: f32,
    /// RGBA colour bytes.
    pub color: [u8; 4],
}

impl Default for Crosshair {
    fn default() -> Self {
        Self {
            enabled: false,
            size: 10.0,
            color: [255, 255, 255, 200],
        }
    }
}

/// One HUD element — the enum variant carried in `HudState`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum HudElement {
    Text(HudText),
    Bar(HudBar),
    Image(HudImage),
}

impl HudElement {
    /// Return the element's unique id.
    pub fn id(&self) -> &str {
        match self {
            Self::Text(t) => &t.id,
            Self::Bar(b) => &b.id,
            Self::Image(i) => &i.id,
        }
    }
}

/// ECS resource holding the full HUD state for the current frame.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HudState {
    /// Ordered list of HUD elements to paint.
    pub elements: Vec<HudElement>,
    /// Global crosshair settings.
    pub crosshair: Crosshair,
}

impl HudState {
    /// Upsert a `HudText` element: if an element with the same id already
    /// exists it is replaced; otherwise it is appended.
    pub fn set_text(
        &mut self,
        id: impl Into<String>,
        text: impl Into<String>,
        x: f32,
        y: f32,
        size: f32,
        color: [u8; 4],
    ) {
        let id = id.into();
        let element = HudElement::Text(HudText {
            id: id.clone(),
            text: text.into(),
            x,
            y,
            size,
            color,
        });
        self.upsert(id, element);
    }

    /// Upsert a `HudBar` element.
    pub fn set_bar(
        &mut self,
        id: impl Into<String>,
        value: f32,
        max: f32,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        color: [u8; 4],
        background: [u8; 4],
    ) {
        let id = id.into();
        let element = HudElement::Bar(HudBar {
            id: id.clone(),
            value,
            max,
            x,
            y,
            width,
            height,
            color,
            background,
        });
        self.upsert(id, element);
    }

    /// Upsert a `HudImage` element.
    pub fn set_image(
        &mut self,
        id: impl Into<String>,
        asset: impl Into<String>,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) {
        let id = id.into();
        let element = HudElement::Image(HudImage {
            id: id.clone(),
            asset: asset.into(),
            x,
            y,
            width,
            height,
        });
        self.upsert(id, element);
    }

    /// Remove an element by id. No-op if the id is not present.
    pub fn clear(&mut self, id: &str) {
        self.elements.retain(|e| e.id() != id);
    }

    /// Replace the entire element list.
    pub fn replace_all(&mut self, elements: Vec<HudElement>) {
        self.elements = elements;
    }

    // Internal helper: replace-or-append by id.
    fn upsert(&mut self, id: String, element: HudElement) {
        if let Some(slot) = self.elements.iter_mut().find(|e| e.id() == id) {
            *slot = element;
        } else {
            self.elements.push(element);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_text_twice_same_id_replaces() {
        let mut state = HudState::default();
        state.set_text("score", "Score: 0", 10.0, 10.0, 16.0, [255, 255, 255, 255]);
        assert_eq!(state.elements.len(), 1);

        state.set_text("score", "Score: 99", 10.0, 10.0, 16.0, [255, 255, 255, 255]);
        assert_eq!(state.elements.len(), 1);

        match &state.elements[0] {
            HudElement::Text(t) => assert_eq!(t.text, "Score: 99"),
            _ => panic!("expected Text element"),
        }
    }

    #[test]
    fn set_text_different_ids_appends() {
        let mut state = HudState::default();
        state.set_text("a", "A", 0.0, 0.0, 12.0, [0; 4]);
        state.set_text("b", "B", 0.0, 0.0, 12.0, [0; 4]);
        assert_eq!(state.elements.len(), 2);
    }

    #[test]
    fn clear_removes_by_id() {
        let mut state = HudState::default();
        state.set_text("hp", "HP: 100", 0.0, 0.0, 14.0, [255, 0, 0, 255]);
        state.set_text("ammo", "Ammo: 30", 0.0, 20.0, 14.0, [255, 255, 0, 255]);
        assert_eq!(state.elements.len(), 2);

        state.clear("hp");
        assert_eq!(state.elements.len(), 1);
        assert_eq!(state.elements[0].id(), "ammo");
    }

    #[test]
    fn clear_noop_when_not_found() {
        let mut state = HudState::default();
        state.set_text("x", "X", 0.0, 0.0, 12.0, [0; 4]);
        state.clear("nonexistent");
        assert_eq!(state.elements.len(), 1);
    }

    #[test]
    fn replace_all_clears_and_sets() {
        let mut state = HudState::default();
        state.set_text("old", "Old", 0.0, 0.0, 12.0, [0; 4]);
        state.replace_all(vec![HudElement::Text(HudText {
            id: "new".to_string(),
            text: "New".to_string(),
            x: 0.0,
            y: 0.0,
            size: 12.0,
            color: [0; 4],
        })]);
        assert_eq!(state.elements.len(), 1);
        assert_eq!(state.elements[0].id(), "new");
    }

    #[test]
    fn set_bar_upserts_correctly() {
        let mut state = HudState::default();
        state.set_bar(
            "health",
            80.0,
            100.0,
            10.0,
            40.0,
            200.0,
            20.0,
            [255, 0, 0, 255],
            [64, 0, 0, 255],
        );
        state.set_bar(
            "health",
            50.0,
            100.0,
            10.0,
            40.0,
            200.0,
            20.0,
            [255, 0, 0, 255],
            [64, 0, 0, 255],
        );
        assert_eq!(state.elements.len(), 1);
        match &state.elements[0] {
            HudElement::Bar(b) => assert!((b.value - 50.0).abs() < f32::EPSILON),
            _ => panic!("expected Bar element"),
        }
    }
}
