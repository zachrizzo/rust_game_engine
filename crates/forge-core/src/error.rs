//! Engine-wide error types.

use thiserror::Error;

/// The main error type for Forge Engine.
#[derive(Error, Debug)]
pub enum ForgeError {
    #[error("Asset not found: {0}")]
    AssetNotFound(String),

    #[error("Asset loading failed: {path}: {source}")]
    AssetLoadFailed {
        path: String,
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    #[error("Scene error: {0}")]
    Scene(String),

    #[error("Render error: {0}")]
    Render(String),

    #[error("Script error: {0}")]
    Script(String),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Other(String),
}

/// Convenience type alias for Forge Engine results.
pub type ForgeResult<T> = Result<T, ForgeError>;
