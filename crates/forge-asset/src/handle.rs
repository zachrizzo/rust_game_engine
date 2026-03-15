//! Asset handles and identifiers.

use std::any::TypeId;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicU64, Ordering};

/// A unique identifier for an asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AssetId(pub u64);

static NEXT_ASSET_ID: AtomicU64 = AtomicU64::new(1);

impl AssetId {
    /// Generate a new unique asset ID.
    pub fn new() -> Self {
        Self(NEXT_ASSET_ID.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for AssetId {
    fn default() -> Self {
        Self::new()
    }
}

/// A typed handle to a loaded asset.
#[derive(Debug)]
pub struct Handle<T: 'static> {
    pub id: AssetId,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Handle<T> {
    pub fn new(id: AssetId) -> Self {
        Self {
            id,
            _marker: PhantomData,
        }
    }

    /// Convert to an untyped handle.
    pub fn untyped(self) -> HandleUntyped {
        HandleUntyped {
            id: self.id,
            type_id: TypeId::of::<T>(),
        }
    }
}

impl<T: 'static> Clone for Handle<T> {
    fn clone(&self) -> Self {
        Self {
            id: self.id,
            _marker: PhantomData,
        }
    }
}

impl<T: 'static> Copy for Handle<T> {}

impl<T: 'static> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl<T: 'static> Eq for Handle<T> {}

impl<T: 'static> std::hash::Hash for Handle<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

/// A type-erased handle to a loaded asset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HandleUntyped {
    pub id: AssetId,
    pub type_id: TypeId,
}

impl HandleUntyped {
    /// Attempt to convert back to a typed handle.
    /// Returns `None` if the type doesn't match.
    pub fn typed<T: 'static>(self) -> Option<Handle<T>> {
        if self.type_id == TypeId::of::<T>() {
            Some(Handle::new(self.id))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_asset_id_unique() {
        let a = AssetId::new();
        let b = AssetId::new();
        assert_ne!(a, b);
    }

    #[test]
    fn test_handle_typed_untyped_roundtrip() {
        let handle: Handle<String> = Handle::new(AssetId::new());
        let untyped = handle.untyped();
        let back: Option<Handle<String>> = untyped.typed();
        assert!(back.is_some());
        assert_eq!(back.unwrap().id, handle.id);

        // Wrong type returns None
        let wrong: Option<Handle<u32>> = untyped.typed();
        assert!(wrong.is_none());
    }
}
