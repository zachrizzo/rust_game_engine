//! Type-erased resource storage.

use std::any::{Any, TypeId};
use std::collections::HashMap;

use crate::event::Events;

/// A unique resource, identified by its type.
/// Resources are singleton data accessible to systems (e.g., Time, Input state).
pub struct Resources {
    data: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
    event_updaters: HashMap<TypeId, fn(&mut (dyn Any + Send + Sync))>,
}

impl Resources {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
            event_updaters: HashMap::new(),
        }
    }

    /// Inserts a resource, replacing any existing resource of the same type.
    pub fn insert<T: Send + Sync + 'static>(&mut self, value: T) -> Option<T> {
        self.data
            .insert(TypeId::of::<T>(), Box::new(value))
            .and_then(|old| old.downcast::<T>().ok())
            .map(|b| *b)
    }

    /// Removes a resource.
    pub fn remove<T: Send + Sync + 'static>(&mut self) -> Option<T> {
        self.event_updaters.remove(&TypeId::of::<T>());
        self.data
            .remove(&TypeId::of::<T>())
            .and_then(|b| b.downcast::<T>().ok())
            .map(|b| *b)
    }

    /// Returns true if a resource of type T exists.
    pub fn contains<T: Send + Sync + 'static>(&self) -> bool {
        self.data.contains_key(&TypeId::of::<T>())
    }

    /// Gets an immutable reference to a resource.
    pub fn get<T: Send + Sync + 'static>(&self) -> Option<&T> {
        self.data
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref::<T>())
    }

    /// Gets a mutable reference to a resource.
    pub fn get_mut<T: Send + Sync + 'static>(&mut self) -> Option<&mut T> {
        self.data
            .get_mut(&TypeId::of::<T>())
            .and_then(|b| b.downcast_mut::<T>())
    }

    /// Inserts an event resource and records how to advance it at frame boundaries.
    pub fn insert_event<T: Send + Sync + 'static>(&mut self) -> Option<Events<T>> {
        let type_id = TypeId::of::<Events<T>>();
        self.event_updaters.insert(type_id, |resource| {
            if let Some(events) = resource.downcast_mut::<Events<T>>() {
                events.update();
            }
        });
        self.insert(Events::<T>::new())
    }

    /// Advances all registered event resources by one frame.
    pub fn update_events(&mut self) {
        for (type_id, resource) in &mut self.data {
            if let Some(update) = self.event_updaters.get(type_id) {
                update(resource.as_mut());
            }
        }
    }
}

impl Default for Resources {
    fn default() -> Self {
        Self::new()
    }
}

/// Immutable resource reference obtained from the World.
pub struct Res<'a, T: 'static> {
    value: &'a T,
}

impl<'a, T: 'static> Res<'a, T> {
    pub fn new(value: &'a T) -> Self {
        Self { value }
    }
}

impl<T: 'static> std::ops::Deref for Res<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        self.value
    }
}

/// Mutable resource reference obtained from the World.
pub struct ResMut<'a, T: 'static> {
    value: &'a mut T,
}

impl<'a, T: 'static> ResMut<'a, T> {
    pub fn new(value: &'a mut T) -> Self {
        Self { value }
    }
}

impl<T: 'static> std::ops::Deref for ResMut<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        self.value
    }
}

impl<T: 'static> std::ops::DerefMut for ResMut<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resource_insert_get_remove() {
        let mut resources = Resources::new();
        resources.insert(42u32);
        resources.insert("hello".to_string());

        assert_eq!(resources.get::<u32>(), Some(&42));
        assert_eq!(resources.get::<String>(), Some(&"hello".to_string()));
        assert!(resources.contains::<u32>());

        *resources.get_mut::<u32>().unwrap() = 100;
        assert_eq!(resources.get::<u32>(), Some(&100));

        let removed = resources.remove::<u32>();
        assert_eq!(removed, Some(100));
        assert!(!resources.contains::<u32>());
    }
}
