//! Query filters: With, Without, Changed, Added.

use std::marker::PhantomData;

use crate::component::{Component, Components};
use crate::change_detection::{Tick};
use crate::storage::archetype::Archetype;
use crate::storage::table::Table;

/// Trait for query filters that restrict which archetypes/entities match.
pub trait QueryFilter {
    /// Returns true if this filter matches the archetype.
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool;

    /// Returns true if this filter matches a specific entity row within a matched archetype.
    /// This is used for per-entity filters like `Changed<T>` and `Added<T>`.
    fn matches_entity(
        _table: &Table,
        _table_row: usize,
        _components: &Components,
        _last_run: Tick,
        _this_run: Tick,
    ) -> bool {
        true // Default: all entities in a matched archetype pass.
    }
}

/// Filter that requires the entity to have component T.
pub struct With<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for With<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        if let Some(id) = components.component_id::<T>() {
            archetype.contains(id)
        } else {
            false
        }
    }
}

/// Filter that requires the entity to NOT have component T.
pub struct Without<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for Without<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        if let Some(id) = components.component_id::<T>() {
            !archetype.contains(id)
        } else {
            true // If not registered, no entity has it.
        }
    }
}

/// Filter that matches entities whose component T was changed since last_run.
pub struct Changed<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for Changed<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        // Archetype must have the component.
        if let Some(id) = components.component_id::<T>() {
            archetype.contains(id)
        } else {
            false
        }
    }

    fn matches_entity(
        table: &Table,
        table_row: usize,
        components: &Components,
        last_run: Tick,
        this_run: Tick,
    ) -> bool {
        if let Some(id) = components.component_id::<T>() {
            if let Some(column) = table.get_column(id) {
                if let Some(ticks) = column.get_ticks(table_row) {
                    return ticks.is_changed(last_run, this_run);
                }
            }
        }
        false
    }
}

/// Filter that matches entities whose component T was added since last_run.
pub struct Added<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for Added<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        if let Some(id) = components.component_id::<T>() {
            archetype.contains(id)
        } else {
            false
        }
    }

    fn matches_entity(
        table: &Table,
        table_row: usize,
        components: &Components,
        last_run: Tick,
        this_run: Tick,
    ) -> bool {
        if let Some(id) = components.component_id::<T>() {
            if let Some(column) = table.get_column(id) {
                if let Some(ticks) = column.get_ticks(table_row) {
                    return ticks.is_added(last_run, this_run);
                }
            }
        }
        false
    }
}

/// No-op filter that matches everything.
impl QueryFilter for () {
    fn matches_archetype(_archetype: &Archetype, _components: &Components) -> bool {
        true
    }
}

// Implement QueryFilter for tuples of filters (AND logic).
macro_rules! impl_query_filter_tuple {
    ($($T:ident),+) => {
        impl<$($T: QueryFilter),+> QueryFilter for ($($T,)+) {
            fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
                $($T::matches_archetype(archetype, components))&&+
            }

            fn matches_entity(
                table: &Table,
                table_row: usize,
                components: &Components,
                last_run: Tick,
                this_run: Tick,
            ) -> bool {
                $($T::matches_entity(table, table_row, components, last_run, this_run))&&+
            }
        }
    };
}

impl_query_filter_tuple!(A);
impl_query_filter_tuple!(A, B);
impl_query_filter_tuple!(A, B, C);
impl_query_filter_tuple!(A, B, C, D);
