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
        let table_row = self.tables[TableId(0).0].allocate_row();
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
        let table = &mut self.tables[table_id.0];
        let _table_row = table.allocate_row();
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
        let location = match self.entities.get_location(entity) {
            Some(loc) => loc,
            None => return false,
        };

        let archetype = self.archetypes.get_mut(location.archetype_id);
        let table_id = archetype.table_id();
        let row = location.table_row;

        // Remove all component data from the table.
        let table = &mut self.tables[table_id.0];
        for comp_id in archetype.components().clone() {
            if let Some(column) = table.get_column_mut(comp_id) {
                unsafe { column.swap_remove_and_drop(row) };
            }
        }
        table.decrement_len();

        // Remove entity from archetype (swap-remove).
        let moved_entity = archetype.swap_remove_entity(row);

        // Update the moved entity's location if one was swapped.
        if let Some(moved) = moved_entity {
            self.entities.set_location(
                moved,
                EntityLocation {
                    archetype_id: location.archetype_id,
                    table_row: row,
                },
            );
        }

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

    /// Gets an immutable reference to a component on an entity.
    pub fn get<T: Component>(&self, entity: Entity) -> Option<&T> {
        let comp_id = self.components.component_id::<T>()?;
        let location = self.entities.get_location(entity)?;
        let archetype = self.archetypes.get(location.archetype_id);
        if !archetype.contains(comp_id) {
            return None;
        }
        let table = &self.tables[archetype.table_id().0];
        let column = table.get_column(comp_id)?;
        let ptr = unsafe { column.get_data_unchecked(location.table_row) };
        Some(unsafe { &*(ptr as *const T) })
    }

    /// Gets a mutable reference to a component on an entity.
    pub fn get_mut<T: Component>(&mut self, entity: Entity) -> Option<&mut T> {
        let comp_id = self.components.component_id::<T>()?;
        let location = self.entities.get_location(entity)?;
        let archetype = self.archetypes.get(location.archetype_id);
        if !archetype.contains(comp_id) {
            return None;
        }
        let table_id = archetype.table_id();
        let table = &mut self.tables[table_id.0];
        let change_tick = self.change_tick;
        let column = table.get_column_mut(comp_id)?;
        if let Some(ticks) = column.get_ticks_mut(location.table_row) {
            ticks.set_changed(change_tick);
        }
        let ptr = unsafe { column.get_data_unchecked_mut(location.table_row) };
        Some(unsafe { &mut *(ptr as *mut T) })
    }

    /// Checks if an entity has a component of type T.
    pub fn has<T: Component>(&self, entity: Entity) -> bool {
        let comp_id = match self.components.component_id::<T>() {
            Some(id) => id,
            None => return false,
        };
        let location = match self.entities.get_location(entity) {
            Some(loc) => loc,
            None => return false,
        };
        self.archetypes.get(location.archetype_id).contains(comp_id)
    }

    /// Adds a component to an entity, moving it to a new archetype.
    pub fn insert<T: Component>(&mut self, entity: Entity, value: T) -> bool {
        let comp_id = self.components.register::<T>();
        let location = match self.entities.get_location(entity) {
            Some(loc) => loc,
            None => return false,
        };

        let old_archetype_id = location.archetype_id;
        let old_row = location.table_row;

        // Check if entity already has this component — just update it.
        {
            let archetype = self.archetypes.get(old_archetype_id);
            if archetype.contains(comp_id) {
                let table_id = archetype.table_id();
                let change_tick = self.change_tick;
                let table = &mut self.tables[table_id.0];
                let column = table.get_column_mut(comp_id).unwrap();
                unsafe {
                    column.replace(old_row, &value as *const T as *const u8, change_tick);
                }
                std::mem::forget(value);
                return true;
            }
        }

        // Build new component set.
        let mut new_components = self.archetypes.get(old_archetype_id).components().clone();
        new_components.insert(comp_id);

        let new_archetype_id = self.get_or_create_archetype(&new_components);

        // Move entity data from old archetype/table to new.
        self.move_entity(entity, old_archetype_id, old_row, new_archetype_id);

        // Now push the new component.
        let _new_location = self.entities.get_location(entity).unwrap();
        let new_table_id = self.archetypes.get(new_archetype_id).table_id();
        let table = &mut self.tables[new_table_id.0];
        let column = table.get_column_mut(comp_id).unwrap();
        let ticks = ComponentTicks::new(self.change_tick);
        unsafe { column.push(&value as *const T as *const u8, ticks) };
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

        // Extract the component value before moving.
        let old_table_id = archetype.table_id();
        let table = &mut self.tables[old_table_id.0];
        let column = table.get_column_mut(comp_id).unwrap();
        let mut value = std::mem::MaybeUninit::<T>::uninit();
        unsafe {
            column.swap_remove_and_forget(old_row, value.as_mut_ptr() as *mut u8);
        }
        table.decrement_len();

        // Build new component set without this component.
        let mut new_components = self.archetypes.get(old_archetype_id).components().clone();
        new_components.remove(&comp_id);

        let new_archetype_id = self.get_or_create_archetype(&new_components);

        // Move remaining components. We need to handle this carefully since we already
        // removed the component column for comp_id.
        self.move_entity_partial(entity, old_archetype_id, old_row, new_archetype_id, comp_id);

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
            self.resources.insert(Events::<T>::new());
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

    // ── Internal helpers ──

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
        let old_table_id = self.archetypes.get(old_archetype_id).table_id();
        let new_table_id = self.archetypes.get(new_archetype_id).table_id();
        let old_components = self.archetypes.get(old_archetype_id).components().clone();
        let new_components = self.archetypes.get(new_archetype_id).components().clone();

        // For each component in the old archetype that also exists in the new one, move data.
        let shared: Vec<ComponentId> = old_components
            .intersection(&new_components)
            .copied()
            .collect();

        // Allocate a row in the new table.
        let new_table = &mut self.tables[new_table_id.0];
        let new_row = new_table.allocate_row();

        // Move shared component data.
        for comp_id in &shared {
            let info = self.components.get_info(*comp_id).unwrap();
            let size = info.layout().size();
            let mut buf = vec![0u8; size.max(1)];

            // Remove from old table.
            let old_table = &mut self.tables[old_table_id.0];
            if let Some(column) = old_table.get_column_mut(*comp_id) {
                let ticks = unsafe { column.swap_remove_and_forget(old_row, buf.as_mut_ptr()) };
                // Push to new table.
                let new_table = &mut self.tables[new_table_id.0];
                if let Some(new_column) = new_table.get_column_mut(*comp_id) {
                    unsafe { new_column.push(buf.as_ptr(), ticks) };
                }
            }
        }

        // Drop components that exist in old but not in new.
        let removed: Vec<ComponentId> = old_components
            .difference(&new_components)
            .copied()
            .collect();
        for comp_id in &removed {
            let old_table = &mut self.tables[old_table_id.0];
            if let Some(column) = old_table.get_column_mut(*comp_id) {
                unsafe { column.swap_remove_and_drop(old_row) };
            }
        }

        let old_table = &mut self.tables[old_table_id.0];
        old_table.decrement_len();

        // Swap-remove entity from old archetype.
        let old_archetype = self.archetypes.get_mut(old_archetype_id);
        let moved_entity = old_archetype.swap_remove_entity(old_row);

        // Update the swapped entity's location.
        if let Some(moved) = moved_entity {
            self.entities.set_location(
                moved,
                EntityLocation {
                    archetype_id: old_archetype_id,
                    table_row: old_row,
                },
            );
        }

        // Add entity to new archetype.
        let new_archetype = self.archetypes.get_mut(new_archetype_id);
        let arch_row = new_archetype.push_entity(entity);
        debug_assert_eq!(arch_row, new_row);

        // Update entity location.
        self.entities.set_location(
            entity,
            EntityLocation {
                archetype_id: new_archetype_id,
                table_row: new_row,
            },
        );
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
        let old_table_id = self.archetypes.get(old_archetype_id).table_id();
        let new_table_id = self.archetypes.get(new_archetype_id).table_id();
        let old_components = self.archetypes.get(old_archetype_id).components().clone();
        let new_components = self.archetypes.get(new_archetype_id).components().clone();

        let shared: Vec<ComponentId> = old_components
            .intersection(&new_components)
            .copied()
            .filter(|id| *id != skip_component)
            .collect();

        // Allocate a row in the new table.
        let new_table = &mut self.tables[new_table_id.0];
        let new_row = new_table.allocate_row();

        // Move shared component data.
        for comp_id in &shared {
            let info = self.components.get_info(*comp_id).unwrap();
            let size = info.layout().size();
            let mut buf = vec![0u8; size.max(1)];

            let old_table = &mut self.tables[old_table_id.0];
            if let Some(column) = old_table.get_column_mut(*comp_id) {
                let ticks = unsafe { column.swap_remove_and_forget(old_row, buf.as_mut_ptr()) };
                let new_table = &mut self.tables[new_table_id.0];
                if let Some(new_column) = new_table.get_column_mut(*comp_id) {
                    unsafe { new_column.push(buf.as_ptr(), ticks) };
                }
            }
        }

        // The skip_component was already removed from the old table by the caller, so we
        // only need to handle swap-remove fallout for remaining old-only components.
        let removed: Vec<ComponentId> = old_components
            .difference(&new_components)
            .copied()
            .filter(|id| *id != skip_component)
            .collect();
        for comp_id in &removed {
            let old_table = &mut self.tables[old_table_id.0];
            if let Some(column) = old_table.get_column_mut(*comp_id) {
                unsafe { column.swap_remove_and_drop(old_row) };
            }
        }

        // Note: the caller already decremented old table len for the skip_component column.
        // But we need to account for the fact that we also swap-removed from shared columns.
        // Actually the old table len was only decremented once by the caller, but swap_remove_and_forget
        // on the shared columns also changed their individual column lens. The table len itself
        // was only decremented once. But each column now has the right len after swap_remove_and_forget.
        // The table's own len counter was decremented once by the caller (for the skip_component removal).
        // Since all other columns also had swap_remove_and_forget, their lens are now consistent
        // with the table's len. This is correct since all columns in the table should have the same len.

        // Swap-remove entity from old archetype.
        let old_archetype = self.archetypes.get_mut(old_archetype_id);
        let moved_entity = old_archetype.swap_remove_entity(old_row);

        if let Some(moved) = moved_entity {
            self.entities.set_location(
                moved,
                EntityLocation {
                    archetype_id: old_archetype_id,
                    table_row: old_row,
                },
            );
        }

        let new_archetype = self.archetypes.get_mut(new_archetype_id);
        let arch_row = new_archetype.push_entity(entity);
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

    #[derive(Debug, PartialEq, Clone)]
    struct Position {
        x: f32,
        y: f32,
    }
    impl Component for Position {}

    #[derive(Debug, PartialEq, Clone)]
    struct Velocity {
        dx: f32,
        dy: f32,
    }
    impl Component for Velocity {}

    #[derive(Debug, PartialEq)]
    struct Health(u32);
    impl Component for Health {}

    #[derive(Debug, PartialEq)]
    struct Marker;
    impl Component for Marker {}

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
}
