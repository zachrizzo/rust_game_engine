//! Forge Engine atmosphere (sky, fog, water, volumetrics).

pub mod common;
pub mod fog;
pub mod sky;
pub mod water;

// DRY Fix #10: Macro that generates the boilerplate ECS Component wrapper
// for a config struct. FogComponent, WaterComponent, and SkyComponent all
// follow the identical pattern: a struct with a single `config` field, a
// `Component` impl, a `Default` that delegates to the config's `Default`,
// and a `new()` constructor. This macro eliminates the copy-paste.
macro_rules! atmosphere_component {
    (
        $(#[$meta:meta])*
        $vis:vis struct $name:ident {
            config_type: $cfg:ty,
        }
    ) => {
        $(#[$meta])*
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
