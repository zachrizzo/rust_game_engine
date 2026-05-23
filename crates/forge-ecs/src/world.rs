//! The World — central container for all ECS data.

use std::collections::BTreeSet;

use crate::bundle::Bundle;
use crate::change_detection::{ComponentTicks, Tick};
use crate::component::{Component, ComponentId, Components};
use crate::entity::{Entities, Entity, EntityLocation};
use crate::event::Events;
use crate::resource::Resources;
use crate::storage::archetype::{ArchetypeId, Archetypes};
use crate::storage::table::{Table, TableId};

/// The World stores all entities, components, resources, and events.
pub struct World {
    pub(crate) entities: Entities,
    pub(crate) components: Components,
    pub(crate) archetypes: Archetypes,
    pub(crate) tables: Vec<Table>,
    pub(crate) resources: Resources,
    pub(crate) change_tick: Tick,
    pub(crate) last_change_tick: Tick,
}

impl World {
    pub fn new() -> Self {
        // Create the empty table (index 0) for the empty archetype.
        let empty_table = Table::new(0);
        Self {
            entities: Entities::new(),
            components: Components::new(),
            archetypes: Archetypes::new(),
            tables: vec![empty_table],
            resources: Resources::new(),
            change_tick: Tick::new(1),
            last_change_tick: Tick::new(0),
        }
    }

    /// Increments and returns the current change tick.
    pub fn increment_change_tick(&mut self) -> Tick {
        let tick = self.change_tick;
        self.change_tick = Tick::new(tick.get().wrapping_add(1));
        tick
    }

    /// Returns the current change tick.
    #[inline]
    pub fn change_tick(&self) -> Tick {
        self.change_tick
    }

    /// Returns the last change tick.
    #[inline]
    pub fn last_change_tick(&self) -> Tick {
        self.last_change_tick
    }

    /// Sets the last change tick (typically done at frame boundaries).
    pub fn set_last_change_tick(&mut self, tick: Tick) {
        self.last_change_tick = tick;
    }

    // ── Entity management ──

    /// Spawns a new empty entity (in the empty archetype).
    pub fn spawn_empty(&mut self) -> Entity {
        let entity = self.entities.alloc();
        let archetype = self.archetypes.get_mut(ArchetypeId::EMPTY);
        let row = archetype.push_entity(entity);
        let table_row = self.table_mut(TableId(0)).allocate_row();
        debug_assert_eq!(row, table_row);
        self.entities.set_location(
            entity,
            EntityLocation {
                archetype_id: ArchetypeId::EMPTY,
                table_row,
            },
        );
        entity
    }

    /// Spawns a new entity with the given bundle of components.
    pub fn spawn<B: Bundle>(&mut self, bundle: B) -> Entity {
        let entity = self.entities.alloc();
        let component_ids = B::register_components(&mut self.components);
        let component_set: BTreeSet<ComponentId> = component_ids.iter().copied().collect();

        let archetype_id = self.get_or_create_archetype(&component_set);
        let table_id = self.archetypes.get(archetype_id).table_id();

        // Allocate a row in the archetype and table.
        let archetype = self.archetypes.get_mut(archetype_id);
        let row = archetype.push_entity(entity);
        let _table_row = self.table_mut(table_id).allocate_row();
        debug_assert_eq!(row, _table_row);

        // Write component data into the table.
        let change_tick = self.change_tick;
        let ticks = ComponentTicks::new(change_tick);

        bundle.write_components(&component_ids, &mut |comp_id, ptr| {
            let table = &mut self.tables[table_id.0];
            if let Some(column) = table.get_column_mut(comp_id) {
                unsafe { column.push(ptr, ticks) };
            }
        });

        self.entities.set_location(
            entity,
            EntityLocation {
                archetype_id,
                table_row: row,
            },
        );

        entity
    }

