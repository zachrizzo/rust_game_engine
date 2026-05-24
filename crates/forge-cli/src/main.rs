//! Forge Engine CLI — project management and development tool.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use forge_core::{ForgeProject, ProjectConfig};

#[derive(Parser)]
#[command(
    name = "forge",
    about = "Forge Engine CLI — create, build, and run game projects",
    version
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Create a new Forge Engine project.
    ///
    /// The positional argument is the destination path (e.g. `/tmp/my-game` or
    /// `./projects/my_game`). The Rust crate name is derived from the last path
    /// component: lowercased, with non-alphanumeric characters replaced by `_`,
    /// and a leading `_` prepended if the result starts with a digit.
    New {
        /// Destination path for the new project (the last component becomes the
        /// crate name in Cargo.toml)
        path: PathBuf,
        /// Starter template to use: default, fps, tps, rts
        #[arg(long, default_value = "default")]
        template: String,
    },

    /// Run the game project
    Run {
        /// Path to the project directory
        #[arg(short, long, default_value = ".")]
        project: PathBuf,
        /// Scene file to load on startup
        #[arg(short, long)]
        scene: Option<String>,
    },

    /// Open the editor
    Editor {
        /// Path to the project directory
        #[arg(short, long, default_value = ".")]
        project: PathBuf,
    },

    /// Build and package the project for the current native desktop platform
    Build {
        /// Path to the project directory
        #[arg(short, long, default_value = ".")]
        project: PathBuf,
        /// Target platform
        #[arg(short, long, default_value = "native")]
        target: String,
    },

    /// Scene file utilities
    Scene {
        #[command(subcommand)]
        command: SceneCommands,
    },

    /// MCP server for AI agent integration
    Mcp {
        #[command(subcommand)]
        command: McpCommands,
    },

    /// Asset pipeline utilities
    Asset {
        #[command(subcommand)]
        command: AssetCommands,
    },

    /// Play a scene file directly (no project required)
    Play {
        /// Path to the .scene.ron file to play
        scene: PathBuf,
        /// Run without a window (headless loop)
        #[arg(long)]
        headless: bool,
    },
}

#[derive(Subcommand)]
enum SceneCommands {
    /// List all .scene.ron files in a directory
    List {
        /// Directory to search (defaults to current directory)
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Inspect a scene file — parse and pretty-print its entities
    Inspect {
        /// Path to the .scene.ron file
        path: PathBuf,
    },
    /// Create a new empty scene file
    New {
        /// Path for the new scene file
        path: PathBuf,
    },
}

#[derive(Subcommand)]
enum McpCommands {
    /// Start the headless MCP server on stdio for a Forge project
    Start {
        /// Path to the project directory
        #[arg(short, long, default_value = ".")]
        project: PathBuf,
    },
}

#[derive(Subcommand)]
enum AssetCommands {
    /// List all assets in the project
    List {
        /// Path to the assets directory
        #[arg(short, long, default_value = "assets")]
        path: PathBuf,
    },
    /// Watch assets directory for changes
    Watch {
        /// Path to the assets directory
        #[arg(short, long, default_value = "assets")]
        path: PathBuf,
    },
}

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();

    match cli.command {
        Some(Commands::New { path, template }) => cmd_new(&path, &template)?,
        Some(Commands::Run { project, scene }) => cmd_run(&project, scene.as_deref())?,
        Some(Commands::Editor { project }) => cmd_editor(&project)?,
        Some(Commands::Build { project, target }) => cmd_build(&project, &target)?,
        Some(Commands::Scene { command }) => match command {
            SceneCommands::List { path } => cmd_scene_list(&path)?,
            SceneCommands::Inspect { path } => cmd_scene_inspect(&path)?,
            SceneCommands::New { path } => cmd_scene_new(&path)?,
        },
        Some(Commands::Mcp { command }) => match command {
            McpCommands::Start { project } => cmd_mcp_start(&project)?,
        },
        Some(Commands::Asset { command }) => match command {
            AssetCommands::List { path } => cmd_asset_list(&path)?,
            AssetCommands::Watch { path } => cmd_asset_watch(&path)?,
        },
        Some(Commands::Play { scene, headless }) => cmd_play(&scene, headless)?,
        None => {
            println!("Forge Engine v{}", env!("CARGO_PKG_VERSION"));
            println!("An AI-first Rust game engine.");
            println!();
            println!("Use --help for available commands.");
        }
    }

    Ok(())
}

struct EmbeddedTemplateFile {
    path: &'static str,
    contents: &'static str,
}

