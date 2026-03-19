//! EditorApp — main editor state with egui dock integration.

use std::collections::HashMap;
use std::collections::HashSet;
use std::path::PathBuf;

use rayon::prelude::*;

use egui_dock::DockState;

use crate::command::UndoStack;
use crate::panels::inspector::default_directional_light_transform;
use crate::panels::scene_hierarchy::EntityPreset;
use crate::panels::{
    AssetBrowserPanel, ConsolePanel, EnvironmentPanel, InspectorPanel, ProfilerPanel,
    SceneHierarchyPanel, ViewportPanel, WorldPanel,
};
use crate::play_mode::{PlayMode, PlayModeState};
use crate::selection::SelectionState;
use crate::tab::EditorTab;

use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{
    CharacterController, Collider, ColliderShape, GameModeConfig, RigidBody, RigidBodyType,
    SpawnBehavior, SpawnPoint, Velocity,
};
use forge_postprocess::PostProcessConfig;
use forge_renderer::{
    AmbientLight, Camera, DirectionalLight, GameCameraState, MeshRenderer, PointLight,
    RendererSettings, ShadowConfig, SpotLight,
};
use forge_scene::{EntityName, SceneSpawner};
use forge_terrain::voxel::chunk::ChunkMesh;
use forge_terrain::voxel::physics::VoxelPhysicsState;
use forge_terrain::voxel::world::VoxelWorld;
use forge_terrain::{VOXEL_WORLD_ENTITY_NAME, VoxelWorldSettings};

/// Resource stored in the ECS world holding the generated voxel terrain and its cached meshes.
pub struct VoxelWorldResource {
    pub generation: u64,
    pub settings: VoxelWorldSettings,
    pub voxel_world: VoxelWorld,
    /// Pre-computed meshes keyed by chunk position.
    pub chunk_meshes: HashMap<glam::IVec3, ChunkMesh>,
    /// Runtime state for voxel physics simulation.
    pub physics_state: VoxelPhysicsState,
}

/// Deferred actions that need to happen outside the UI frame.
#[derive(Default)]
pub struct PendingActions {
    pub new_scene: bool,
    pub save_scene: bool,
    pub open_scene: bool,
    /// If a file dialog returned a path, store it here.
    pub open_scene_path: Option<PathBuf>,
    pub save_scene_path: Option<PathBuf>,
}

fn dock_style(ctx: &egui::Context) -> egui_dock::Style {
    let mut style = egui_dock::Style::from_egui(ctx.style().as_ref());

    style.dock_area_padding = Some(egui::Margin::same(6));
    style.main_surface_border_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(42, 47, 55));
    style.main_surface_border_rounding = egui::CornerRadius::same(6);

    style.separator.width = 2.0;
    style.separator.extra_interact_width = 10.0;
    style.separator.color_idle = egui::Color32::from_rgb(43, 47, 55);
    style.separator.color_hovered = egui::Color32::from_rgb(82, 114, 180);
    style.separator.color_dragged = egui::Color32::from_rgb(112, 150, 225);

    style.tab_bar.bg_fill = egui::Color32::from_rgb(23, 25, 30);
    style.tab_bar.height = 30.0;
    style.tab_bar.inner_margin = egui::Margin::symmetric(6, 4);
    style.tab_bar.corner_radius = egui::CornerRadius::same(6);
    style.tab_bar.hline_color = egui::Color32::from_rgb(45, 49, 58);
    style.tab_bar.show_scroll_bar_on_overflow = false;

    style.tab.spacing = 4.0;
    style.tab.minimum_width = Some(108.0);
    style.tab.active.bg_fill = egui::Color32::from_rgb(38, 44, 54);
    style.tab.active.text_color = egui::Color32::from_rgb(240, 243, 247);
    style.tab.inactive.bg_fill = egui::Color32::from_rgb(29, 32, 38);
    style.tab.inactive.text_color = egui::Color32::from_rgb(145, 151, 164);
    style.tab.hovered.bg_fill = egui::Color32::from_rgb(45, 50, 60);
    style.tab.hovered.text_color = egui::Color32::from_rgb(248, 249, 251);
    style.tab.focused.bg_fill = egui::Color32::from_rgb(33, 38, 47);
    style.tab.focused.text_color = egui::Color32::from_rgb(225, 229, 236);
    style.tab.tab_body.bg_fill = egui::Color32::from_rgb(19, 21, 25);
    style.tab.tab_body.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(42, 47, 55));
    style.tab.tab_body.corner_radius = egui::CornerRadius::same(6);
    style.tab.tab_body.inner_margin = egui::Margin::same(8);

    style.overlay.overlay_type = egui_dock::OverlayType::HighlightedAreas;
    style.overlay.selection_color = egui::Color32::from_rgb(70, 120, 220).linear_multiply(0.35);
    style.overlay.hovered_leaf_highlight = egui_dock::LeafHighlighting {
        color: egui::Color32::from_rgb(70, 120, 220).linear_multiply(0.12),
        corner_radius: egui::CornerRadius::same(6),
        stroke: egui::Stroke::new(1.0, egui::Color32::from_rgb(82, 114, 180)),
        expansion: 2.0,
    };

    style
}

