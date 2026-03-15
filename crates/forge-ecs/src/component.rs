//! Component trait and registry.

use std::alloc::Layout;
use std::any::TypeId;
use std::collections::HashMap;

/// Marker trait for ECS components. Components must be `Send + Sync + 'static`.
pub trait Component: Send + Sync + 'static {}

/// How a component is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageType {
    /// Column-based storage in archetype tables (default, cache-friendly for iteration).
    Table,
    /// Sparse set storage (fast add/remove, slower iteration).
    SparseSet,
}

impl Default for StorageType {
    fn default() -> Self {
        StorageType::Table
    }
}

/// A unique identifier for a component type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ComponentId(pub(crate) usize);

impl ComponentId {
    #[inline]
    pub fn index(self) -> usize {
        self.0
    }
}

/// Metadata about a registered component.
#[derive(Debug, Clone)]
pub struct ComponentInfo {
    id: ComponentId,
    name: String,
    type_id: Option<TypeId>,
    layout: Layout,
    storage_type: StorageType,
    drop_fn: Option<unsafe fn(*mut u8)>,
}

impl ComponentInfo {
    #[inline]
    pub fn id(&self) -> ComponentId {
        self.id
    }

    #[inline]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[inline]
    pub fn type_id(&self) -> Option<TypeId> {
        self.type_id
    }

    #[inline]
    pub fn layout(&self) -> Layout {
        self.layout
    }

    #[inline]
    pub fn storage_type(&self) -> StorageType {
        self.storage_type
    }

    #[inline]
    pub fn drop_fn(&self) -> Option<unsafe fn(*mut u8)> {
        self.drop_fn
    }
}

/// Registry of all component types.
pub struct Components {
    components: Vec<ComponentInfo>,
    type_id_to_component_id: HashMap<TypeId, ComponentId>,
}

impl Components {
    pub fn new() -> Self {
        Self {
            components: Vec::new(),
            type_id_to_component_id: HashMap::new(),
        }
    }

    /// Registers a component type, returning its `ComponentId`.
    /// If the type is already registered, returns the existing id.
    pub fn register<T: Component>(&mut self) -> ComponentId {
        self.register_with_storage::<T>(StorageType::Table)
    }

    /// Registers a component type with a specific storage type.
    pub fn register_with_storage<T: Component>(
        &mut self,
        storage_type: StorageType,
    ) -> ComponentId {
        let type_id = TypeId::of::<T>();
        if let Some(&id) = self.type_id_to_component_id.get(&type_id) {
            return id;
        }

        let id = ComponentId(self.components.len());

        let drop_fn: Option<unsafe fn(*mut u8)> = if std::mem::needs_drop::<T>() {
            Some(|ptr: *mut u8| unsafe { std::ptr::drop_in_place(ptr as *mut T) })
        } else {
            None
        };

        let info = ComponentInfo {
            id,
            name: std::any::type_name::<T>().to_string(),
            type_id: Some(type_id),
            layout: Layout::new::<T>(),
            storage_type,
            drop_fn,
        };

        self.components.push(info);
        self.type_id_to_component_id.insert(type_id, id);
        id
    }

    /// Gets the ComponentId for a Rust type, if registered.
    pub fn get_id(&self, type_id: TypeId) -> Option<ComponentId> {
        self.type_id_to_component_id.get(&type_id).copied()
    }

    /// Gets the ComponentId for a component type T.
    pub fn component_id<T: Component>(&self) -> Option<ComponentId> {
        self.get_id(TypeId::of::<T>())
    }

    /// Gets component info by id.
    pub fn get_info(&self, id: ComponentId) -> Option<&ComponentInfo> {
        self.components.get(id.0)
    }

    /// Returns the total number of registered components.
    pub fn len(&self) -> usize {
        self.components.len()
    }

    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }
}

impl Default for Components {
    fn default() -> Self {
        Self::new()
    }
}
