//! Sparse set storage for components.

use std::collections::HashMap;

use crate::entity::Entity;

/// A sparse set that maps entities to densely-packed component data.
pub struct SparseSet<T> {
    /// Dense array of values.
    dense: Vec<T>,
    /// Dense array of entities (parallel to `dense`).
    entities: Vec<Entity>,
    /// Sparse map from entity index to dense index.
    sparse: HashMap<u32, usize>,
}

impl<T> SparseSet<T> {
    pub fn new() -> Self {
        Self {
            dense: Vec::new(),
            entities: Vec::new(),
            sparse: HashMap::new(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.dense.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.dense.is_empty()
    }

    /// Returns true if the entity has a value in this set.
    #[inline]
    pub fn contains(&self, entity: Entity) -> bool {
        self.sparse.contains_key(&entity.index())
    }

    /// Gets an immutable reference to the component for an entity.
    pub fn get(&self, entity: Entity) -> Option<&T> {
        self.sparse
            .get(&entity.index())
            .map(|&idx| &self.dense[idx])
    }

    /// Gets a mutable reference to the component for an entity.
    pub fn get_mut(&mut self, entity: Entity) -> Option<&mut T> {
        self.sparse
            .get(&entity.index())
            .map(|&idx| &mut self.dense[idx])
    }

    /// Inserts a component for an entity. If the entity already has a value, it is replaced.
    pub fn insert(&mut self, entity: Entity, value: T) -> Option<T> {
        if let Some(&idx) = self.sparse.get(&entity.index()) {
            let old = std::mem::replace(&mut self.dense[idx], value);
            Some(old)
        } else {
            let idx = self.dense.len();
            self.dense.push(value);
            self.entities.push(entity);
            self.sparse.insert(entity.index(), idx);
            None
        }
    }

    /// Removes the component for an entity, returning it if it existed.
    pub fn remove(&mut self, entity: Entity) -> Option<T> {
        if let Some(idx) = self.sparse.remove(&entity.index()) {
            let value = self.dense.swap_remove(idx);
            self.entities.swap_remove(idx);
            // Update the sparse entry for the entity that was swapped in.
            if idx < self.dense.len() {
                let swapped_entity = self.entities[idx];
                self.sparse.insert(swapped_entity.index(), idx);
            }
            Some(value)
        } else {
            None
        }
    }

    /// Iterates over all (entity, &value) pairs.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &T)> {
        self.entities.iter().copied().zip(self.dense.iter())
    }

    /// Iterates over all (entity, &mut value) pairs.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (Entity, &mut T)> {
        self.entities.iter().copied().zip(self.dense.iter_mut())
    }

    /// Clears the sparse set.
    pub fn clear(&mut self) {
        self.dense.clear();
        self.entities.clear();
        self.sparse.clear();
    }
}

impl<T> Default for SparseSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sparse_set_insert_get_remove() {
        let mut set = SparseSet::new();
        let e0 = Entity::from_raw_parts(0, 0);
        let e1 = Entity::from_raw_parts(1, 0);

        assert!(set.insert(e0, 42u32).is_none());
        assert!(set.insert(e1, 99u32).is_none());

        assert_eq!(set.get(e0), Some(&42));
        assert_eq!(set.get(e1), Some(&99));

        let old = set.insert(e0, 100);
        assert_eq!(old, Some(42));
        assert_eq!(set.get(e0), Some(&100));

        let removed = set.remove(e0);
        assert_eq!(removed, Some(100));
        assert!(!set.contains(e0));
        assert!(set.contains(e1));
    }
}
