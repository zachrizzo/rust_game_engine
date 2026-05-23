//! Play/stop mode for the editor — snapshot and restore world state.
//!
//! Core mode types (`PlayMode`, `PlayModeState`) now live in `forge_core::sim`
//! and are re-exported here for backwards compatibility. Editor-specific state
//! (player entity, camera entity, editor-cam snapshot) lives in `EditorPlayState`.

pub use forge_core::sim::{PlayMode, PlayModeState};

/// Editor-specific play state that wraps the core `PlayModeState` and adds
/// fields that only make sense inside the editor binary.
pub struct EditorPlayState {
    pub core: PlayModeState,
    /// Entity spawned as the player character during play mode.
    pub player_entity: Option<forge_ecs::Entity>,
    /// Camera entity used during play mode.
    pub camera_entity: Option<forge_ecs::Entity>,
    /// Editor fly-cam position/yaw snapshotted on enter_play.
    /// Consumed by the editor binary via take_pending_editor_cam()
    /// so Stop restores the fly-cam exactly where Play began.
    pending_editor_cam: Option<(glam::Vec3, f32)>,
}

impl EditorPlayState {
    pub fn new() -> Self {
        Self {
            core: PlayModeState::default(),
            player_entity: None,
            camera_entity: None,
            pending_editor_cam: None,
        }
    }

    /// Convenience accessor for the current mode.
    pub fn mode(&self) -> PlayMode {
        self.core.mode
    }

    /// Enter play mode: snapshot the world as RON, then switch to Playing.
    ///
    /// If the scene snapshot fails (e.g. unserializable components), play mode
    /// still enters — the user just won't be able to restore the scene on stop.
    ///
    /// `editor_cam_pos` and `editor_cam_yaw` are captured so the editor binary
    /// can restore the fly-cam to its pre-play location on Stop. The caller
    /// reads them back via [`take_pending_editor_cam`].
    pub fn enter_play(
        &mut self,
        world: &forge_ecs::World,
        spawner: &forge_scene::SceneSpawner,
        editor_cam_pos: glam::Vec3,
        editor_cam_yaw: f32,
    ) {
        if self.core.mode != PlayMode::Editing {
            return;
        }

        // Try to snapshot for restore-on-stop, but don't block play mode entry.
        match spawner.save_world(world) {
            Ok(scene) => match forge_scene::scene_to_string(&scene) {
                Ok(ron_str) => {
                    self.core.snapshot = Some(ron_str);
                }
                Err(e) => {
                    tracing::warn!("Could not snapshot scene for play mode restore: {}", e);
                    self.core.snapshot = None;
                }
            },
            Err(e) => {
                tracing::warn!("Could not save world for play mode restore: {}", e);
                self.core.snapshot = None;
            }
        }

        // Always enter play mode regardless of snapshot success.
        self.core.mode = PlayMode::Playing;
        self.pending_editor_cam = Some((editor_cam_pos, editor_cam_yaw));
    }

    /// Exit play mode: restore the snapshot if available.
    pub fn exit_play(&mut self, world: &mut forge_ecs::World, spawner: &forge_scene::SceneSpawner) {
        if self.core.mode != PlayMode::Playing && self.core.mode != PlayMode::Paused {
            return;
        }
        if let Some(ref ron_str) = self.core.snapshot {
            // Clear all entities from the world by collecting entity ids first.
            let mut query = forge_ecs::QueryState::<forge_ecs::Entity>::new(world);
            let entities: Vec<forge_ecs::Entity> = query.collect(world);
            for entity in entities {
                world.despawn(entity);
            }

            // Parse saved scene and re-spawn.
            match forge_scene::load_scene_from_str(ron_str) {
                Ok(scene) => {
                    if let Err(e) = spawner.spawn_scene(world, &scene) {
                        tracing::error!("Failed to restore scene from snapshot: {}", e);
                    }
                }
                Err(e) => {
                    tracing::error!("Failed to parse scene snapshot: {}", e);
                }
            }
        } else {
            tracing::warn!(
                "No scene snapshot available — scene was not restored on play mode exit."
            );
        }
        self.core.snapshot = None;
        self.player_entity = None;
        self.camera_entity = None;
        self.core.mode = PlayMode::Editing;
    }

    /// Toggle between Playing and Paused.
    pub fn toggle_pause(&mut self) {
        self.core.mode = match self.core.mode {
            PlayMode::Playing => PlayMode::Paused,
            PlayMode::Paused => PlayMode::Playing,
            other => other,
        };
    }

    /// Returns true if in Playing mode.
    pub fn is_playing(&self) -> bool {
        self.core.mode == PlayMode::Playing
    }

    /// Consume the saved editor fly-cam position/yaw. Returns `None` if
    /// no play session has occurred since the last take.
    pub fn take_pending_editor_cam(&mut self) -> Option<(glam::Vec3, f32)> {
        self.pending_editor_cam.take()
    }
}

