//! Project manifest loading and canonical path resolution.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{ForgeError, ForgeResult};

const DEFAULT_SCENE_PATH: &str = "scenes/main.scene.ron";
const DEFAULT_OUTPUT_NAME: &str = "forge-game";

fn default_engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn default_scene_path() -> String {
    DEFAULT_SCENE_PATH.to_string()
}

fn deserialize_optional_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OptionalString {
        String(String),
        Option(Option<String>),
    }

    Ok(match OptionalString::deserialize(deserializer)? {
        OptionalString::String(value) => Some(value),
        OptionalString::Option(value) => value,
    })
}

/// Public project manifest stored in `project.ron`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectConfig {
    pub name: String,
    pub version: String,
    #[serde(default = "default_engine_version")]
    pub engine_version: String,
    #[serde(default = "default_scene_path")]
    pub default_scene: String,
    #[serde(default, deserialize_with = "deserialize_optional_string")]
    pub output_name: Option<String>,
}

impl ProjectConfig {
    /// Return a filesystem-safe output name, falling back to the project name.
    pub fn resolved_output_name(&self) -> String {
        sanitize_output_name(self.output_name.as_deref().unwrap_or(&self.name))
    }
}

/// A loaded Forge project rooted at a project directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForgeProject {
    root: PathBuf,
    manifest_path: PathBuf,
    config: ProjectConfig,
}

impl ForgeProject {
    /// Load a Forge project from a project root directory containing `project.ron`.
    pub fn load(project_root: impl AsRef<Path>) -> ForgeResult<Self> {
        let root = project_root.as_ref();
        if !root.exists() {
            return Err(ForgeError::project(format!(
                "Project directory not found: {}",
                root.display()
            )));
        }

        let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let manifest_path = root.join("project.ron");
        let contents = std::fs::read_to_string(&manifest_path).map_err(|error| {
            ForgeError::project(format!(
                "Failed to read project manifest {}: {}",
                manifest_path.display(),
                error
            ))
        })?;
        let config: ProjectConfig = ron::from_str(&contents).map_err(|error| {
            ForgeError::project(format!(
                "Failed to parse project manifest {}: {}",
                manifest_path.display(),
                error
            ))
        })?;

        let project = Self {
            root,
            manifest_path,
            config,
        };
        project.validate()?;
        Ok(project)
    }

    /// Return the canonical project root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Return the path to `project.ron`.
    pub fn manifest_path(&self) -> &Path {
        &self.manifest_path
    }

    /// Return the loaded project configuration.
    pub fn config(&self) -> &ProjectConfig {
        &self.config
    }

    /// Resolve a project-relative path against the project root.
    pub fn resolve_path(&self, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        }
    }

    /// Resolve the default scene path from the project manifest.
    pub fn default_scene_path(&self) -> PathBuf {
        self.resolve_path(Path::new(&self.config.default_scene))
    }

    /// Resolve the package output directory for `forge build`.
    pub fn build_output_dir(&self) -> PathBuf {
        self.root
            .join("build")
            .join("native")
            .join(self.config.resolved_output_name())
    }

    /// Return the resolved output name for packaging.
    pub fn output_name(&self) -> String {
        self.config.resolved_output_name()
    }

    /// Validate the project manifest and the golden-path on-disk layout.
    pub fn validate(&self) -> ForgeResult<()> {
        if self.config.name.trim().is_empty() {
            return Err(ForgeError::validation("Project name cannot be empty"));
        }
        if self.config.version.trim().is_empty() {
            return Err(ForgeError::validation("Project version cannot be empty"));
        }
        if self.config.default_scene.trim().is_empty() {
            return Err(ForgeError::validation(
                "Project default_scene cannot be empty",
            ));
        }

        let default_scene = Path::new(&self.config.default_scene);
        if default_scene.is_absolute() {
            return Err(ForgeError::validation(
                "Project default_scene must be relative to the project root",
            ));
        }

        let output_name = self.output_name();
        if output_name.is_empty() {
            return Err(ForgeError::validation(
                "Project output_name must resolve to a non-empty value",
            ));
        }

        let default_scene_path = self.default_scene_path();
        if !default_scene_path.is_file() {
            return Err(ForgeError::validation(format!(
                "Project default scene not found: {}",
                default_scene_path.display()
            )));
        }

        Ok(())
    }
}

fn sanitize_output_name(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut last_was_separator = false;

    for ch in value.chars() {
        let mapped = match ch {
            'a'..='z' | '0'..='9' | '_' | '-' => Some(ch),
            'A'..='Z' => Some(ch.to_ascii_lowercase()),
            _ if ch.is_ascii_whitespace() => Some('-'),
            _ => None,
        };

        let Some(mapped) = mapped else {
            continue;
        };

        if matches!(mapped, '-' | '_') {
            if output.is_empty() || last_was_separator {
                continue;
            }
            last_was_separator = true;
        } else {
            last_was_separator = false;
        }

        output.push(mapped);
    }

    while output.ends_with('-') || output.ends_with('_') {
        output.pop();
    }

    if output.is_empty() {
        DEFAULT_OUTPUT_NAME.to_string()
    } else {
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("forge_project_{label}_{nanos}"))
    }

    #[test]
    fn load_project_resolves_default_scene_and_output_name() {
        let dir = unique_temp_dir("load");
        std::fs::create_dir_all(dir.join("scenes")).unwrap();
        std::fs::write(dir.join("scenes/main.scene.ron"), "Scene(entities: [])").unwrap();
        std::fs::write(
            dir.join("project.ron"),
            r#"(
    name: "My Cool Game",
    version: "0.1.0",
    engine_version: "0.1.0",
    default_scene: "scenes/main.scene.ron",
)
"#,
        )
        .unwrap();

        let project = ForgeProject::load(&dir).unwrap();
        assert_eq!(project.config().name, "My Cool Game");
        assert!(
            project
                .default_scene_path()
                .ends_with("scenes/main.scene.ron")
        );
        assert_eq!(project.output_name(), "my-cool-game");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn explicit_output_name_wins() {
        let dir = unique_temp_dir("output");
        std::fs::create_dir_all(dir.join("scenes")).unwrap();
        std::fs::write(dir.join("scenes/main.scene.ron"), "Scene(entities: [])").unwrap();
        std::fs::write(
            dir.join("project.ron"),
            r#"(
    name: "My Game",
    version: "0.1.0",
    default_scene: "scenes/main.scene.ron",
    output_name: "ForgeLauncher",
)
"#,
        )
        .unwrap();

        let project = ForgeProject::load(&dir).unwrap();
        assert_eq!(project.output_name(), "forgelauncher");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn missing_default_scene_is_rejected() {
        let dir = unique_temp_dir("missing_scene");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("project.ron"),
            r#"(
    name: "Broken",
    version: "0.1.0",
    default_scene: "scenes/main.scene.ron",
)
"#,
        )
        .unwrap();

        let error = ForgeProject::load(&dir).unwrap_err();
        assert!(error.to_string().contains("default scene"));

        let _ = std::fs::remove_dir_all(dir);
    }
}
