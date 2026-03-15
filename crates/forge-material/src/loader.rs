//! Material loading and saving (RON format).

use std::path::Path;

use tracing::debug;

use crate::types::MaterialDefinition;
use forge_core::{ForgeError, ForgeResult};

/// Load a material definition from a .material.ron file.
pub fn load_material(path: &Path) -> ForgeResult<MaterialDefinition> {
    let content = std::fs::read_to_string(path).map_err(|e| ForgeError::AssetLoadFailed {
        path: path.display().to_string(),
        source: Box::new(e),
    })?;

    load_material_from_str(&content)
}

/// Parse a material definition from a RON string.
pub fn load_material_from_str(ron_str: &str) -> ForgeResult<MaterialDefinition> {
    let material: MaterialDefinition = ron::from_str(ron_str)
        .map_err(|e| ForgeError::Serialization(format!("RON parse error: {e}")))?;

    debug!("Loaded material '{}'", material.name);
    Ok(material)
}

/// Save a material definition to a .material.ron file.
pub fn save_material(material: &MaterialDefinition, path: &Path) -> ForgeResult<()> {
    let ron_str = serialize_material(material)?;

    std::fs::write(path, &ron_str).map_err(|e| ForgeError::AssetLoadFailed {
        path: path.display().to_string(),
        source: Box::new(e),
    })?;

    debug!("Saved material '{}' to {}", material.name, path.display());
    Ok(())
}

/// Serialize a material definition to a pretty-printed RON string.
pub fn serialize_material(material: &MaterialDefinition) -> ForgeResult<String> {
    let config = ron::ser::PrettyConfig::default()
        .struct_names(true)
        .enumerate_arrays(false);

    ron::ser::to_string_pretty(material, config)
        .map_err(|e| ForgeError::Serialization(format!("RON serialize error: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::*;

    fn sample_material() -> MaterialDefinition {
        MaterialDefinition {
            name: "rusty_metal".to_string(),
            shader: ShaderRef::new("pbr_standard"),
            domain: MaterialDomain::Surface,
            blend_mode: BlendMode::Opaque,
            properties: MaterialProperties {
                base_color: PropertyValue::Texture(TextureRef::new("textures/rusty_basecolor.png")),
                metallic: PropertyValue::TextureWithFactor {
                    texture: TextureRef::new("textures/rusty_metallic.png"),
                    factor: 1.0,
                },
                roughness: PropertyValue::Constant(0.7),
                normal: Some(TextureRef {
                    path: "textures/rusty_normal.png".to_string(),
                    sampler: SamplerDescriptor {
                        address_mode_u: AddressMode::Repeat,
                        address_mode_v: AddressMode::Repeat,
                        mag_filter: FilterMode::Linear,
                        min_filter: FilterMode::Linear,
                        mipmap_filter: FilterMode::Linear,
                        max_anisotropy: 4,
                    },
                }),
                ao: PropertyValue::Texture(TextureRef::new("textures/rusty_ao.png")),
                emissive: PropertyValue::Constant([0.0, 0.0, 0.0]),
            },
        }
    }

    #[test]
    fn test_serialize_material_to_ron() {
        let material = sample_material();
        let ron_str = serialize_material(&material).unwrap();

        // Verify it contains expected content.
        assert!(ron_str.contains("rusty_metal"));
        assert!(ron_str.contains("pbr_standard"));
        assert!(ron_str.contains("textures/rusty_basecolor.png"));
    }

    #[test]
    fn test_round_trip_ron() {
        let original = sample_material();
        let ron_str = serialize_material(&original).unwrap();
        let deserialized = load_material_from_str(&ron_str).unwrap();
        assert_eq!(original, deserialized);
    }

    #[test]
    fn test_minimal_material_ron() {
        let ron_str = r#"
            MaterialDefinition(
                name: "simple",
                shader: ShaderRef(name: "pbr_standard"),
            )
        "#;
        let material = load_material_from_str(ron_str).unwrap();
        assert_eq!(material.name, "simple");
        assert_eq!(material.shader.name, "pbr_standard");
        assert_eq!(material.blend_mode, BlendMode::Opaque);
        assert_eq!(material.domain, MaterialDomain::Surface);
        // Default properties.
        assert_eq!(
            material.properties.base_color,
            PropertyValue::Constant([1.0, 1.0, 1.0, 1.0])
        );
    }

    #[test]
    fn test_save_and_load_file() {
        let material = sample_material();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.material.ron");

        save_material(&material, &path).unwrap();
        let loaded = load_material(&path).unwrap();
        assert_eq!(material, loaded);
    }

    #[test]
    fn test_all_blend_modes_serialize() {
        for mode in [
            BlendMode::Opaque,
            BlendMode::AlphaTest,
            BlendMode::Translucent,
            BlendMode::Additive,
        ] {
            let mut mat = MaterialDefinition::new("test", ShaderRef::new("shader"));
            mat.blend_mode = mode;
            let ron_str = serialize_material(&mat).unwrap();
            let loaded = load_material_from_str(&ron_str).unwrap();
            assert_eq!(loaded.blend_mode, mode);
        }
    }

    #[test]
    fn test_all_domains_serialize() {
        for domain in [
            MaterialDomain::Surface,
            MaterialDomain::PostProcess,
            MaterialDomain::Decal,
            MaterialDomain::UI,
            MaterialDomain::Particle,
        ] {
            let mut mat = MaterialDefinition::new("test", ShaderRef::new("shader"));
            mat.domain = domain;
            let ron_str = serialize_material(&mat).unwrap();
            let loaded = load_material_from_str(&ron_str).unwrap();
            assert_eq!(loaded.domain, domain);
        }
    }
}
