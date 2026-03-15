//! Material types — definitions, properties, and enums.

use serde::{Deserialize, Serialize};

/// Reference to a shader by name.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ShaderRef {
    pub name: String,
}

impl ShaderRef {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// Reference to a texture asset by path.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TextureRef {
    pub path: String,
    #[serde(default)]
    pub sampler: SamplerDescriptor,
}

impl TextureRef {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            sampler: SamplerDescriptor::default(),
        }
    }
}

/// Sampler descriptor for texture sampling behavior.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SamplerDescriptor {
    pub address_mode_u: AddressMode,
    pub address_mode_v: AddressMode,
    pub mag_filter: FilterMode,
    pub min_filter: FilterMode,
    pub mipmap_filter: FilterMode,
    pub max_anisotropy: u8,
}

impl Default for SamplerDescriptor {
    fn default() -> Self {
        Self {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            max_anisotropy: 1,
        }
    }
}

/// Texture address mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AddressMode {
    ClampToEdge,
    Repeat,
    MirrorRepeat,
}

/// Texture filter mode.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum FilterMode {
    Nearest,
    Linear,
}

/// A material property value that can be a constant, a texture, or a texture with a factor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum PropertyValue<T> {
    Constant(T),
    Texture(TextureRef),
    TextureWithFactor { texture: TextureRef, factor: T },
}

impl<T: Default> Default for PropertyValue<T> {
    fn default() -> Self {
        Self::Constant(T::default())
    }
}

/// Blend mode for materials.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum BlendMode {
    Opaque,
    AlphaTest,
    Translucent,
    Additive,
}

impl Default for BlendMode {
    fn default() -> Self {
        Self::Opaque
    }
}

/// Material domain — determines which rendering pass this material belongs to.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MaterialDomain {
    Surface,
    PostProcess,
    Decal,
    UI,
    Particle,
}

impl Default for MaterialDomain {
    fn default() -> Self {
        Self::Surface
    }
}

/// PBR material properties.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaterialProperties {
    #[serde(default = "default_base_color")]
    pub base_color: PropertyValue<[f32; 4]>,
    #[serde(default = "default_metallic")]
    pub metallic: PropertyValue<f32>,
    #[serde(default = "default_roughness")]
    pub roughness: PropertyValue<f32>,
    #[serde(default)]
    pub normal: Option<TextureRef>,
    #[serde(default = "default_ao")]
    pub ao: PropertyValue<f32>,
    #[serde(default = "default_emissive")]
    pub emissive: PropertyValue<[f32; 3]>,
}

fn default_base_color() -> PropertyValue<[f32; 4]> {
    PropertyValue::Constant([1.0, 1.0, 1.0, 1.0])
}

fn default_metallic() -> PropertyValue<f32> {
    PropertyValue::Constant(0.0)
}

fn default_roughness() -> PropertyValue<f32> {
    PropertyValue::Constant(0.5)
}

fn default_ao() -> PropertyValue<f32> {
    PropertyValue::Constant(1.0)
}

fn default_emissive() -> PropertyValue<[f32; 3]> {
    PropertyValue::Constant([0.0, 0.0, 0.0])
}

impl Default for MaterialProperties {
    fn default() -> Self {
        Self {
            base_color: default_base_color(),
            metallic: default_metallic(),
            roughness: default_roughness(),
            normal: None,
            ao: default_ao(),
            emissive: default_emissive(),
        }
    }
}

/// A complete material definition, serializable to/from RON.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MaterialDefinition {
    pub name: String,
    pub shader: ShaderRef,
    #[serde(default)]
    pub domain: MaterialDomain,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub properties: MaterialProperties,
}

impl MaterialDefinition {
    /// Create a new material definition with default PBR properties.
    pub fn new(name: impl Into<String>, shader: ShaderRef) -> Self {
        Self {
            name: name.into(),
            shader,
            domain: MaterialDomain::default(),
            blend_mode: BlendMode::default(),
            properties: MaterialProperties::default(),
        }
    }
}
