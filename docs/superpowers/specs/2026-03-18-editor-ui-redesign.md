# Forge Editor UI Redesign — UE5-Style Overhaul

## Summary

Complete UI/UX overhaul of the Forge Engine editor to match Unreal Engine 5's layout, interaction patterns, and progressive disclosure philosophy. The current editor is functional but clunky — controls are buried in wrong panels, concerns are mixed (World Panel = 1,734 lines mixing terrain/rendering/game mode), the Inspector has no Add Component flow, and the asset browser is barebones. Target audience ranges from power users to newcomers, so progressive disclosure is essential.

## Current State

### Panels (8 total, ~4,500 lines)
- **Viewport** (258 lines) — functional, has gizmo toolbar and play controls
- **Scene Hierarchy** (223 lines) — entity tree with search, add presets
- **Inspector** (1,329 lines) — monolithic property editor, no Add Component, tiny remove buttons
- **World Panel** (1,734 lines) — voxel sculpting + rendering settings + game mode config all in one
- **Asset Browser** (473 lines) — basic file list, no thumbnails/drag-drop
- **Console** (210 lines) — log viewer, REPL not wired
- **Environment** (115 lines) — sky/fog/ambient controls (partially redundant with World Panel)
- **Profiler** (144 lines) — frame time graph, good

### Layout System
- `egui_dock::DockState<EditorTab>` with hardcoded default layout
- No layout persistence across sessions
- Tabs not closeable

### Core Problems
1. World Panel mixes 3 unrelated concerns
2. Inspector has no component management UX
3. No mode-based workflow (terrain editing vs. placing vs. selecting are all always visible)
4. Asset browser is unusable for real workflows
5. No layout persistence
6. Controls that look functional but aren't wired up

## Design

### 1. Overall Layout

```
┌──────────────────────────────────────────────────────────────────────┐
│  File  Edit  Window  Tools  Help                           ─ □ ✕    │
├──────┬───────────────────────────────────────────────┬──────────────┤
│      │  ┌─ Viewport Toolbar (floating overlay) ────┐ │  Outliner    │
│ Mode │  │ Select│Move│Rotate│Scale │ Snap │ ▶ Play │ │  [Search__]  │
│ Bar  │  └──────────────────────────────────────────┘ │  ▸ Sun       │
│      │                                               │  ▸ Terrain   │
│[Sel] │              3D VIEWPORT                      │  ▸ Player    │
│[Land]│              (dominant, 70%+ area)            │  ▸ Camera    │
│[Foli]│                                               ├──────────────┤
│[Plac]│                                               │  Details     │
│[Mesh]│                                               │  [Transform ▾]│
│[Anim]│                                               │  [Mesh ▾]    │
│      │                                               │  [Physics ▾] │
│      │                                               │  +Add Component│
│      │                                               │              │
├──────┴───────────────────────────────────────────────┴──────────────┤
│  Output Log ▸                                             [Clear]   │
├──────────────────────────────────────────────────────────────────────┤
│ ● Ready │ 60 FPS │ 12 entities │ MyScene.scene.ron                  │
└──────────────────────────────────────────────────────────────────────┘

Content Drawer (hidden, slides up on Ctrl+Space):
┌──────────────────────────────────────────────────────────────────────┐
│  Content Drawer          [Search___________]   ◀ ▶  assets/materials │
│  ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐ ┌──────┐            │
│  │      │ │      │ │      │ │      │ │      │ │      │            │
│  │ icon │ │ icon │ │ icon │ │ icon │ │ icon │ │ icon │            │
│  │      │ │      │ │      │ │      │ │      │ │      │            │
│  │mat_01│ │mat_02│ │tex_01│ │mesh_1│ │scene │ │scrpt │            │
│  └──────┘ └──────┘ └──────┘ └──────┘ └──────┘ └──────┘            │
└──────────────────────────────────────────────────────────────────────┘
```

### 2. Mode Bar (Left Sidebar)

Vertical icon strip replacing the current "everything visible at once" approach. Each mode changes what context-sensitive tools appear in the viewport toolbar and what the left panel area shows.

**Modes:**
- **Select** (default) — Standard selection, transform gizmos. No left panel beyond the mode bar.
- **Landscape** — Terrain sculpting tools. Opens a Landscape tools panel to the right of the mode bar with brush settings, sculpt/paint/smooth tools, material layers.
- **Place** — Entity placement. Opens a placement browser with draggable entity presets (primitives, lights, gameplay objects).
- **Paint** — Vertex/material painting. Opens brush and material selection.
- **Settings** — Rendering, game mode, project settings. Opens a settings panel with categorized sections.

Each mode icon is 32x32 with tooltip. Active mode is highlighted. Only one mode active at a time.

### 3. Details Panel (Inspector Redesign)

