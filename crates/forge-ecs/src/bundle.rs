//! Bundles — groups of components that can be spawned together.

use std::any::TypeId;

use crate::component::{Component, ComponentId, Components};

/// A bundle is a group of components that can be added to an entity at once.
///
/// Implemented via a macro for tuples, but can also be implemented manually.
pub trait Bundle: Send + Sync + 'static {
    /// Returns the component type IDs in this bundle.
    fn component_type_ids() -> Vec<TypeId>;

    /// Registers all component types in this bundle, returning their ComponentIds.
    fn register_components(components: &mut Components) -> Vec<ComponentId>;

    /// Writes the bundle's component data into the provided closure.
    /// The closure is called once per component with (ComponentId, *const u8).
    fn write_components(self, ids: &[ComponentId], func: &mut dyn FnMut(ComponentId, *const u8));
}

// Implement Bundle for individual components.
impl<T: Component> Bundle for T {
    fn component_type_ids() -> Vec<TypeId> {
        vec![TypeId::of::<T>()]
    }

    fn register_components(components: &mut Components) -> Vec<ComponentId> {
        vec![components.register::<T>()]
    }

    fn write_components(self, ids: &[ComponentId], func: &mut dyn FnMut(ComponentId, *const u8)) {
        let ptr = &self as *const T as *const u8;
        func(ids[0], ptr);
        std::mem::forget(self);
    }
}

// Implement Bundle for tuples of components.
macro_rules! impl_bundle_for_tuple {
    ($($T:ident),+) => {
        impl<$($T: Component),+> Bundle for ($($T,)+) {
            fn component_type_ids() -> Vec<TypeId> {
                vec![$(TypeId::of::<$T>()),+]
            }

            fn register_components(components: &mut Components) -> Vec<ComponentId> {
                vec![$(components.register::<$T>()),+]
            }

            #[allow(non_snake_case)]
            fn write_components(self, ids: &[ComponentId], func: &mut dyn FnMut(ComponentId, *const u8)) {
                let ($($T,)+) = self;
                let mut _idx = 0;
                $(
                    let ptr = &$T as *const $T as *const u8;
                    func(ids[_idx], ptr);
                    std::mem::forget($T);
                    _idx += 1;
                )+
            }
        }
    };
}

impl_bundle_for_tuple!(A);
impl_bundle_for_tuple!(A, B);
impl_bundle_for_tuple!(A, B, C);
impl_bundle_for_tuple!(A, B, C, D);
impl_bundle_for_tuple!(A, B, C, D, E);
impl_bundle_for_tuple!(A, B, C, D, E, F);
impl_bundle_for_tuple!(A, B, C, D, E, F, G);
impl_bundle_for_tuple!(A, B, C, D, E, F, G, H);
impl_bundle_for_tuple!(A, B, C, D, E, F, G, H, I);
impl_bundle_for_tuple!(A, B, C, D, E, F, G, H, I, J);
impl_bundle_for_tuple!(A, B, C, D, E, F, G, H, I, J, K);
impl_bundle_for_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
