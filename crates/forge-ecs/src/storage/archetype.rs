//! Archetype definitions — a unique combination of component types.

use std::collections::{BTreeSet, HashMap};

use crate::component::ComponentId;
use crate::entity::Entity;
use crate::storage::table::TableId;

/// A unique identifier for an archetype.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ArchetypeId(pub(crate) usize);

impl ArchetypeId {
    /// The empty archetype (no components).
    pub const EMPTY: ArchetypeId = ArchetypeId(0);

    #[inline]
    pub fn index(self) -> usize {
        self.0
    }
}

/// An archetype describes a unique set of components shared by a group of entities.
pub struct Archetype {
    id: ArchetypeId,
    /// The sorted set of component IDs that define this archetype.
    components: BTreeSet<ComponentId>,
    /// Entities currently in this archetype.
    entities: Vec<Entity>,
    /// The table storing this archetype's component data.
    table_id: TableId,
    /// Edges for archetype graph navigation: adding a component leads to another archetype.
    add_edges: HashMap<ComponentId, ArchetypeId>,
    /// Edges for archetype graph navigation: removing a component leads to another archetype.
    remove_edges: HashMap<ComponentId, ArchetypeId>,
}

impl Archetype {
    pub fn new(id: ArchetypeId, components: BTreeSet<ComponentId>, table_id: TableId) -> Self {
        Self {
            id,
            components,
            entities: Vec::new(),
            table_id,
            add_edges: HashMap::new(),
            remove_edges: HashMap::new(),
        }
    }

    #[inline]
    pub fn id(&self) -> ArchetypeId {
        self.id
    }

    #[inline]
    pub fn table_id(&self) -> TableId {
        self.table_id
    }

    #[inline]
    pub fn components(&self) -> &BTreeSet<ComponentId> {
        &self.components
    }

    #[inline]
    pub fn contains(&self, component_id: ComponentId) -> bool {
        self.components.contains(&component_id)
    }

    #[inline]
    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.entities.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// Adds an entity to this archetype, returns its row index.
    pub fn push_entity(&mut self, entity: Entity) -> usize {
        let row = self.entities.len();
        self.entities.push(entity);
        row
    }

    /// Swap-removes an entity at `row`, returns the entity that was moved (if any).
    pub fn swap_remove_entity(&mut self, row: usize) -> Option<Entity> {
        self.entities.swap_remove(row);
        // If row is now within bounds, the entity at that index was moved from the end.
        if row < self.entities.len() {
            Some(self.entities[row])
        } else {
            None
        }
    }

    /// Gets the entity at a given row.
    pub fn entity_at(&self, row: usize) -> Entity {
        self.entities[row]
    }

    /// Gets the add edge for a component.
    pub fn get_add_edge(&self, component_id: ComponentId) -> Option<ArchetypeId> {
        self.add_edges.get(&component_id).copied()
    }

    /// Sets the add edge for a component.
    pub fn set_add_edge(&mut self, component_id: ComponentId, target: ArchetypeId) {
        self.add_edges.insert(component_id, target);
    }

    /// Gets the remove edge for a component.
    pub fn get_remove_edge(&self, component_id: ComponentId) -> Option<ArchetypeId> {
        self.remove_edges.get(&component_id).copied()
    }

    /// Sets the remove edge for a component.
    pub fn set_remove_edge(&mut self, component_id: ComponentId, target: ArchetypeId) {
        self.remove_edges.insert(component_id, target);
    }
}

/// Storage for all archetypes.
pub struct Archetypes {
    archetypes: Vec<Archetype>,
    /// Maps sorted component sets to archetype IDs.
    by_components: HashMap<Vec<ComponentId>, ArchetypeId>,
}

/// Converts a `BTreeSet<ComponentId>` into the `Vec<ComponentId>` used as a
/// hash-map key. Centralises the conversion so it stays consistent.
#[inline]
fn component_set_key(components: &BTreeSet<ComponentId>) -> Vec<ComponentId> {
    components.iter().copied().collect()
}

impl Archetypes {
    pub fn new() -> Self {
        let empty_components = BTreeSet::new();
        let empty_archetype = Archetype::new(ArchetypeId::EMPTY, empty_components, TableId(0));
        let mut by_components = HashMap::new();
        by_components.insert(Vec::new(), ArchetypeId::EMPTY);
        Self {
            archetypes: vec![empty_archetype],
            by_components,
        }
    }

    /// Gets or creates an archetype for the given set of component IDs.
    /// Returns (ArchetypeId, true) if newly created, (ArchetypeId, false) if already existed.
    pub fn get_or_create(
        &mut self,
        components: &BTreeSet<ComponentId>,
        table_id: TableId,
    ) -> (ArchetypeId, bool) {
        let key = component_set_key(components);
        if let Some(&id) = self.by_components.get(&key) {
            return (id, false);
        }
        let id = ArchetypeId(self.archetypes.len());
        let archetype = Archetype::new(id, components.clone(), table_id);
        self.archetypes.push(archetype);
        self.by_components.insert(key, id);
        (id, true)
    }

    /// Finds the archetype for a given component set.
    pub fn find(&self, components: &BTreeSet<ComponentId>) -> Option<ArchetypeId> {
        self.by_components.get(&component_set_key(components)).copied()
    }

    #[inline]
    pub fn get(&self, id: ArchetypeId) -> &Archetype {
        &self.archetypes[id.0]
    }

    #[inline]
    pub fn get_mut(&mut self, id: ArchetypeId) -> &mut Archetype {
        &mut self.archetypes[id.0]
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.archetypes.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.archetypes.is_empty()
    }

    /// Iterates over all archetypes.
    pub fn iter(&self) -> impl Iterator<Item = &Archetype> {
        self.archetypes.iter()
    }
}

impl Default for Archetypes {
    fn default() -> Self {
        Self::new()
    }
}