Complete rewrite of the current 1,329-line inspector. UE5 style:

**Component Cards:**
Each component renders as a collapsible card with:
- Header: component icon + name + enabled toggle + kebab menu (remove, copy, paste, reset)
- Body: property editors grouped logically
- Cards are collapsible independently

**Standard Component Cards:**
- **Transform** — Position/Rotation/Scale with XYZ color-coded inputs (always first, not removable)
- **Static Mesh** — Mesh selector dropdown, material slots list
- **Light** (Directional/Point/Spot) — Type indicator, color, intensity, type-specific params
- **Rigid Body** — Body type dropdown, mass, physics material
- **Collider** — Shape dropdown, size params
- **Character Controller** — Movement params, camera mode
- **Script** — Script path with browse button, script params

**Add Component Button:**
Large `+ Add Component` button at bottom. Opens searchable dropdown:
- Search field at top (auto-focused)
- Categorized list: Physics, Rendering, Gameplay, Audio, Custom
- Recently used at top
- Keyboard navigable

**Remove Component:**
Via kebab menu on each card header (three dots → "Remove Component"). Clear, discoverable.

### 4. Outliner (Scene Hierarchy Redesign)

Compact version in top-right:
- Search bar with type filter dropdown
- Tree view with expand/collapse
- Drag-to-reparent entities
- Right-click context menu: Rename, Duplicate, Delete, Focus in Viewport
- Entity icons by type (cube for mesh, sun for light, camera icon, etc.)
- Multi-select with Shift+Click and Ctrl+Click
- Visibility toggle (eye icon) per entity

### 5. Content Drawer (Asset Browser Redesign)

Hidden by default. Slides up from bottom of viewport on `Ctrl+Space` (like UE5).

**Features:**
- **Breadcrumb navigation** at top
- **Search** with type filters (Meshes, Materials, Textures, Scenes, Scripts, All)
- **Grid view** with asset thumbnails (icon-based for now, actual thumbnails later)
- **List view** toggle
- **Drag-and-drop** — drag asset onto viewport to spawn entity, drag material onto mesh to assign
- **Right-click** — Rename, Delete, Duplicate, Show in Explorer
- **Import** button — opens file dialog for importing external assets
- Slide animation: 300ms ease-in-out, ~40% of viewport height

### 6. Viewport Toolbar (Floating Overlay)

Floating translucent bar at top of viewport (not a separate panel):

**Left group:**
- Select / Translate / Rotate / Scale mode buttons
- Local / World space toggle
- Snap toggle + snap grid size

**Center group:**
- Play / Pause / Stop with clear state indicators
- Eject (leave player, free camera during play)

**Right group:**
- Viewport options dropdown (wireframe, unlit, lit, etc.)
- Camera speed slider
- Grid toggle
- Gizmo size

**Style:** Semi-transparent dark background (rgba(20,22,27,0.85)), rounded corners, slight blur if possible.

### 7. Output Log (Collapsible Bar)