const EMBEDDED_TEMPLATE_FILES: &[EmbeddedTemplateFile] = &[
    EmbeddedTemplateFile {
        path: "CLAUDE.md",
        contents: include_str!("../../../templates/default/CLAUDE.md"),
    },
    EmbeddedTemplateFile {
        path: "project.ron",
        contents: include_str!("../../../templates/default/project.ron"),
    },
    EmbeddedTemplateFile {
        path: "prefabs/player.prefab.ron",
        contents: include_str!("../../../templates/default/prefabs/player.prefab.ron"),
    },
    EmbeddedTemplateFile {
        path: "scenes/main.scene.ron",
        contents: include_str!("../../../templates/default/scenes/main.scene.ron"),
    },
    EmbeddedTemplateFile {
        path: "scripts/hello.rhai",
        contents: include_str!("../../../templates/default/scripts/hello.rhai"),
    },
    EmbeddedTemplateFile {
        path: "scripts/player.rhai",
        contents: include_str!("../../../templates/default/scripts/player.rhai"),
    },
];

// ── forge new ──

/// Available starter templates (besides "default").
const AVAILABLE_TEMPLATES: &[&str] = &["default", "fps", "tps", "rts"];

/// Resolve a user-facing template alias to the directory name under `templates/`.
fn resolve_template_dir(template: &str) -> Option<&'static str> {
    match template {
        "default" => Some("default"),
        "fps" | "first_person" => Some("first_person"),
        "tps" | "third_person" => Some("third_person"),
        "rts" => Some("rts"),
        _ => None,
    }
}

/// Derive a valid Rust crate name from a filesystem path.
///
/// Takes the last path component, lowercases it, replaces every character that
/// is not `[a-z0-9_]` with `_`, and prepends `_` if the result starts with a
/// digit (Rust identifiers may not start with a digit).
///
/// Examples:
/// - `/tmp/My-Game`  -> `my_game`
/// - `/tmp/123start` -> `_123start`
/// - `/tmp/foo/bar`  -> `bar`
pub fn derive_crate_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("forge_game");
    let mut name: String = raw
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' | '_' => c,
            'A'..='Z' => c.to_ascii_lowercase(),
            _ => '_',
        })
        .collect();
    if name.is_empty() || name.chars().next().unwrap().is_ascii_digit() {
        name.insert(0, '_');
    }
    name
}

/// Rewrite `path = "../../crates/..."` entries in a Cargo.toml string to use
/// absolute paths pointing into the engine repository root.
///
/// The replacement targets the literal string `"../../crates` (including the
/// opening double-quote) so that comments referencing the same path are not
/// accidentally modified.
///
/// A `[workspace]` table is appended at the end so the scaffolded project opts
/// out of inheriting the engine's workspace when placed inside the repo tree.
pub fn rewrite_cargo_toml_paths(cargo_toml_text: &str, engine_root: &Path) -> String {
    // Canonicalize so macOS /private symlinks resolve consistently.
    let canonical_root = engine_root
        .canonicalize()
        .unwrap_or_else(|_| engine_root.to_path_buf());

    let needle = "\"../../crates";
    let replacement = format!("\"{}/crates", canonical_root.display());
    let mut result = cargo_toml_text.replace(needle, &replacement);

    // Append [workspace] to opt out of the parent workspace.
    result.push_str("\n[workspace]\n");
    result
}

/// Creates a new project at `project_path`.
///
/// The crate name is derived from the last component of `project_path`; see
/// [`derive_crate_name`] for the sanitisation rules.
pub fn cmd_new(project_path: &Path, template: &str) -> Result<()> {
    let template_dir_name = resolve_template_dir(template).ok_or_else(|| {
        anyhow::anyhow!(
            "Unknown template '{}'. Available templates: {}",
            template,
            AVAILABLE_TEMPLATES.join(", ")
        )
    })?;

    let crate_name = derive_crate_name(project_path);

    if project_path.exists() {
        let mut entries = std::fs::read_dir(project_path)?;
        if entries.next().transpose()?.is_some() {
            anyhow::bail!(
                "Project directory already exists and is not empty: {}",
                project_path.display()
            );
        }
    }

    println!(
        "Creating new Forge Engine project: {} (crate: {}, template: {})",
        project_path.display(),
        crate_name,
        template
    );
    std::fs::create_dir_all(project_path)?;
    copy_template(&crate_name, project_path, template_dir_name)?;
    let project = ForgeProject::load(project_path)
        .map_err(|error| anyhow::anyhow!("Template project validation failed: {}", error))?;

    println!("Project created at: {}", project_path.display());
    println!();
    println!("Created:");
    println!("  {}/project.ron", project_path.display());
    println!("  {}/CLAUDE.md", project_path.display());
    println!("  {}/scenes/main.scene.ron", project_path.display());
    println!("  {}/assets/", project_path.display());
    println!();
    println!("Next steps:");
    println!("  cd {}", project_path.display());
    println!("  forge editor --project .   # Open the project in the editor");
    println!("  forge run --project .      # Run the default scene");
    println!(
        "  forge build --project .    # Package a native desktop build to {}",
        project.build_output_dir().display()
    );
    println!("  forge mcp start --project .# Start the headless MCP server");

    Ok(())
}

