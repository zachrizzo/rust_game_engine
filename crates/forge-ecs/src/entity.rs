//! Entity identifiers and allocation.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A unique identifier for an entity: packed u64 with high 32 bits as generation, low 32 as index.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Entity {
    bits: u64,
}

impl Entity {
    /// Packs index and generation into an Entity.
    #[inline]
    pub const fn from_raw_parts(index: u32, generation: u32) -> Self {
        Self {
            bits: ((generation as u64) << 32) | (index as u64),
        }
    }

    /// Returns the index part of this entity.
    #[inline]
    pub const fn index(self) -> u32 {
        self.bits as u32
    }

    /// Returns the generation part of this entity.
    #[inline]
    pub const fn generation(self) -> u32 {
        (self.bits >> 32) as u32
    }

    /// Returns the raw u64 representation.
    #[inline]
    pub const fn to_bits(self) -> u64 {
        self.bits
    }

    /// Creates an Entity from a raw u64.
    #[inline]
    pub const fn from_bits(bits: u64) -> Self {
        Self { bits }
    }

    /// A placeholder entity (should never appear in a live world).
    pub const PLACEHOLDER: Entity = Entity::from_raw_parts(u32::MAX, u32::MAX);
}

impl fmt::Debug for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Entity({}v{})", self.index(), self.generation())
    }
}

impl fmt::Display for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}v{}", self.index(), self.generation())
    }
}

/// Tracks where an entity's components are stored.
#[derive(Debug, Clone, Copy)]
pub struct EntityLocation {
    /// The archetype this entity belongs to.
    pub archetype_id: crate::storage::archetype::ArchetypeId,
    /// The row within the archetype's table.
    pub table_row: usize,
}

/// Metadata for a single entity slot.
#[derive(Debug)]
struct EntityMeta {
    /// Current generation for this slot.
    generation: u32,
    /// If alive, stores the location. If dead, meaningless.
    location: EntityLocation,
    /// Whether this slot is currently alive.
    alive: bool,
}

/// Entity allocator with generational indices and free list recycling.
pub struct Entities {
    meta: Vec<EntityMeta>,
    /// Indices of free (dead) slots.
    free_list: Vec<u32>,
    /// Total number of alive entities.
    alive_count: usize,
}

impl Entities {
    pub fn new() -> Self {
        Self {
            meta: Vec::new(),
            free_list: Vec::new(),
            alive_count: 0,
        }
    }

    /// Allocates a new entity, reusing a slot from the free list if possible.
    pub fn alloc(&mut self) -> Entity {
        self.alive_count += 1;
        if let Some(index) = self.free_list.pop() {
            let meta = &mut self.meta[index as usize];
            meta.alive = true;
            Entity::from_raw_parts(index, meta.generation)
        } else {
            let index = self.meta.len() as u32;
            self.meta.push(EntityMeta {
                generation: 0,
                location: EntityLocation {
                    archetype_id: crate::storage::archetype::ArchetypeId(0),
                    table_row: 0,
                },
                alive: true,
            });
            Entity::from_raw_parts(index, 0)
        }
    }

    /// Frees an entity, incrementing its generation.
    /// Returns `true` if the entity was alive and is now freed.
    pub fn free(&mut self, entity: Entity) -> bool {
        let Some(meta) = self.meta.get_mut(entity.index() as usize) else {
            return false;
        };
        if !meta.alive || meta.generation != entity.generation() {
            return false;
        }
        meta.alive = false;
        meta.generation = meta.generation.wrapping_add(1);
        self.free_list.push(entity.index());
        self.alive_count -= 1;
        true
    }

    /// Returns whether the entity is currently alive with the correct generation.
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.live_meta(entity).is_some()
    }

    /// Gets the location for a live entity.
    pub fn get_location(&self, entity: Entity) -> Option<EntityLocation> {
        self.live_meta(entity).map(|meta| meta.location)
    }

    /// Returns the metadata for `entity` only if the slot is alive and the
    /// generation matches. Used by the public `is_alive` / `get_location`
    /// accessors to share the index/generation check.
    fn live_meta(&self, entity: Entity) -> Option<&EntityMeta> {
        let meta = self.meta.get(entity.index() as usize)?;
        (meta.alive && meta.generation == entity.generation()).then_some(meta)
    }

    /// Sets the location for a live entity.
    pub fn set_location(&mut self, entity: Entity, location: EntityLocation) {
        debug_assert!(self.is_alive(entity));
        self.meta[entity.index() as usize].location = location;
    }

    /// Returns the number of alive entities.
    pub fn len(&self) -> usize {
        self.alive_count
    }

    pub fn is_empty(&self) -> bool {
        self.alive_count == 0
    }
}

impl Default for Entities {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_entity_packing() {
        let e = Entity::from_raw_parts(42, 7);
        assert_eq!(e.index(), 42);
        assert_eq!(e.generation(), 7);

        let bits = e.to_bits();
        let e2 = Entity::from_bits(bits);
        assert_eq!(e, e2);
    }

    #[test]
    fn test_entity_alloc_free_reuse() {
        let mut entities = Entities::new();
        let e0 = entities.alloc();
        let e1 = entities.alloc();
        assert_eq!(e0.index(), 0);
        assert_eq!(e0.generation(), 0);
        assert_eq!(e1.index(), 1);
        assert!(entities.is_alive(e0));
        assert!(entities.is_alive(e1));

        assert!(entities.free(e0));
        assert!(!entities.is_alive(e0));
        assert!(entities.is_alive(e1));

        // Reuse slot 0 with incremented generation.
        let e2 = entities.alloc();
        assert_eq!(e2.index(), 0);
        assert_eq!(e2.generation(), 1);
        assert!(entities.is_alive(e2));
        // Old entity handle is no longer valid.
        assert!(!entities.is_alive(e0));
    }

    #[test]
    fn test_double_free() {
        let mut entities = Entities::new();
        let e = entities.alloc();
        assert!(entities.free(e));
        assert!(!entities.free(e)); // second free fails
    }
}
