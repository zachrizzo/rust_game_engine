//! Entity selection: per-entity marker and world-level selection set.

use forge_ecs::{Component, Entity};
use serde::{Deserialize, Serialize};

/// Tag making an entity eligible for click/box selection.
/// `radius` is the selection hit-circle in world units — used for single-click
/// pick hit-tests and for rendering selection decals.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Selectable {
    pub radius: f32,
}

impl Component for Selectable {}

impl Default for Selectable {
    fn default() -> Self {
        Self { radius: 0.5 }
    }
}

/// Tag applied to currently-selected entities. Mirrors [`SelectionSet`] for
/// fast ECS queries (`With<Selected>`) without touching the resource.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Selected;

impl Component for Selected {}

/// World-level selection state. Stored as a resource; not serialized because
/// [`Entity`] is a runtime handle.
#[derive(Debug, Default, Clone)]
pub struct SelectionSet {
    entities: Vec<Entity>,
}

impl SelectionSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn contains(&self, entity: Entity) -> bool {
        self.entities.contains(&entity)
    }

    /// Add `entity` if not present. Returns `true` if newly inserted.
    pub fn add(&mut self, entity: Entity) -> bool {
        if self.contains(entity) {
            false
        } else {
            self.entities.push(entity);
            true
        }
    }

    /// Remove `entity` if present. Returns `true` if it was removed.
    pub fn remove(&mut self, entity: Entity) -> bool {
        if let Some(pos) = self.entities.iter().position(|&e| e == entity) {
            self.entities.swap_remove(pos);
            true
        } else {
            false
        }
    }

    /// Toggle membership — add if absent, remove if present. Returns the new state.
    pub fn toggle(&mut self, entity: Entity) -> bool {
        if self.remove(entity) {
            false
        } else {
            self.entities.push(entity);
            true
        }
    }

    /// Replace the contents wholesale, deduplicating.
    pub fn replace<I: IntoIterator<Item = Entity>>(&mut self, entities: I) {
        self.entities.clear();
        self.entities.extend(entities);
        self.entities.sort_by_key(|e| e.to_bits());
        self.entities.dedup();
    }

    pub fn clear(&mut self) {
        self.entities.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_ecs::World;

    #[test]
    fn add_remove_toggle_contains() {
        let mut world = World::new();
        let a = world.spawn_empty();
        let b = world.spawn_empty();

        let mut set = SelectionSet::new();
        assert!(set.is_empty());

        assert!(set.add(a));
        assert!(!set.add(a));
        assert_eq!(set.len(), 1);
        assert!(set.contains(a));

        assert!(set.toggle(b));
        assert_eq!(set.len(), 2);
        assert!(!set.toggle(b));
        assert!(!set.contains(b));

        assert!(set.remove(a));
        assert!(!set.remove(a));
        assert!(set.is_empty());
    }

    #[test]
    fn replace_dedups() {
        let mut world = World::new();
        let a = world.spawn_empty();
        let b = world.spawn_empty();

        let mut set = SelectionSet::new();
        set.replace([a, b, a, b, a]);
        assert_eq!(set.len(), 2);
    }
}