fn template_root(template_dir_name: &str) -> PathBuf {
    workspace_root().join("templates").join(template_dir_name)
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|path| path.parent())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf()
}

fn default_project_config(name: &str) -> ProjectConfig {
    ProjectConfig {
        name: name.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        engine_version: env!("CARGO_PKG_VERSION").to_string(),
        default_scene: "scenes/main.scene.ron".to_string(),
        output_name: None,
    }
}

fn default_template_replacements(name: &str) -> [(&'static str, String); 2] {
    let output_name = default_project_config(name).resolved_output_name();
    [
        ("{{project_name}}", name.to_string()),
        ("{{output_name}}", output_name),
    ]
}

/// Copy a named template (e.g. "default", "first_person", "third_person", "rts")
/// into `destination`, applying project-name replacements.
fn copy_template(project_name: &str, destination: &Path, template_dir_name: &str) -> Result<()> {
    let replacements = default_template_replacements(project_name);
    let root = template_root(template_dir_name);

    // Compute the engine root for Cargo.toml path rewriting (only needed for
    // templates that include a Cargo.toml with relative `path =` deps).
    let engine_root = workspace_root();

    if root.is_dir() {
        copy_template_dir(&root, &root, destination, &replacements, &engine_root)?;
    } else if template_dir_name == "default" {
        // Fall back to embedded files only for the default template.
        copy_embedded_template(destination, &replacements)?;
    } else {
        anyhow::bail!(
            "Template directory not found: {}. \
             Run `forge new` from the Forge Engine workspace root, \
             or use --template default.",
            root.display()
        );
    }

    std::fs::create_dir_all(destination.join("assets"))?;
    Ok(())
}

fn copy_embedded_template(destination: &Path, replacements: &[(&str, String)]) -> Result<()> {
    for file in EMBEDDED_TEMPLATE_FILES {
        let output_path = destination.join(file.path);
        if let Some(parent) = output_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let contents = apply_template_replacements(file.contents, replacements);
        std::fs::write(output_path, contents)?;
    }
    Ok(())
}

fn copy_template_dir(
    template_root: &Path,
    current_dir: &Path,
    destination: &Path,
    replacements: &[(&str, String)],
    engine_root: &Path,
) -> Result<()> {
    for entry in std::fs::read_dir(current_dir)? {
        let entry = entry?;
        let path = entry.path();
        let relative = path
            .strip_prefix(template_root)
            .context("Template path escaped template root")?;

        if should_skip_template_path(relative) {
            continue;
        }

        let output_path = destination.join(relative);
        if path.is_dir() {
            std::fs::create_dir_all(&output_path)?;
            copy_template_dir(template_root, &path, destination, replacements, engine_root)?;
        } else {
            if let Some(parent) = output_path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            copy_template_file(&path, &output_path, relative, replacements, engine_root)?;
        }
    }
    Ok(())
}

fn copy_template_file(
    source: &Path,
    destination: &Path,
    relative: &Path,
    replacements: &[(&str, String)],
    engine_root: &Path,
) -> Result<()> {
    let bytes = std::fs::read(source)?;
    match String::from_utf8(bytes) {
        Ok(contents) => {
            let mut contents = apply_template_replacements(&contents, replacements);
            // For Cargo.toml files, rewrite relative crate paths to absolute
            // engine-repo paths and append [workspace] to opt out of the
            // parent workspace.
            if relative.file_name().and_then(|n| n.to_str()) == Some("Cargo.toml") {
                contents = rewrite_cargo_toml_paths(&contents, engine_root);
            }
            std::fs::write(destination, contents)?;
        }
        Err(error) => {
            std::fs::write(destination, error.into_bytes())?;
        }
    }
    Ok(())
}

fn apply_template_replacements(contents: &str, replacements: &[(&str, String)]) -> String {
    let mut rendered = contents.to_string();
    for (needle, replacement) in replacements {
        rendered = rendered.replace(needle, replacement);
    }
    rendered
}

fn should_skip_template_path(relative: &Path) -> bool {
    relative
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name == ".DS_Store")
        .unwrap_or(false)
}

