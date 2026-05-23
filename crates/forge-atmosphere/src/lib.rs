//! Forge Engine atmosphere (sky, fog, water, volumetrics).

pub mod common;
pub mod fog;
pub mod sky;
pub mod water;

/// Generates the ECS `Component` wrapper for an atmosphere config struct.
///
/// `FogComponent`, `WaterComponent`, and `SkyComponent` all follow the same
/// pattern: a single `config` field, a `Component` impl, and a `Default` /
/// `new()` that delegate to the config's `Default`.
macro_rules! atmosphere_component {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            config_type: $cfg:ty,
        }
    ) => {
        $(#[$meta])*
        #[derive(Clone)]
        $vis struct $name {
            pub config: $cfg,
        }

        impl forge_ecs::Component for $name {}

        impl $name {
            /// Create a new component with default configuration.
            pub fn new() -> Self {
                Self {
                    config: <$cfg>::default(),
                }
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::new()
            }
        }
    };
}

pub(crate) use atmosphere_component;

#[cfg(test)]
pub(crate) mod test_utils;
