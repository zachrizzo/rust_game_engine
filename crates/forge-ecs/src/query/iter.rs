//! Query iterators.

use crate::change_detection::Tick;
use crate::component::Components;
use crate::query::fetch::ReadOnlyWorldQuery;
use crate::query::filter::QueryFilter;
use crate::storage::archetype::{ArchetypeId, Archetypes};
use crate::storage::table::Table;

/// Iterator over query results.
pub struct QueryIter<'w, Q: ReadOnlyWorldQuery, F: QueryFilter = ()> {
    archetypes: &'w Archetypes,
    tables: &'w [Table],
    components: &'w Components,
    fetch_state: &'w Q::State,
    matched_archetypes: &'w [ArchetypeId],
    /// Index into matched_archetypes.
    archetype_index: usize,
    /// Row within the current archetype.
    current_row: usize,
    last_run: Tick,
    this_run: Tick,
    _filter: std::marker::PhantomData<F>,
}

impl<'w, Q: ReadOnlyWorldQuery, F: QueryFilter> QueryIter<'w, Q, F> {
    pub fn new(
        archetypes: &'w Archetypes,
        tables: &'w [Table],
        components: &'w Components,
        fetch_state: &'w Q::State,
        matched_archetypes: &'w [ArchetypeId],
        last_run: Tick,
        this_run: Tick,
    ) -> Self {
        Self {
            archetypes,
            tables,
            components,
            fetch_state,
            matched_archetypes,
            archetype_index: 0,
            current_row: 0,
            last_run,
            this_run,
            _filter: std::marker::PhantomData,
        }
    }
}

impl<'w, Q: ReadOnlyWorldQuery, F: QueryFilter> Iterator for QueryIter<'w, Q, F> {
    type Item = Q::Item<'w>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if self.archetype_index >= self.matched_archetypes.len() {
                return None;
            }

            let archetype_id = self.matched_archetypes[self.archetype_index];
            let archetype = self.archetypes.get(archetype_id);

            if self.current_row >= archetype.len() {
                self.archetype_index += 1;
                self.current_row = 0;
                continue;
            }

            let row = self.current_row;
            self.current_row += 1;

            let table = &self.tables[archetype.table_id().0];

            if !F::matches_entity(table, row, self.components, self.last_run, self.this_run) {
                continue;
            }

            let entity = archetype.entity_at(row);
            let item = unsafe {
                Q::fetch(
                    std::ptr::from_ref(table).cast_mut(),
                    entity,
                    row,
                    self.fetch_state,
                    self.last_run,
                    self.this_run,
                )
            };
            return Some(item);
        }
    }
}