// ── forge run ──

fn cmd_run(project: &Path, scene: Option<&str>) -> Result<()> {
    let project = ForgeProject::load(project)
        .map_err(|error| anyhow::anyhow!("Failed to open project: {}", error))?;
    let scene_path = resolve_scene_path(&project, scene);
    println!("Running project: {}", project.root().display());
    println!("Loading scene: {}", scene_path.display());

    let mut app = forge_app::App::new();

    // Add the render plugin (registers mesh upload + render systems).
    app.add_plugin(forge_renderer::RenderPlugin);

    // Insert a window descriptor resource.
    app.insert_resource(forge_window::WindowDescriptor::new().with_title("Forge Engine"));

    // Insert physics resources -- always active in game mode.
    app.insert_resource(forge_physics::PhysicsWorld::with_default_gravity());
    app.insert_resource(forge_physics::PhysicsActive);

    // Insert scripting resources -- always active in game mode.
    app.insert_resource(forge_scripting::ScriptEngine::new());
    app.insert_resource(forge_scripting::ScriptingActive);

    // Insert input state for ESC-to-quit and script key queries.
    app.insert_resource(forge_input::InputState::new());

    // Register the physics update system.
    app.add_system(forge_physics::physics_update_system);

    // Register the scripting update system (wraps to read dt from Time resource).
    app.add_system(|world: &mut forge_app::World| {
        let dt = world
            .resource::<forge_core::Time>()
            .map(|t| t.delta_seconds() as f64)
            .unwrap_or(1.0 / 60.0);
        forge_scripting::systems::script_update_system(world, dt);
    });

    // ESC-to-quit system: inserts AppExit when Escape is pressed.
    app.add_system(|world: &mut forge_app::World| {
        let esc_pressed = world
            .resource::<forge_input::InputState>()
            .map(|input| input.key_just_pressed(forge_input::KeyCode::Escape))
            .unwrap_or(false);
        if esc_pressed {
            world.insert_resource(forge_app::app::AppExit);
        }
    });

    // Load and spawn the scene if the file exists.
    if scene_path.exists() {
        let scene = forge_scene::load_scene(&scene_path).context("Failed to load scene")?;
        println!("Scene loaded: {} entities", scene.entities.len());

        let spawner = forge_scene::SceneSpawner::new();
        spawner
            .spawn_scene(app.world_mut(), &scene)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    } else {
        anyhow::bail!("Scene file not found: {}", scene_path.display());
    }

    // Run with the winit event loop (this never returns).
    app.run_with(forge_window::WinitRunner);
}

fn cmd_editor(project: &Path) -> Result<()> {
    let project = ForgeProject::load(project)
        .map_err(|error| anyhow::anyhow!("Failed to open project: {}", error))?;
    let project_root = project.root().to_path_buf();

    println!("Opening editor for project: {}", project_root.display());
    let status = launch_editor(&project_root)?;
    if !status.success() {
        anyhow::bail!("Editor exited with status {}", status);
    }
    Ok(())
}

