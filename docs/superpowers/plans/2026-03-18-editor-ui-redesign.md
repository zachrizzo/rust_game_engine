# Editor UI Redesign — UE5-Style Overhaul

> **For agentic workers:** REQUIRED: Use superpowers:subagent-driven-development (if subagents available) or superpowers:executing-plans to implement this plan. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the current clunky egui_dock editor layout with a UE5-style fixed layout featuring a mode bar, floating viewport toolbar, content drawer, component cards in the Details panel, and proper progressive disclosure.

**Architecture:** Replace the dock-based layout with a custom layout manager that renders panels in fixed screen regions (mode bar left, viewport center, outliner top-right, details bottom-right, output log bottom, status bar). The Content Drawer slides up from the bottom on hotkey. Each editor "mode" (Select, Landscape, Place, Settings) shows different context-sensitive tools. Component editing uses a card-based system with Add Component flow.

**Tech Stack:** Rust, egui (immediate-mode GUI), egui_dock (kept for right-side split only), wgpu (viewport), serde (layout persistence)

**Spec:** `docs/superpowers/specs/2026-03-18-editor-ui-redesign.md`

---

## Chunk 1: Foundation (Theme + Layout Manager + Mode System)

### Task 1: Theme Module

**Files:**
- Create: `crates/forge-editor/src/theme.rs`
- Modify: `crates/forge-editor/src/lib.rs`

- [ ] **Step 1: Create theme.rs with UE5-style color constants**

```rust
//! Centralized theme constants for the Forge editor (UE5-style dark theme).

/// Panel and window backgrounds.
pub const BG_WINDOW: egui::Color32 = egui::Color32::from_rgb(26, 26, 26);
pub const BG_PANEL: egui::Color32 = egui::Color32::from_rgb(36, 36, 36);
pub const BG_CARD: egui::Color32 = egui::Color32::from_rgb(42, 42, 42);
pub const BG_TOOLBAR: egui::Color32 = egui::Color32::from_rgba_premultiplied(20, 22, 27, 217);
pub const BG_INPUT: egui::Color32 = egui::Color32::from_rgb(30, 30, 30);
pub const BG_HOVER: egui::Color32 = egui::Color32::from_rgb(50, 50, 50);

/// Accent colors.
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(0, 122, 204);
pub const ACCENT_HOVER: egui::Color32 = egui::Color32::from_rgb(30, 144, 220);
pub const ACCENT_ACTIVE: egui::Color32 = egui::Color32::from_rgb(0, 100, 180);

/// Text colors.
pub const TEXT_PRIMARY: egui::Color32 = egui::Color32::from_rgb(220, 220, 220);
pub const TEXT_SECONDARY: egui::Color32 = egui::Color32::from_rgb(140, 140, 140);
pub const TEXT_DISABLED: egui::Color32 = egui::Color32::from_rgb(90, 90, 90);

/// Borders.
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(55, 55, 55);
pub const BORDER_LIGHT: egui::Color32 = egui::Color32::from_rgb(65, 65, 65);

/// Status colors.
pub const STATUS_ERROR: egui::Color32 = egui::Color32::from_rgb(220, 50, 50);
pub const STATUS_WARNING: egui::Color32 = egui::Color32::from_rgb(220, 180, 50);
pub const STATUS_SUCCESS: egui::Color32 = egui::Color32::from_rgb(50, 180, 80);
pub const STATUS_INFO: egui::Color32 = egui::Color32::from_rgb(79, 140, 255);

/// XYZ axis colors (shared across transform editors).
pub const AXIS_X: egui::Color32 = egui::Color32::from_rgb(230, 80, 80);
pub const AXIS_Y: egui::Color32 = egui::Color32::from_rgb(80, 200, 80);
pub const AXIS_Z: egui::Color32 = egui::Color32::from_rgb(80, 130, 230);

/// Component type indicator colors.
pub const COMP_TRANSFORM: egui::Color32 = egui::Color32::from_rgb(79, 140, 255);
pub const COMP_LIGHT: egui::Color32 = egui::Color32::from_rgb(255, 200, 60);
pub const COMP_PHYSICS: egui::Color32 = egui::Color32::from_rgb(80, 200, 120);
pub const COMP_SCRIPT: egui::Color32 = egui::Color32::from_rgb(255, 140, 50);
pub const COMP_CAMERA: egui::Color32 = egui::Color32::from_rgb(160, 120, 255);
pub const COMP_MESH: egui::Color32 = egui::Color32::from_rgb(200, 200, 200);
pub const COMP_CHARACTER: egui::Color32 = egui::Color32::from_rgb(0, 200, 200);

/// Standard sizing.
pub const CORNER_RADIUS: f32 = 4.0;
pub const CARD_RADIUS: f32 = 8.0;
pub const MODE_BAR_WIDTH: f32 = 48.0;
pub const TOOLBAR_HEIGHT: f32 = 36.0;
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
pub const CONTENT_DRAWER_HEIGHT_FRAC: f32 = 0.4;
pub const RIGHT_PANEL_WIDTH_FRAC: f32 = 0.22;
pub const OUTLINER_HEIGHT_FRAC: f32 = 0.35;

/// Apply the Forge UE5-style theme to the egui context.
pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.visuals.dark_mode = true;
    style.visuals.panel_fill = BG_PANEL;
    style.visuals.window_fill = BG_WINDOW;
    style.visuals.extreme_bg_color = BG_INPUT;
    style.visuals.faint_bg_color = BG_CARD;

    style.visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::same(CORNER_RADIUS);

    style.visuals.widgets.inactive.bg_fill = BG_CARD;
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(CORNER_RADIUS);

    style.visuals.widgets.hovered.bg_fill = BG_HOVER;
    style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(CORNER_RADIUS);

    style.visuals.widgets.active.bg_fill = ACCENT_ACTIVE;
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, TEXT_PRIMARY);
    style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(CORNER_RADIUS);

    style.visuals.selection.bg_fill = ACCENT.linear_multiply(0.4);
    style.visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);

    style.visuals.window_corner_radius = egui::CornerRadius::same(CARD_RADIUS);
    style.visuals.window_stroke = egui::Stroke::new(1.0, BORDER);

    style.spacing.item_spacing = egui::vec2(6.0, 4.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);

    ctx.set_style(style);
}
```

