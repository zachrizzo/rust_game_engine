//! EditorApp — main editor state with egui dock integration.

use egui_dock::DockState;

use crate::command::UndoStack;
use crate::panels::{
    AssetBrowserPanel, ConsolePanel, InspectorPanel, ProfilerPanel, SceneHierarchyPanel,
    ViewportPanel,
};
use crate::selection::SelectionState;
use crate::tab::EditorTab;

use forge_ecs::World;
use forge_math::Transform;
use forge_renderer::{Camera, DirectionalLight};
use forge_scene::EntityName;

/// The main editor application state.
///
/// Holds the dock layout, panel states, selection, and undo stack.
pub struct EditorApp {
    /// Dock state driving the tab layout.
    pub dock_state: DockState<EditorTab>,
    /// Selection tracking.
    pub selection: SelectionState,
    /// Undo/redo stack.
    pub undo_stack: UndoStack,

    // Panel states.
    pub viewport: ViewportPanel,
    pub scene_hierarchy: SceneHierarchyPanel,
    pub inspector: InspectorPanel,
    pub asset_browser: AssetBrowserPanel,
    pub console: ConsolePanel,
    pub profiler: ProfilerPanel,

    /// Pending editor actions to process after the UI frame.
    pub pending_new_scene: bool,
    pub pending_save_scene: bool,
}

impl EditorApp {
    /// Creates a new editor app with the default dock layout.
    pub fn new() -> Self {
        Self {
            dock_state: Self::default_layout(),
            selection: SelectionState::new(),
            undo_stack: UndoStack::new(),
            viewport: ViewportPanel::new(),
            scene_hierarchy: SceneHierarchyPanel::new(),
            inspector: InspectorPanel::new(),
            asset_browser: AssetBrowserPanel::new(),
            console: ConsolePanel::new(),
            profiler: ProfilerPanel::new(),
            pending_new_scene: false,
            pending_save_scene: false,
        }
    }

    /// Creates the default dock layout:
    ///
    /// ```text
    /// +-------------------+-------------+
    /// | Scene Hierarchy   |  Viewport   |  Inspector |
    /// |                   |             |            |
    /// |                   |             |            |
    /// +-------------------+-------------+            |
    /// | Asset Browser | Console | Profiler           |
    /// +-------------------+--------------------------+
    /// ```
    fn default_layout() -> DockState<EditorTab> {
        // Start with the viewport as the main surface.
        let mut dock_state = DockState::new(vec![EditorTab::Viewport]);

        let surface = dock_state.main_surface_mut();

        // Split the root to create a left panel for Scene Hierarchy.
        let [_left, center] =
            surface.split_left(egui_dock::NodeIndex::root(), 0.2, vec![EditorTab::SceneHierarchy]);

        // Split the center to create a right panel for Inspector.
        let [center, _right] =
            surface.split_right(center, 0.75, vec![EditorTab::Inspector]);

        // Split the center bottom for Asset Browser, Console, Profiler.
        let [_center_top, _bottom] = surface.split_below(
            center,
            0.7,
            vec![EditorTab::AssetBrowser, EditorTab::Console, EditorTab::Profiler],
        );

        dock_state
    }

    /// Set up a new default scene in the world (camera + directional light).
    pub fn new_scene(world: &mut World) {
        // Clear existing entities by creating a fresh world.
        // We swap out the world contents with a new world.
        *world = World::new();

        // Spawn default camera.
        let cam_entity = world.spawn(EntityName("Main Camera".to_string()));
        world.insert(
            cam_entity,
            Transform::from_translation(forge_math::Vec3::new(0.0, 5.0, -10.0)),
        );
        world.insert(cam_entity, Camera::default());

        // Spawn default directional light.
        let light_entity = world.spawn(EntityName("Directional Light".to_string()));
        world.insert(
            light_entity,
            Transform::from_translation(forge_math::Vec3::new(0.0, 10.0, 0.0)),
        );
        world.insert(light_entity, DirectionalLight::default());
    }