fn launch_editor(project_root: &Path) -> Result<ExitStatus> {
    let mut direct = Command::new("forge-editor");
    direct
        .arg("--project")
        .arg(project_root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    match direct.status() {
        Ok(status) => return Ok(status),
        Err(err) if err.kind() != io::ErrorKind::NotFound => {
            return Err(err).context("Failed to launch forge-editor");
        }
        Err(_) => {}
    }

    println!("forge-editor not found on PATH, falling back to cargo run...");
    launch_editor_via_cargo(project_root)
}

fn launch_editor_via_cargo(project_root: &Path) -> Result<ExitStatus> {
    let cargo_manifest = workspace_root().join("Cargo.toml");

    Command::new("cargo")
        .arg("run")
        .arg("--quiet")
        .arg("--manifest-path")
        .arg(cargo_manifest)
        .arg("--package")
        .arg("forge-editor-bin")
        .arg("--bin")
        .arg("forge-editor")
        .arg("--")
        .arg("--project")
        .arg(project_root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .context("Failed to launch forge-editor via cargo")
}

fn resolve_scene_path(project: &ForgeProject, scene: Option<&str>) -> PathBuf {
    scene
        .map(PathBuf::from)
        .map(|path| project.resolve_path(path))
        .unwrap_or_else(|| project.default_scene_path())
}

fn build_native_package(project: &ForgeProject) -> Result<PathBuf> {
    let runtime_binary = build_runtime_binary()?;
    package_native_runtime(project, &runtime_binary)
}

fn build_runtime_binary() -> Result<PathBuf> {
    let workspace_root = workspace_root();
    let status = Command::new("cargo")
        .arg("build")
        .arg("--release")
        .arg("--package")
        .arg("forge-cli")
        .arg("--bin")
        .arg("forge")
        .current_dir(&workspace_root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .context("Failed to build the Forge runtime binary")?;

    if !status.success() {
        anyhow::bail!("cargo build failed with status {}", status);
    }

    let runtime_binary = workspace_root
        .join("target")
        .join("release")
        .join(runtime_binary_name());
    if !runtime_binary.is_file() {
        anyhow::bail!(
            "Runtime binary missing after build: {}",
            runtime_binary.display()
        );
    }

    Ok(runtime_binary)
}

fn package_native_runtime(project: &ForgeProject, runtime_binary: &Path) -> Result<PathBuf> {
    let output_dir = project.build_output_dir();
    if output_dir.exists() {
        std::fs::remove_dir_all(&output_dir)?;
    }

    let packaged_project_root = output_dir.join("project");
    let bin_dir = output_dir.join("bin");
    std::fs::create_dir_all(&packaged_project_root)?;
    std::fs::create_dir_all(&bin_dir)?;

    let packaged_runtime = bin_dir.join(runtime_binary_name());
    std::fs::copy(runtime_binary, &packaged_runtime).with_context(|| {
        format!(
            "Failed to copy runtime binary from {} to {}",
            runtime_binary.display(),
            packaged_runtime.display()
        )
    })?;

    copy_packaged_project_entries(project, &packaged_project_root)?;
    write_native_launcher(&output_dir)?;
    Ok(output_dir)
}

fn copy_packaged_project_entries(project: &ForgeProject, destination: &Path) -> Result<()> {
    for file_name in ["project.ron", "CLAUDE.md"] {
        let source = project.root().join(file_name);
        if source.is_file() {
            let target = destination.join(file_name);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&source, &target)?;
        }
    }

    for dir_name in ["assets", "prefabs", "scenes", "scripts"] {
        let source = project.root().join(dir_name);
        if source.is_dir() {
            copy_directory_recursive(&source, &destination.join(dir_name))?;
        }
    }

    Ok(())
}

fn copy_directory_recursive(source: &Path, destination: &Path) -> Result<()> {
    std::fs::create_dir_all(destination)?;
    for entry in std::fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let target = destination.join(entry.file_name());
        if path.is_dir() {
            copy_directory_recursive(&path, &target)?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(&path, &target)?;
        }
    }
    Ok(())
}

fn runtime_binary_name() -> String {
    if cfg!(windows) {
        "forge.exe".to_string()
    } else {
        "forge".to_string()
    }
}

fn launcher_name() -> &'static str {
    if cfg!(windows) {
        "run-game.bat"
    } else {
        "run-game"
    }
}

fn write_native_launcher(output_dir: &Path) -> Result<()> {
    let launcher_path = output_dir.join(launcher_name());
    let contents = if cfg!(windows) {
        "@echo off\r\nset SCRIPT_DIR=%~dp0\r\n\"%SCRIPT_DIR%bin\\forge.exe\" run --project \"%SCRIPT_DIR%project\" %*\r\n".to_string()
    } else {
        "#!/usr/bin/env sh\nSCRIPT_DIR=\"$(CDPATH= cd -- \"$(dirname -- \"$0\")\" && pwd)\"\nexec \"$SCRIPT_DIR/bin/forge\" run --project \"$SCRIPT_DIR/project\" \"$@\"\n".to_string()
    };
    std::fs::write(&launcher_path, contents)?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;

        let mut permissions = std::fs::metadata(&launcher_path)?.permissions();
        permissions.set_mode(0o755);
        std::fs::set_permissions(&launcher_path, permissions)?;
    }

    Ok(())
}

fn launch_mcp_server(project_root: &Path) -> Result<ExitStatus> {
    let mut direct = Command::new("forge-mcp-stdio");
    direct
        .env("FORGE_PROJECT_ROOT", project_root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit());

    match direct.status() {
        Ok(status) => return Ok(status),
        Err(err) if err.kind() != io::ErrorKind::NotFound => {
            return Err(err).context("Failed to launch forge-mcp-stdio");
        }
        Err(_) => {}
    }

    println!("forge-mcp-stdio not found on PATH, falling back to cargo run...");
    launch_mcp_server_via_cargo(project_root)
}

