//! Forge Engine PBR material system.
//!
//! Provides material definitions with PBR properties, serializable to/from
//! RON format (.material.ron files).

pub mod loader;
pub mod types;

pub use loader::{load_material, load_material_from_str, save_material, serialize_material};
pub use types::{
    AddressMode, BlendMode, FilterMode, MaterialDefinition, MaterialDomain, MaterialProperties,
    PropertyValue, SamplerDescriptor, ShaderRef, TextureRef,
};
