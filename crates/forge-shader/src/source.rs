//! Shader source representation.

use std::path::PathBuf;

/// A shader source with its WGSL text and optional file origin.
#[derive(Debug, Clone)]
pub struct ShaderSource {
    /// The WGSL source code.
    pub source: String,
    /// The file path this shader was loaded from, if any.
    pub path: Option<PathBuf>,
    /// A human-readable label for this shader.
    pub label: String,
}

impl ShaderSource {
    /// Create a shader source from a WGSL string.
    pub fn from_wgsl(label: impl Into<String>, source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            path: None,
            label: label.into(),
        }
    }

    /// Create a shader source from a file path and its content.
    pub fn from_file(path: PathBuf, source: String) -> Self {
        let label = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "unnamed".to_string());
        Self {
            source,
            path: Some(path),
            label,
        }
    }
}