fn launch_mcp_server_via_cargo(project_root: &Path) -> Result<ExitStatus> {
    let cargo_manifest = workspace_root().join("Cargo.toml");

    Command::new("cargo")
        .arg("run")
        .arg("--quiet")
        .arg("--manifest-path")
        .arg(cargo_manifest)
        .arg("--package")
        .arg("forge-mcp-stdio")
        .arg("--bin")
        .arg("forge-mcp-stdio")
        .env("FORGE_PROJECT_ROOT", project_root)
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .status()
        .context("Failed to launch forge-mcp-stdio via cargo")
}

fn cmd_build(project: &Path, target: &str) -> Result<()> {
    if target != "native" {
        anyhow::bail!(
            "Unsupported build target '{}'. Forge 0.1 currently supports only 'native'.",
            target
        );
    }

    let project = ForgeProject::load(project)
        .map_err(|error| anyhow::anyhow!("Failed to open project: {}", error))?;
    println!(
        "Building project: {} for target: {}",
        project.root().display(),
        target
    );
    let output_dir = build_native_package(&project)?;
    println!("Native package created at: {}", output_dir.display());
    Ok(())
}

// ── forge scene ──

/// Find and list all `.scene.ron` files recursively.
fn cmd_scene_list(path: &Path) -> Result<()> {
    let scenes = find_scene_files(path)?;
    if scenes.is_empty() {
        println!("No .scene.ron files found in {}", path.display());
    } else {
        println!("Scene files in {}:", path.display());
        for scene_path in &scenes {
            // Try to load and show entity count
            match forge_scene::load_scene(scene_path) {
                Ok(scene) => {
                    println!(
                        "  {} ({} entities)",
                        scene_path.display(),
                        scene.entities.len()
                    );
                }
                Err(_) => {
                    println!("  {} (parse error)", scene_path.display());
                }
            }
        }
    }
    Ok(())
}

/// Recursively find all .scene.ron files.
fn find_scene_files(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut results = Vec::new();
    if !dir.exists() {
        return Ok(results);
    }
    if dir.is_file() {
        if dir.to_string_lossy().ends_with(".scene.ron") {
            results.push(dir.to_path_buf());
        }
        return Ok(results);
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            results.extend(find_scene_files(&path)?);
        } else if path.to_string_lossy().ends_with(".scene.ron") {
            results.push(path);
        }
    }
    results.sort();
    Ok(results)
}

/// Parse and pretty-print a scene file.
fn cmd_scene_inspect(path: &Path) -> Result<()> {
    let scene = forge_scene::load_scene(path)
        .context(format!("Failed to parse scene: {}", path.display()))?;

    println!(
        "Scene: {} ({} top-level entities)",
        path.display(),
        scene.entities.len()
    );
    println!();
    for entity in &scene.entities {
        print_entity(entity, 0);
    }
    Ok(())
}

fn print_entity(entity: &forge_scene::EntityDescriptor, depth: usize) {
    let indent = "  ".repeat(depth);
    println!("{}[{}]", indent, entity.name);
    for comp in &entity.components {
        println!("{}  - {}: {:?}", indent, comp.type_name, comp.data);
    }
    for child in &entity.children {
        print_entity(child, depth + 1);
    }
}

fn cmd_scene_new(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let scene = forge_scene::Scene::new();
    forge_scene::save_scene(&scene, path)?;
    println!("Created empty scene: {}", path.display());
    Ok(())
}

// ── forge mcp ──

fn cmd_mcp_start(project: &Path) -> Result<()> {
    let project = ForgeProject::load(project)
        .map_err(|error| anyhow::anyhow!("Failed to open project: {}", error))?;

    // FIX-M: canonicalize the project root before exporting it as
    // FORGE_PROJECT_ROOT so the spawned MCP server always sees an absolute
    // path — independent of whatever cwd it inherits.  This is what
    // forge_mcp::executor::build's `resolve_project_cwd` reads when an agent
    // calls forge_build/test/clippy without a manifest_path.
    let project_root = project
        .root()
        .canonicalize()
        .unwrap_or_else(|_| project.root().to_path_buf());

    println!("Forge MCP server starting on stdio...");
    println!("Project: {}", project_root.display());
    let status = launch_mcp_server(&project_root)?;
    if !status.success() {
        anyhow::bail!("MCP server exited with status {}", status);
    }
    Ok(())
}

// ── forge asset ──

fn cmd_asset_list(path: &Path) -> Result<()> {
    if !path.exists() {
        println!("Assets directory not found: {}", path.display());
        return Ok(());
    }

    println!("Assets in {}:", path.display());
    list_assets_recursive(path, 0)?;
    Ok(())
}