    /// Despawns an entity, removing it and all its components.
    pub fn despawn(&mut self, entity: Entity) -> bool {
        let Some(location) = self.entities.get_location(entity) else {
            return false;
        };

        let row = location.table_row;

        // Gather archetype metadata before taking mutable borrows.
        let archetype = self.archetypes.get(location.archetype_id);
        let table_id = archetype.table_id();
        let components = archetype.components().clone();

        // Remove all component data from the table.
        let table = self.table_mut(table_id);
        for comp_id in components {
            if let Some(column) = table.get_column_mut(comp_id) {
                unsafe { column.swap_remove_and_drop(row) };
            }
        }
        table.decrement_len();

        // Remove entity from archetype and update the swapped entity's location.
        self.swap_remove_and_update_location(location.archetype_id, row);

        self.entities.free(entity);
        true
    }

    /// Returns true if the entity is alive.
    #[inline]
    pub fn is_alive(&self, entity: Entity) -> bool {
        self.entities.is_alive(entity)
    }

    /// Returns the number of alive entities.
    #[inline]
    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    // ── Component access ──

    /// Registers a component type, returning its ComponentId.
    pub fn register_component<T: Component>(&mut self) -> ComponentId {
        self.components.register::<T>()
    }

    /// Gets the ComponentId for a type, if registered.
    pub fn component_id<T: Component>(&self) -> Option<ComponentId> {
        self.components.component_id::<T>()
    }

    /// Resolves the component ID, entity location, and table ID for a
    /// (component type, entity) pair, returning `None` if the component is
    /// unregistered, the entity is dead, or the archetype does not contain
    /// the component. This eliminates the repeated lookup chain in `get`,
    /// `get_mut`, and `has`.
    fn resolve_entity_component<T: Component>(
        &self,
        entity: Entity,
    ) -> Option<(ComponentId, EntityLocation, TableId)> {
        let comp_id = self.components.component_id::<T>()?;
        let location = self.entities.get_location(entity)?;
        let archetype = self.archetypes.get(location.archetype_id);
        if !archetype.contains(comp_id) {
            return None;
        }
        Some((comp_id, location, archetype.table_id()))
    }

