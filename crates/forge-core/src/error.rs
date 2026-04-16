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

    #[error("Project error: {0}")]
    Project(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("{0}")]
    Other(String),
}

impl ForgeError {
    /// Wrap any `std::error::Error` as an `AssetLoadFailed` error for the given path.
    pub fn asset_load_failed(
        path: impl Into<String>,
        source: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self::AssetLoadFailed {
            path: path.into(),
            source: Box::new(source),
        }
    }

    /// Wrap a display-able error as a `Scene` error with contextual message.
    pub fn scene(msg: impl std::fmt::Display) -> Self {
        Self::Scene(msg.to_string())
    }

    /// Wrap a display-able error as a `Serialization` error with contextual message.
    pub fn serialization(msg: impl std::fmt::Display) -> Self {
        Self::Serialization(msg.to_string())
    }

    /// Wrap a display-able error as a `Project` error with contextual message.
    pub fn project(msg: impl std::fmt::Display) -> Self {
        Self::Project(msg.to_string())
    }

    /// Wrap a display-able error as a `Validation` error with contextual message.
    pub fn validation(msg: impl std::fmt::Display) -> Self {
        Self::Validation(msg.to_string())
    }
}

/// Convenience type alias for Forge Engine results.
pub type ForgeResult<T> = Result<T, ForgeError>;
