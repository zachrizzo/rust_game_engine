//! Shader permutation keys for feature-based variants.

use bitflags::bitflags;

bitflags! {
    /// Feature flags that define a shader permutation.
    ///
    /// Each combination of flags produces a distinct compiled shader variant
    /// via preprocessor defines injected into the WGSL source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct ShaderPermutationKey: u32 {
        const HAS_NORMAL_MAP         = 1 << 0;
        const HAS_METALLIC_TEXTURE   = 1 << 1;
        const HAS_ROUGHNESS_TEXTURE  = 1 << 2;
        const HAS_AO_TEXTURE         = 1 << 3;
        const HAS_EMISSIVE_TEXTURE   = 1 << 4;
        const HAS_VERTEX_COLORS      = 1 << 5;
        const HAS_SKINNING           = 1 << 6;
        const HAS_INSTANCING         = 1 << 7;
        const ALPHA_TEST             = 1 << 8;
        const DOUBLE_SIDED           = 1 << 9;
    }
}

impl ShaderPermutationKey {
    /// Generate WGSL preprocessor defines for this permutation.
    ///
    /// Returns lines like `const HAS_NORMAL_MAP: bool = true;` that can be
    /// prepended to a WGSL shader source.
    pub fn to_wgsl_defines(&self) -> String {
        let mut defines = String::new();
        for (flag, name) in Self::flag_names() {
            let value = self.contains(*flag);
            defines.push_str(&format!("const {name}: bool = {value};\n"));
        }
        defines
    }

    /// Returns all known flag/name pairs.
    fn flag_names() -> &'static [(ShaderPermutationKey, &'static str)] {
        &[
            (Self::HAS_NORMAL_MAP, "HAS_NORMAL_MAP"),
            (Self::HAS_METALLIC_TEXTURE, "HAS_METALLIC_TEXTURE"),
            (Self::HAS_ROUGHNESS_TEXTURE, "HAS_ROUGHNESS_TEXTURE"),
            (Self::HAS_AO_TEXTURE, "HAS_AO_TEXTURE"),
            (Self::HAS_EMISSIVE_TEXTURE, "HAS_EMISSIVE_TEXTURE"),
            (Self::HAS_VERTEX_COLORS, "HAS_VERTEX_COLORS"),
            (Self::HAS_SKINNING, "HAS_SKINNING"),
            (Self::HAS_INSTANCING, "HAS_INSTANCING"),
            (Self::ALPHA_TEST, "ALPHA_TEST"),
            (Self::DOUBLE_SIDED, "DOUBLE_SIDED"),
        ]
    }
}

impl Default for ShaderPermutationKey {
    fn default() -> Self {
        Self::empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_permutation_defines() {
        let key = ShaderPermutationKey::HAS_NORMAL_MAP | ShaderPermutationKey::ALPHA_TEST;
        let defines = key.to_wgsl_defines();
        assert!(defines.contains("const HAS_NORMAL_MAP: bool = true;"));
        assert!(defines.contains("const ALPHA_TEST: bool = true;"));
        assert!(defines.contains("const HAS_METALLIC_TEXTURE: bool = false;"));
    }

    #[test]
    fn test_empty_permutation() {
        let key = ShaderPermutationKey::empty();
        let defines = key.to_wgsl_defines();
        assert!(defines.contains("const HAS_NORMAL_MAP: bool = false;"));
    }
}