- [ ] **Step 2: Export from lib.rs**

Add `pub mod theme;` to `crates/forge-editor/src/lib.rs`.

- [ ] **Step 3: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`
Expected: compiles successfully

- [ ] **Step 4: Commit**

```bash
git add crates/forge-editor/src/theme.rs crates/forge-editor/src/lib.rs
git commit -m "feat(editor): add centralized UE5-style theme module"
```

---

### Task 2: Editor Mode System

**Files:**
- Create: `crates/forge-editor/src/editor_mode.rs`
- Modify: `crates/forge-editor/src/lib.rs`

- [ ] **Step 1: Create editor_mode.rs**

```rust
//! Editor mode system — determines which tools and panels are active.

use serde::{Deserialize, Serialize};

/// The active editor mode. Only one mode is active at a time.
/// Each mode changes which context-sensitive tools appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EditorMode {
    /// Default mode: selection, transform gizmos.
    Select,
    /// Terrain sculpting: brush tools, material painting.
    Landscape,
    /// Entity placement: drag presets into viewport.
    Place,
    /// Rendering, game mode, project settings.
    Settings,
}

impl EditorMode {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Select => "Select",
            Self::Landscape => "Landscape",
            Self::Place => "Place",
            Self::Settings => "Settings",
        }
    }

    pub fn icon_label(&self) -> &'static str {
        match self {
            Self::Select => "Sel",
            Self::Landscape => "Land",
            Self::Place => "Place",
            Self::Settings => "Set",
        }
    }

    pub fn tooltip(&self) -> &'static str {
        match self {
            Self::Select => "Select and transform entities",
            Self::Landscape => "Sculpt and paint terrain",
            Self::Place => "Place entities into the scene",
            Self::Settings => "Rendering, game mode, and project settings",
        }
    }

    pub fn all() -> &'static [EditorMode] {
        &[Self::Select, Self::Landscape, Self::Place, Self::Settings]
    }
}

