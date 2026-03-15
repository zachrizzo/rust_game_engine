//! WorldQuery trait and implementations for fetching component data.

use crate::component::{Component, ComponentId, Components};
use crate::entity::Entity;
use crate::storage::archetype::Archetype;
use crate::storage::table::Table;

/// Trait for types that can be fetched from the world as part of a query.
///
/// # Safety
/// Implementations must correctly describe their component access.
pub unsafe trait WorldQuery {
    /// The item returned for each matching entity.
    type Item<'w>;

    /// The per-archetype state needed to fetch items.
    type State;

    /// Returns the component IDs this query reads.
    fn read_component_ids(components: &Components) -> Vec<ComponentId>;

    /// Returns the component IDs this query writes.
    fn write_component_ids(components: &Components) -> Vec<ComponentId>;

    /// Returns true if this query matches the given archetype.
    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool;

    /// Initializes per-archetype fetch state.
    fn init_state(components: &Components) -> Self::State;

    /// Fetches the item for the entity at the given table row.
    ///
    /// # Safety
    /// - `table_row` must be valid.
    /// - The table must belong to a matching archetype.
    unsafe fn fetch<'w>(
        table: &'w Table,
        entity: Entity,
        table_row: usize,
        state: &Self::State,
    ) -> Self::Item<'w>;
}

unsafe impl<T: Component> WorldQuery for &T {
    type Item<'w> = &'w T;
    type State = Option<ComponentId>;

    fn read_component_ids(components: &Components) -> Vec<ComponentId> {
        components.component_id::<T>().into_iter().collect()
    }

    fn write_component_ids(_components: &Components) -> Vec<ComponentId> {
        Vec::new()
    }

    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        if let Some(id) = components.component_id::<T>() {
            archetype.contains(id)
        } else {
            false
        }
    }

    fn init_state(components: &Components) -> Self::State {
        components.component_id::<T>()
    }

    unsafe fn fetch<'w>(
        table: &'w Table,
        _entity: Entity,
        table_row: usize,
        state: &Self::State,
    ) -> Self::Item<'w> {
        let comp_id = state.unwrap();
        let column = table.get_column(comp_id).unwrap();
        let ptr = unsafe { column.get_data_unchecked(table_row) };
        unsafe { &*(ptr as *const T) }
    }
}

/// Fetch implementation for `&mut T` — mutable component access.
unsafe impl<T: Component> WorldQuery for &mut T {
    type Item<'w> = &'w mut T;
    type State = Option<ComponentId>;

    fn read_component_ids(_components: &Components) -> Vec<ComponentId> {
        Vec::new()
    }

    fn write_component_ids(components: &Components) -> Vec<ComponentId> {
        components.component_id::<T>().into_iter().collect()
    }

    fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
        if let Some(id) = components.component_id::<T>() {
            archetype.contains(id)
        } else {
            false
        }
    }

    fn init_state(components: &Components) -> Self::State {
        components.component_id::<T>()
    }

    unsafe fn fetch<'w>(
        table: &'w Table,
        _entity: Entity,
        table_row: usize,
        state: &Self::State,
    ) -> Self::Item<'w> {
        let comp_id = state.unwrap();
        let column = table.get_column(comp_id).unwrap();
        // SAFETY: We have exclusive world access when using &mut T queries.
        let ptr = unsafe { column.get_data_unchecked(table_row) } as *mut T;
        unsafe { &mut *ptr }
    }
}

/// Fetch implementation for `Option<&T>` — optional immutable component access.
unsafe impl<T: Component> WorldQuery for Option<&T> {
    type Item<'w> = Option<&'w T>;
    type State = Option<ComponentId>;

    fn read_component_ids(components: &Components) -> Vec<ComponentId> {
        components.component_id::<T>().into_iter().collect()
    }

    fn write_component_ids(_components: &Components) -> Vec<ComponentId> {
        Vec::new()
    }

    fn matches_archetype(_archetype: &Archetype, _components: &Components) -> bool {
        true // Optional queries always match.
    }

    fn init_state(components: &Components) -> Self::State {
        components.component_id::<T>()
    }

    unsafe fn fetch<'w>(
        table: &'w Table,
        _entity: Entity,
        table_row: usize,
        state: &Self::State,
    ) -> Self::Item<'w> {
        let comp_id = (*state)?;
        let column = table.get_column(comp_id)?;
        let ptr = unsafe { column.get_data_unchecked(table_row) };
        Some(unsafe { &*(ptr as *const T) })
    }
}

/// Fetch implementation for `Entity` — returns the entity id itself.
unsafe impl WorldQuery for Entity {
    type Item<'w> = Entity;
    type State = ();

    fn read_component_ids(_components: &Components) -> Vec<ComponentId> {
        Vec::new()
    }

    fn write_component_ids(_components: &Components) -> Vec<ComponentId> {
        Vec::new()
    }

    fn matches_archetype(_archetype: &Archetype, _components: &Components) -> bool {
        true
    }

    fn init_state(_components: &Components) -> Self::State {}

    unsafe fn fetch<'w>(
        _table: &'w Table,
        entity: Entity,
        _table_row: usize,
        _state: &Self::State,
    ) -> Self::Item<'w> {
        entity
    }
}

// Implement WorldQuery for tuples.
macro_rules! impl_world_query_tuple {
    ($($T:ident),+) => {
        unsafe impl<$($T: WorldQuery),+> WorldQuery for ($($T,)+) {
            type Item<'w> = ($($T::Item<'w>,)+);
            type State = ($($T::State,)+);

            fn read_component_ids(components: &Components) -> Vec<ComponentId> {
                let mut ids = Vec::new();
                $(ids.extend($T::read_component_ids(components));)+
                ids
            }

            fn write_component_ids(components: &Components) -> Vec<ComponentId> {
                let mut ids = Vec::new();
                $(ids.extend($T::write_component_ids(components));)+
                ids
            }

            fn matches_archetype(archetype: &Archetype, components: &Components) -> bool {
                $($T::matches_archetype(archetype, components))&&+
            }

            fn init_state(components: &Components) -> Self::State {
                ($($T::init_state(components),)+)
            }

            #[allow(non_snake_case)]
            unsafe fn fetch<'w>(
                table: &'w Table,
                entity: Entity,
                table_row: usize,
                state: &Self::State,
            ) -> Self::Item<'w> {
                let ($($T,)+) = state;
                unsafe { ($($T::fetch(table, entity, table_row, $T),)+) }
            }
        }
    };
}

impl_world_query_tuple!(A);
impl_world_query_tuple!(A, B);
impl_world_query_tuple!(A, B, C);
impl_world_query_tuple!(A, B, C, D);
impl_world_query_tuple!(A, B, C, D, E);
impl_world_query_tuple!(A, B, C, D, E, F);
impl_world_query_tuple!(A, B, C, D, E, F, G);
impl_world_query_tuple!(A, B, C, D, E, F, G, H);
