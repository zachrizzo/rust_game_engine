//! QueryState — cached archetype matching for queries.

use crate::query::fetch::WorldQuery;
use crate::query::filter::QueryFilter;
use crate::storage::archetype::ArchetypeId;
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

        Self {
            matched_archetypes: matched,
            fetch_state,
            last_archetype_count: world.archetypes.len(),
            _filter: PhantomData,
        }
    }

    /// Updates the cached matches if new archetypes have been added.
    pub fn update_archetypes(&mut self, world: &World) {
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
                let item = unsafe { Q::fetch(table, entity, row, &self.fetch_state) };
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