impl Default for EditorMode {
    fn default() -> Self {
        Self::Select
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_mode_is_select() {
        assert_eq!(EditorMode::default(), EditorMode::Select);
    }

    #[test]
    fn all_modes_returns_four() {
        assert_eq!(EditorMode::all().len(), 4);
    }

    #[test]
    fn mode_labels_not_empty() {
        for mode in EditorMode::all() {
            assert!(!mode.label().is_empty());
            assert!(!mode.icon_label().is_empty());
            assert!(!mode.tooltip().is_empty());
        }
    }

    #[test]
    fn mode_serialization_roundtrip() {
        let mode = EditorMode::Landscape;
        let json = serde_json::to_string(&mode).unwrap();
        let back: EditorMode = serde_json::from_str(&json).unwrap();
        assert_eq!(mode, back);
    }
}
```

- [ ] **Step 2: Export from lib.rs**

Add `pub mod editor_mode;` to `crates/forge-editor/src/lib.rs`.

- [ ] **Step 3: Run tests**

Run: `cargo test -p forge-editor -- editor_mode`
Expected: 4 tests pass

- [ ] **Step 4: Commit**

```bash
git add crates/forge-editor/src/editor_mode.rs crates/forge-editor/src/lib.rs
git commit -m "feat(editor): add EditorMode system (Select/Landscape/Place/Settings)"
```

---

### Task 3: Mode Bar Panel

**Files:**
- Create: `crates/forge-editor/src/panels/mode_bar.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create mode_bar.rs**

```rust
//! Mode bar — vertical icon strip on the left edge (UE5-style).

use crate::editor_mode::EditorMode;
use crate::theme;

/// State for the mode bar panel.
pub struct ModeBarPanel {
    /// Currently active editor mode.
    pub active_mode: EditorMode,
}

impl Default for ModeBarPanel {
    fn default() -> Self {
        Self {
            active_mode: EditorMode::default(),
        }
    }
}

impl ModeBarPanel {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the mode bar. Returns true if the mode changed this frame.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        ui.vertical_centered(|ui| {
            ui.add_space(8.0);

            for &mode in EditorMode::all() {
                let is_active = self.active_mode == mode;

                let (bg, text_col) = if is_active {
                    (theme::ACCENT, theme::TEXT_PRIMARY)
                } else {
                    (egui::Color32::TRANSPARENT, theme::TEXT_SECONDARY)
                };

                let button = egui::Button::new(
                    egui::RichText::new(mode.icon_label())
                        .color(text_col)
                        .size(11.0),
                )
                .fill(bg)
                .corner_radius(egui::CornerRadius::same(theme::CORNER_RADIUS))
                .min_size(egui::vec2(theme::MODE_BAR_WIDTH - 8.0, 40.0));

                let resp = ui.add(button);

                if resp.clicked() && !is_active {
                    self.active_mode = mode;
                    changed = true;
                }

                if resp.hovered() {
                    resp.on_hover_text(mode.tooltip());
                }

                ui.add_space(2.0);
            }
        });

        changed
    }
}
```

- [ ] **Step 2: Export from panels/mod.rs**

Add `pub mod mode_bar;` and `pub use mode_bar::ModeBarPanel;` to `crates/forge-editor/src/panels/mod.rs`.

- [ ] **Step 3: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`

- [ ] **Step 4: Commit**

```bash
git add crates/forge-editor/src/panels/mode_bar.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add UE5-style mode bar panel"
```

---

### Task 4: Viewport Toolbar (Floating Overlay)

**Files:**
- Create: `crates/forge-editor/src/panels/viewport_toolbar.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create viewport_toolbar.rs**

```rust
//! Floating viewport toolbar — translucent overlay at top of viewport (UE5-style).

use crate::play_mode::PlayMode;
use crate::theme;
use forge_renderer::GizmoMode;

/// State for the floating viewport toolbar.
pub struct ViewportToolbar {
    pub gizmo_mode: GizmoMode,
    pub show_gizmos: bool,
    pub show_grid: bool,
    pub snap_enabled: bool,
    pub snap_grid_size: f32,
    pub local_space: bool,
}

impl Default for ViewportToolbar {
    fn default() -> Self {
        Self {
            gizmo_mode: GizmoMode::Translate,
            show_gizmos: true,
            show_grid: true,
            snap_enabled: false,
            snap_grid_size: 1.0,
            local_space: false,
        }
    }
}

/// Actions that the toolbar can request.
pub struct ToolbarActions {
    pub play_requested: Option<bool>,
    pub pause_requested: bool,
}

impl Default for ToolbarActions {
    fn default() -> Self {
        Self {
            play_requested: None,
            pause_requested: false,
        }
    }
}

impl ViewportToolbar {
    pub fn new() -> Self {
        Self::default()
    }

    /// Render the floating toolbar inside the given viewport rect.
    /// Returns any actions requested this frame.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        viewport_rect: egui::Rect,
        play_mode: PlayMode,
    ) -> ToolbarActions {
        let mut actions = ToolbarActions::default();

        let toolbar_width = 600.0_f32.min(viewport_rect.width() - 20.0);
        let toolbar_pos = egui::pos2(
            viewport_rect.center().x - toolbar_width / 2.0,
            viewport_rect.min.y + 8.0,
        );
        let toolbar_rect = egui::Rect::from_min_size(
            toolbar_pos,
            egui::vec2(toolbar_width, theme::TOOLBAR_HEIGHT),
        );

        // Semi-transparent background
        ui.painter().rect_filled(
            toolbar_rect,
            egui::CornerRadius::same(theme::CARD_RADIUS),
            theme::BG_TOOLBAR,
        );
        ui.painter().rect_stroke(
            toolbar_rect,
            egui::CornerRadius::same(theme::CARD_RADIUS),
            egui::Stroke::new(1.0, theme::BORDER),
        );

        let mut child_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(toolbar_rect.shrink(4.0))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );

        // === Left group: Transform tools ===
        self.tool_button(&mut child_ui, "W", GizmoMode::Translate, "Translate (W)");
        self.tool_button(&mut child_ui, "E", GizmoMode::Rotate, "Rotate (E)");
        self.tool_button(&mut child_ui, "R", GizmoMode::Scale, "Scale (R)");

        child_ui.separator();

        // Space toggle
        let space_label = if self.local_space { "Local" } else { "World" };
        if child_ui
            .add(
                egui::Button::new(egui::RichText::new(space_label).size(11.0))
                    .min_size(egui::vec2(44.0, 24.0)),
            )
            .clicked()
        {
            self.local_space = !self.local_space;
        }

        // Spacer to push play controls to center
        let remaining = child_ui.available_width();
        child_ui.add_space((remaining / 2.0 - 60.0).max(0.0));

        // === Center group: Play controls ===
        let is_playing = matches!(play_mode, PlayMode::Playing | PlayMode::Paused);
        let is_paused = matches!(play_mode, PlayMode::Paused);

        let play_label = if is_playing { "Stop" } else { "Play" };
        let play_color = if is_playing {
            theme::STATUS_ERROR
        } else {
            theme::STATUS_SUCCESS
        };

        if child_ui
            .add(
                egui::Button::new(
                    egui::RichText::new(play_label).color(play_color).size(12.0),
                )
                .min_size(egui::vec2(50.0, 24.0)),
            )
            .clicked()
        {
            actions.play_requested = Some(!is_playing);
        }

        if is_playing {
            let pause_label = if is_paused { "Resume" } else { "Pause" };
            if child_ui
                .add(
                    egui::Button::new(egui::RichText::new(pause_label).size(12.0))
                        .min_size(egui::vec2(54.0, 24.0)),
                )
                .clicked()
            {
                actions.pause_requested = true;
            }
        }

        actions
    }

    fn tool_button(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        mode: GizmoMode,
        tooltip: &str,
    ) {
        let is_active = self.gizmo_mode == mode;
        let bg = if is_active {
            theme::ACCENT
        } else {
            egui::Color32::TRANSPARENT
        };

        let resp = ui.add(
            egui::Button::new(egui::RichText::new(label).size(12.0))
                .fill(bg)
                .min_size(egui::vec2(28.0, 24.0)),
        );

        if resp.clicked() {
            self.gizmo_mode = mode;
        }

        resp.on_hover_text(tooltip);
    }
}
```

- [ ] **Step 2: Export from panels/mod.rs**

Add `pub mod viewport_toolbar;` and `pub use viewport_toolbar::ViewportToolbar;` to mod.rs.

- [ ] **Step 3: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`

- [ ] **Step 4: Commit**

```bash
git add crates/forge-editor/src/panels/viewport_toolbar.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add floating viewport toolbar overlay"
```

---

### Task 5: Status Bar Panel

**Files:**
- Create: `crates/forge-editor/src/panels/status_bar.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create status_bar.rs**

```rust
//! Status bar — always-visible bar at the bottom of the editor.

use crate::editor_mode::EditorMode;
use crate::play_mode::PlayMode;
use crate::theme;

/// Render the status bar. This is a pure function — no state needed.
pub fn status_bar_ui(
    ui: &mut egui::Ui,
    mode: EditorMode,
    play_mode: PlayMode,
    fps: f64,
    frame_time_ms: f64,
    entity_count: usize,
    selected_name: Option<&str>,
    scene_name: Option<&str>,
) {
    ui.horizontal(|ui| {
        // Mode indicator
        let (mode_color, mode_label) = match play_mode {
            PlayMode::Editing => (theme::STATUS_SUCCESS, mode.label()),
            PlayMode::Playing => (theme::STATUS_INFO, "Playing"),
            PlayMode::Paused => (theme::STATUS_WARNING, "Paused"),
        };
        let dot = egui::RichText::new("●").color(mode_color).size(10.0);
        ui.label(dot);
        ui.label(egui::RichText::new(mode_label).color(theme::TEXT_SECONDARY).size(11.0));

        ui.separator();

        // FPS
        let fps_color = if fps >= 55.0 {
            theme::STATUS_SUCCESS
        } else if fps >= 30.0 {
            theme::STATUS_WARNING
        } else {
            theme::STATUS_ERROR
        };
        ui.label(
            egui::RichText::new(format!("{:.0} FPS", fps))
                .color(fps_color)
                .size(11.0),
        );
        ui.label(
            egui::RichText::new(format!("({:.1}ms)", frame_time_ms))
                .color(theme::TEXT_SECONDARY)
                .size(11.0),
        );

        ui.separator();

        // Entity count
        ui.label(
            egui::RichText::new(format!("{} entities", entity_count))
                .color(theme::TEXT_SECONDARY)
                .size(11.0),
        );

        // Selection
        if let Some(name) = selected_name {
            ui.separator();
            ui.label(
                egui::RichText::new(name)
                    .color(theme::TEXT_PRIMARY)
                    .size(11.0),
            );
        }

        // Scene name (right-aligned)
        if let Some(scene) = scene_name {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(scene)
                        .color(theme::TEXT_SECONDARY)
                        .size(11.0),
                );
            });
        }
    });
}
```

- [ ] **Step 2: Export from mod.rs**

Add `pub mod status_bar;` to panels/mod.rs.

- [ ] **Step 3: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`

- [ ] **Step 4: Commit**

```bash
git add crates/forge-editor/src/panels/status_bar.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add UE5-style status bar"
```

---

## Chunk 2: Right Panel (Outliner + Details + Component Cards)

### Task 6: Outliner Panel

**Files:**
- Create: `crates/forge-editor/src/panels/outliner.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create outliner.rs**

Compact entity tree with search, entity type icons, visibility toggles, right-click context menu (Rename, Duplicate, Delete, Focus). Replaces scene_hierarchy.rs.

Key features:
- Search bar with type filter
- Entity list with colored type icons (sun for light, cube for mesh, camera, etc.)
- Single-click to select, Shift+Click multi-select, Ctrl+Click toggle
- Right-click context menu: Rename, Duplicate, Delete
- Eye icon per entity for visibility toggle (stores in a `HashSet<Entity>` of hidden entities)
- "+" button opens Add Entity menu (same presets as current scene_hierarchy)

The panel struct:
```rust
pub struct OutlinerPanel {
    pub search_filter: String,
    pub hidden_entities: std::collections::HashSet<forge_ecs::Entity>,
    pub rename_entity: Option<(forge_ecs::Entity, String)>,
}
```

- [ ] **Step 2: Implement the full `ui()` method**

Port the entity listing logic from `scene_hierarchy.rs` (lines 55-223) but with:
- Type icons instead of plain text
- Visibility eye toggle column
- Inline rename on double-click
- Context menu via `response.context_menu()`

- [ ] **Step 3: Export from mod.rs**

Add `pub mod outliner;` and `pub use outliner::OutlinerPanel;`.

- [ ] **Step 4: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`

- [ ] **Step 5: Commit**

```bash
git add crates/forge-editor/src/panels/outliner.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add UE5-style Outliner panel with search and context menus"
```

---

### Task 7: Component Card System

**Files:**
- Create: `crates/forge-editor/src/component_cards/mod.rs`
- Create: `crates/forge-editor/src/component_cards/transform.rs`
- Create: `crates/forge-editor/src/component_cards/mesh.rs`
- Create: `crates/forge-editor/src/component_cards/light.rs`
- Create: `crates/forge-editor/src/component_cards/physics.rs`
- Create: `crates/forge-editor/src/component_cards/character.rs`
- Create: `crates/forge-editor/src/component_cards/script.rs`
- Create: `crates/forge-editor/src/component_cards/camera.rs`
- Modify: `crates/forge-editor/src/lib.rs`

- [ ] **Step 1: Create mod.rs with the card rendering framework**

```rust
//! Component card system — each ECS component renders as a collapsible card.

pub mod camera;
pub mod character;
pub mod light;
pub mod mesh;
pub mod physics;
pub mod script;
pub mod transform;

use crate::theme;

/// Actions a component card can request.
pub enum CardAction {
    /// No action.
    None,
    /// Request removal of this component.
    Remove,
}

/// Render a component card header with collapse, enable toggle, and kebab menu.
/// Returns (is_open, action).
pub fn card_header(
    ui: &mut egui::Ui,
    id_salt: &str,
    label: &str,
    color: egui::Color32,
    removable: bool,
) -> (bool, CardAction) {
    let mut action = CardAction::None;

    let id = ui.make_persistent_id(id_salt);
    let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
        ui.ctx(),
        id,
        true,
    );

