//! QueryState — cached archetype matching for queries.

use crate::component::Components;
use crate::query::fetch::{ReadOnlyWorldQuery, WorldQuery};
use crate::query::filter::QueryFilter;
use crate::storage::archetype::ArchetypeId;
use crate::storage::table::Table;
use crate::world::World;

use std::marker::PhantomData;

/// Cached query state that tracks which archetypes match a query.
pub struct QueryState<Q: WorldQuery, F: QueryFilter = ()> {
    /// Archetype IDs that match this query.
    pub(crate) matched_archetypes: Vec<ArchetypeId>,
    /// Fetch state for the query.
    pub(crate) fetch_state: Q::State,
    /// Number of archetypes we've checked (for incremental updates).
    last_archetype_count: usize,
    /// Number of registered components when the fetch state was initialized.
    last_component_count: usize,
    _filter: PhantomData<F>,
}

impl<Q: WorldQuery, F: QueryFilter> QueryState<Q, F> {
    /// Creates a new QueryState, scanning all existing archetypes.
    pub fn new(world: &World) -> Self {
        let fetch_state = Q::init_state(&world.components);
        let mut matched = Vec::new();

        for archetype in world.archetypes.iter() {
            if Q::matches_archetype(archetype, &world.components)
                && F::matches_archetype(archetype, &world.components)
            {
                matched.push(archetype.id());
            }
        }

        let state = Self {
            matched_archetypes: matched,
            fetch_state,
            last_archetype_count: world.archetypes.len(),
            last_component_count: world.components.len(),
            _filter: PhantomData,
        };
        state.validate_access(&world.components);
        state
    }

    /// Updates the cached matches if new archetypes have been added.
    pub fn update_archetypes(&mut self, world: &World) {
        self.refresh_fetch_state(world);

        let current_count = world.archetypes.len();
        if current_count == self.last_archetype_count {
            return;
        }

        for i in self.last_archetype_count..current_count {
            let archetype = world.archetypes.get(ArchetypeId(i));
            if Q::matches_archetype(archetype, &world.components)
                && F::matches_archetype(archetype, &world.components)
            {
                self.matched_archetypes.push(ArchetypeId(i));
            }
        }

        self.last_archetype_count = current_count;
    }
}

impl<Q: WorldQuery, F: QueryFilter> QueryState<Q, F> {
    fn refresh_fetch_state(&mut self, world: &World) {
        let current_count = world.components.len();
        if current_count == self.last_component_count {
            return;
        }

        self.fetch_state = Q::init_state(&world.components);
        self.last_component_count = current_count;
        self.validate_access(&world.components);
    }

    fn validate_access(&self, components: &Components) {
        let mut reads = Q::read_component_ids(components);
        reads.sort_unstable();
        reads.dedup();

        let mut writes = Q::write_component_ids(components);
        writes.sort_unstable();
        if writes.windows(2).any(|pair| pair[0] == pair[1]) {
            panic!("query requests duplicate mutable access to the same component");
        }

        if writes
            .iter()
            .any(|component_id| reads.binary_search(component_id).is_ok())
        {
            panic!("query mixes immutable and mutable access to the same component");
        }
    }

    /// Iterates over all matching entities, calling `func` for each, with mutable world access.
    pub fn for_each_mut<'w>(&mut self, world: &'w mut World, mut func: impl FnMut(Q::Item<'w>)) {
        self.update_archetypes(world);

        let last_run = world.last_change_tick;
        let this_run = world.change_tick;
        let components_ptr = std::ptr::from_ref(&world.components);

        for archetype_id in self.matched_archetypes.clone() {
            let (table_id, entities) = {
                let archetype = world.archetypes.get(archetype_id);
                (archetype.table_id(), archetype.entities().to_vec())
            };
            let table_ptr: *mut Table = &mut world.tables[table_id.0];

            for (row, entity) in entities.into_iter().enumerate() {
                let matches = unsafe {
                    F::matches_entity(&*table_ptr, row, &*components_ptr, last_run, this_run)
                };
                if !matches {
                    continue;
                }

                let item = unsafe {
                    Q::fetch(
                        table_ptr,
                        entity,
                        row,
                        &self.fetch_state,
                        last_run,
                        this_run,
                    )
                };
                func(item);
            }
        }
    }
}

impl<Q: ReadOnlyWorldQuery, F: QueryFilter> QueryState<Q, F> {
    /// Iterates over all matching entities, calling `func` for each.
    pub fn for_each<'w>(&mut self, world: &'w World, mut func: impl FnMut(Q::Item<'w>)) {
        self.update_archetypes(world);
        let last_run = world.last_change_tick;
        let this_run = world.change_tick;

        for &archetype_id in &self.matched_archetypes {
            let archetype = world.archetypes.get(archetype_id);
            let table = &world.tables[archetype.table_id().0];

            for row in 0..archetype.len() {
                if !F::matches_entity(table, row, &world.components, last_run, this_run) {
                    continue;
                }
                let entity = archetype.entity_at(row);
                let item = unsafe {
                    Q::fetch(
                        std::ptr::from_ref(table).cast_mut(),
                        entity,
                        row,
                        &self.fetch_state,
                        last_run,
                        this_run,
                    )
                };
                func(item);
            }
        }
    }

    /// Collects all matching items into a Vec.
    pub fn collect<'w>(&mut self, world: &'w World) -> Vec<Q::Item<'w>> {
        let mut results = Vec::new();
        self.for_each(world, |item| results.push(item));
        results
    }

    /// Returns the number of matching entities.
    pub fn count(&mut self, world: &World) -> usize {
        self.update_archetypes(world);
        let last_run = world.last_change_tick;
        let this_run = world.change_tick;
        let mut count = 0;

        for &archetype_id in &self.matched_archetypes {
            let archetype = world.archetypes.get(archetype_id);
            let table = &world.tables[archetype.table_id().0];

            for row in 0..archetype.len() {
                if F::matches_entity(table, row, &world.components, last_run, this_run) {
                    count += 1;
                }
            }
        }

        count
    }

    /// Gets a single matching item. Returns None if zero or more than one match.
    pub fn get_single<'w>(&mut self, world: &'w World) -> Option<Q::Item<'w>> {
        let items = self.collect(world);
        if items.len() == 1 {
            items.into_iter().next()
        } else {
            None
        }
    }
}