fn list_assets_recursive(dir: &Path, depth: usize) -> Result<()> {
    let indent = "  ".repeat(depth);
    let mut entries: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.file_name());

    for entry in entries {
        let path = entry.path();
        let name = entry.file_name();
        if path.is_dir() {
            println!("{}{}/", indent, name.to_string_lossy());
            list_assets_recursive(&path, depth + 1)?;
        } else {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            println!("{}{} ({}B)", indent, name.to_string_lossy(), size);
        }
    }
    Ok(())
}

fn cmd_asset_watch(path: &Path) -> Result<()> {
    if !path.exists() {
        anyhow::bail!("Assets directory not found: {}", path.display());
    }

    println!("Watching for asset changes in: {}", path.display());
    println!("Press Ctrl+C to stop.");

    let watcher = forge_asset::FileWatcher::new(path.to_path_buf())
        .context("Failed to start file watcher")?;

    loop {
        let events = watcher.poll_events();
        for event in &events {
            println!("  [{:?}] {}", event.kind, event.path.display());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

// ── forge play ──

fn cmd_play(scene: &Path, headless: bool) -> Result<()> {
    let abs_path = scene
        .canonicalize()
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_default().join(scene));

    if !scene.exists() {
        eprintln!("Scene not found: {}", abs_path.display());
        eprintln!("Hint: run `forge new <project>` to scaffold a project");
        std::process::exit(1);
    }

    println!("Playing scene: {}", abs_path.display());

    let mut app = forge_app::App::new();

    // Add the render plugin (registers mesh upload + render systems).
    app.add_plugin(forge_renderer::RenderPlugin);

    // Insert a window descriptor resource.
    app.insert_resource(forge_window::WindowDescriptor::new().with_title("Forge Engine"));

    // Insert physics resources.
    app.insert_resource(forge_physics::PhysicsWorld::with_default_gravity());
    app.insert_resource(forge_physics::PhysicsActive);

    // Insert scripting resources.
    app.insert_resource(forge_scripting::ScriptEngine::new());
    app.insert_resource(forge_scripting::ScriptingActive);

    // Insert input state.
    app.insert_resource(forge_input::InputState::new());

    // Register the physics update system.
    app.add_system(forge_physics::physics_update_system);

    // Register the scripting update system.
    app.add_system(|world: &mut forge_app::World| {
        let dt = world
            .resource::<forge_core::Time>()
            .map(|t| t.delta_seconds() as f64)
            .unwrap_or(1.0 / 60.0);
        forge_scripting::systems::script_update_system(world, dt);
    });

    // ESC-to-quit system.
    app.add_system(|world: &mut forge_app::World| {
        let esc_pressed = world
            .resource::<forge_input::InputState>()
            .map(|input| input.key_just_pressed(forge_input::KeyCode::Escape))
            .unwrap_or(false);
        if esc_pressed {
            world.insert_resource(forge_app::app::AppExit);
        }
    });

    // Load and spawn the scene.
    let scene_data = forge_scene::load_scene(&abs_path).context("Failed to load scene")?;
    println!("Scene loaded: {} entities", scene_data.entities.len());

    let spawner = forge_scene::SceneSpawner::new();
    spawner
        .spawn_scene(app.world_mut(), &scene_data)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    if headless {
        // Set PlayMode::Playing so SimulationTick advances every frame.
        app.insert_resource(forge_app::PlayModeState {
            mode: forge_app::PlayMode::Playing,
            snapshot: None,
        });
        // Use a fixed dt so the tick loop is deterministic (no wall-clock drift).
        app.insert_resource(forge_app::FixedDt(Some(1.0 / 60.0)));
        app.run_with(forge_app::HeadlessRunner::default());
    } else {
        app.run_with(forge_window::WinitRunner);
    }
}

// ── Tests ──

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("forge_cli_{label}_{nanos}"))
    }

    // ── derive_crate_name ──

    #[test]
    fn derive_crate_name_from_path() {
        assert_eq!(derive_crate_name(Path::new("/tmp/My-Game")), "my_game");
        assert_eq!(derive_crate_name(Path::new("/tmp/123start")), "_123start");
        assert_eq!(derive_crate_name(Path::new("/tmp/foo/bar")), "bar");
    }

    #[test]
    fn derive_crate_name_already_valid() {
        assert_eq!(derive_crate_name(Path::new("/tmp/my_game")), "my_game");
        assert_eq!(derive_crate_name(Path::new("hello")), "hello");
    }

    // ── rewrite_cargo_toml_paths ──

    #[test]
    fn rewrite_cargo_toml_paths_substitutes_prefix() {
        let input = "[dependencies]\nforge-app = { path = \"../../crates/forge-app\" }\nforge-core = { path = \"../../crates/forge-core\" }\n";
        let engine_root = Path::new("/home/u/forge");
        let output = rewrite_cargo_toml_paths(input, engine_root);
        assert!(
            output.contains("path = \"/home/u/forge/crates/forge-app\""),
            "forge-app path not rewritten: {output}"
        );
        assert!(
            output.contains("path = \"/home/u/forge/crates/forge-core\""),
            "forge-core path not rewritten: {output}"
        );
    }

    #[test]
    fn rewrite_cargo_toml_paths_appends_workspace_table() {
        let input = "[package]\nname = \"test\"\n";
        let output = rewrite_cargo_toml_paths(input, Path::new("/some/root"));
        assert!(
            output.contains("\n[workspace]\n"),
            "[workspace] table missing: {output}"
        );
    }

    // ── forge new (integration) ──

    #[test]
    fn test_forge_new_creates_expected_files() {
        // Use a path whose last component is "test_game" so the derived crate name matches.
        let dir = unique_temp_dir("new").join("test_game");

        cmd_new(&dir, "default").unwrap();

        // Verify all expected files exist
        assert!(dir.join("project.ron").exists(), "project.ron missing");
        assert!(dir.join("CLAUDE.md").exists(), "CLAUDE.md missing");
        assert!(
            dir.join("scenes/main.scene.ron").exists(),
            "scenes/main.scene.ron missing"
        );
        assert!(
            dir.join("scripts/player.rhai").exists(),
            "scripts/player.rhai missing"
        );
        assert!(dir.join("assets").is_dir(), "assets/ dir missing");
        assert!(dir.join("prefabs").is_dir(), "prefabs/ dir missing");

        let project = ForgeProject::load(&dir).unwrap();
        assert_eq!(project.config().name, "test_game");
        assert_eq!(project.output_name(), "test_game");

        // Verify the scene file is valid RON
        let scene = forge_scene::load_scene(&dir.join("scenes/main.scene.ron")).unwrap();
        assert!(scene.entities.len() >= 2); // Camera + DirectionalLight

        // Verify CLAUDE.md mentions the project
        let claude_md = std::fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
        assert!(claude_md.contains("test_game"));
        assert!(claude_md.contains("forge mcp start"));

        let hello_rhai = std::fs::read_to_string(dir.join("scripts/hello.rhai")).unwrap();
        assert!(hello_rhai.contains("Hello from Rhai"));

        // Verify player.rhai content
        let rhai = std::fs::read_to_string(dir.join("scripts/player.rhai")).unwrap();
        assert!(rhai.contains("get_translation"));

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn test_scene_list_finds_scene_files() {
        let dir = unique_temp_dir("scene_list");
        std::fs::create_dir_all(dir.join("sub")).unwrap();

        // Create some scene files
        let scene = forge_scene::Scene::new();
        forge_scene::save_scene(&scene, &dir.join("a.scene.ron")).unwrap();
        forge_scene::save_scene(&scene, &dir.join("sub/b.scene.ron")).unwrap();

        // Also create a non-scene file
        std::fs::write(dir.join("readme.txt"), "hello").unwrap();

        let found = find_scene_files(&dir).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|p| p.ends_with("a.scene.ron")));
        assert!(found.iter().any(|p| p.ends_with("b.scene.ron")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_scene_inspect_parses_file() {
        let dir = unique_temp_dir("inspect");
        std::fs::create_dir_all(&dir).unwrap();

        let scene_path = dir.join("test.scene.ron");
        let ron_str = r#"Scene(
    entities: [
        (
            name: "Player",
            components: [
                (type_name: "Transform", data: (x: 0.0)),
            ],
            children: [],
        ),
    ],
)"#;
        std::fs::write(&scene_path, ron_str).unwrap();

        // Should not error
        cmd_scene_inspect(&scene_path).unwrap();

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_package_native_runtime_creates_launchable_layout() {
        let dir = unique_temp_dir("build").join("packaged_game");
        cmd_new(&dir, "default").unwrap();
        let project = ForgeProject::load(&dir).unwrap();

        let fake_runtime = dir.join(runtime_binary_name());
        std::fs::write(&fake_runtime, "#!/usr/bin/env sh\n").unwrap();

        let output_dir = package_native_runtime(&project, &fake_runtime).unwrap();
        assert!(output_dir.join("bin").join(runtime_binary_name()).exists());
        assert!(output_dir.join(launcher_name()).exists());
        assert!(output_dir.join("project/project.ron").exists());
        assert!(output_dir.join("project/scenes/main.scene.ron").exists());
        assert!(output_dir.join("project/scripts/player.rhai").exists());

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}