    let header_resp = ui.horizontal(|ui| {
        // Colored dot
        let dot_rect = ui.allocate_space(egui::vec2(8.0, 8.0));
        ui.painter().circle_filled(dot_rect.1.center(), 4.0, color);

        // Toggle collapse
        let toggle_label = if state.is_open() { "▾" } else { "▸" };
        if ui.small_button(toggle_label).clicked() {
            state.toggle(ui);
        }

        // Component name
        ui.label(egui::RichText::new(label).strong().size(13.0));

        // Right-aligned kebab menu
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if removable {
                ui.menu_button("⋮", |ui| {
                    if ui.button("Remove Component").clicked() {
                        action = CardAction::Remove;
                        ui.close();
                    }
                    if ui.button("Reset to Default").clicked() {
                        ui.close();
                    }
                });
            }
        });
    });

    let is_open = state.is_open();
    state.store(ui.ctx());

    (is_open, action)
}

/// Wrap card body in a styled frame.
pub fn card_body(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::BG_CARD)
        .corner_radius(egui::CornerRadius::same(theme::CORNER_RADIUS))
        .inner_margin(egui::Margin::same(8))
        .outer_margin(egui::Margin::symmetric(0, 2))
        .show(ui, |ui| {
            add_contents(ui);
        });
}
```

- [ ] **Step 2: Create transform.rs**

Port transform editing from inspector.rs (vec3_row for position, rotation, scale) into a card. Transform card is never removable.

- [ ] **Step 3: Create mesh.rs**

Port MeshRenderer editing (mesh name, material name fields).

- [ ] **Step 4: Create light.rs**

Port DirectionalLight, PointLight, SpotLight editing. Each light type is its own card variant. Include the sun azimuth/elevation controls for DirectionalLight.

- [ ] **Step 5: Create physics.rs**

Port RigidBody (body type, mass, gravity scale, restitution, friction, damping) and Collider (shape, size params) as two separate cards.

- [ ] **Step 6: Create character.rs**

Port CharacterController editing (move speed, jump force, sprint multiplier, camera mode).

- [ ] **Step 7: Create script.rs**

Port Script editing (script path text field).

- [ ] **Step 8: Create camera.rs**

Port Camera editing (projection, FOV, near/far, clear color).

- [ ] **Step 9: Export from lib.rs**

Add `pub mod component_cards;` to lib.rs.

- [ ] **Step 10: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`