Replaces the always-visible Console panel:
- **Collapsed state:** Single bar at bottom showing last log message + level badge. Click to expand.
- **Expanded state:** Full log viewer with level filters, search, clear, auto-scroll. Takes ~30% of viewport height.
- **REPL input** at bottom of expanded view (wire to Rhai engine)
- Hotkey: backtick (`) to toggle

### 8. Status Bar

Always visible, single line at very bottom:
- Left: Mode indicator (e.g., "Select Mode", "Landscape Mode")
- Center: FPS + frame time
- Right: Entity count, selection info, current scene path

### 9. Toolbar / Menu Bar

**Menu Bar** (simplified):
- **File:** New Scene, Open Scene, Save, Save As, Recent Scenes, Exit
- **Edit:** Undo, Redo, Project Settings
- **Window:** Reset Layout, toggle panels (Outliner, Details, Output Log, Profiler)
- **Tools:** MCP Server, Rhai Console, Performance Profiler
- **Help:** Documentation, About

No separate toolbar row — the viewport toolbar overlay replaces it.

### 10. Settings Mode Panel

When "Settings" mode is active on the mode bar, a panel opens replacing the mode bar area:

**Sections (collapsible):**
- **Rendering:** Shadow quality, TAA, GTAO, SSR, Bloom, Tone mapping, Volumetric fog, GI mode, Debug views
- **Game Mode:** Gravity, camera defaults, spawn behavior, cursor lock, crosshair, player movement
- **Project:** Project name, scene defaults
- **Profiler:** Embedded frame time graph + draw call stats + memory

This replaces the current World Panel's rendering and game mode sections.

### 11. Landscape Mode Panel

When "Landscape" mode is active:

**Tool Selection:**
- Sculpt, Smooth, Flatten, Erosion, Noise
- Paint (material layers)

**Brush Settings:**
- Size slider (with viewport preview circle)
- Strength slider
- Falloff curve

**Terrain Settings:**
- Voxel world settings (size, resolution, biome)
- Generate button
- Material layers list with add/remove

This replaces the current World Panel's voxel sculpting section.

### 12. Layout Persistence

- Serialize panel visibility, sizes, and positions to `~/.forge/editor_layout.json` on exit
- Reload on startup
- `Window > Reset Layout` restores defaults
- Store per-project overrides in `.forge/` in project root

### 13. Theming

Match UE5's dark theme:
- **Background:** rgb(26, 26, 26)
- **Panel bg:** rgb(36, 36, 36)
- **Card bg:** rgb(42, 42, 42)
- **Accent:** rgb(0, 122, 204) (blue selection/active)
- **Text primary:** rgb(220, 220, 220)
- **Text secondary:** rgb(140, 140, 140)
- **Borders:** rgb(55, 55, 55)
- **Error:** rgb(220, 50, 50)
- **Warning:** rgb(220, 180, 50)
- **Success:** rgb(50, 180, 80)

Rounded corners (4px default, 8px for cards). Subtle hover states. No harsh borders between panels.

## File Architecture

### New Files
- `crates/forge-editor/src/panels/details_panel.rs` — New Details/Inspector panel
- `crates/forge-editor/src/panels/mode_bar.rs` — Mode bar sidebar
- `crates/forge-editor/src/panels/content_drawer.rs` — Content drawer (asset browser replacement)
- `crates/forge-editor/src/panels/outliner.rs` — Redesigned scene hierarchy
- `crates/forge-editor/src/panels/output_log.rs` — Collapsible output log
- `crates/forge-editor/src/panels/viewport_toolbar.rs` — Floating viewport toolbar
- `crates/forge-editor/src/panels/settings_panel.rs` — Settings mode panel (rendering + game mode)
- `crates/forge-editor/src/panels/landscape_panel.rs` — Landscape mode tools
- `crates/forge-editor/src/panels/placement_panel.rs` — Place mode entity browser
- `crates/forge-editor/src/panels/status_bar.rs` — Status bar
- `crates/forge-editor/src/theme.rs` — Centralized theme constants
- `crates/forge-editor/src/layout.rs` — Layout persistence (serialize/deserialize)
- `crates/forge-editor/src/component_cards/mod.rs` — Component card registry
- `crates/forge-editor/src/component_cards/transform.rs` — Transform card
- `crates/forge-editor/src/component_cards/mesh.rs` — Mesh card
- `crates/forge-editor/src/component_cards/light.rs` — Light cards
- `crates/forge-editor/src/component_cards/physics.rs` — RigidBody + Collider cards
- `crates/forge-editor/src/component_cards/character.rs` — CharacterController card
- `crates/forge-editor/src/component_cards/script.rs` — Script card

### Modified Files
- `crates/forge-editor/src/editor_app.rs` — New layout system, mode management, remove dock_state
- `crates/forge-editor/src/panels/mod.rs` — New panel exports
- `crates/forge-editor/src/tab.rs` — May be removed or heavily simplified
- `forge-editor-bin/src/main.rs` — Theme application, input routing for content drawer hotkey

### Deleted Files
- `crates/forge-editor/src/panels/inspector.rs` — Replaced by details_panel.rs + component_cards/
- `crates/forge-editor/src/panels/world_panel.rs` — Split into settings_panel.rs + landscape_panel.rs
- `crates/forge-editor/src/panels/asset_browser.rs` — Replaced by content_drawer.rs
- `crates/forge-editor/src/panels/scene_hierarchy.rs` — Replaced by outliner.rs
- `crates/forge-editor/src/panels/console.rs` — Replaced by output_log.rs
- `crates/forge-editor/src/panels/environment.rs` — Absorbed into settings_panel.rs

### Kept Files
- `crates/forge-editor/src/panels/viewport.rs` — Kept, modified for floating toolbar integration
- `crates/forge-editor/src/panels/profiler.rs` — Kept, embedded in Settings panel

## Implementation Strategy

All new panels are independent modules that take `&mut EditorApp` context. The EditorApp struct changes from dock-based to a fixed layout manager that renders panels in specific screen regions. This is a deliberate departure from egui_dock — UE5 doesn't let you drag the outliner into the viewport; panels have fixed roles and positions.

egui_dock is still used for the right-side split (Outliner top / Details bottom) and could be used for tab groups, but the overall layout is controlled by a custom layout manager.

## Non-Goals (For This Phase)
- Actual asset thumbnail rendering (icons only for now)
- Blueprint/visual scripting
- Animation timeline
- Multi-viewport
- Undo/redo UI beyond menu items