impl Default for EditorPlayState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_ecs::World;
    use forge_math::Transform;
    use forge_scene::EntityName;
    use forge_scene::{ComponentDescriptor, EntityDescriptor, Scene, SceneSpawner};

    fn make_test_scene() -> Scene {
        let transform_ron = r#"(
            translation: (1.0, 2.0, 3.0),
            rotation: (0.0, 0.0, 0.0, 1.0),
            scale: (1.0, 1.0, 1.0),
        )"#;

        Scene::with_entities(vec![EntityDescriptor::new("TestEntity").with_component(
            ComponentDescriptor::from_ron_str("Transform", transform_ron).unwrap(),
        )])
    }

    #[test]
    fn enter_and_exit_play_mode_restores_world() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();

        // Spawn initial scene.
        let scene = make_test_scene();
        let roots = spawner.spawn_scene(&mut world, &scene).unwrap();
        assert_eq!(roots.len(), 1);
        assert_eq!(world.entity_count(), 1);

        let original_transform = world.get::<Transform>(roots[0]).unwrap().clone();

        // Enter play mode.
        let mut play_state = EditorPlayState::new();
        play_state.enter_play(&world, &spawner, glam::Vec3::ZERO, 0.0);
        assert_eq!(play_state.core.mode, PlayMode::Playing);

        // Modify the world during play.
        {
            let t = world.get_mut::<Transform>(roots[0]).unwrap();
            t.translation.x = 999.0;
        }
        assert!((world.get::<Transform>(roots[0]).unwrap().translation.x - 999.0).abs() < 1e-5);

        // Exit play mode — should restore.
        play_state.exit_play(&mut world, &spawner);
        assert_eq!(play_state.core.mode, PlayMode::Editing);
        assert_eq!(world.entity_count(), 1);

        // Find the restored entity and check its transform.
        let mut query = forge_ecs::QueryState::<(forge_ecs::Entity, &EntityName)>::new(&world);
        let results = query.collect(&world);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].1.0, "TestEntity");

        let restored_transform = world.get::<Transform>(results[0].0).unwrap();
        assert!((restored_transform.translation.x - original_transform.translation.x).abs() < 1e-5);
        assert!((restored_transform.translation.y - original_transform.translation.y).abs() < 1e-5);
        assert!((restored_transform.translation.z - original_transform.translation.z).abs() < 1e-5);
    }

    #[test]
    fn toggle_pause() {
        let mut play_state = EditorPlayState::new();
        let spawner = SceneSpawner::new();
        let mut world = World::new();

        let scene = make_test_scene();
        spawner.spawn_scene(&mut world, &scene).unwrap();

        play_state.enter_play(&world, &spawner, glam::Vec3::ZERO, 0.0);
        assert_eq!(play_state.core.mode, PlayMode::Playing);

        play_state.toggle_pause();
        assert_eq!(play_state.core.mode, PlayMode::Paused);

        play_state.toggle_pause();
        assert_eq!(play_state.core.mode, PlayMode::Playing);
    }

    #[test]
    fn toggle_pause_in_editing_does_nothing() {
        let mut play_state = EditorPlayState::new();
        assert_eq!(play_state.core.mode, PlayMode::Editing);
        play_state.toggle_pause();
        assert_eq!(play_state.core.mode, PlayMode::Editing);
    }

    #[test]
    fn enter_play_while_playing_does_nothing() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let scene = make_test_scene();
        spawner.spawn_scene(&mut world, &scene).unwrap();

        let mut play_state = EditorPlayState::new();
        play_state.enter_play(&world, &spawner, glam::Vec3::ZERO, 0.0);
        assert_eq!(play_state.core.mode, PlayMode::Playing);

        // Entering again should be a no-op.
        play_state.enter_play(&world, &spawner, glam::Vec3::ZERO, 0.0);
        assert_eq!(play_state.core.mode, PlayMode::Playing);
    }

    #[test]
    fn exit_play_while_editing_does_nothing() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();

        let mut play_state = EditorPlayState::new();
        assert_eq!(play_state.core.mode, PlayMode::Editing);

        // Exiting while already editing should be a no-op.
        play_state.exit_play(&mut world, &spawner);
        assert_eq!(play_state.core.mode, PlayMode::Editing);
    }

    #[test]
    fn enter_play_saves_editor_cam_and_take_retrieves_it() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let scene = make_test_scene();
        spawner.spawn_scene(&mut world, &scene).unwrap();

        let mut play_state = EditorPlayState::new();
        let cam_pos = glam::Vec3::new(7.0, 3.0, -2.0);
        let cam_yaw = 1.5_f32;

        play_state.enter_play(&world, &spawner, cam_pos, cam_yaw);
        // Before exit, take() returns the saved cam.
        // (We exercise the exit → take path below instead.)

        play_state.exit_play(&mut world, &spawner);

        let taken = play_state.take_pending_editor_cam();
        assert!(taken.is_some());
        let (pos, yaw) = taken.unwrap();
        assert!((pos - cam_pos).length() < 1e-5);
        assert!((yaw - cam_yaw).abs() < 1e-5);

        // Second take returns None.
        assert!(play_state.take_pending_editor_cam().is_none());
    }
}