- [ ] **Step 11: Commit**

```bash
git add crates/forge-editor/src/component_cards/ crates/forge-editor/src/lib.rs
git commit -m "feat(editor): add component card system with all component editors"
```

---

### Task 8: Details Panel

**Files:**
- Create: `crates/forge-editor/src/panels/details_panel.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create details_panel.rs**

This replaces inspector.rs. It renders:
1. Entity name (editable text field at top)
2. Component cards for every component on the selected entity (using component_cards module)
3. "+ Add Component" button at bottom with searchable dropdown

The panel queries the ECS world for each component type on the selected entity and renders the appropriate card.

```rust
pub struct DetailsPanel {
    /// Search text for the Add Component dropdown.
    pub add_component_search: String,
    /// Whether the Add Component popup is open.
    pub add_component_open: bool,
}
```

The `ui()` method:
- If no entity selected: show "Select an entity to view details"
- If entity selected: show name field, then iterate component cards, then Add Component button
- Add Component opens a popup with searchable list of addable components

- [ ] **Step 2: Implement Add Component popup**

Categories: Rendering (Camera, MeshRenderer), Physics (RigidBody, Collider), Gameplay (CharacterController, Script), Lighting (DirectionalLight, PointLight, SpotLight).

Search filters by name. Click adds the component with defaults and closes popup.

- [ ] **Step 3: Export from mod.rs**

Add `pub mod details_panel;` and `pub use details_panel::DetailsPanel;`.

- [ ] **Step 4: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -5`

