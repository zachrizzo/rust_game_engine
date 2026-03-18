//! Renderer-owned scene history used for temporal rendering features.

use std::collections::{HashMap, HashSet};

use forge_ecs::{Entity, QueryState, World};
use forge_math::Transform;
use glam::Mat4;

/// Per-entity transform history tracked across rendered frames.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransformHistoryEntry {
    pub previous_model: Mat4,
    pub current_model: Mat4,
    pub last_seen_frame: u64,
}

/// Renderer-owned cache of current and previous transforms.
#[derive(Debug, Default)]
pub struct RendererSceneHistory {
    entries: HashMap<Entity, TransformHistoryEntry>,
}

impl RendererSceneHistory {
    /// Returns the number of tracked entities.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no entities are currently tracked.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns the tracked history entry for an entity.
    pub fn entry(&self, entity: Entity) -> Option<&TransformHistoryEntry> {
        self.entries.get(&entity)
    }

    /// Returns the previous model matrix for an entity if it exists.
    pub fn previous_model(&self, entity: Entity) -> Option<Mat4> {
        self.entry(entity).map(|entry| entry.previous_model)
    }

    /// Returns the current model matrix for an entity if it exists.
    pub fn current_model(&self, entity: Entity) -> Option<Mat4> {
        self.entry(entity).map(|entry| entry.current_model)
    }

    /// Capture the latest transforms from the ECS world for this frame.
    pub fn capture_world(&mut self, world: &World, frame_index: u64) {
        let mut query = QueryState::<(Entity, &Transform)>::new(world);
        let snapshot: Vec<(Entity, Mat4)> = query
            .collect(world)
            .into_iter()
            .map(|(entity, transform)| (entity, transform.to_matrix()))
            .collect();
        self.capture_snapshot(snapshot, frame_index);
    }

    /// Capture the latest transforms from a prepared snapshot for this frame.
    pub fn capture_snapshot<I>(&mut self, snapshot: I, frame_index: u64)
    where
        I: IntoIterator<Item = (Entity, Mat4)>,
    {
        let mut live_entities = HashSet::new();
        for (entity, model) in snapshot {
            live_entities.insert(entity);
            self.entries
                .entry(entity)
                .and_modify(|entry| {
                    entry.previous_model = entry.current_model;
                    entry.current_model = model;
                    entry.last_seen_frame = frame_index;
                })
                .or_insert(TransformHistoryEntry {
                    previous_model: model,
                    current_model: model,
                    last_seen_frame: frame_index,
                });
        }

        self.entries
            .retain(|entity, _| live_entities.contains(entity));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_world_tracks_previous_and_current_transforms() {
        let mut world = World::new();
        let entity = world.spawn(Transform::default());

        let mut history = RendererSceneHistory::default();
        history.capture_world(&world, 1);
        let initial = history.entry(entity).expect("entity should be tracked");
        assert_eq!(initial.previous_model, initial.current_model);
        assert_eq!(initial.last_seen_frame, 1);

        let updated = world.get_mut::<Transform>(entity).expect("transform");
        updated.translation.x = 5.0;
        updated.translation.y = 2.0;

        history.capture_world(&world, 2);
        let second = history.entry(entity).expect("entity should remain tracked");
        assert_ne!(second.previous_model, second.current_model);
        assert_eq!(second.last_seen_frame, 2);
    }

    #[test]
    fn capture_world_prunes_removed_entities() {
        let mut world = World::new();
        let entity = world.spawn(Transform::default());

        let mut history = RendererSceneHistory::default();
        history.capture_world(&world, 1);
        assert_eq!(history.len(), 1);

        assert!(world.despawn(entity));
        history.capture_world(&world, 2);
        assert!(history.is_empty());
    }
}
