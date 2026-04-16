//! Query filters: With, Without, Changed, Added.

use std::marker::PhantomData;

use crate::change_detection::Tick;
use crate::component::{Component, ComponentId, Components};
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

// ── Shared helpers for filter implementations ──

/// Returns true if the archetype contains the given component type.
/// Used by With, Changed, Added, and the WorldQuery impls for &T / &mut T.
#[inline]
pub(crate) fn archetype_contains_component<T: Component>(
    archetype: &Archetype,
    components: &Components,
) -> bool {
    components
        .component_id::<T>()
        .is_some_and(|id| archetype.contains(id))
}

/// Checks a per-entity tick condition for a component column.
/// The `check` closure receives the ticks for the row and returns whether the
/// entity passes the filter.
fn check_entity_ticks(
    table: &Table,
    table_row: usize,
    comp_id: ComponentId,
    check: impl FnOnce(&crate::change_detection::ComponentTicks) -> bool,
) -> bool {
    table
        .get_column(comp_id)
        .and_then(|col| col.get_ticks(table_row))
        .is_some_and(check)
}

/// Filter that requires the entity to have component T.
pub struct With<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for With<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        archetype_contains_component::<T>(archetype, components)
    }
}

/// Filter that requires the entity to NOT have component T.
pub struct Without<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for Without<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        components
            .component_id::<T>()
            .is_none_or(|id| !archetype.contains(id))
    }
}

/// Filter that matches entities whose component T was changed since last_run.
pub struct Changed<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for Changed<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        archetype_contains_component::<T>(archetype, components)
    }

    fn matches_entity(
        table: &Table,
        table_row: usize,
        components: &Components,
        last_run: Tick,
        this_run: Tick,
    ) -> bool {
        components.component_id::<T>().is_some_and(|id| {
            check_entity_ticks(table, table_row, id, |ticks| {
                ticks.is_changed(last_run, this_run)
            })
        })
    }
}

/// Filter that matches entities whose component T was added since last_run.
pub struct Added<T: Component>(PhantomData<T>);

impl<T: Component> QueryFilter for Added<T> {
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        archetype_contains_component::<T>(archetype, components)
    }

    fn matches_entity(
        table: &Table,
        table_row: usize,
        components: &Components,
        last_run: Tick,
        this_run: Tick,
    ) -> bool {
        components.component_id::<T>().is_some_and(|id| {
            check_entity_ticks(table, table_row, id, |ticks| {
                ticks.is_added(last_run, this_run)
            })
        })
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