- [ ] **Step 5: Commit**

```bash
git add crates/forge-editor/src/panels/details_panel.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add Details panel with component cards and Add Component flow"
```

---

## Chunk 3: Content Drawer + Output Log + Mode Panels

### Task 9: Content Drawer

**Files:**
- Create: `crates/forge-editor/src/panels/content_drawer.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create content_drawer.rs**

Replaces asset_browser.rs. Slides up from bottom on Ctrl+Space.

```rust
pub struct ContentDrawer {
    /// Whether the drawer is currently open.
    pub is_open: bool,
    /// Animation progress (0.0 = closed, 1.0 = fully open).
    pub anim_progress: f32,
    /// Current directory path.
    pub current_path: std::path::PathBuf,
    /// Search filter text.
    pub search_filter: String,
    /// Grid vs list view.
    pub grid_view: bool,
    /// Cached directory listing.
    pub entries: Vec<AssetEntry>,
    /// Whether entries need refresh.
    pub needs_refresh: bool,
}

pub struct AssetEntry {
    pub name: String,
    pub path: std::path::PathBuf,
    pub asset_type: AssetType,
    pub is_directory: bool,
}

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
```

- [ ] **Step 2: Implement slide animation**

Each frame, lerp `anim_progress` toward target (0.0 or 1.0) at rate `dt * 6.0`. Use `anim_progress` to calculate drawer height: `max_height * anim_progress`. Request repaint while animating.

- [ ] **Step 3: Implement grid view with asset type icons**

Grid of cards showing asset type icon + name. Color-coded by type. Breadcrumb nav at top. Click directory to navigate. Double-click file to open/select.

- [ ] **Step 4: Port file listing logic from asset_browser.rs**

Reuse the directory scanning and file type detection from asset_browser.rs (lines 89-180).

- [ ] **Step 5: Export from mod.rs**

Add `pub mod content_drawer;` and `pub use content_drawer::ContentDrawer;`.

- [ ] **Step 6: Verify it compiles and commit**

```bash
git add crates/forge-editor/src/panels/content_drawer.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add sliding Content Drawer with grid view and search"
```

---

### Task 10: Output Log (Collapsible)

**Files:**
- Create: `crates/forge-editor/src/panels/output_log.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create output_log.rs**

Replaces console.rs. Two states: collapsed (single line showing last message) and expanded (full log viewer).

```rust
pub struct OutputLog {
    pub is_expanded: bool,
    pub entries: Vec<LogEntry>,
    pub filter_level: LogLevel,
    pub auto_scroll: bool,
    pub search_filter: String,
    pub max_entries: usize,
}
```

- [ ] **Step 2: Implement collapsed view**

Single bar: level badge of last message + truncated message text + expand button. Click anywhere to expand. Backtick hotkey handled by EditorApp.

- [ ] **Step 3: Implement expanded view**

Full log viewer with: level filter dropdown, search field, clear button, auto-scroll toggle. Scrollable list of entries with colored level badges and timestamps. Takes ~30% viewport height.

- [ ] **Step 4: Port log entry types from console.rs**

Reuse `LogEntry` and `LogLevel` from console.rs.

- [ ] **Step 5: Export and commit**

```bash
git add crates/forge-editor/src/panels/output_log.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add collapsible Output Log panel"
```

---

### Task 11: Settings Panel

**Files:**
- Create: `crates/forge-editor/src/panels/settings_panel.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create settings_panel.rs**

Absorbs the rendering settings and game mode config from world_panel.rs, plus environment.rs content. Shows when Settings mode is active.

Sections (collapsible):
- **Rendering**: Shadow quality, PCSS light size, TAA toggle, GTAO toggle/params, SSR toggle/params, Bloom toggle/params, Tone mapping operator, Volumetric fog toggle/params, GI mode, Debug views
- **Environment**: Sky enabled/time-of-day, Sun color/intensity, Fog density/color, Ambient color/intensity
- **Game Mode**: Gravity vector, camera mode, spawn behavior, cursor lock, crosshair, player movement params
- **Profiler**: Embed the profiler frame time graph (reuse ProfilerPanel)

- [ ] **Step 2: Port rendering settings from world_panel.rs**

Copy the rendering settings UI from world_panel.rs (approximately lines 800-1200 covering shadow, TAA, GTAO, SSR, bloom, tonemap, fog, GI, debug views). Keep the same field names and sync patterns.

- [ ] **Step 3: Port game mode settings from world_panel.rs**

Copy game mode UI (approximately lines 1500-1734).

- [ ] **Step 4: Port environment controls from environment.rs**

Copy sky/fog/ambient controls.

- [ ] **Step 5: Export and commit**

```bash
git add crates/forge-editor/src/panels/settings_panel.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add Settings panel (rendering + environment + game mode)"
```

---

### Task 12: Landscape Panel

**Files:**
- Create: `crates/forge-editor/src/panels/landscape_panel.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create landscape_panel.rs**

Absorbs the voxel sculpting tools from world_panel.rs. Shows when Landscape mode is active.

Sections:
- **Tool Selection**: Sculpt, Smooth, Flatten, Erosion, Noise, Paint, Erase (icon buttons in a row)
- **Brush Settings**: Size slider, Strength slider, Falloff (dropdown: Linear, Smooth, Sphere)
- **Terrain Generation**: Biome config, world size, generate button
- **Material Layers**: Material list with add/remove, material editing