    /// Render the editor UI using egui_dock. Call this from your egui frame.
    pub fn ui(&mut self, ctx: &egui::Context, world: &mut World) {
        // Top menu bar.
        egui::TopBottomPanel::top("editor_menu_bar").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Scene").clicked() {
                        self.pending_new_scene = true;
                        ui.close();
                    }
                    if ui.button("Open Scene...").clicked() {
                        ui.close();
                    }
                    if ui.button("Save Scene").clicked() {
                        self.pending_save_scene = true;
                        ui.close();
                    }
                    ui.separator();
                    if ui.button("Exit").clicked() {
                        ui.close();
                        std::process::exit(0);
                    }
                });
                ui.menu_button("Edit", |ui| {
                    let undo_label = match self.undo_stack.undo_description() {
                        Some(desc) => format!("Undo: {}", desc),
                        None => "Undo".to_string(),
                    };
                    if ui
                        .add_enabled(self.undo_stack.can_undo(), egui::Button::new(undo_label))
                        .clicked()
                    {
                        self.undo_stack.undo(world);
                        ui.close();
                    }
                    let redo_label = match self.undo_stack.redo_description() {
                        Some(desc) => format!("Redo: {}", desc),
                        None => "Redo".to_string(),
                    };
                    if ui
                        .add_enabled(self.undo_stack.can_redo(), egui::Button::new(redo_label))
                        .clicked()
                    {
                        self.undo_stack.redo(world);
                        ui.close();
                    }
                });
                ui.menu_button("View", |ui| {
                    for tab in EditorTab::all() {
                        if ui.button(tab.label()).clicked() {
                            // Re-add the tab if it was closed.
                            ui.close();
                        }
                    }
                });
            });
        });

        // Status bar.
        egui::TopBottomPanel::bottom("editor_status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Selected: {}",
                    self.selection.count()
                ));
                ui.separator();
                ui.label(format!(
                    "Undo: {} | Redo: {}",
                    self.undo_stack.undo_count(),
                    self.undo_stack.redo_count()
                ));
                ui.separator();
                ui.label(format!("Entities: {}", world.entity_count()));
            });
        });

        // Central dock area — we need to use a TabViewer.
        let mut tab_viewer = EditorTabViewer {
            viewport: &mut self.viewport,
            scene_hierarchy: &mut self.scene_hierarchy,
            inspector: &mut self.inspector,
            asset_browser: &mut self.asset_browser,
            console: &mut self.console,
            profiler: &mut self.profiler,
            selection: &mut self.selection,
            world,
        };

        egui_dock::DockArea::new(&mut self.dock_state)
            .style(egui_dock::Style::from_egui(ctx.style().as_ref()))
            .show(ctx, &mut tab_viewer);

        // Process deferred actions.
        if self.pending_new_scene {
            self.pending_new_scene = false;
            // world was borrowed above, we need to use tab_viewer.world
            // But tab_viewer is dropped by now, so we can access world again.
        }
    }

    /// Process deferred actions that need mutable world access outside the UI frame.
    pub fn process_deferred(&mut self, world: &mut World) {
        if self.pending_new_scene {
            self.pending_new_scene = false;
            Self::new_scene(world);
            self.selection.clear();
            self.undo_stack.clear();
        }
        if self.pending_save_scene {
            self.pending_save_scene = false;
            // Serialize world to RON and log it.
            tracing::info!("Save Scene requested (not yet connected to file dialog)");
        }
    }
}

impl Default for EditorApp {
    fn default() -> Self {
        Self::new()
    }
}

/// TabViewer implementation that routes each tab to its panel's `ui()` method.
struct EditorTabViewer<'a> {
    viewport: &'a mut ViewportPanel,
    scene_hierarchy: &'a mut SceneHierarchyPanel,
    inspector: &'a mut InspectorPanel,
    asset_browser: &'a mut AssetBrowserPanel,
    console: &'a mut ConsolePanel,
    profiler: &'a mut ProfilerPanel,
    selection: &'a mut SelectionState,
    world: &'a mut World,
}

impl egui_dock::TabViewer for EditorTabViewer<'_> {
    type Tab = EditorTab;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        tab.label().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Self::Tab) {
        match tab {
            EditorTab::Viewport => self.viewport.ui(ui),
            EditorTab::SceneHierarchy => {
                self.scene_hierarchy.ui(ui, self.world, self.selection);
            }
            EditorTab::Inspector => self.inspector.ui(ui, self.selection, self.world),
            EditorTab::AssetBrowser => self.asset_browser.ui(ui),
            EditorTab::Console => self.console.ui(ui),
            EditorTab::Profiler => self.profiler.ui(ui),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_editor_app_creation() {
        let editor = EditorApp::new();
        assert!(editor.selection.is_empty());
        assert!(!editor.undo_stack.can_undo());
        assert!(!editor.undo_stack.can_redo());
    }

    #[test]
    fn test_default_layout_has_tabs() {
        let editor = EditorApp::new();
        // The dock state should contain all 6 tab types.
        let mut found_tabs = std::collections::HashSet::new();
        for (_surface_idx, node) in editor.dock_state.iter_all_nodes() {
            if let Some(tabs) = node.tabs() {
                for tab in tabs {
                    found_tabs.insert(*tab);
                }
            }
        }
        assert!(found_tabs.contains(&EditorTab::Viewport));
        assert!(found_tabs.contains(&EditorTab::SceneHierarchy));
        assert!(found_tabs.contains(&EditorTab::Inspector));
        assert!(found_tabs.contains(&EditorTab::AssetBrowser));
        assert!(found_tabs.contains(&EditorTab::Console));
        assert!(found_tabs.contains(&EditorTab::Profiler));
    }

    #[test]
    fn test_new_scene() {
        let mut world = World::new();
        EditorApp::new_scene(&mut world);
        assert_eq!(world.entity_count(), 2);
    }
}
