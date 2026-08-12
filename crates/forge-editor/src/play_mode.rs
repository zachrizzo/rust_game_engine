//! Play/stop mode for the editor — snapshot and restore world state.

/// The current mode of the editor play state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    Editing,
    Playing,
    Paused,
}

/// Manages play/stop mode by snapshotting the world as RON on enter
/// and restoring it on exit.
pub struct PlayModeState {
    pub mode: PlayMode,
    saved_scene_ron: Option<String>,
    /// Entity spawned as the player character during play mode.
    pub player_entity: Option<forge_ecs::Entity>,
    /// True once the player entity has been spawned in this play session.
    pub spawned_player: bool,
    /// The camera entity used during play mode.
    pub camera_entity: Option<forge_ecs::Entity>,
}

impl PlayModeState {
    pub fn new() -> Self {
        Self {
            mode: PlayMode::Editing,
            saved_scene_ron: None,
            player_entity: None,
            spawned_player: false,
            camera_entity: None,
        }
    }

    /// Enter play mode: snapshot the world as RON, then switch to Playing.
    ///
    /// If the scene snapshot fails (e.g. unserializable components), play mode
    /// still enters — the user just won't be able to restore the scene on stop.
    pub fn enter_play(&mut self, world: &forge_ecs::World, spawner: &forge_scene::SceneSpawner) {
        if self.mode != PlayMode::Editing {
            return;
        }

        // Try to snapshot for restore-on-stop, but don't block play mode entry.
        match spawner.save_world(world) {
            Ok(scene) => match forge_scene::scene_to_string(&scene) {
                Ok(ron_str) => {
                    self.saved_scene_ron = Some(ron_str);
                }
                Err(e) => {
                    tracing::warn!("Could not snapshot scene for play mode restore: {}", e);
                    self.saved_scene_ron = None;
                }
            },
            Err(e) => {
                tracing::warn!("Could not save world for play mode restore: {}", e);
                self.saved_scene_ron = None;
            }
        }

        // Always enter play mode regardless of snapshot success.
        self.mode = PlayMode::Playing;
    }

    /// Exit play mode: restore the snapshot if available.
    pub fn exit_play(&mut self, world: &mut forge_ecs::World, spawner: &forge_scene::SceneSpawner) {
        if self.mode != PlayMode::Playing && self.mode != PlayMode::Paused {
            return;
        }
        if let Some(ref ron_str) = self.saved_scene_ron {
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
            tracing::warn!("No scene snapshot available — scene was not restored on play mode exit.");
        }
        self.saved_scene_ron = None;
        self.player_entity = None;
        self.spawned_player = false;
        self.camera_entity = None;
        self.mode = PlayMode::Editing;
    }

    /// Toggle between Playing and Paused.
    pub fn toggle_pause(&mut self) {
        self.mode = match self.mode {
            PlayMode::Playing => PlayMode::Paused,
            PlayMode::Paused => PlayMode::Playing,
            other => other,
        };
    }

    /// Returns true if in Playing mode.
    pub fn is_playing(&self) -> bool {
        self.mode == PlayMode::Playing
    }
}

impl Default for PlayModeState {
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
        let mut play_state = PlayModeState::new();
        play_state.enter_play(&world, &spawner);
        assert_eq!(play_state.mode, PlayMode::Playing);

        // Modify the world during play.
        {
            let t = world.get_mut::<Transform>(roots[0]).unwrap();
            t.translation.x = 999.0;
        }
        assert!((world.get::<Transform>(roots[0]).unwrap().translation.x - 999.0).abs() < 1e-5);

        // Exit play mode — should restore.
        play_state.exit_play(&mut world, &spawner);
        assert_eq!(play_state.mode, PlayMode::Editing);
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
        let mut play_state = PlayModeState::new();
        let spawner = SceneSpawner::new();
        let mut world = World::new();

        let scene = make_test_scene();
        spawner.spawn_scene(&mut world, &scene).unwrap();

        play_state.enter_play(&world, &spawner);
        assert_eq!(play_state.mode, PlayMode::Playing);

        play_state.toggle_pause();
        assert_eq!(play_state.mode, PlayMode::Paused);

        play_state.toggle_pause();
        assert_eq!(play_state.mode, PlayMode::Playing);
    }

    #[test]
    fn toggle_pause_in_editing_does_nothing() {
        let mut play_state = PlayModeState::new();
        assert_eq!(play_state.mode, PlayMode::Editing);
        play_state.toggle_pause();
        assert_eq!(play_state.mode, PlayMode::Editing);
    }

    #[test]
    fn enter_play_while_playing_does_nothing() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();
        let scene = make_test_scene();
        spawner.spawn_scene(&mut world, &scene).unwrap();

        let mut play_state = PlayModeState::new();
        play_state.enter_play(&world, &spawner);
        assert_eq!(play_state.mode, PlayMode::Playing);

        // Entering again should be a no-op.
        play_state.enter_play(&world, &spawner);
        assert_eq!(play_state.mode, PlayMode::Playing);
    }

    #[test]
    fn exit_play_while_editing_does_nothing() {
        let spawner = SceneSpawner::new();
        let mut world = World::new();

        let mut play_state = PlayModeState::new();
        assert_eq!(play_state.mode, PlayMode::Editing);

        // Exiting while already editing should be a no-op.
        play_state.exit_play(&mut world, &spawner);
        assert_eq!(play_state.mode, PlayMode::Editing);
    }
}