- [ ] **Step 2: Port sculpting tools and brush settings from world_panel.rs**

Copy SculptTool enum, brush size/strength sliders, material painting UI (approximately lines 400-700).

- [ ] **Step 3: Port terrain generation settings from world_panel.rs**

Copy voxel generation UI (biome, world size, meshing mode, generate button — approximately lines 100-400).

- [ ] **Step 4: Export and commit**

```bash
git add crates/forge-editor/src/panels/landscape_panel.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add Landscape panel for terrain sculpting"
```

---

### Task 13: Placement Panel

**Files:**
- Create: `crates/forge-editor/src/panels/placement_panel.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs`

- [ ] **Step 1: Create placement_panel.rs**

Shows when Place mode is active. Grid of draggable entity presets.

```rust
pub struct PlacementPanel {
    pub search_filter: String,
    pub selected_category: PlacementCategory,
}

pub enum PlacementCategory {
    All,
    Primitives,
    Lights,
    Gameplay,
    Environment,
}
```

Categories with presets:
- **Primitives**: Empty, Cube, Sphere, Plane
- **Lights**: DirectionalLight, PointLight, SpotLight
- **Gameplay**: Camera, Player, SpawnPoint, PhysicsCube
- **Environment**: Terrain, Water, Sky

Click a preset to spawn at origin (or in front of camera). Reuse `EntityPreset` enum from scene_hierarchy.rs.

- [ ] **Step 2: Implement category tabs and preset grid**

Tab bar for categories, grid of preset buttons with icons and labels.

- [ ] **Step 3: Export and commit**

```bash
git add crates/forge-editor/src/panels/placement_panel.rs crates/forge-editor/src/panels/mod.rs
git commit -m "feat(editor): add Placement panel for entity preset spawning"
```

---

## Chunk 4: Integration (Wire Everything Together)

### Task 14: Layout Manager

**Files:**
- Create: `crates/forge-editor/src/layout.rs`
- Modify: `crates/forge-editor/src/lib.rs`

- [ ] **Step 1: Create layout.rs**

Custom layout manager that renders panels in fixed screen regions instead of free-form docking.

```rust
use serde::{Deserialize, Serialize};

/// Persisted layout preferences.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutConfig {
    pub right_panel_width_frac: f32,
    pub outliner_height_frac: f32,
    pub output_log_expanded: bool,
    pub content_drawer_open: bool,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            right_panel_width_frac: 0.22,
            outliner_height_frac: 0.35,
            output_log_expanded: false,
            content_drawer_open: false,
        }
    }
}

impl LayoutConfig {
    /// Load from disk, falling back to defaults.
    pub fn load() -> Self {
        let path = Self::config_path();
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Save to disk.
    pub fn save(&self) {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(&path, json);
        }
    }

    fn config_path() -> std::path::PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| std::path::PathBuf::from("."))
            .join("forge")
            .join("editor_layout.json")
    }
}

/// Computed screen regions for the current frame.
pub struct LayoutRegions {
    pub mode_bar: egui::Rect,
    pub viewport: egui::Rect,
    pub outliner: egui::Rect,
    pub details: egui::Rect,
    pub mode_panel: Option<egui::Rect>,
    pub content_drawer: Option<egui::Rect>,
    pub output_log: egui::Rect,
    pub status_bar: egui::Rect,
}
```

- [ ] **Step 2: Implement region computation**

Given total available rect (after menu bar), compute all regions based on config fractions and current mode.

- [ ] **Step 3: Export and commit**

```bash
git add crates/forge-editor/src/layout.rs crates/forge-editor/src/lib.rs
git commit -m "feat(editor): add layout manager with region computation and persistence"
```

---

### Task 15: Rewrite EditorApp Integration

**Files:**
- Modify: `crates/forge-editor/src/editor_app.rs`

This is the most critical task. It replaces the egui_dock-based `ui()` method with the new fixed-layout system.

- [ ] **Step 1: Update EditorApp struct**

Replace old panel fields with new ones:

```rust
pub struct EditorApp {
    // Layout
    pub layout: LayoutConfig,
    pub active_mode: EditorMode,

    // New panels
    pub mode_bar: ModeBarPanel,
    pub viewport: ViewportPanel,        // kept, modified
    pub viewport_toolbar: ViewportToolbar,
    pub outliner: OutlinerPanel,
    pub details: DetailsPanel,
    pub content_drawer: ContentDrawer,
    pub output_log: OutputLog,
    pub settings_panel: SettingsPanel,
    pub landscape_panel: LandscapePanel,
    pub placement_panel: PlacementPanel,
    pub profiler: ProfilerPanel,        // kept, embedded in settings

    // Keep existing
    pub selection: SelectionState,
    pub undo_stack: UndoStack,
    pub pending: PendingActions,
    pub current_scene_path: Option<PathBuf>,
    pub play_mode: PlayModeState,
    pub spawner: SceneSpawner,
    pub last_frame_time: Duration,
    pub editor_camera_pos: Vec3,
    pub editor_camera_yaw: f32,
}
```

- [ ] **Step 2: Rewrite `ui()` method**

Replace the dock-based rendering with fixed layout:

1. Apply theme via `theme::apply_theme(ctx)`
2. Render menu bar (top) — simplified: File, Edit, Window, Tools, Help
3. Render status bar (bottom) — using `status_bar::status_bar_ui()`
4. Render mode bar (left) — `egui::SidePanel::left` with fixed width
5. Render right panel — `egui::SidePanel::right` split into outliner (top) and details (bottom)
6. Render output log (bottom of central area) — collapsed or expanded
7. Render viewport (central area) — with floating toolbar overlay
8. Render content drawer — if open, overlays bottom of viewport
9. Render mode-specific panel — if Landscape/Place/Settings, panel appears between mode bar and viewport

Handle hotkeys:
- `Ctrl+Space`: toggle content drawer
- Backtick: toggle output log
- `W/E/R`: gizmo modes (when not typing)

- [ ] **Step 3: Update `new()` constructor**

Initialize all new panels with defaults. Load layout config from disk.

- [ ] **Step 4: Update `process_deferred()`**

Wire play/pause/stop from new viewport toolbar. Wire entity spawn from placement panel. Wire entity delete from outliner context menu.

- [ ] **Step 5: Add sync methods for new panels**

Port the `sync_world_panel_from_world` / `persist_world_panel_to_world` patterns for settings_panel and landscape_panel.

- [ ] **Step 6: Remove old panel references**

Remove references to `dock_state`, `scene_hierarchy`, `inspector`, `asset_browser`, `console`, `environment`, `world_panel` from EditorApp. Update all method signatures.

- [ ] **Step 7: Update EditorApp public API**

Ensure `viewport_size()`, `set_viewport_texture()`, and other methods used by main.rs still work.

- [ ] **Step 8: Verify it compiles**

Run: `cargo build -p forge-editor 2>&1 | head -20`

Fix any compilation errors. This step will likely require multiple iterations.

- [ ] **Step 9: Commit**

```bash
git add crates/forge-editor/src/editor_app.rs
git commit -m "feat(editor): rewrite EditorApp with UE5-style fixed layout"
```

---

### Task 16: Update main.rs Integration

**Files:**
- Modify: `forge-editor-bin/src/main.rs`

- [ ] **Step 1: Apply theme on startup**

Call `theme::apply_theme(&ctx)` in the egui setup callback.

- [ ] **Step 2: Update input routing**

Route `Ctrl+Space` for content drawer toggle, backtick for output log toggle. These should be handled before passing to EditorApp.

- [ ] **Step 3: Update viewport texture binding**

Ensure `set_viewport_texture()` still works with the new ViewportPanel (it should — the panel is kept).

- [ ] **Step 4: Remove old dock-style code**

Remove `dock_style()` function if it was duplicated in main.rs. Remove any references to old panel types.

- [ ] **Step 5: Verify full build**

Run: `cargo build -p forge-editor-bin 2>&1 | head -20`

- [ ] **Step 6: Commit**

```bash
git add forge-editor-bin/src/main.rs
git commit -m "feat(editor): wire UE5-style UI in editor binary"
```

---

### Task 17: Clean Up Old Panels

**Files:**
- Delete: `crates/forge-editor/src/panels/inspector.rs`
- Delete: `crates/forge-editor/src/panels/world_panel.rs`
- Delete: `crates/forge-editor/src/panels/asset_browser.rs`
- Delete: `crates/forge-editor/src/panels/scene_hierarchy.rs`
- Delete: `crates/forge-editor/src/panels/console.rs`
- Delete: `crates/forge-editor/src/panels/environment.rs`
- Modify: `crates/forge-editor/src/panels/mod.rs` (remove old exports)
- Modify: `crates/forge-editor/src/tab.rs` (simplify or remove)

- [ ] **Step 1: Remove old panel files**

Delete the 6 files listed above.

- [ ] **Step 2: Update mod.rs**

Remove old module declarations and re-exports. Keep only new panels.

- [ ] **Step 3: Simplify tab.rs**

Either remove tab.rs entirely (if egui_dock is no longer used for the main layout) or simplify to only the tabs still used.

- [ ] **Step 4: Fix any remaining compilation errors**

Run: `cargo build -p forge-editor-bin 2>&1 | head -30`

Grep for any remaining references to old panel types and fix them.

- [ ] **Step 5: Run all tests**

Run: `cargo test -p forge-editor`

- [ ] **Step 6: Commit**

```bash
git add -A crates/forge-editor/src/
git commit -m "refactor(editor): remove old panel files replaced by UE5-style UI"
```

---

### Task 18: Final Integration Testing

- [ ] **Step 1: Full build**

Run: `cargo build 2>&1 | tail -5`

- [ ] **Step 2: Run all tests**

Run: `cargo test 2>&1 | tail -10`

- [ ] **Step 3: Run clippy**

Run: `cargo clippy -p forge-editor -p forge-editor-bin 2>&1 | head -30`

Fix any warnings.

- [ ] **Step 4: Manual smoke test**

Run: `cargo run -p forge-editor-bin`

Verify:
- Mode bar visible on left
- Viewport fills center with floating toolbar
- Outliner shows entities in top-right
- Details panel shows component cards for selected entity
- Ctrl+Space opens content drawer
- Status bar at bottom
- Settings/Landscape/Place modes switch correctly

- [ ] **Step 5: Final commit**

```bash
git add -A
git commit -m "feat(editor): complete UE5-style editor UI overhaul"
```