    /// Gets an immutable reference to a component on an entity.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        let (comp_id, location, table_id) = self.resolve_entity_component::<T>(entity)?;
        let column = self.table(table_id).get_column(comp_id)?;
        let ptr = unsafe { column.get_data_unchecked(location.table_row) };
        Some(unsafe { &*(ptr as *const T) })
    }

    /// Gets a mutable reference to a component on an entity.
    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        let (comp_id, location, table_id) = self.resolve_entity_component::<T>(entity)?;
        let change_tick = self.change_tick;
        let column = self.table_mut(table_id).get_column_mut(comp_id)?;
        if let Some(ticks) = column.get_ticks_mut(location.table_row) {
            ticks.set_changed(change_tick);
        }
        let ptr = unsafe { column.get_data_unchecked_mut(location.table_row) };
        Some(unsafe { &mut *(ptr as *mut T) })
    }

    /// Checks if an entity has a component of type T.
    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        self.resolve_entity_component::<T>(entity).is_some()
    }

    /// Adds a component to an entity, moving it to a new archetype.
    pub fn insert<T: Component>(&mut self, entity: Entity, value: T) -> bool {
        let comp_id = self.components.register::<T>();
        let Some(location) = self.entities.get_location(entity) else {
            return false;
        };
        let old_archetype_id = location.archetype_id;
        let old_row = location.table_row;
        let value_ptr = &value as *const T as *const u8;

        // Fast path: entity already has the component — replace in place.
        let old_archetype = self.archetypes.get(old_archetype_id);
        if old_archetype.contains(comp_id) {
            let table_id = old_archetype.table_id();
            let change_tick = self.change_tick;
            let column = self.table_mut(table_id).get_column_mut(comp_id).unwrap();
            // SAFETY: the column stores values of type `T` (it was registered
            // for `comp_id`), `value_ptr` is a valid `T`, and `old_row` is in
            // bounds since the entity's location points there.
            unsafe { column.replace(old_row, value_ptr, change_tick) };
            std::mem::forget(value);
            return true;
        }

        // Slow path: move the entity into a new archetype that includes `T`.
        let new_archetype_id = self.archetype_with_added(old_archetype_id, comp_id);
        self.move_entity(entity, old_archetype_id, old_row, new_archetype_id);

        let new_table_id = self.archetypes.get(new_archetype_id).table_id();
        let ticks = ComponentTicks::new(self.change_tick);
        let column = self
            .table_mut(new_table_id)
            .get_column_mut(comp_id)
            .unwrap();
        // SAFETY: same as above — the column was just created/sized for type `T`.
        unsafe { column.push(value_ptr, ticks) };
        std::mem::forget(value);
        true
    }

    /// Removes a component from an entity, moving it to a new archetype.
    pub fn remove<T: Component>(&mut self, entity: Entity) -> Option<T> {
        let comp_id = self.components.component_id::<T>()?;
        let location = self.entities.get_location(entity)?;
        let old_archetype_id = location.archetype_id;
        let old_row = location.table_row;

        let archetype = self.archetypes.get(old_archetype_id);
        if !archetype.contains(comp_id) {
            return None;
        }
        let old_table_id = archetype.table_id();

        // Extract the component value before moving the entity.
        let mut value = std::mem::MaybeUninit::<T>::uninit();
        let table = self.table_mut(old_table_id);
        let column = table.get_column_mut(comp_id).unwrap();
        // SAFETY: the column stores values of type `T`; `value` is a valid
        // destination of size `T`; `old_row` is in bounds for the entity.
        unsafe { column.swap_remove_and_forget(old_row, value.as_mut_ptr() as *mut u8) };
        table.decrement_len();

        // Move the remaining components. `move_entity_partial` skips `comp_id`
        // since we just removed it above (and decremented the old table's len).
        let new_archetype_id = self.archetype_with_removed(old_archetype_id, comp_id);
        self.move_entity_partial(entity, old_archetype_id, old_row, new_archetype_id, comp_id);

        // SAFETY: the swap-remove above wrote a valid `T` into `value`.
        Some(unsafe { value.assume_init() })
    }

    // ── Resource management ──

    /// Inserts a resource.
    pub fn insert_resource<T: Send + Sync + 'static>(&mut self, value: T) {
        self.resources.insert(value);
    }

    /// Removes a resource.
    pub fn remove_resource<T: Send + Sync + 'static>(&mut self) -> Option<T> {
        self.resources.remove::<T>()
    }

    /// Gets an immutable reference to a resource.
    pub fn resource<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.resources.get::<T>()
    }

    /// Gets a mutable reference to a resource.
    pub fn resource_mut<T: Send + Sync + 'static>(&mut self) -> Option<&mut T> {
        self.resources.get_mut::<T>()
    }

    /// Returns true if the world contains a resource of type T.
    pub fn has_resource<T: Send + Sync + 'static>(&self) -> bool {
        self.resources.contains::<T>()
    }

    // ── Event management ──

    /// Registers an event type and inserts its Events<T> resource.
    pub fn add_event<T: Send + Sync + 'static>(&mut self) {
        if !self.resources.contains::<Events<T>>() {
            self.resources.insert_event::<T>();
        }
    }

    /// Sends an event.
    pub fn send_event<T: Send + Sync + 'static>(&mut self, event: T) {
        if let Some(events) = self.resources.get_mut::<Events<T>>() {
            events.send(event);
        }
    }

    /// Gets the Events resource for reading.
    pub fn events<T: Send + Sync + 'static>(&self) -> Option<&Events<T>> {
        self.resources.get::<Events<T>>()
    }

    /// Gets the Events resource for writing.
    pub fn events_mut<T: Send + Sync + 'static>(&mut self) -> Option<&mut Events<T>> {
        self.resources.get_mut::<Events<T>>()
    }

    /// Advances all registered event buffers by one frame.
    pub fn update_events(&mut self) {
        self.resources.update_events();
    }

    // ── Internal helpers ──

    /// Returns a shared reference to the table for the given `TableId`.
    #[inline]
    fn table(&self, id: TableId) -> &Table {
        &self.tables[id.0]
    }

    /// Returns a mutable reference to the table for the given `TableId`.
    #[inline]
    fn table_mut(&mut self, id: TableId) -> &mut Table {
        &mut self.tables[id.0]
    }

    /// Swap-removes an entity from an archetype and, if another entity was
    /// moved into the vacated slot, updates that entity's stored location.
    /// This pattern is shared by `despawn` and `move_entity_inner`.
    fn swap_remove_and_update_location(&mut self, archetype_id: ArchetypeId, row: usize) {
        let moved_entity = self
            .archetypes
            .get_mut(archetype_id)
            .swap_remove_entity(row);
        if let Some(moved) = moved_entity {
            self.entities.set_location(
                moved,
                EntityLocation {
                    archetype_id,
                    table_row: row,
                },
            );
        }
    }

    /// Derives a new archetype from an existing one by adding `comp_id`.
    fn archetype_with_added(
        &mut self,
        old_archetype_id: ArchetypeId,
        comp_id: ComponentId,
    ) -> ArchetypeId {
        self.archetype_edited(old_archetype_id, |components| {
            components.insert(comp_id);
        })
    }

    /// Derives a new archetype from an existing one by removing `comp_id`.
    fn archetype_with_removed(
        &mut self,
        old_archetype_id: ArchetypeId,
        comp_id: ComponentId,
    ) -> ArchetypeId {
        self.archetype_edited(old_archetype_id, |components| {
            components.remove(&comp_id);
        })
    }

    /// Clones the old archetype's component set, applies `edit`, and resolves
    /// the resulting archetype (creating it if needed).
    fn archetype_edited(
        &mut self,
        old_archetype_id: ArchetypeId,
        edit: impl FnOnce(&mut BTreeSet<ComponentId>),
    ) -> ArchetypeId {
        let mut components = self.archetypes.get(old_archetype_id).components().clone();
        edit(&mut components);
        self.get_or_create_archetype(&components)
    }

    /// Gets or creates an archetype for the given component set, including its table.
    fn get_or_create_archetype(&mut self, components: &BTreeSet<ComponentId>) -> ArchetypeId {
        if let Some(id) = self.archetypes.find(components) {
            return id;
        }

        // Create a new table for this archetype.
        let table_id = TableId(self.tables.len());
        let mut table = Table::new(4);

        // Add columns for each component.
        for &comp_id in components {
            if let Some(info) = self.components.get_info(comp_id) {
                unsafe {
                    table.add_column(comp_id, info.layout(), info.drop_fn());
                }
            }
        }

        self.tables.push(table);
        let (archetype_id, _) = self.archetypes.get_or_create(components, table_id);
        archetype_id
    }

    /// Moves an entity from one archetype to another, copying all shared component data.
    fn move_entity(
        &mut self,
        entity: Entity,
        old_archetype_id: ArchetypeId,
        old_row: usize,
        new_archetype_id: ArchetypeId,
    ) {
        self.move_entity_inner(entity, old_archetype_id, old_row, new_archetype_id, None);
    }

    /// Moves an entity, skipping a specific component that was already removed.
    fn move_entity_partial(
        &mut self,
        entity: Entity,
        old_archetype_id: ArchetypeId,
        old_row: usize,
        new_archetype_id: ArchetypeId,
        skip_component: ComponentId,
    ) {
        self.move_entity_inner(
            entity,
            old_archetype_id,
            old_row,
            new_archetype_id,
            Some(skip_component),
        );
    }

    /// Shared implementation for moving an entity between archetypes.
    ///
    /// When `skip_component` is `Some`, that component is excluded from both the
    /// shared-data transfer and the old-only cleanup (the caller has already
    /// handled it, e.g., during `remove`). When `None`, all components are
    /// processed and the old table length is decremented here.
    fn move_entity_inner(
        &mut self,
        entity: Entity,
        old_archetype_id: ArchetypeId,
        old_row: usize,
        new_archetype_id: ArchetypeId,
        skip_component: Option<ComponentId>,
    ) {
        let old_table_id = self.archetypes.get(old_archetype_id).table_id();
        let new_table_id = self.archetypes.get(new_archetype_id).table_id();
        let old_components = self.archetypes.get(old_archetype_id).components().clone();
        let new_components = self.archetypes.get(new_archetype_id).components().clone();

        let keep = |id: &&ComponentId| skip_component != Some(**id);

        // Allocate a row in the new table.
        let new_row = self.table_mut(new_table_id).allocate_row();

        // Move shared component data from old table to new table.
        let shared: Vec<ComponentId> = old_components
            .intersection(&new_components)
            .filter(keep)
            .copied()
            .collect();
        for comp_id in shared {
            let info = self.components.get_info(comp_id).unwrap();
            let mut buf = vec![0u8; info.layout().size().max(1)];

            let old_column = self.tables[old_table_id.0].get_column_mut(comp_id).unwrap();
            // SAFETY: `comp_id` came from `old_components`, so the column
            // exists; `old_row` is the entity's row; `buf` is sized for the
            // component's layout.
            let ticks = unsafe { old_column.swap_remove_and_forget(old_row, buf.as_mut_ptr()) };
            if let Some(new_column) = self.tables[new_table_id.0].get_column_mut(comp_id) {
                // SAFETY: `buf` now holds a valid component value just moved
                // out of the old column; the new column stores the same type.
                unsafe { new_column.push(buf.as_ptr(), ticks) };
            }
        }

        // Drop components that exist in old but not in new.
        let removed: Vec<ComponentId> = old_components
            .difference(&new_components)
            .filter(keep)
            .copied()
            .collect();
        for comp_id in removed {
            if let Some(column) = self.tables[old_table_id.0].get_column_mut(comp_id) {
                // SAFETY: `comp_id` came from `old_components`; `old_row` is
                // the entity's row.
                unsafe { column.swap_remove_and_drop(old_row) };
            }
        }

        // Only decrement the old table len when the caller has not already
        // done so. When `skip_component` is `Some`, the caller's earlier
        // swap-remove already accounted for that row.
        if skip_component.is_none() {
            self.table_mut(old_table_id).decrement_len();
        }

        // Swap-remove entity from old archetype, fixing up the moved entity.
        self.swap_remove_and_update_location(old_archetype_id, old_row);

        // Push entity into the new archetype and record its location.
        let arch_row = self
            .archetypes
            .get_mut(new_archetype_id)
            .push_entity(entity);
        debug_assert_eq!(arch_row, new_row);
        self.entities.set_location(
            entity,
            EntityLocation {
                archetype_id: new_archetype_id,
                table_row: new_row,
            },
        );
    }

    // ── Public access to internals (for query system) ──

    #[inline]
    pub fn entities(&self) -> &Entities {
        &self.entities
    }

    #[inline]
    pub fn components(&self) -> &Components {
        &self.components
    }

    #[inline]
    pub fn components_mut(&mut self) -> &mut Components {
        &mut self.components
    }

    #[inline]
    pub fn archetypes(&self) -> &Archetypes {
        &self.archetypes
    }

    #[inline]
    pub fn tables(&self) -> &[Table] {
        &self.tables
    }

    #[inline]
    pub fn tables_mut(&mut self) -> &mut Vec<Table> {
        &mut self.tables
    }

    #[inline]
    pub fn resources(&self) -> &Resources {
        &self.resources
    }

    #[inline]
    pub fn resources_mut(&mut self) -> &mut Resources {
        &mut self.resources
    }
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::{QueryState, With, Without};
    use crate::test_utils::{Health, Marker, Position, Velocity};

    #[test]
    fn test_spawn_and_get() {
        let mut world = World::new();
        let e = world.spawn((Position { x: 1.0, y: 2.0 }, Velocity { dx: 3.0, dy: 4.0 }));

        assert!(world.is_alive(e));
        assert_eq!(world.entity_count(), 1);

        let pos = world.get::<Position>(e).unwrap();
        assert_eq!(pos.x, 1.0);
        assert_eq!(pos.y, 2.0);

        let vel = world.get::<Velocity>(e).unwrap();
        assert_eq!(vel.dx, 3.0);
        assert_eq!(vel.dy, 4.0);
    }

    #[test]
    fn test_spawn_single_component() {
        let mut world = World::new();
        let e = world.spawn(Health(100));
        assert_eq!(world.get::<Health>(e).unwrap().0, 100);
    }

    #[test]
    fn test_get_mut() {
        let mut world = World::new();
        let e = world.spawn(Position { x: 0.0, y: 0.0 });

        {
            let pos = world.get_mut::<Position>(e).unwrap();
            pos.x = 10.0;
            pos.y = 20.0;
        }

        let pos = world.get::<Position>(e).unwrap();
        assert_eq!(pos.x, 10.0);
        assert_eq!(pos.y, 20.0);
    }

    #[test]
    fn test_despawn() {
        let mut world = World::new();
        let e1 = world.spawn(Position { x: 1.0, y: 1.0 });
        let e2 = world.spawn(Position { x: 2.0, y: 2.0 });
        assert_eq!(world.entity_count(), 2);

        assert!(world.despawn(e1));
        assert!(!world.is_alive(e1));
        assert!(world.is_alive(e2));
        assert_eq!(world.entity_count(), 1);

        // The surviving entity's data should still be accessible.
        let pos = world.get::<Position>(e2).unwrap();
        assert_eq!(pos.x, 2.0);
    }

    #[test]
    fn test_has_component() {
        let mut world = World::new();
        let e = world.spawn(Position { x: 0.0, y: 0.0 });
        assert!(world.has::<Position>(e));
        assert!(!world.has::<Velocity>(e));
    }

    #[test]
    fn test_insert_component() {
        let mut world = World::new();
        let e = world.spawn(Position { x: 1.0, y: 2.0 });
        assert!(!world.has::<Velocity>(e));

        world.insert(e, Velocity { dx: 5.0, dy: 6.0 });
        assert!(world.has::<Velocity>(e));
        assert!(world.has::<Position>(e));

        let vel = world.get::<Velocity>(e).unwrap();
        assert_eq!(vel.dx, 5.0);
        let pos = world.get::<Position>(e).unwrap();
        assert_eq!(pos.x, 1.0);
    }

    #[test]
    fn test_remove_component() {
        let mut world = World::new();
        let e = world.spawn((Position { x: 1.0, y: 2.0 }, Velocity { dx: 3.0, dy: 4.0 }));

        let removed = world.remove::<Velocity>(e);
        assert_eq!(removed, Some(Velocity { dx: 3.0, dy: 4.0 }));
        assert!(!world.has::<Velocity>(e));
        assert!(world.has::<Position>(e));

        let pos = world.get::<Position>(e).unwrap();
        assert_eq!(pos.x, 1.0);
    }

    #[test]
    fn test_resources() {
        let mut world = World::new();
        world.insert_resource(42u32);
        assert_eq!(world.resource::<u32>(), Some(&42));
        *world.resource_mut::<u32>().unwrap() = 100;
        assert_eq!(world.resource::<u32>(), Some(&100));
    }

    #[test]
    fn test_multiple_entities_same_archetype() {
        let mut world = World::new();
        let e1 = world.spawn(Position { x: 1.0, y: 1.0 });
        let e2 = world.spawn(Position { x: 2.0, y: 2.0 });
        let e3 = world.spawn(Position { x: 3.0, y: 3.0 });

        assert_eq!(world.get::<Position>(e1).unwrap().x, 1.0);
        assert_eq!(world.get::<Position>(e2).unwrap().x, 2.0);
        assert_eq!(world.get::<Position>(e3).unwrap().x, 3.0);

        // Despawn middle entity.
        world.despawn(e2);
        assert_eq!(world.entity_count(), 2);
        assert_eq!(world.get::<Position>(e1).unwrap().x, 1.0);
        assert_eq!(world.get::<Position>(e3).unwrap().x, 3.0);
    }

    #[test]
    fn test_spawn_despawn_reuse() {
        let mut world = World::new();
        let e1 = world.spawn(Health(100));
        let idx = e1.index();
        world.despawn(e1);

        let e2 = world.spawn(Health(200));
        assert_eq!(e2.index(), idx); // reused slot
        assert_eq!(e2.generation(), 1); // incremented generation
        assert_eq!(world.get::<Health>(e2).unwrap().0, 200);
    }

    #[test]
    fn test_query_basic() {
        let mut world = World::new();
        world.spawn((Position { x: 1.0, y: 2.0 }, Velocity { dx: 10.0, dy: 20.0 }));
        world.spawn(Position { x: 3.0, y: 4.0 }); // no velocity
        world.spawn((Position { x: 5.0, y: 6.0 }, Velocity { dx: 50.0, dy: 60.0 }));

        // Query for entities with both Position and Velocity.
        let mut query = QueryState::<(&Position, &Velocity)>::new(&world);
        let results = query.collect(&world);
        assert_eq!(results.len(), 2);

        let xs: Vec<f32> = results.iter().map(|(p, _)| p.x).collect();
        assert!(xs.contains(&1.0));
        assert!(xs.contains(&5.0));
    }

    #[test]
    fn test_query_single_component() {
        let mut world = World::new();
        world.spawn(Position { x: 1.0, y: 2.0 });
        world.spawn(Position { x: 3.0, y: 4.0 });
        world.spawn(Health(100)); // different archetype

        let mut query = QueryState::<&Position>::new(&world);
        assert_eq!(query.count(&world), 2);
    }

    #[test]
    fn test_query_entity_id() {
        let mut world = World::new();
        let e1 = world.spawn(Position { x: 1.0, y: 2.0 });
        let e2 = world.spawn(Position { x: 3.0, y: 4.0 });

        let mut query = QueryState::<(Entity, &Position)>::new(&world);
        let results = query.collect(&world);
        assert_eq!(results.len(), 2);

        let entities: Vec<Entity> = results.iter().map(|(e, _)| *e).collect();
        assert!(entities.contains(&e1));
        assert!(entities.contains(&e2));
    }

    #[test]
    fn test_query_with_filter() {
        let mut world = World::new();
        world.spawn((Position { x: 1.0, y: 2.0 }, Marker));
        world.spawn(Position { x: 3.0, y: 4.0 }); // no marker
        world.spawn((Position { x: 5.0, y: 6.0 }, Marker));

        let mut query = QueryState::<&Position, With<Marker>>::new(&world);
        assert_eq!(query.count(&world), 2);
    }

    #[test]
    fn test_query_without_filter() {
        let mut world = World::new();
        world.spawn((Position { x: 1.0, y: 2.0 }, Velocity { dx: 10.0, dy: 20.0 }));
        world.spawn(Position { x: 3.0, y: 4.0 });
        world.spawn((Position { x: 5.0, y: 6.0 }, Velocity { dx: 50.0, dy: 60.0 }));

        let mut query = QueryState::<&Position, Without<Velocity>>::new(&world);
        let results = query.collect(&world);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].x, 3.0);
    }

    #[test]
    fn test_query_optional() {
        let mut world = World::new();
        world.spawn((Position { x: 1.0, y: 2.0 }, Velocity { dx: 10.0, dy: 20.0 }));
        world.spawn(Position { x: 3.0, y: 4.0 });

        let mut query = QueryState::<(&Position, Option<&Velocity>)>::new(&world);
        let results = query.collect(&world);
        assert_eq!(results.len(), 2);

        let with_vel: Vec<_> = results.iter().filter(|(_, v)| v.is_some()).collect();
        assert_eq!(with_vel.len(), 1);
        assert_eq!(with_vel[0].0.x, 1.0);
    }

    #[test]
    fn test_query_for_each() {
        let mut world = World::new();
        world.spawn(Health(10));
        world.spawn(Health(20));
        world.spawn(Health(30));

        let mut query = QueryState::<&Health>::new(&world);
        let mut sum = 0u32;
        query.for_each(&world, |h| sum += h.0);
        assert_eq!(sum, 60);
    }

    #[test]
    fn test_spawn_empty_tracks_empty_table_row() {
        let mut world = World::new();
        let entity = world.spawn_empty();

        assert!(world.despawn(entity));
        assert_eq!(world.entity_count(), 0);
    }

    #[test]
    fn test_spawn_empty_insert_component() {
        let mut world = World::new();
        let entity = world.spawn_empty();

        assert!(world.insert(entity, Health(7)));
        assert_eq!(world.get::<Health>(entity).unwrap().0, 7);
    }

    #[test]
    fn test_query_refreshes_fetch_state_when_component_registers_late() {
        let mut world = World::new();
        let mut query = QueryState::<&Health>::new(&world);

        world.spawn(Health(99));

        let results = query.collect(&world);
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].0, 99);
    }

    #[test]
    #[should_panic(expected = "duplicate mutable access")]
    fn test_query_rejects_duplicate_mutable_access() {
        let mut world = World::new();
        world.spawn(Position { x: 1.0, y: 2.0 });

        let _ = QueryState::<(&mut Position, &mut Position)>::new(&world);
    }

    #[test]
    fn test_mutable_query_updates_component_ticks() {
        let mut world = World::new();
        let entity = world.spawn(Health(1));
        let expected_tick = world.change_tick();

        let mut query = QueryState::<&mut Health>::new(&world);
        query.for_each_mut(&mut world, |health| {
            health.0 += 1;
        });

        let comp_id = world.component_id::<Health>().unwrap();
        let location = world.entities.get_location(entity).unwrap();
        let archetype = world.archetypes.get(location.archetype_id);
        let table = &world.tables[archetype.table_id().0];
        let column = table.get_column(comp_id).unwrap();

        assert_eq!(
            column.get_ticks(location.table_row).unwrap().changed,
            expected_tick
        );
        assert_eq!(world.get::<Health>(entity).unwrap().0, 2);
    }

    #[test]
    fn test_events_integration() {
        let mut world = World::new();
        world.add_event::<String>();
        world.send_event("hello".to_string());
        world.send_event("world".to_string());

        let events = world.events::<String>().unwrap();
        let all: Vec<_> = events.iter().collect();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], "hello");
        assert_eq!(all[1], "world");
    }

    #[test]
    fn update_events_advances_registered_event_buffers() {
        let mut world = World::new();
        world.add_event::<String>();
        world.send_event("hello".to_string());

        world.update_events();
        let events = world.events::<String>().unwrap();
        assert_eq!(
            events.iter().collect::<Vec<_>>(),
            vec![&"hello".to_string()]
        );

        world.update_events();
        assert!(
            world.events::<String>().unwrap().is_empty(),
            "events should expire after one additional update"
        );
    }
}
