//! EditorApp — main editor state with UE5-style fixed layout.

use std::collections::HashMap;
use std::path::PathBuf;

use rayon::prelude::*;

use crate::command::UndoStack;
use crate::component_cards::light::default_directional_light_transform;
use crate::editor_mode::EditorMode;
use crate::layout::LayoutConfig;
use crate::panels::script_editor::ScriptEditorPanel;
use crate::panels::{
    ContentDrawer, DetailsPanel, EntityPreset, LandscapePanel, ModeBarPanel, OutlinerPanel,
    OutputLog, PlacementPanel, SettingsPanel, ViewportPanel, ViewportToolbar,
};
use crate::play_mode::{PlayMode, PlayModeState};
use crate::selection::SelectionState;

use forge_ecs::World;
use forge_math::Transform;
use forge_physics::{
    CharacterController, GameModeConfig, SpawnBehavior, SpawnPlayerOpts, SpawnPoint,
    spawn_player_entity,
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

/// Convert an empty string to `None`, non-empty to `Some(String)`.
fn non_empty_string(s: &str) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

/// Compute the next available material ID from the existing list.
fn next_material_id(materials: &[forge_terrain::VoxelMaterial]) -> u16 {
    materials.iter().map(|m| m.id.0).max().unwrap_or(0) + 1
}

/// Create a default `VoxelMaterial` with the given ID. Used when growing the
/// material list (e.g. "New Material" button or duplicate).
fn default_voxel_material(id: u16) -> forge_terrain::VoxelMaterial {
    forge_terrain::VoxelMaterial {
        id: forge_terrain::voxel::VoxelMaterialId(id),
        name: "New Material".into(),
        color: [0.5, 0.5, 0.5],
        hardness: 5.0,
        rarity: 0.0,
        emissive: false,
        transparent: false,
        albedo_texture: None,
        normal_texture: None,
        roughness_metallic_texture: None,
        texture_scale: 1.0,
        roughness: 0.5,
        metallic: 0.0,
        detail_fade_start: 32.0,
        detail_fade_end: 64.0,
    }
}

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

/// Active drag-and-drop placement state.
pub struct PlacementDrag {
    pub preset: EntityPreset,
    /// World-space position where the entity would be placed (updated each frame via raycast).
    pub world_position: Option<glam::Vec3>,
    /// Whether the drag is currently over the viewport.
    pub over_viewport: bool,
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
    /// Spawn a preset entity at a specific world position (from drag-and-drop).
    pub spawn_at: Option<(EntityPreset, glam::Vec3)>,
}

/// The main editor application state.
///
/// Uses a UE5-style fixed panel layout instead of dockable tabs.
pub struct EditorApp {
    // Layout
    pub layout: LayoutConfig,

    // New panels
    pub mode_bar: ModeBarPanel,
    pub viewport: ViewportPanel,
    pub viewport_toolbar: ViewportToolbar,
    pub outliner: OutlinerPanel,
    pub details: DetailsPanel,
    pub content_drawer: ContentDrawer,
    pub output_log: OutputLog,
    pub settings_panel: SettingsPanel,
    pub landscape_panel: LandscapePanel,
    pub placement_panel: PlacementPanel,

    /// Blueprint-style visual script editor (opened from content browser).
    pub script_editor: ScriptEditorPanel,

    // Existing state
    pub selection: SelectionState,
    pub undo_stack: UndoStack,
    pub pending: PendingActions,
    pub current_scene_path: Option<PathBuf>,
    pub play_mode: PlayModeState,
    pub spawner: SceneSpawner,
    pub last_frame_time: std::time::Duration,
    pub editor_camera_pos: forge_math::Vec3,
    pub editor_camera_yaw: f32,

    /// Active drag-and-drop placement from the Place Actors panel.
    pub placement_drag: Option<PlacementDrag>,

    /// Whether the cursor is currently locked (set by main.rs during play mode).
    /// Used to block toolbar button clicks when cursor is invisible.
    pub cursor_locked: bool,
}

impl EditorApp {
    /// Creates a new editor app with the default fixed layout.
    pub fn new() -> Self {
        let layout = LayoutConfig::default();
        let mut app = Self {
            layout,
            mode_bar: ModeBarPanel::new(),
            viewport: ViewportPanel::new(),
            viewport_toolbar: ViewportToolbar::new(),
            outliner: OutlinerPanel::new(),
            details: DetailsPanel::new(),
            content_drawer: ContentDrawer::new(),
            output_log: OutputLog::new(),
            settings_panel: SettingsPanel::new(),
            landscape_panel: LandscapePanel::new(),
            placement_panel: PlacementPanel::new(),
            script_editor: ScriptEditorPanel::new(),
            selection: SelectionState::new(),
            undo_stack: UndoStack::new(),
            pending: PendingActions::default(),
            current_scene_path: None,
            play_mode: PlayModeState::new(),
            spawner: SceneSpawner::new(),
            last_frame_time: std::time::Duration::ZERO,
            editor_camera_pos: forge_math::Vec3::ZERO,
            editor_camera_yaw: 0.0,
            placement_drag: None,
            cursor_locked: false,
        };
        app.apply_layout_state();
        app
    }

    fn apply_layout_state(&mut self) {
        self.output_log.is_expanded = self.layout.output_log_expanded;
        self.content_drawer.is_open = self.layout.content_drawer_open;
    }

    fn sync_layout_state(&mut self) {
        self.layout.output_log_expanded = self.output_log.is_expanded;
        self.layout.content_drawer_open = self.content_drawer.is_open;
    }

    fn content_drawer_overlay_ui(&mut self, ctx: &egui::Context) {
        let Some(viewport_rect) = self.viewport.viewport_rect else {
            return;
        };

        let handle_height = 26.0;
        let resize_grip_height = if self.content_drawer.anim_progress > 0.01 {
            6.0
        } else {
            0.0
        };
        let max_body_height = (viewport_rect.height() - 120.0).max(140.0);
        self.layout.content_drawer_height = self
            .layout
            .content_drawer_height
            .clamp(140.0, max_body_height);
        let body_height = self.layout.content_drawer_height * self.content_drawer.anim_progress;
        let total_height = handle_height + resize_grip_height + body_height.max(0.0);

        egui::Area::new(egui::Id::new("content_drawer_overlay"))
            .order(egui::Order::Middle)
            .fixed_pos(egui::pos2(
                viewport_rect.left(),
                viewport_rect.bottom() - total_height,
            ))
            .show(ctx, |ui| {
                ui.set_width(viewport_rect.width());
                ui.spacing_mut().item_spacing.y = 0.0;

                if body_height > 1.0 {
                    let (grip_rect, grip_resp) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), resize_grip_height),
                        egui::Sense::drag(),
                    );
                    if grip_resp.hovered() || grip_resp.dragged() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                    }
                    if grip_resp.dragged() {
                        let dy = ui.ctx().input(|i| i.pointer.delta().y);
                        self.layout.content_drawer_height =
                            (self.layout.content_drawer_height - dy).clamp(140.0, max_body_height);
                    }
                    ui.painter().line_segment(
                        [
                            egui::pos2(grip_rect.center().x - 32.0, grip_rect.center().y),
                            egui::pos2(grip_rect.center().x + 32.0, grip_rect.center().y),
                        ],
                        egui::Stroke::new(2.0, crate::theme::BORDER),
                    );

                    egui::Frame::new()
                        .fill(crate::theme::BG_PANEL)
                        .stroke(egui::Stroke::new(1.0, crate::theme::BG_HOVER))
                        .inner_margin(egui::Margin::same(4))
                        .show(ui, |ui| {
                            ui.set_min_height(body_height);
                            self.content_drawer.panel_ui(ui);
                        });
                }

                egui::Frame::new()
                    .fill(crate::theme::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0, crate::theme::BG_HOVER))
                    .inner_margin(egui::Margin::symmetric(8, 2))
                    .show(ui, |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(ui.available_width(), handle_height),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
                                let text_style = |s: &str, size: f32| {
                                    egui::RichText::new(s)
                                        .size(size)
                                        .color(crate::theme::TEXT_SECONDARY)
                                };
                                let frameless_btn = |label: &str, size: f32| {
                                    egui::Button::new(text_style(label, size)).frame(false)
                                };

                                if ui.add(frameless_btn("Content Browser", 11.0)).clicked() {
                                    self.content_drawer.toggle();
                                }

                                ui.separator();
                                let path_text =
                                    self.content_drawer.current_path.display().to_string();
                                ui.label(text_style(&path_text, 10.0));

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let action_label = if self.content_drawer.is_open {
                                            "Collapse"
                                        } else {
                                            "Expand"
                                        };
                                        if ui.add(frameless_btn(action_label, 10.0)).clicked() {
                                            self.content_drawer.toggle();
                                        }
                                    },
                                );
                            },
                        );
                    });
            });
    }

    // ── Menu bar ─────────────────────────────────────────────────────

    fn menu_bar_ui(&mut self, ui: &mut egui::Ui, world: &mut World) {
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
            ui.menu_button("Window", |ui| {
                if ui
                    .button(if self.output_log.is_expanded {
                        "Hide Output Log"
                    } else {
                        "Show Output Log"
                    })
                    .clicked()
                {
                    self.output_log.is_expanded = !self.output_log.is_expanded;
                    ui.close();
                }
                if ui
                    .button(if self.content_drawer.is_open {
                        "Hide Content Drawer"
                    } else {
                        "Show Content Drawer"
                    })
                    .clicked()
                {
                    self.content_drawer.toggle();
                    ui.close();
                }
                ui.separator();
                if ui.button("Reset Layout").clicked() {
                    self.layout = LayoutConfig::default();
                    self.apply_layout_state();
                    ui.close();
                }
            });
        });
    }

    // ── World sync methods ───────────────────────────────────────────

    /// Sync panel state from ECS world resources (called each frame before rendering UI).
    fn sync_panels_from_world(&mut self, world: &mut World) {
        // Sync voxel settings → landscape panel
        let entity = Self::ensure_voxel_world_entity(world);
        if let Some(settings) = world.get::<VoxelWorldSettings>(entity) {
            self.landscape_panel.sync_from_settings(settings);
        }
        // Sync rendering resources → settings panel
        if let (Some(shadow), Some(post_process), Some(renderer_settings)) = (
            world.resource::<ShadowConfig>(),
            world.resource::<PostProcessConfig>(),
            world.resource::<RendererSettings>(),
        ) {
            self.settings_panel
                .sync_from_resources(shadow, post_process, renderer_settings);
        }
        // Sync game mode → settings panel + crosshair
        let config = Self::ensure_game_mode_config(world);
        self.settings_panel.sync_from_game_mode_config(&config);
        self.viewport.show_crosshair = config.show_crosshair;
        Self::apply_game_mode_config(world, &config);
    }

    /// Persist landscape panel voxel settings back to ECS world. Returns the settings.
    fn persist_landscape_to_world(&mut self, world: &mut World) -> VoxelWorldSettings {
        let entity = Self::ensure_voxel_world_entity(world);
        let settings = self.landscape_panel.snapshot_settings();
        world.insert(entity, settings.clone());
        settings
    }

    /// Write settings panel changes back to the ECS world (rendering + game mode).
    fn persist_settings_panel_to_world(&mut self, world: &mut World) {
        let shadow_snapshot = world.resource::<ShadowConfig>().cloned();
        let post_process_snapshot = world.resource::<PostProcessConfig>().cloned();
        let renderer_settings_snapshot = world.resource::<RendererSettings>().cloned();
        if let (Some(mut shadow), Some(mut post_process), Some(mut renderer_settings)) = (
            shadow_snapshot,
            post_process_snapshot,
            renderer_settings_snapshot,
        ) {
            self.settings_panel.apply_to_resources(
                &mut shadow,
                &mut post_process,
                &mut renderer_settings,
            );
            world.insert_resource(shadow);
            world.insert_resource(post_process);
            world.insert_resource(renderer_settings);
        }
        let game_mode = self.settings_panel.game_mode_config();
        self.viewport.show_crosshair = game_mode.show_crosshair;
        Self::apply_game_mode_config(world, &game_mode);
        world.insert_resource(game_mode);
    }

    // ── Scene management ─────────────────────────────────────────────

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

        // GameModeConfig is a global resource, not per-entity data.
        world.insert_resource(GameModeConfig::default());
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
        // Resource is the single source of truth.
        if let Some(config) = world.resource::<GameModeConfig>().cloned() {
            return config;
        }

        // Backward compat: migrate from entity component (old scene files) to resource.
        let entity = Self::ensure_voxel_world_entity(world);
        if let Some(config) = world.get::<GameModeConfig>(entity).cloned() {
            world.insert_resource(config.clone());
            return config;
        }

        let config = GameModeConfig::default();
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

        world.insert_resource(VoxelWorldResource {
            generation,
            settings: settings.clone(),
            voxel_world,
            chunk_meshes,
            physics_state: VoxelPhysicsState::new(),
        });
    }

    fn spawn_preset_entity(world: &mut World, preset: EntityPreset) -> forge_ecs::Entity {
        // Simple mesh primitives share the same pattern: name + default transform + mesh.
        if let Some((name, mesh)) = match preset {
            EntityPreset::Cube => Some(("Cube", "cube")),
            EntityPreset::Sphere => Some(("Sphere", "sphere")),
            EntityPreset::Cylinder => Some(("Cylinder", "cylinder")),
            EntityPreset::Cone => Some(("Cone", "cone")),
            EntityPreset::Torus => Some(("Torus", "torus")),
            _ => None,
        } {
            let e = world.spawn(EntityName(name.into()));
            world.insert(e, Transform::default());
            world.insert(e, MeshRenderer::new(mesh));
            return e;
        }

        match preset {
            EntityPreset::Empty => {
                let e = world.spawn(EntityName("Empty".into()));
                world.insert(e, Transform::default());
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
                    Transform::from_translation(forge_math::Vec3::new(0.0, 2.0, 0.0)),
                );
                world.insert(e, MeshRenderer::new("capsule"));
                world.insert(e, forge_physics::CharacterController::default());
                world.insert(
                    e,
                    forge_physics::RigidBody {
                        body_type: forge_physics::RigidBodyType::Dynamic,
                        mass: 80.0,
                        ..Default::default()
                    },
                );
                world.insert(e, forge_physics::Collider::default());
                e
            }
            EntityPreset::SpawnPoint => {
                let e = world.spawn(EntityName("Player Start".into()));
                world.insert(
                    e,
                    Transform::from_translation(forge_math::Vec3::new(0.0, 1.0, 0.0)),
                );
                world.insert(
                    e,
                    SpawnPoint {
                        is_default: true,
                        label: "Player Start".into(),
                        player_class: String::new(),
                    },
                );
                // Visible capsule so you can see the spawn location in the editor.
                world.insert(e, MeshRenderer::new("capsule"));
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
            // Simple mesh primitives are handled by the early return above.
            EntityPreset::Cube
            | EntityPreset::Sphere
            | EntityPreset::Cylinder
            | EntityPreset::Cone
            | EntityPreset::Torus => unreachable!(),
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

    // ── Public API (called by main.rs) ───────────────────────────────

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

    /// Render the editor UI using fixed UE5-style layout. Call this from your egui frame.
    pub fn ui(&mut self, ctx: &egui::Context, world: &mut World) {
        // Apply theme
        crate::theme::apply_theme(ctx);

        // Keyboard shortcuts for undo/redo (Ctrl+Z / Ctrl+Y or Ctrl+Shift+Z).
        let (wants_undo, wants_redo) = ctx.input(|i| {
            let ctrl = i.modifiers.ctrl || i.modifiers.command;
            let undo = ctrl && i.key_pressed(egui::Key::Z);
            let redo = ctrl
                && (i.key_pressed(egui::Key::Y)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Z)));
            (undo, redo)
        });
        if wants_undo {
            self.undo_stack.undo(world);
        }
        if wants_redo {
            self.undo_stack.redo(world);
        }

        // Sync state from world to panels
        self.sync_panels_from_world(world);
        self.viewport.sync_play_state(self.play_mode.mode);

        // ── Menu bar (top) ──
        egui::TopBottomPanel::top("editor_menu_bar").show(ctx, |ui| {
            self.menu_bar_ui(ui, world);
        });

        // ── Status bar (bottom) ──
        let ft = self.last_frame_time.as_secs_f64();
        let fps = if ft > 0.0 { 1.0 / ft } else { 0.0 };
        self.viewport.display_fps = fps;

        egui::TopBottomPanel::bottom("editor_status_bar")
            .exact_height(crate::theme::STATUS_BAR_HEIGHT)
            .show(ctx, |ui| {
                crate::panels::status_bar::status_bar_ui(
                    ui,
                    self.mode_bar.active_mode,
                    self.play_mode.mode,
                    fps,
                    ft * 1000.0,
                    world.entity_count(),
                    self.selection
                        .primary()
                        .and_then(|e| world.get::<EntityName>(e).map(|n| n.0.as_str())),
                    self.current_scene_path
                        .as_ref()
                        .and_then(|p| p.file_name().map(|f| f.to_str().unwrap_or(""))),
                );
            });

        // ── Output log bar (bottom, above status) ──
        let output_log_panel = if self.output_log.is_expanded {
            egui::TopBottomPanel::bottom("output_log_bar")
                .resizable(true)
                .default_height(self.layout.output_log_height)
                .height_range(140.0..=420.0)
        } else {
            egui::TopBottomPanel::bottom("output_log_bar").exact_height(24.0)
        };
        let output_log_response = output_log_panel.show(ctx, |ui| {
            if self.output_log.is_expanded {
                self.layout.output_log_height = ui.max_rect().height();
                self.output_log.expanded_ui(ui);
            } else {
                self.output_log.collapsed_ui(ui);
            }
        });
        if self.output_log.is_expanded {
            self.layout.output_log_height = output_log_response.response.rect.height();
        }

        // ── Content Drawer (bottom panel, above output log) ──
        // Sync materials from voxel world so the Materials filter works.
        let voxel_materials: Vec<forge_terrain::VoxelMaterial> = world
            .resource::<VoxelWorldResource>()
            .map(|res| res.settings.materials.clone())
            .unwrap_or_default();
        self.content_drawer.sync_materials(&voxel_materials);

        // Handle script editor signals from content drawer
        if let Some(path) = self.content_drawer.open_script_path.take() {
            self.script_editor.open_file(path);
        }
        if let Some(path) = self.content_drawer.open_scene_path.take() {
            self.pending.open_scene_path = Some(path);
        }
        if let Some(dir) = self.content_drawer.new_script_dir.take() {
            let mut name = "new_script".to_string();
            for i in 1..=99usize {
                let candidate = dir.join(format!("{}.rhai", name));
                if !candidate.exists() {
                    break;
                }
                name = format!("new_script_{}", i);
            }
            self.script_editor.new_script(&dir, &name);
            self.content_drawer.needs_refresh = true;
        }
        // ── Handle "New Material" request from the content drawer ──
        if self.content_drawer.new_material_requested {
            self.content_drawer.new_material_requested = false;
            if let Some(voxel_res) = world.resource_mut::<VoxelWorldResource>() {
                let new_id = next_material_id(&voxel_res.settings.materials);
                voxel_res
                    .settings
                    .materials
                    .push(default_voxel_material(new_id));
            }
            // Force re-sync so the content drawer picks up the new material.
            self.content_drawer.edit_entries.clear();
            self.content_drawer.material_entries.clear();
            let new_materials: Vec<forge_terrain::VoxelMaterial> = world
                .resource::<VoxelWorldResource>()
                .map(|res| res.settings.materials.clone())
                .unwrap_or_default();
            self.content_drawer.sync_materials(&new_materials);
            // Auto-select the new material
            if !self.content_drawer.edit_entries.is_empty() {
                self.content_drawer.selected_material =
                    Some(self.content_drawer.edit_entries.len() - 1);
            }
            // Persist to ECS
            let entity = Self::ensure_voxel_world_entity(world);
            if let Some(voxel_res) = world.resource::<VoxelWorldResource>() {
                world.insert(entity, voxel_res.settings.clone());
            }
        }

        // ── Write dirty material edits back to the ECS world ──
        let dirty_indices = self.content_drawer.take_dirty_material_indices();
        if !dirty_indices.is_empty() {
            if let Some(voxel_res) = world.resource_mut::<VoxelWorldResource>() {
                // Grow the materials list if editor has new entries (from duplicate)
                while voxel_res.settings.materials.len() < self.content_drawer.edit_entries.len() {
                    let new_id = next_material_id(&voxel_res.settings.materials);
                    voxel_res
                        .settings
                        .materials
                        .push(default_voxel_material(new_id));
                }
                // Shrink if entries were deleted
                while voxel_res.settings.materials.len() > self.content_drawer.edit_entries.len()
                    && voxel_res.settings.materials.len() > 1
                {
                    voxel_res.settings.materials.pop();
                }

                for &idx in &dirty_indices {
                    if let Some(edited) = self.content_drawer.edit_entries.get(idx) {
                        if let Some(mat) = voxel_res.settings.materials.get_mut(idx) {
                            mat.name = edited.name.clone();
                            mat.color = edited.color;
                            mat.roughness = edited.roughness;
                            mat.metallic = edited.metallic;
                            mat.hardness = edited.hardness;
                            mat.rarity = edited.rarity;
                            mat.emissive = edited.emissive;
                            mat.transparent = edited.transparent;
                            mat.texture_scale = edited.texture_scale;
                            mat.albedo_texture = non_empty_string(&edited.albedo_texture);
                            mat.normal_texture = non_empty_string(&edited.normal_texture);
                            mat.roughness_metallic_texture =
                                non_empty_string(&edited.roughness_metallic_texture);
                            mat.detail_fade_start = edited.detail_fade_start;
                            mat.detail_fade_end = edited.detail_fade_end;
                            mat.id = forge_terrain::voxel::VoxelMaterialId(edited.id);
                        }
                    }
                }
            }
            // Also persist to the voxel world entity's VoxelWorldSettings component.
            let entity = Self::ensure_voxel_world_entity(world);
            if let Some(voxel_res) = world.resource::<VoxelWorldResource>() {
                world.insert(entity, voxel_res.settings.clone());
            }
        }

        // ── Mode bar (left) ──
        egui::SidePanel::left("mode_bar")
            .exact_width(crate::theme::MODE_BAR_WIDTH)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::BG_PANEL)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                self.mode_bar.ui(ui);
            });

        // ── Mode-specific panel (left, after mode bar) ──
        if self.mode_bar.active_mode != EditorMode::Select {
            let width = match self.mode_bar.active_mode {
                EditorMode::Settings => 320.0,
                _ => 280.0,
            };
            egui::SidePanel::left("mode_panel")
                .default_width(width)
                .resizable(true)
                .show(ctx, |ui| match self.mode_bar.active_mode {
                    EditorMode::Landscape => self.landscape_panel.ui(ui),
                    EditorMode::Place => self.placement_panel.ui(ui),
                    EditorMode::Settings => self.settings_panel.ui(ui),
                    EditorMode::Select => unreachable!(),
                });
        }

        // Check if the placement panel started a drag-and-drop.
        if let Some(preset) = self.placement_panel.drag_started.take() {
            self.placement_drag = Some(PlacementDrag {
                preset,
                world_position: None,
                over_viewport: false,
            });
        }

        // ── Right panel (outliner + details) ──
        let right_panel = egui::SidePanel::right("right_panel")
            .default_width(
                (ctx.content_rect().width() * self.layout.right_panel_width_frac)
                    .clamp(220.0, 500.0),
            )
            .width_range(200.0..=500.0)
            .show(ctx, |ui| {
                let available = ui.available_height();
                let splitter_h = 6.0;
                let available_for_split = (available - splitter_h).max(280.0);
                let min_panel_height = 140.0;
                let max_outliner_height =
                    (available_for_split - min_panel_height).max(min_panel_height);
                let outliner_height = (available_for_split * self.layout.outliner_height_frac)
                    .clamp(min_panel_height, max_outliner_height);

                // Outliner (top portion)
                ui.allocate_ui_with_layout(
                    egui::vec2(ui.available_width(), outliner_height),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        self.outliner.ui(ui, world, &mut self.selection);
                    },
                );

                let (split_rect, split_resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), splitter_h),
                    egui::Sense::drag(),
                );
                if split_resp.hovered() || split_resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                }
                ui.painter().rect_filled(
                    split_rect.shrink2(egui::vec2(0.0, 2.0)),
                    0.0,
                    crate::theme::BORDER,
                );
                if split_resp.dragged() {
                    let dy = ui.ctx().input(|i| i.pointer.delta().y);
                    self.layout.outliner_height_frac =
                        ((outliner_height + dy) / available_for_split).clamp(0.2, 0.8);
                }

                // Details (bottom portion)
                ui.heading("Details");
                ui.separator();
                self.details.ui(ui, &self.selection, world);
            });
        self.layout.right_panel_width_frac = (right_panel.response.rect.width()
            / ctx.content_rect().width().max(1.0))
        .clamp(0.18, 0.5);

        // ── Script editor window (separate from viewport) ──
        self.script_editor.show(ctx);

        // ── Central panel (viewport) ──
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(crate::theme::BG_WINDOW)
                    .inner_margin(egui::Margin::same(0)),
            )
            .show(ctx, |ui| {
                let viewport_rect = ui.max_rect();
                self.viewport.viewport_rect = Some(viewport_rect);

                // Show viewport texture if available
                if let Some(tex_id) = self.viewport.texture_id {
                    ui.put(
                        viewport_rect,
                        egui::Image::new(egui::load::SizedTexture::new(
                            tex_id,
                            viewport_rect.size(),
                        )),
                    );
                } else {
                    // Placeholder when no texture is available
                    ui.painter().rect_filled(
                        viewport_rect,
                        0.0,
                        egui::Color32::from_rgb(30, 30, 30),
                    );
                    ui.painter().text(
                        viewport_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Viewport preview will appear here",
                        egui::FontId::proportional(18.0),
                        egui::Color32::GRAY,
                    );
                }

                // Tint viewport border green when in play mode
                if self.viewport.is_playing {
                    ui.painter().rect_stroke(
                        viewport_rect,
                        0.0,
                        egui::Stroke::new(3.0, egui::Color32::from_rgb(0, 200, 0)),
                        egui::StrokeKind::Outside,
                    );
                }

                // Floating toolbar overlay
                self.viewport.is_hovered = ui.rect_contains_pointer(viewport_rect);

                // Track whether the placement drag is over the viewport.
                if let Some(drag) = &mut self.placement_drag {
                    drag.over_viewport = self.viewport.is_hovered;
                }

                let play_mode = self.play_mode.mode;
                let actions = self.viewport_toolbar.ui(ui, viewport_rect, play_mode);

                if !self.cursor_locked {
                    if let Some(play) = actions.play_requested {
                        self.viewport.play_requested = Some(play);
                    }
                    if actions.pause_requested {
                        self.viewport.pause_requested = true;
                    }
                }

                // Sync gizmo mode from toolbar to viewport
                self.viewport.gizmo_mode = self.viewport_toolbar.gizmo_mode;
                self.viewport.show_gizmos = self.viewport_toolbar.show_gizmos;
                self.viewport.show_grid = self.viewport_toolbar.show_grid;

                // Play mode crosshair
                if self.viewport.is_playing && self.viewport.show_crosshair {
                    let center = viewport_rect.center();
                    let stroke = egui::Stroke::new(1.5, egui::Color32::WHITE);
                    ui.painter().line_segment(
                        [center - egui::vec2(8.0, 0.0), center + egui::vec2(8.0, 0.0)],
                        stroke,
                    );
                    ui.painter().line_segment(
                        [center - egui::vec2(0.0, 8.0), center + egui::vec2(0.0, 8.0)],
                        stroke,
                    );
                }

                // FPS overlay in top-right of viewport
                if viewport_rect.width() > 100.0 {
                    let fps_text = format!("{:.0} FPS", fps);
                    let fps_pos = viewport_rect.right_top() + egui::vec2(-60.0, 8.0);
                    ui.painter().text(
                        fps_pos,
                        egui::Align2::RIGHT_TOP,
                        &fps_text,
                        egui::FontId::proportional(12.0),
                        crate::theme::TEXT_SECONDARY,
                    );
                }

                // Controls hint at bottom-left
                if viewport_rect.width() > 240.0 && viewport_rect.height() > 120.0 {
                    ui.painter().text(
                        viewport_rect.left_bottom() + egui::vec2(10.0, -10.0),
                        egui::Align2::LEFT_BOTTOM,
                        "RMB Look | WASD Move | F Focus",
                        egui::FontId::proportional(11.0),
                        egui::Color32::from_rgb(145, 145, 160),
                    );
                }

                // Handle viewport hotkeys
                let pointer_is_busy = ui.input(|i| i.pointer.any_down());
                if self.viewport.is_hovered && !pointer_is_busy && !ui.ctx().wants_keyboard_input()
                {
                    ui.input(|i| {
                        if i.key_pressed(egui::Key::W) {
                            self.viewport_toolbar.gizmo_mode = forge_renderer::GizmoMode::Translate;
                        }
                        if i.key_pressed(egui::Key::E) {
                            self.viewport_toolbar.gizmo_mode = forge_renderer::GizmoMode::Rotate;
                        }
                        if i.key_pressed(egui::Key::R) {
                            self.viewport_toolbar.gizmo_mode = forge_renderer::GizmoMode::Scale;
                        }
                        if i.key_pressed(egui::Key::G) {
                            self.viewport_toolbar.show_grid = !self.viewport_toolbar.show_grid;
                        }
                    });
                }
            });

        self.content_drawer_overlay_ui(ctx);

        // ── Handle global hotkeys ──
        ctx.input(|i| {
            // Ctrl+Space: toggle content drawer
            if i.key_pressed(egui::Key::Space) && i.modifiers.command {
                self.content_drawer.toggle();
            }
            // Backtick: toggle output log
            if i.key_pressed(egui::Key::Backtick) {
                self.output_log.is_expanded = !self.output_log.is_expanded;
            }
        });

        // Handle placement drag completion: spawn entity when pointer is released.
        if self.placement_drag.is_some() && ctx.input(|i| i.pointer.any_released()) {
            if let Some(drag) = self.placement_drag.take() {
                if let (true, Some(pos)) = (drag.over_viewport, drag.world_position) {
                    self.pending.spawn_at = Some((drag.preset, pos));
                }
            }
        }

        self.sync_layout_state();

        // Update content drawer animation
        let dt = self.last_frame_time.as_secs_f32();
        if self.content_drawer.update_animation(dt) {
            ctx.request_repaint();
        }
    }

    /// Process deferred actions that need mutable world access outside the UI frame.
    pub fn process_deferred(&mut self, world: &mut World) {
        // Handle play/stop/pause requests from the viewport toolbar.
        if let Some(play) = self.viewport.play_requested.take() {
            if play {
                tracing::info!("Play mode requested — entering play mode...");
                self.play_mode.enter_play(world, &self.spawner);
                self.viewport.sync_play_state(self.play_mode.mode);
                tracing::info!("Play mode state: {:?}", self.play_mode.mode);
                if self.play_mode.mode == PlayMode::Playing {
                    let game_config = Self::ensure_game_mode_config(world);
                    Self::apply_game_mode_config(world, &game_config);
                    if !world.has_resource::<forge_scripting::ScriptEngine>() {
                        world.insert_resource(forge_scripting::ScriptEngine::new());
                    }
                    world.insert_resource(forge_physics::PhysicsActive);
                    world.insert_resource(forge_scripting::ScriptingActive);

                    // ── UE5-style player resolution ──
                    // Always spawn a NEW player from PlayerClass — no reuse of
                    // existing entities.  The spawn position comes from:
                    //   1. Player Start (SpawnPoint) in the scene
                    //   2. Fallback to editor camera position

                    let (player_start_pos, spawn_class_name) = {
                        let mut sq =
                            forge_ecs::QueryState::<(&SpawnPoint, &Transform)>::new(world);
                        let points: Vec<_> = sq.collect(world);
                        let chosen = points
                            .iter()
                            .find(|(sp, _)| sp.is_default)
                            .or(points.first());
                        (
                            chosen.map(|(_, t)| t.translation),
                            chosen
                                .map(|(sp, _)| sp.player_class.clone())
                                .unwrap_or_default(),
                        )
                    };

                    let spawn_pos = match game_config.spawn_behavior {
                        SpawnBehavior::Auto | SpawnBehavior::AtSpawnPoint => {
                            player_start_pos.unwrap_or(self.editor_camera_pos)
                        }
                        SpawnBehavior::AtEditorCamera => self.editor_camera_pos,
                        SpawnBehavior::AtOrigin => glam::Vec3::ZERO,
                    };

                    let pc = game_config.resolve_player_class(&spawn_class_name);
                    tracing::info!(
                        "Spawning player '{}' (mesh={}, speed={})",
                        pc.name,
                        pc.mesh,
                        pc.move_speed,
                    );

                    let player = spawn_player_entity(
                        world,
                        spawn_pos,
                        &pc,
                        &SpawnPlayerOpts {
                            yaw: self.editor_camera_yaw,
                            ..Default::default()
                        },
                    );
                    world.insert(player, EntityName("Player".into()));
                    let player_pos = spawn_pos;

                    self.play_mode.player_entity = Some(player);
                    self.play_mode.spawned_player = true;

                    // ── Ensure an active Camera entity exists ──
                    // Priority:
                    //   1. Player entity already has an active Camera
                    //   2. Any entity in the scene with an active Camera
                    //   3. Any entity with an inactive Camera — activate it
                    //   4. Spawn a new Camera entity at the player position

                    let active_camera_entity = {
                        let mut q = forge_ecs::QueryState::<(
                            forge_ecs::Entity,
                            &Camera,
                        )>::new(world);
                        let cameras: Vec<_> = q.collect(world);
                        // Prefer the player's own camera if it has one and it's active.
                        cameras
                            .iter()
                            .find(|(e, c)| *e == player && c.is_active)
                            .or_else(|| cameras.iter().find(|(_, c)| c.is_active))
                            .map(|(e, _)| *e)
                    };

                    let camera_entity = if let Some(cam_ent) = active_camera_entity {
                        cam_ent
                    } else {
                        // No active camera — try to activate an existing inactive one.
                        let inactive_camera = {
                            let mut q = forge_ecs::QueryState::<(
                                forge_ecs::Entity,
                                &Camera,
                            )>::new(world);
                            q.collect(world).into_iter().next().map(|(e, _)| e)
                        };

                        if let Some(entity) = inactive_camera {
                            if let Some(cam) = world.get_mut::<Camera>(entity) {
                                cam.is_active = true;
                            }
                            tracing::info!(
                                "No active camera found — activated camera on entity {:?}",
                                entity
                            );
                            entity
                        } else {
                            // No Camera entity at all — create one at the player position.
                            let cam_ent = world.spawn(EntityName("PlayCamera".into()));
                            world.insert(cam_ent, Transform::from_translation(player_pos));
                            world.insert(cam_ent, Camera::default());
                            tracing::info!(
                                "No camera entity in scene — spawned PlayCamera at {:?}",
                                player_pos
                            );
                            cam_ent
                        }
                    };

                    self.play_mode.camera_entity = Some(camera_entity);

                    // Read the player's CharacterController for camera setup.
                    let yaw = world
                        .get::<CharacterController>(player)
                        .map(|cc| cc.yaw)
                        .unwrap_or(self.editor_camera_yaw);

                    // Reset the no-camera warning flag for this play session.
                    forge_renderer::reset_no_camera_warning();

                    // Insert input + camera resources.
                    world.insert_resource(forge_input::InputState::new());
                    world.insert_resource(forge_input::default_player_bindings());
                    world.insert_resource(forge_core::Time::new());
                    world.insert_resource(GameCameraState {
                        active: true,
                        player_position: player_pos,
                        yaw,
                        ..Default::default()
                    });

                    tracing::info!(
                        "Entered play mode — player at {:?}, camera entity {:?}",
                        player_pos,
                        camera_entity,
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
                self.sync_panels_from_world(world);
                tracing::info!("Exited play mode");
            }
        }
        if self.viewport.pause_requested {
            self.viewport.pause_requested = false;
            self.play_mode.toggle_pause();
            self.viewport.sync_play_state(self.play_mode.mode);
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
            self.sync_panels_from_world(world);
            let settings = self.landscape_panel.snapshot_settings();
            Self::rebuild_voxel_world_resource(world, &settings);
            self.landscape_panel.sync_from_settings(&settings);
            self.selection.clear();
            self.undo_stack.clear();
            self.current_scene_path = None;
            tracing::info!("Created new scene");
        }

        // Handle entity preset spawning from the outliner dropdown.
        if let Some(preset) = self.outliner.add_preset.take() {
            let entity = Self::spawn_preset_entity(world, preset);
            self.selection.select(entity);
            tracing::info!("Created preset entity {:?} (from outliner)", entity);
        }

        // Handle entity preset spawning from the placement panel.
        if let Some(preset) = self.placement_panel.spawn_preset.take() {
            let entity = Self::spawn_preset_entity(world, preset);
            self.selection.select(entity);
            tracing::info!("Created preset entity {:?} (from placement)", entity);
        }

        // Handle drag-and-drop entity placement at a specific world position.
        if let Some((preset, position)) = self.pending.spawn_at.take() {
            let entity = Self::spawn_preset_entity(world, preset);
            if let Some(t) = world.get_mut::<Transform>(entity) {
                t.translation = position;
            }
            self.selection.select(entity);
            tracing::info!(
                "Placed entity {:?} at ({:.1}, {:.1}, {:.1}) via drag-and-drop",
                preset,
                position.x,
                position.y,
                position.z
            );
        }

        // Handle entity deletion from outliner.
        if let Some(entity) = self.outliner.delete_entity_requested.take() {
            if self.delete_entity(world, entity) {
                tracing::info!("Deleted entity {:?}", entity);
            }
        }

        if self.outliner.delete_selection_requested {
            self.outliner.delete_selection_requested = false;
            let deleted = self.delete_selected_entities(world);
            if deleted > 0 {
                tracing::info!(
                    "Deleted {} selected entit{}",
                    deleted,
                    if deleted == 1 { "y" } else { "ies" }
                );
            }
        }

        let settings = self.persist_landscape_to_world(world);
        self.persist_settings_panel_to_world(world);

        // Handle terrain generation from landscape panel.
        let should_rebuild = self.landscape_panel.generate_requested
            || world.resource::<VoxelWorldResource>().is_none();
        if should_rebuild {
            // If landscape panel triggered the generation, use its full settings.
            if self.landscape_panel.generate_requested {
                let entity = Self::ensure_voxel_world_entity(world);
                let voxel_settings = self.landscape_panel.snapshot_settings();
                world.insert(entity, voxel_settings.clone());
                Self::rebuild_voxel_world_resource(world, &voxel_settings);
            } else {
                Self::rebuild_voxel_world_resource(world, &settings);
            }
            self.landscape_panel.generate_requested = false;

            if let Some(resource) = world.resource::<VoxelWorldResource>() {
                self.landscape_panel.sync_from_settings(&resource.settings);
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
                            self.sync_panels_from_world(world);
                            let settings = self.landscape_panel.snapshot_settings();
                            Self::rebuild_voxel_world_resource(world, &settings);
                            self.landscape_panel.sync_from_settings(&settings);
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
    fn test_new_scene() {
        let mut world = World::new();
        EditorApp::new_scene(&mut world);
        assert_eq!(world.entity_count(), 4);
        let voxel_world = EditorApp::voxel_world_entity(&world).expect("voxel world should exist");
        assert!(world.has::<VoxelWorldSettings>(voxel_world));
        // GameModeConfig is only stored as a resource, not as a component on entities.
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
    fn test_new_scene_refreshes_landscape_panel_settings() {
        let mut editor = EditorApp::new();
        editor.landscape_panel.settings.world_gen.biomes.clear();

        let mut world = World::new();
        editor.pending.new_scene = true;
        editor.process_deferred(&mut world);

        let voxel_world = EditorApp::voxel_world_entity(&world).expect("voxel world should exist");
        let settings = world
            .get::<VoxelWorldSettings>(voxel_world)
            .expect("voxel world settings should exist");

        assert_eq!(editor.landscape_panel.snapshot_settings(), settings.clone());
    }

    #[test]
    fn test_add_entity_from_outliner_spawns_and_selects() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        EditorApp::new_scene(&mut world);

        editor.outliner.add_preset = Some(EntityPreset::Cube);
        editor.process_deferred(&mut world);

        let entity = editor
            .selection
            .primary()
            .expect("new entity should be selected");
        let name = world
            .get::<EntityName>(entity)
            .expect("new entity should have a name");

        assert_eq!(world.entity_count(), 5);
        assert_eq!(name.0, "Cube");
        assert!(world.has::<Transform>(entity));
        assert!(editor.outliner.add_preset.is_none());
    }

    #[test]
    fn test_add_entity_from_placement_panel() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        EditorApp::new_scene(&mut world);

        editor.placement_panel.spawn_preset = Some(EntityPreset::PointLight);
        editor.process_deferred(&mut world);

        let entity = editor
            .selection
            .primary()
            .expect("new entity should be selected");
        assert!(world.has::<PointLight>(entity));
        assert!(editor.placement_panel.spawn_preset.is_none());
    }

    #[test]
    fn test_basic_shape_presets_spawn_expected_meshes() {
        let mut world = World::new();

        let cases = [
            (EntityPreset::Cube, "Cube", "cube"),
            (EntityPreset::Sphere, "Sphere", "sphere"),
            (EntityPreset::Cylinder, "Cylinder", "cylinder"),
            (EntityPreset::Cone, "Cone", "cone"),
            (EntityPreset::Torus, "Torus", "torus"),
            (EntityPreset::Plane, "Plane", "plane"),
        ];

        for (preset, expected_name, expected_mesh) in cases {
            let entity = EditorApp::spawn_preset_entity(&mut world, preset);
            let name = world
                .get::<EntityName>(entity)
                .expect("preset entity should have a name");
            let mesh = world
                .get::<MeshRenderer>(entity)
                .expect("preset entity should have a mesh renderer");

            assert_eq!(name.0, expected_name);
            assert_eq!(mesh.mesh, expected_mesh);
        }
    }

    #[test]
    fn test_delete_entity_from_outliner() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        let keep = world.spawn(EntityName("Keep".to_string()));
        let delete = world.spawn(EntityName("Delete".to_string()));

        editor.selection.select(delete);
        editor.outliner.delete_entity_requested = Some(delete);
        editor.process_deferred(&mut world);

        assert_eq!(world.entity_count(), 2);
        assert!(world.get::<EntityName>(keep).is_some());
        assert!(world.get::<EntityName>(delete).is_none());
        assert!(!editor.selection.is_selected(delete));
    }

    #[test]
    fn test_delete_selection_from_outliner() {
        let mut editor = EditorApp::new();
        let mut world = World::new();
        let e1 = world.spawn(EntityName("Entity 1".to_string()));
        let e2 = world.spawn(EntityName("Entity 2".to_string()));
        let keep = world.spawn(EntityName("Keep".to_string()));

        editor.selection.add_to_selection(e1);
        editor.selection.add_to_selection(e2);
        editor.outliner.delete_selection_requested = true;
        editor.process_deferred(&mut world);

        assert_eq!(world.entity_count(), 2);
        assert!(world.get::<EntityName>(e1).is_none());
        assert!(world.get::<EntityName>(e2).is_none());
        assert!(world.get::<EntityName>(keep).is_some());
        assert!(editor.selection.is_empty());
    }

    #[test]
    fn test_layout_config_defaults() {
        let config = LayoutConfig::default();
        assert!((config.right_panel_width_frac - 0.22).abs() < f32::EPSILON);
        assert!((config.outliner_height_frac - 0.35).abs() < f32::EPSILON);
        assert!(!config.output_log_expanded);
        assert!((config.output_log_height - 200.0).abs() < f32::EPSILON);
        assert!(!config.content_drawer_open);
        assert!((config.content_drawer_height - 260.0).abs() < f32::EPSILON);
    }

    #[test]
    fn test_apply_layout_state_syncs_bottom_panels() {
        let mut editor = EditorApp::new();
        editor.layout.output_log_expanded = true;
        editor.layout.content_drawer_open = true;

        editor.apply_layout_state();

        assert!(editor.output_log.is_expanded);
        assert!(editor.content_drawer.is_open);
    }

    #[test]
    fn test_sync_layout_state_tracks_bottom_panels() {
        let mut editor = EditorApp::new();
        editor.output_log.is_expanded = true;
        editor.content_drawer.is_open = true;

        editor.sync_layout_state();

        assert!(editor.layout.output_log_expanded);
        assert!(editor.layout.content_drawer_open);
    }
}