fn toolbar_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let mut button = egui::Button::new(label);
    if selected {
        button = button.fill(egui::Color32::from_rgb(64, 104, 186));
    }
    ui.add(button)
}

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
    pub environment: EnvironmentPanel,
    pub world_panel: WorldPanel,

    /// Pending editor actions to process after the UI frame.
    pub pending: PendingActions,

    /// The path of the currently loaded scene file, if any.
    pub current_scene_path: Option<PathBuf>,

    /// Play/stop mode state.
    pub play_mode: PlayModeState,

    /// Scene spawner for play mode snapshot/restore.
    pub spawner: SceneSpawner,

    /// Frame time tracking for FPS display.
    pub last_frame_time: std::time::Duration,

    /// Editor camera position/yaw/pitch, set by main.rs each frame so that play mode
    /// can spawn the player at the current camera location.
    pub editor_camera_pos: forge_math::Vec3,
    pub editor_camera_yaw: f32,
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
            environment: EnvironmentPanel::new(),
            world_panel: WorldPanel::new(),
            pending: PendingActions::default(),
            current_scene_path: None,
            play_mode: PlayModeState::new(),
            spawner: SceneSpawner::new(),
            last_frame_time: std::time::Duration::ZERO,
            editor_camera_pos: forge_math::Vec3::ZERO,
            editor_camera_yaw: 0.0,
        }
    }

    /// Creates the default dock layout:
    ///
    /// ```text
    /// +------------------+------------------------+-------------------+
    /// | World Outliner   | Viewport               | Details           |
    /// |                  |                        | World Settings    |
    /// |                  |                        | Environment       |
    /// +------------------+------------------------+-------------------+
    /// | Content Browser      | Output Log | Profiler                |
    /// +--------------------------------------------------------------+
    /// ```
    fn default_layout() -> DockState<EditorTab> {
        let mut dock_state = DockState::new(vec![EditorTab::Viewport]);

        let surface = dock_state.main_surface_mut();

        let [_left, workspace] = surface.split_left(
            egui_dock::NodeIndex::root(),
            0.18,
            vec![EditorTab::SceneHierarchy],
        );

        let [workspace, _right] = surface.split_right(
            workspace,
            0.74,
            vec![
                EditorTab::Inspector,
                EditorTab::World,
                EditorTab::Environment,
            ],
        );

        let [_workspace_top, _bottom] = surface.split_below(
            workspace,
            0.74,
            vec![
                EditorTab::AssetBrowser,
                EditorTab::Console,
                EditorTab::Profiler,
            ],
        );

        dock_state
    }

    fn reset_layout(&mut self) {
        self.dock_state = Self::default_layout();
    }

    fn focus_or_restore_tab(&mut self, tab: EditorTab) {
        if let Some((surface, node, tab_index)) = self.dock_state.find_tab(&tab) {
            self.dock_state.set_active_tab((surface, node, tab_index));
            self.dock_state
                .set_focused_node_and_surface((surface, node));
            return;
        }

        self.dock_state.main_surface_mut().push_to_first_leaf(tab);

        if let Some((surface, node, tab_index)) = self.dock_state.find_tab(&tab) {
            self.dock_state.set_active_tab((surface, node, tab_index));
            self.dock_state
                .set_focused_node_and_surface((surface, node));
        }
    }

    fn toolbar_ui(&mut self, ui: &mut egui::Ui, world: &World) {
        let mode_label = match self.play_mode.mode {
            PlayMode::Editing => "Editing",
            PlayMode::Playing => "Playing",
            PlayMode::Paused => "Paused",
        };

        let scene_label = self.current_scene_path.as_ref().and_then(|path| {
            path.file_name()
                .map(|file_name| file_name.to_string_lossy().to_string())
        });

        ui.horizontal_wrapped(|ui| {
            if ui.button("New").clicked() {
                self.pending.new_scene = true;
            }
            if ui.button("Open").clicked() {
                self.pending.open_scene = true;
            }
            if ui.button("Save").clicked() {
                self.pending.save_scene = true;
            }

            ui.separator();

            ui.menu_button("Create", |ui| {
                self.scene_hierarchy.add_entity_menu_ui(ui);
            });

            ui.separator();

            if toolbar_button(
                ui,
                "Translate",
                self.viewport.gizmo_mode == forge_renderer::GizmoMode::Translate,
            )
            .clicked()
            {
                self.viewport.gizmo_mode = forge_renderer::GizmoMode::Translate;
            }
            if toolbar_button(
                ui,
                "Rotate",
                self.viewport.gizmo_mode == forge_renderer::GizmoMode::Rotate,
            )
            .clicked()
            {
                self.viewport.gizmo_mode = forge_renderer::GizmoMode::Rotate;
            }
            if toolbar_button(
                ui,
                "Scale",
                self.viewport.gizmo_mode == forge_renderer::GizmoMode::Scale,
            )
            .clicked()
            {
                self.viewport.gizmo_mode = forge_renderer::GizmoMode::Scale;
            }

            ui.separator();

            if self.play_mode.mode == PlayMode::Editing {
                let play_button =
                    egui::Button::new("Play").fill(egui::Color32::from_rgb(38, 86, 48));
                if ui.add(play_button).clicked() {
                    self.viewport.play_requested = Some(true);
                }
            } else {
                let stop_button =
                    egui::Button::new("Stop").fill(egui::Color32::from_rgb(98, 54, 54));
                if ui.add(stop_button).clicked() {
                    self.viewport.play_requested = Some(false);
                }

                let pause_label = if self.play_mode.mode == PlayMode::Paused {
                    "Resume"
                } else {
                    "Pause"
                };
                if ui.button(pause_label).clicked() {
                    self.viewport.pause_requested = true;
                }
            }

            ui.separator();

            if ui.button("Outliner").clicked() {
                self.focus_or_restore_tab(EditorTab::SceneHierarchy);
            }
            if ui.button("Content").clicked() {
                self.focus_or_restore_tab(EditorTab::AssetBrowser);
            }
            if ui.button("Details").clicked() {
                self.focus_or_restore_tab(EditorTab::Inspector);
            }
            if ui.button("Reset Layout").clicked() {
                self.reset_layout();
            }
        });

        ui.add_space(2.0);

        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Mode: {}", mode_label));
            ui.separator();
            ui.label(format!("Actors: {}", world.entity_count()));
            ui.separator();
            ui.label(format!("Selection: {}", self.selection.count()));

            if let Some(scene_label) = scene_label {
                ui.separator();
                ui.label(format!("Scene: {}", scene_label));
            }
        });
    }

    /// Set up a new default scene in the world (camera + directional light).
    pub fn new_scene(world: &mut World) {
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
            default_directional_light_transform(forge_math::Vec3::new(0.0, 10.0, 0.0)),
        );
        world.insert(light_entity, DirectionalLight::default());

        // Spawn default ambient light (provides baseline illumination).
        let ambient_entity = world.spawn(EntityName("Ambient Light".to_string()));
        world.insert(ambient_entity, AmbientLight::default());

        let voxel_world = world.spawn(EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
        world.insert(voxel_world, VoxelWorldSettings::default());
        let game_mode = GameModeConfig::default();
        world.insert(voxel_world, game_mode.clone());

        // Insert default game mode config resource.
        world.insert_resource(game_mode);
    }

    fn voxel_world_entity(world: &World) -> Option<forge_ecs::Entity> {
        let mut voxel_query =
            forge_ecs::QueryState::<(forge_ecs::Entity, &VoxelWorldSettings)>::new(world);
        if let Some((entity, _)) = voxel_query.collect(world).into_iter().next() {
            return Some(entity);
        }

        let mut name_query = forge_ecs::QueryState::<(forge_ecs::Entity, &EntityName)>::new(world);
        name_query
            .collect(world)
            .into_iter()
            .find(|(_, name)| name.0 == VOXEL_WORLD_ENTITY_NAME)
            .map(|(entity, _)| entity)
    }

    fn ensure_voxel_world_entity(world: &mut World) -> forge_ecs::Entity {
        if let Some(entity) = Self::voxel_world_entity(world) {
            if !world.has::<VoxelWorldSettings>(entity) {
                world.insert(entity, VoxelWorldSettings::default());
            }
            let needs_name = world.get::<EntityName>(entity).map(|name| name.0.as_str())
                != Some(VOXEL_WORLD_ENTITY_NAME);
            if needs_name {
                world.insert(entity, EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
            }
            return entity;
        }

        let entity = world.spawn(EntityName(VOXEL_WORLD_ENTITY_NAME.to_string()));
        world.insert(entity, VoxelWorldSettings::default());
        entity
    }

    fn ensure_game_mode_config(world: &mut World) -> GameModeConfig {
        let entity = Self::ensure_voxel_world_entity(world);

        if let Some(config) = world.resource::<GameModeConfig>().cloned() {
            world.insert(entity, config.clone());
            return config;
        }

        if let Some(config) = world.get::<GameModeConfig>(entity).cloned() {
            world.insert_resource(config.clone());
            return config;
        }

        let config = GameModeConfig::default();
        world.insert(entity, config.clone());
        world.insert_resource(config.clone());
        config
    }

    fn apply_game_mode_config(world: &mut World, config: &GameModeConfig) {
        if let Some(physics_world) = world.resource_mut::<forge_physics::PhysicsWorld>() {
            physics_world.set_gravity(config.gravity);
        } else {
            world.insert_resource(forge_physics::PhysicsWorld::new(config.gravity));
        }
    }

    fn sync_world_panel_from_world(&mut self, world: &mut World) {
        let entity = Self::ensure_voxel_world_entity(world);
        if let Some(settings) = world.get::<VoxelWorldSettings>(entity) {
            self.world_panel.sync_from_settings(settings);
        }
        if let (Some(shadow), Some(post_process), Some(renderer_settings)) = (
            world.resource::<ShadowConfig>(),
            world.resource::<PostProcessConfig>(),
            world.resource::<RendererSettings>(),
        ) {
            self.world_panel
                .sync_rendering_from_resources(shadow, post_process, renderer_settings);
        }
        let config = Self::ensure_game_mode_config(world);
        self.world_panel.sync_from_game_mode_config(&config);
        self.viewport.show_crosshair = config.show_crosshair;
        Self::apply_game_mode_config(world, &config);
    }

    fn persist_world_panel_to_world(&mut self, world: &mut World) -> VoxelWorldSettings {
        let entity = Self::ensure_voxel_world_entity(world);
        let settings = self.world_panel.snapshot_settings();
        world.insert(entity, settings.clone());
        let shadow_snapshot = world.resource::<ShadowConfig>().cloned();
        let post_process_snapshot = world.resource::<PostProcessConfig>().cloned();
        let renderer_settings_snapshot = world.resource::<RendererSettings>().cloned();
        if let (Some(mut shadow), Some(mut post_process), Some(mut renderer_settings)) = (
            shadow_snapshot,
            post_process_snapshot,
            renderer_settings_snapshot,
        ) {
            self.world_panel.apply_rendering_to_resources(
                &mut shadow,
                &mut post_process,
                &mut renderer_settings,
            );
            world.insert_resource(shadow);
            world.insert_resource(post_process);
            world.insert_resource(renderer_settings);
        }
        let game_mode = self.world_panel.game_mode_config();
        world.insert(entity, game_mode.clone());
        world.insert_resource(game_mode.clone());
        self.viewport.show_crosshair = game_mode.show_crosshair;
        Self::apply_game_mode_config(world, &game_mode);
        settings
    }

    fn rebuild_voxel_world_resource(world: &mut World, settings: &VoxelWorldSettings) {
        let generation = world
            .resource::<VoxelWorldResource>()
            .map(|resource| resource.generation.saturating_add(1))
            .unwrap_or(1);
        let voxel_world = VoxelWorld::from_settings(settings);
        let chunk_positions: Vec<glam::IVec3> = voxel_world.chunks.keys().copied().collect();
        let chunk_meshes: HashMap<glam::IVec3, ChunkMesh> = chunk_positions
            .par_iter()
            .filter_map(|pos| {
                voxel_world.mesh_chunk(pos).and_then(|mesh| {
                    if !mesh.vertices.is_empty() {
                        Some((*pos, mesh))
                    } else {
                        None
                    }
                })
            })
            .collect();

        // A fresh VoxelPhysicsState is created here, which effectively resets
        // any in-flight falling voxels, dirty queues, and tick counters from
        // the previous world.  The frame loop in forge-editor-bin/src/main.rs
        // accesses this physics_state each frame for the voxel physics tick.
        world.insert_resource(VoxelWorldResource {
            generation,
            settings: settings.clone(),
            voxel_world,
            chunk_meshes,
            physics_state: VoxelPhysicsState::new(),
        });
    }

    fn next_entity_name(world: &World) -> String {
        let mut query = forge_ecs::QueryState::<&EntityName>::new(world);
        let existing_names: HashSet<String> = query
            .collect(world)
            .into_iter()
            .map(|name| name.0.clone())
            .collect();

        let mut index = 1;
        loop {
            let candidate = format!("Entity {}", index);
            if !existing_names.contains(&candidate) {
                return candidate;
            }
            index += 1;
        }
    }

    fn spawn_empty_entity(world: &mut World) -> forge_ecs::Entity {
        let name = Self::next_entity_name(world);
        let entity = world.spawn(EntityName(name));
        world.insert(entity, Transform::default());
        entity
    }

    fn spawn_preset_entity(world: &mut World, preset: EntityPreset) -> forge_ecs::Entity {
        match preset {
            EntityPreset::Empty => {
                let e = world.spawn(EntityName("Empty".into()));
                world.insert(e, Transform::default());
                e
            }
            EntityPreset::Cube => {
                let e = world.spawn(EntityName("Cube".into()));
                world.insert(e, Transform::default());
                world.insert(e, MeshRenderer::new("cube"));
                e
            }
            EntityPreset::Sphere => {
                let e = world.spawn(EntityName("Sphere".into()));
                world.insert(e, Transform::default());
                world.insert(e, MeshRenderer::new("sphere"));
                e
            }
            EntityPreset::Plane => {
                let e = world.spawn(EntityName("Plane".into()));
                world.insert(
                    e,
                    Transform {
                        scale: forge_math::Vec3::new(10.0, 0.05, 10.0),
                        ..Default::default()
                    },
                );
                world.insert(e, MeshRenderer::new("plane"));
                e
            }
            EntityPreset::DirectionalLight => {
                let e = world.spawn(EntityName("Directional Light".into()));
                world.insert(
                    e,
                    default_directional_light_transform(forge_math::Vec3::new(0.0, 10.0, 0.0)),
                );
                world.insert(e, DirectionalLight::default());
                e
            }
            EntityPreset::PointLight => {
                let e = world.spawn(EntityName("Point Light".into()));
                world.insert(
                    e,
                    Transform::from_translation(forge_math::Vec3::new(0.0, 3.0, 0.0)),
                );
                world.insert(e, PointLight::default());
                e
            }
            EntityPreset::SpotLight => {
                let e = world.spawn(EntityName("Spot Light".into()));
                world.insert(
                    e,
                    Transform::from_translation(forge_math::Vec3::new(0.0, 5.0, 0.0)),
                );
                world.insert(e, SpotLight::default());
                e
            }
            EntityPreset::Camera => {
                let e = world.spawn(EntityName("Camera".into()));
                world.insert(
                    e,
                    Transform::from_translation(forge_math::Vec3::new(0.0, 5.0, -10.0)),
                );
                world.insert(e, Camera::default());
                e
            }
            EntityPreset::PhysicsCube => {
                let e = world.spawn(EntityName("Physics Cube".into()));
                world.insert(
                    e,
                    Transform::from_translation(forge_math::Vec3::new(0.0, 5.0, 0.0)),
                );
                world.insert(e, MeshRenderer::new("cube"));
                world.insert(
                    e,
                    forge_physics::RigidBody {
                        body_type: forge_physics::RigidBodyType::Dynamic,
                        mass: 1.0,
                        ..Default::default()
                    },
                );
                world.insert(e, forge_physics::Collider::default());
                e
            }
            EntityPreset::Player => {
                let e = world.spawn(EntityName("Player".into()));
                world.insert(
                    e,
                    Transform::from_translation(forge_math::Vec3::new(0.0, 1.0, 0.0)),
                );
                world.insert(e, MeshRenderer::new("capsule"));
                world.insert(e, CharacterController::default());
                world.insert(
                    e,
                    RigidBody {
                        body_type: RigidBodyType::KinematicVelocityBased,
                        mass: 80.0,
                        ..Default::default()
                    },
                );
                world.insert(
                    e,
                    Collider {
                        shape: ColliderShape::Capsule {
                            half_height: 0.5,
                            radius: 0.3,
                        },
                        ..Default::default()
                    },
                );
                world.insert(e, Velocity::default());
                e
            }
            EntityPreset::SpawnPoint => {
                let e = world.spawn(EntityName("Spawn Point".into()));
                world.insert(e, Transform::default());
                world.insert(e, SpawnPoint::default());
                e
            }
            EntityPreset::Terrain => {
                let e = world.spawn(EntityName("Terrain".into()));
                world.insert(
                    e,
                    Transform {
                        scale: forge_math::Vec3::new(50.0, 1.0, 50.0),
                        ..Default::default()
                    },
                );
                world.insert(e, MeshRenderer::new("plane"));
                // NOTE: Full procedural terrain mesh generation is a stretch goal.
                // For now this creates a large ground plane (50x50 units).
                e
            }
            EntityPreset::Water => {
                let e = world.spawn(EntityName("Water".into()));
                world.insert(
                    e,
                    Transform {
                        translation: forge_math::Vec3::new(0.0, -0.5, 0.0),
                        scale: forge_math::Vec3::new(20.0, 0.01, 20.0),
                        ..Default::default()
                    },
                );
                world.insert(e, MeshRenderer::new("plane"));
                e
            }
            EntityPreset::Sky => {
                let e = world.spawn(EntityName("Sky".into()));
                world.insert(e, Transform::default());
                e
            }
        }
    }

    fn delete_entity(&mut self, world: &mut World, entity: forge_ecs::Entity) -> bool {
        let deleted = world.despawn(entity);
        if deleted {
            self.selection.deselect(entity);
        }
        deleted
    }

    fn delete_selected_entities(&mut self, world: &mut World) -> usize {
        let entities = self.selection.selected().to_vec();
        let mut deleted = 0;

        for entity in entities {
            if self.delete_entity(world, entity) {
                deleted += 1;
            }
        }

        deleted
    }

    /// Get the viewport panel size (for offscreen render target sizing).
    pub fn viewport_size(&self) -> (f32, f32) {
        self.viewport
            .viewport_rect
            .map(|r| (r.width(), r.height()))
            .unwrap_or((800.0, 600.0))
    }

    /// Set the viewport texture ID (from offscreen render target).
    pub fn set_viewport_texture(&mut self, tex_id: egui::TextureId) {
        self.viewport.texture_id = Some(tex_id);
    }

    /// Render the editor UI using egui_dock. Call this from your egui frame.
    pub fn ui(&mut self, ctx: &egui::Context, world: &mut World) {
        self.sync_world_panel_from_world(world);
        self.viewport.sync_play_state(self.play_mode.mode);

        // Top menu bar.
        egui::TopBottomPanel::top("editor_menu_bar").show(ctx, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("New Scene").clicked() {
                        self.pending.new_scene = true;
                        ui.close();
                    }
                    if ui.button("Open Scene...").clicked() {
                        self.pending.open_scene = true;
                        ui.close();
                    }
                    if ui.button("Save Scene").clicked() {
                        self.pending.save_scene = true;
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
                    for &tab in EditorTab::all() {
                        if ui.button(tab.label()).clicked() {
                            self.focus_or_restore_tab(tab);
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Reset Layout").clicked() {
                        self.reset_layout();
                        ui.close();
                    }
                });
            });
        });

        egui::TopBottomPanel::top("editor_workspace_bar").show(ctx, |ui| {
            self.toolbar_ui(ui, world);
        });

        // Status bar with colored indicators.
        let ft = self.last_frame_time.as_secs_f64();
        let fps = if ft > 0.0 { 1.0 / ft } else { 0.0 };
        // Pass FPS to viewport for overlay
        self.viewport.display_fps = fps;

        egui::TopBottomPanel::bottom("editor_status_bar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                // Colored dot for mode
                let (mode_dot_color, mode_label) = match self.play_mode.mode {
                    PlayMode::Editing => (egui::Color32::from_rgb(80, 200, 120), "Editing"),
                    PlayMode::Playing => (egui::Color32::from_rgb(79, 140, 255), "Playing"),
                    PlayMode::Paused => (egui::Color32::from_rgb(255, 200, 60), "Paused"),
                };
                ui.colored_label(mode_dot_color, "*");
                ui.label(mode_label);
                ui.separator();

                // FPS color-coded
                let fps_color = if fps >= 55.0 {
                    egui::Color32::from_rgb(80, 200, 120) // green
                } else if fps >= 30.0 {
                    egui::Color32::from_rgb(255, 200, 60) // yellow
                } else {
                    egui::Color32::from_rgb(230, 80, 80) // red
                };
                ui.colored_label(fps_color, format!("{:.1} FPS", fps));
                ui.label(format!("({:.1}ms)", ft * 1000.0));
                ui.separator();

                // Selected entity name
                if let Some(entity) = self.selection.primary() {
                    let name = world
                        .get::<EntityName>(entity)
                        .map(|n| n.0.clone())
                        .unwrap_or_else(|| format!("{:?}", entity));
                    ui.label(format!("Selected: {}", name));
                } else {
                    ui.label("No selection");
                }
                ui.separator();

                ui.label(format!("Entities: {}", world.entity_count()));
                if let Some(ref path) = self.current_scene_path {
                    ui.separator();
                    ui.label(format!(
                        "Scene: {}",
                        path.file_name()
                            .map(|f| f.to_string_lossy().to_string())
                            .unwrap_or_default()
                    ));
                }
            });
        });

        // Central dock area.
        let mut tab_viewer = EditorTabViewer {
            viewport: &mut self.viewport,
            scene_hierarchy: &mut self.scene_hierarchy,
            inspector: &mut self.inspector,
            asset_browser: &mut self.asset_browser,
            console: &mut self.console,
            profiler: &mut self.profiler,
            environment: &mut self.environment,
            world_panel: &mut self.world_panel,
            selection: &mut self.selection,
            world,
        };

        egui_dock::DockArea::new(&mut self.dock_state)
            .show_close_buttons(false)
            .show_leaf_close_all_buttons(false)
            .show_leaf_collapse_buttons(false)
            .style(dock_style(ctx))
            .show(ctx, &mut tab_viewer);
    }

    /// Process deferred actions that need mutable world access outside the UI frame.
    pub fn process_deferred(&mut self, world: &mut World) {
        // Handle play/stop/pause requests from the viewport toolbar.
        if let Some(play) = self.viewport.play_requested.take() {
            if play {
                self.play_mode.enter_play(world, &self.spawner);
                self.viewport.sync_play_state(self.play_mode.mode);
                if self.play_mode.mode == PlayMode::Playing {
                    let game_config = Self::ensure_game_mode_config(world);
                    Self::apply_game_mode_config(world, &game_config);
                    if !world.has_resource::<forge_scripting::ScriptEngine>() {
                        world.insert_resource(forge_scripting::ScriptEngine::new());
                    }
                    world.insert_resource(forge_physics::PhysicsActive);
                    world.insert_resource(forge_scripting::ScriptingActive);

                    // Determine spawn position based on config.
                    let spawn_pos = match game_config.spawn_behavior {
                        SpawnBehavior::AtEditorCamera => self.editor_camera_pos,
                        SpawnBehavior::AtOrigin => glam::Vec3::ZERO,
                        SpawnBehavior::AtSpawnPoint => {
                            // Query for default spawn point.
                            let mut sq =
                                forge_ecs::QueryState::<(&SpawnPoint, &Transform)>::new(world);
                            let points: Vec<_> = sq.collect(world);
                            points
                                .iter()
                                .find(|(sp, _)| sp.is_default)
                                .or(points.first())
                                .map(|(_, t)| t.translation)
                                .unwrap_or(self.editor_camera_pos)
                        }
                    };

                    // Spawn player entity at the determined position.
                    let player = world.spawn(EntityName("Player".into()));
                    world.insert(player, Transform::from_translation(spawn_pos));
                    world.insert(
                        player,
                        CharacterController {
                            yaw: self.editor_camera_yaw,
                            camera_mode: game_config.default_camera_mode.clone(),
                            move_speed: game_config.player_move_speed,
                            jump_force: game_config.player_jump_force,
                            sprint_multiplier: game_config.player_sprint_multiplier,
                            ..Default::default()
                        },
                    );
                    world.insert(
                        player,
                        RigidBody {
                            body_type: RigidBodyType::KinematicVelocityBased,
                            mass: 80.0,
                            gravity_scale: 1.0,
                            ..Default::default()
                        },
                    );
                    world.insert(
                        player,
                        Collider {
                            shape: ColliderShape::Capsule {
                                half_height: 0.5,
                                radius: 0.3,
                            },
                            ..Default::default()
                        },
                    );
                    world.insert(player, Velocity::default());
                    // Attach capsule mesh for third-person visibility.
                    world.insert(player, MeshRenderer::new("capsule"));
                    self.play_mode.player_entity = Some(player);

                    // Insert input resources for the character controller system.
                    world.insert_resource(forge_input::InputState::new());
                    world.insert_resource(forge_input::default_player_bindings());
                    world.insert_resource(forge_core::Time::new());
                    world.insert_resource(GameCameraState {
                        active: true,
                        player_position: spawn_pos,
                        yaw: self.editor_camera_yaw,
                        ..Default::default()
                    });

                    tracing::info!(
                        "Entered play mode — player spawned at {:?} (behavior: {:?})",
                        spawn_pos,
                        game_config.spawn_behavior
                    );
                }
            } else {
                self.play_mode.exit_play(world, &self.spawner);
                self.viewport.sync_play_state(self.play_mode.mode);
                self.selection.clear();
                world.remove_resource::<forge_physics::PhysicsActive>();
                world.remove_resource::<forge_scripting::ScriptingActive>();
                world.remove_resource::<forge_input::InputState>();
                world.remove_resource::<forge_input::InputMap>();
                world.remove_resource::<forge_core::Time>();
                world.remove_resource::<GameCameraState>();
                world.remove_resource::<GameModeConfig>();
                self.sync_world_panel_from_world(world);
                tracing::info!("Exited play mode");
            }
        }
        if self.viewport.pause_requested {
            self.viewport.pause_requested = false;
            self.play_mode.toggle_pause();
            self.viewport.sync_play_state(self.play_mode.mode);
            // Remove or re-add PhysicsActive so physics pauses/resumes with play mode.
            if self.play_mode.mode == PlayMode::Paused {
                world.remove_resource::<forge_physics::PhysicsActive>();
            } else if self.play_mode.mode == PlayMode::Playing {
                world.insert_resource(forge_physics::PhysicsActive);
            }
            tracing::info!("Play mode: {:?}", self.play_mode.mode);
        }

        if self.pending.new_scene {
            self.pending.new_scene = false;
            Self::new_scene(world);
            world.remove_resource::<VoxelWorldResource>();
            self.sync_world_panel_from_world(world);
            let settings = self.world_panel.snapshot_settings();
            Self::rebuild_voxel_world_resource(world, &settings);
            self.selection.clear();
            self.undo_stack.clear();
            self.current_scene_path = None;
            tracing::info!("Created new scene");
        }

        if self.scene_hierarchy.add_entity_requested {
            self.scene_hierarchy.add_entity_requested = false;
            let entity = Self::spawn_empty_entity(world);
            self.selection.select(entity);
            tracing::info!("Created entity {:?}", entity);
        }

        // Handle entity preset spawning from the hierarchy dropdown.
        if let Some(preset) = self.scene_hierarchy.add_preset.take() {
            let entity = Self::spawn_preset_entity(world, preset);
            self.selection.select(entity);
            tracing::info!("Created preset entity {:?}", entity);
        }

        if let Some(entity) = self.scene_hierarchy.delete_entity_requested.take() {
            if self.delete_entity(world, entity) {
                tracing::info!("Deleted entity {:?}", entity);
            }
        }

        if self.scene_hierarchy.delete_selection_requested {
            self.scene_hierarchy.delete_selection_requested = false;
            let deleted = self.delete_selected_entities(world);
            if deleted > 0 {
                tracing::info!(
                    "Deleted {} selected entit{}",
                    deleted,
                    if deleted == 1 { "y" } else { "ies" }
                );
            }
        }

        let settings = self.persist_world_panel_to_world(world);
        let should_rebuild =
            self.world_panel.generate_requested || world.resource::<VoxelWorldResource>().is_none();
        if should_rebuild {
            Self::rebuild_voxel_world_resource(world, &settings);
            self.world_panel.generate_requested = false;

            if let Some(resource) = world.resource::<VoxelWorldResource>() {
                let mesh_count = resource.chunk_meshes.len();
                let total_verts: usize = resource
                    .chunk_meshes
                    .values()
                    .map(|mesh| mesh.vertices.len())
                    .sum();
                tracing::info!(
                    "Voxel world generated: {} chunks with meshes, {} total vertices",
                    mesh_count,
                    total_verts
                );
            }
        }

        // Tick voxel physics if enabled
        if let Some(resource) = world.resource_mut::<VoxelWorldResource>() {
            if resource.settings.physics.enabled {
                let config = resource.settings.physics.clone();
                let vw = &resource.voxel_world;
                let getter = |pos: glam::IVec3| -> forge_terrain::voxel::Voxel {
                    vw.get_voxel(pos.x, pos.y, pos.z)
                };
                let mut pending_sets: Vec<(glam::IVec3, forge_terrain::voxel::Voxel)> = Vec::new();
                let mut setter = |pos: glam::IVec3, v: forge_terrain::voxel::Voxel| {
                    pending_sets.push((pos, v));
                };
                resource.physics_state.tick(&config, &getter, &mut setter);
                // Apply pending voxel writes
                for (pos, v) in pending_sets {
                    resource.voxel_world.set_voxel(pos.x, pos.y, pos.z, v);
                }
                // Remesh dirty chunks and bump generation so the GPU cache is re-synced
                let dirty_chunks = resource.physics_state.take_dirty_chunks();
                if !dirty_chunks.is_empty() {
                    for chunk_pos in dirty_chunks {
                        if let Some(mesh) = resource.voxel_world.mesh_chunk(&chunk_pos) {
                            if !mesh.vertices.is_empty() {
                                resource.chunk_meshes.insert(chunk_pos, mesh);
                            } else {
                                resource.chunk_meshes.remove(&chunk_pos);
                            }
                        }
                    }
                    resource.generation = resource.generation.wrapping_add(1);
                }
            }
        }

        if self.pending.open_scene {
            self.pending.open_scene = false;
            let path = rfd::FileDialog::new()
                .add_filter("Scene files", &["ron", "scene"])
                .add_filter("All files", &["*"])
                .set_title("Open Scene")
                .pick_file();
            if let Some(path) = path {
                self.pending.open_scene_path = Some(path);
            }
        }

        if let Some(path) = self.pending.open_scene_path.take() {
            match forge_scene::load_scene(&path) {
                Ok(scene) => {
                    *world = World::new();
                    match self.spawner.spawn_scene(world, &scene) {
                        Ok(roots) => {
                            Self::ensure_voxel_world_entity(world);
                            world.remove_resource::<VoxelWorldResource>();
                            self.sync_world_panel_from_world(world);
                            let settings = self.world_panel.snapshot_settings();
                            Self::rebuild_voxel_world_resource(world, &settings);
                            self.selection.clear();
                            self.undo_stack.clear();
                            self.current_scene_path = Some(path.clone());
                            tracing::info!(
                                "Loaded scene '{}' ({} root entities)",
                                path.display(),
                                roots.len()
                            );
                        }
                        Err(e) => {
                            tracing::error!("Failed to spawn scene: {}", e);
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("Failed to load scene '{}': {}", path.display(), e);
                }
            }
        }

        if self.pending.save_scene {
            self.pending.save_scene = false;
            // If we already have a path, save there; otherwise show Save As dialog.
            let path = if let Some(ref existing) = self.current_scene_path {
                Some(existing.clone())
            } else {
                rfd::FileDialog::new()
                    .add_filter("Scene files", &["ron"])
                    .set_title("Save Scene As")
                    .set_file_name("scene.ron")
                    .save_file()
            };

            if let Some(path) = path {
                self.pending.save_scene_path = Some(path);
            }
        }

        if let Some(path) = self.pending.save_scene_path.take() {
            match self.spawner.save_world(world) {
                Ok(scene) => match forge_scene::save_scene(&scene, &path) {
                    Ok(()) => {
                        self.current_scene_path = Some(path.clone());
                        tracing::info!("Saved scene to '{}'", path.display());
                    }
                    Err(e) => {
                        tracing::error!("Failed to save scene to '{}': {}", path.display(), e);
                    }
                },
                Err(e) => {
                    tracing::error!("Failed to serialize scene to '{}': {}", path.display(), e);
                }
            }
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
    environment: &'a mut EnvironmentPanel,
    world_panel: &'a mut WorldPanel,
    selection: &'a mut SelectionState,
    world: &'a mut World,
}

impl egui_dock::TabViewer for EditorTabViewer<'_> {
    type Tab = EditorTab;

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        egui::RichText::new(tab.label()).strong().into()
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
            EditorTab::Environment => self.environment.ui(ui),
            EditorTab::World => self.world_panel.ui(ui),
        }
    }

    fn is_closeable(&self, _tab: &Self::Tab) -> bool {
        false
    }

    fn scroll_bars(&self, tab: &Self::Tab) -> [bool; 2] {
        if matches!(tab, EditorTab::Viewport) {
            [false, false]
        } else {
            [false, true]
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
        assert_eq!(world.entity_count(), 4);
        let voxel_world = EditorApp::voxel_world_entity(&world).expect("voxel world should exist");
        assert!(world.has::<VoxelWorldSettings>(voxel_world));
        assert!(world.has::<GameModeConfig>(voxel_world));
        assert!(world.has_resource::<GameModeConfig>());

        let mut query = forge_ecs::QueryState::<(&DirectionalLight, &Transform)>::new(&world);
        let (_, transform) = query
            .collect(&world)
            .into_iter()
            .next()
            .expect("directional light should exist");
        let sun_direction = -transform.forward();
        assert!(
            sun_direction.y > 0.0,
            "default sun should start above the horizon"
        );
    }

    #[test]
    fn test_add_entity_request_spawns_and_selects_entity() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        EditorApp::new_scene(&mut world);

        editor.scene_hierarchy.add_entity_requested = true;
        editor.process_deferred(&mut world);

        let entity = editor
            .selection
            .primary()
            .expect("new entity should be selected");
        let name = world
            .get::<EntityName>(entity)
            .expect("new entity should have a name");

        assert_eq!(world.entity_count(), 5);
        assert_eq!(name.0, "Entity 1");
        assert!(world.has::<Transform>(entity));
        assert!(!editor.scene_hierarchy.add_entity_requested);
    }

    #[test]
    fn test_next_entity_name_skips_existing_names() {
        let mut world = World::new();
        world.spawn(EntityName("Entity 1".to_string()));
        world.spawn(EntityName("Entity 2".to_string()));
        world.spawn(EntityName("Camera".to_string()));

        assert_eq!(EditorApp::next_entity_name(&world), "Entity 3");
    }

    #[test]
    fn test_delete_entity_request_despawns_requested_entity() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        let keep = world.spawn(EntityName("Keep".to_string()));
        let delete = world.spawn(EntityName("Delete".to_string()));

        editor.selection.select(delete);
        editor.scene_hierarchy.delete_entity_requested = Some(delete);
        editor.process_deferred(&mut world);

        assert_eq!(world.entity_count(), 2);
        assert!(world.get::<EntityName>(keep).is_some());
        assert!(world.get::<EntityName>(delete).is_none());
        assert!(!editor.selection.is_selected(delete));
    }

    #[test]
    fn test_delete_selection_request_despawns_all_selected_entities() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        let e1 = world.spawn(EntityName("Entity 1".to_string()));
        let e2 = world.spawn(EntityName("Entity 2".to_string()));
        let keep = world.spawn(EntityName("Keep".to_string()));

        editor.selection.add_to_selection(e1);
        editor.selection.add_to_selection(e2);
        editor.scene_hierarchy.delete_selection_requested = true;
        editor.process_deferred(&mut world);

        assert_eq!(world.entity_count(), 2);
        assert!(world.get::<EntityName>(e1).is_none());
        assert!(world.get::<EntityName>(e2).is_none());
        assert!(world.get::<EntityName>(keep).is_some());
        assert!(editor.selection.is_empty());
    }

    #[test]
    fn test_focus_or_restore_tab_reinserts_missing_tab() {
        let mut editor = EditorApp::new();
        let tab_location = editor
            .dock_state
            .find_tab(&EditorTab::AssetBrowser)
            .expect("asset browser tab should exist");

        editor.dock_state.remove_tab(tab_location);
        assert!(
            editor
                .dock_state
                .find_tab(&EditorTab::AssetBrowser)
                .is_none()
        );

        editor.focus_or_restore_tab(EditorTab::AssetBrowser);

        assert!(
            editor
                .dock_state
                .find_tab(&EditorTab::AssetBrowser)
                .is_some()
        );
    }
}
