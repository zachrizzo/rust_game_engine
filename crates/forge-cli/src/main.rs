//! Forge Engine CLI — project management and development tool.

use std::io::{self, BufRead, Write};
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
        /// Starter template to use: default, fps, bladeguard, voxel_knight, tps, rts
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

    /// Agent-facing deterministic commands with JSON output
    Ai {
        #[command(subcommand)]
        command: AiCommands,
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

#[derive(Subcommand)]
enum AiCommands {
    /// Run the canonical headless input -> physics -> observe movement smoke test
    Smoke {
        /// Number of idle frames to settle the spawned player onto the floor
        #[arg(long, default_value_t = 30)]
        settle_frames: u32,
        /// Number of frames to advance while applying input
        #[arg(long, default_value_t = 120)]
        frames: u32,
        /// Key to hold during the run, e.g. KeyW, KeyA, Space
        #[arg(long, default_value = "KeyW")]
        hold_key: String,
        /// Minimum horizontal movement in meters required for ok=true
        #[arg(long, default_value_t = 0.3)]
        min_horizontal: f32,
    },

    /// Load a project scene, optionally spawn a player, replay input, step, and observe
    Run {
        /// Path to the project directory
        #[arg(short, long, default_value = ".")]
        project: PathBuf,
        /// Scene file to load on startup; defaults to project.ron default_scene
        #[arg(short, long)]
        scene: Option<String>,
        /// Number of deterministic frames to advance
        #[arg(long, default_value_t = 120)]
        frames: u32,
        /// Optional RON InputReplay file to apply
        #[arg(long)]
        replay: Option<PathBuf>,
        /// Optional key to hold during the run when no replay file is supplied
        #[arg(long)]
        hold_key: Option<String>,
        /// Number of frames to hold --hold-key; defaults to --frames
        #[arg(long)]
        hold_frames: Option<u32>,
        /// Spawn a default playable character before stepping
        #[arg(long)]
        spawn_player: bool,
        /// Spawned player feet position as x,y,z
        #[arg(long, default_value = "0,0,0")]
        player_position: String,
        /// Add a static halfspace floor at this Y value
        #[arg(long)]
        floor_y: Option<f32>,
    },

    /// Keep a headless game session alive and control it with JSON lines on stdin
    Serve {
        /// Optional path to a Forge project directory to load on startup
        #[arg(short, long)]
        project: Option<PathBuf>,
        /// Optional scene to load on startup. With --project, this is project-relative.
        #[arg(short, long)]
        scene: Option<String>,
        /// Built-in headless game scenario to launch, e.g. voxel_planet_rts
        #[arg(long)]
        game: Option<String>,
        /// Spawn a default playable character on startup
        #[arg(long)]
        spawn_player: bool,
        /// Startup player feet position as x,y,z
        #[arg(long, default_value = "0,0,0")]
        player_position: String,
        /// Add a static halfspace floor at this Y value on startup
        #[arg(long)]
        floor_y: Option<f32>,
    },

    /// Run cargo test and optionally clippy, returning machine-readable JSON
    Check {
        /// Optional package passed as `cargo test -p <package>`
        #[arg(short, long)]
        package: Option<String>,
        /// Optional test name filter
        #[arg(long)]
        test_name: Option<String>,
        /// Optional path to Cargo.toml
        #[arg(long)]
        manifest_path: Option<PathBuf>,
        /// Also run `cargo clippy -- -D warnings`
        #[arg(long)]
        clippy: bool,
    },

    /// Validate project.ron, scenes, scripts, and prefab-like data as JSON
    ValidateGameData {
        /// Project directory or project.ron path to validate
        #[arg(default_value = ".")]
        path: PathBuf,
        /// Scene file to validate instead of project.ron default_scene
        #[arg(short, long)]
        scene: Option<String>,
    },

    /// Validate procedural voxel game data as JSON
    ValidateVoxelGame {
        /// Voxel game package directory
        #[arg(default_value = "games/forge_voxel_knight")]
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
        Some(Commands::Ai { command }) => match command {
            AiCommands::Smoke {
                settle_frames,
                frames,
                hold_key,
                min_horizontal,
            } => cmd_ai_smoke(settle_frames, frames, &hold_key, min_horizontal)?,
            AiCommands::Run {
                project,
                scene,
                frames,
                replay,
                hold_key,
                hold_frames,
                spawn_player,
                player_position,
                floor_y,
            } => cmd_ai_run(
                &project,
                scene.as_deref(),
                frames,
                replay.as_deref(),
                hold_key.as_deref(),
                hold_frames,
                spawn_player,
                &player_position,
                floor_y,
            )?,
            AiCommands::Serve {
                project,
                scene,
                game,
                spawn_player,
                player_position,
                floor_y,
            } => cmd_ai_serve(
                project.as_deref(),
                scene.as_deref(),
                game.as_deref(),
                spawn_player,
                &player_position,
                floor_y,
            )?,
            AiCommands::Check {
                package,
                test_name,
                manifest_path,
                clippy,
            } => cmd_ai_check(
                package.as_deref(),
                test_name.as_deref(),
                manifest_path.as_deref(),
                clippy,
            )?,
            AiCommands::ValidateGameData { path, scene } => {
                cmd_ai_validate_game_data(&path, scene.as_deref())?
            }
            AiCommands::ValidateVoxelGame { path } => cmd_ai_validate_voxel_game(&path)?,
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
const AVAILABLE_TEMPLATES: &[&str] = &[
    "default",
    "fps",
    "first_person",
    "bladeguard",
    "fp_melee",
    "first_person_melee",
    "voxel",
    "voxel_knight",
    "procedural_voxel",
    "first_person_voxel",
    "tps",
    "third_person",
    "rts",
];

/// Resolve a user-facing template alias to the directory name under `templates/`.
fn resolve_template_dir(template: &str) -> Option<&'static str> {
    match template {
        "default" => Some("default"),
        "fps" | "first_person" | "bladeguard" | "fp_melee" | "first_person_melee" => {
            Some("first_person")
        }
        "voxel" | "voxel_knight" | "procedural_voxel" | "first_person_voxel" => {
            Some("first_person")
        }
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

// ── forge ai ──

fn cmd_ai_smoke(
    settle_frames: u32,
    frames: u32,
    hold_key: &str,
    min_horizontal: f32,
) -> Result<()> {
    let mut app = forge_app::App::new();
    configure_ai_headless_app(&mut app);

    if let Some(pw) = app
        .world_mut()
        .resource_mut::<forge_physics::PhysicsWorld>()
    {
        pw.add_static_halfspace_floor(0.0);
    }

    let player_class = forge_physics::PlayerClass::default();
    let spawn_opts = forge_physics::SpawnPlayerOpts {
        camera_mode_override: Some(forge_physics::CameraMode::FirstPerson),
        yaw: 0.0,
    };
    forge_physics::spawn_player_entity(
        app.world_mut(),
        forge_math::Vec3::ZERO,
        &player_class,
        &spawn_opts,
    );

    app.insert_resource(forge_input::replay::InputReplayQueue {
        replay: forge_input::replay::InputReplay::default(),
        current_frame: 0,
    });
    app.step(settle_frames);

    let start_obs = current_observation(&app)?;
    let start_pos = observed_player_pos(&start_obs)
        .ok_or_else(|| anyhow::anyhow!("AI smoke failed: Observation.player is missing"))?;

    app.insert_resource(forge_input::replay::InputReplayQueue {
        replay: forge_input::replay::InputReplay::hold_key(hold_key, frames),
        current_frame: 0,
    });
    app.step(frames);

    let end_obs = current_observation(&app)?;
    let end_pos = observed_player_pos(&end_obs)
        .ok_or_else(|| anyhow::anyhow!("AI smoke failed: Observation.player disappeared"))?;
    let delta = [
        end_pos[0] - start_pos[0],
        end_pos[1] - start_pos[1],
        end_pos[2] - start_pos[2],
    ];
    let horizontal_move = (delta[0] * delta[0] + delta[2] * delta[2]).sqrt();
    let vertical_abs = delta[1].abs();
    let ok = horizontal_move >= min_horizontal && vertical_abs < 0.5;

    let output = serde_json::json!({
        "ok": ok,
        "kind": "ai_movement_smoke",
        "settle_frames": settle_frames,
        "frames": frames,
        "input": {
            "hold_key": hold_key,
        },
        "requirements": {
            "min_horizontal": min_horizontal,
            "max_vertical_abs": 0.5,
        },
        "start_pos": start_pos,
        "end_pos": end_pos,
        "delta": delta,
        "horizontal_move": horizontal_move,
        "vertical_abs": vertical_abs,
        "simulation_tick": simulation_tick(&app),
        "observation": end_obs,
    });

    print_json_and_exit_on_failure(output, ok)
}

#[allow(clippy::too_many_arguments)]
fn cmd_ai_run(
    project: &Path,
    scene: Option<&str>,
    frames: u32,
    replay: Option<&Path>,
    hold_key: Option<&str>,
    hold_frames: Option<u32>,
    spawn_player: bool,
    player_position: &str,
    floor_y: Option<f32>,
) -> Result<()> {
    let project = ForgeProject::load(project)
        .map_err(|error| anyhow::anyhow!("Failed to open project: {}", error))?;
    let scene_path = resolve_scene_path(&project, scene);
    if !scene_path.exists() {
        anyhow::bail!("Scene file not found: {}", scene_path.display());
    }

    let mut app = forge_app::App::new();
    configure_ai_headless_app(&mut app);

    if let Some(floor_y) = floor_y {
        if let Some(pw) = app
            .world_mut()
            .resource_mut::<forge_physics::PhysicsWorld>()
        {
            pw.add_static_halfspace_floor(floor_y);
        }
    }

    let scene_data = forge_scene::load_scene(&scene_path)
        .with_context(|| format!("Failed to load scene: {}", scene_path.display()))?;
    forge_scene::SceneSpawner::new()
        .spawn_scene(app.world_mut(), &scene_data)
        .map_err(|error| anyhow::anyhow!("{error}"))?;

    let spawned_player = if spawn_player {
        let position = parse_vec3_csv(player_position)?;
        let player_class = forge_physics::PlayerClass::default();
        let spawn_opts = forge_physics::SpawnPlayerOpts {
            camera_mode_override: Some(forge_physics::CameraMode::FirstPerson),
            yaw: 0.0,
        };
        let entity = forge_physics::spawn_player_entity(
            app.world_mut(),
            position,
            &player_class,
            &spawn_opts,
        );
        Some(entity.index())
    } else {
        None
    };

    let input_replay = match replay {
        Some(path) => forge_input::replay::InputReplay::load(path)
            .map_err(|error| anyhow::anyhow!("{error}"))?,
        None => match hold_key {
            Some(key) => {
                forge_input::replay::InputReplay::hold_key(key, hold_frames.unwrap_or(frames))
            }
            None => forge_input::replay::InputReplay::default(),
        },
    };
    let input_frame_count = input_replay.frames.len();
    app.insert_resource(forge_input::replay::InputReplayQueue {
        replay: input_replay,
        current_frame: 0,
    });

    app.step(frames);

    let observation = current_observation(&app)?;
    let replay_frame = app
        .world()
        .resource::<forge_input::replay::InputReplayQueue>()
        .map(|queue| queue.current_frame)
        .unwrap_or(0);
    let ok = true;
    let output = serde_json::json!({
        "ok": ok,
        "kind": "ai_scene_run",
        "project": project.root().display().to_string(),
        "scene": scene_path.display().to_string(),
        "frames": frames,
        "simulation_tick": simulation_tick(&app),
        "spawned_player": spawned_player,
        "input": {
            "replay": replay.map(|path| path.display().to_string()),
            "hold_key": hold_key,
            "hold_frames": hold_frames.unwrap_or(frames),
            "input_frame_count": input_frame_count,
            "queue_current_frame": replay_frame,
        },
        "observation": observation,
    });

    print_json_and_exit_on_failure(output, ok)
}

fn cmd_ai_serve(
    project: Option<&Path>,
    scene: Option<&str>,
    game: Option<&str>,
    spawn_player: bool,
    player_position: &str,
    floor_y: Option<f32>,
) -> Result<()> {
    let mut session = match game {
        Some("voxel_planet_rts") | Some("voxel-planet-rts") => AiSession::new_voxel_planet_rts(),
        Some("forge_bladeguard")
        | Some("forge-bladeguard")
        | Some("bladeguard")
        | Some("fp_knight")
        | Some("forge_fps")
        | Some("forge-fps")
        | Some("fps") => AiSession::new_forge_bladeguard(),
        Some(other) => {
            anyhow::bail!(
                "Unknown AI serve game '{other}'. Available games: voxel_planet_rts, forge_bladeguard"
            )
        }
        None => AiSession::new(),
    };
    let mut startup = serde_json::json!({
        "ok": true,
        "kind": "ai_serve_ready",
        "protocol": "forge-ai-jsonl-v1",
        "commands": ai_serve_command_names(),
    });
    if let Some(game) = game {
        startup["game"] = serde_json::json!(game);
    }

    if let Some(floor_y) = floor_y {
        session.set_floor(floor_y);
        startup["floor_y"] = serde_json::json!(floor_y);
    }

    if project.is_some() || scene.is_some() {
        let scene_path = session.load_startup_scene(project, scene)?;
        startup["scene"] = serde_json::json!(scene_path.display().to_string());
        if let Some(project_root) = &session.project_root {
            startup["project"] = serde_json::json!(project_root.display().to_string());
        }
    }

    if spawn_player {
        let entity = session.spawn_player_from_str(player_position)?;
        startup["spawned_player"] = serde_json::json!(entity);
    }
    startup["simulation_tick"] = serde_json::json!(session.simulation_tick());
    startup["observation"] = serde_json::to_value(session.observation()?)?;

    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    write_json_line(&mut stdout, &startup)?;

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let request = match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(value) => value,
            Err(error) => {
                write_json_line(
                    &mut stdout,
                    &serde_json::json!({
                        "ok": false,
                        "error": format!("invalid_json: {error}"),
                    }),
                )?;
                continue;
            }
        };

        let should_quit = ai_request_command(&request)
            .map(|cmd| matches!(cmd, "quit" | "exit" | "stop"))
            .unwrap_or(false);
        let response = session.handle_request(request);
        write_json_line(&mut stdout, &response)?;
        if should_quit {
            break;
        }
    }

    Ok(())
}

fn cmd_ai_check(
    package: Option<&str>,
    test_name: Option<&str>,
    manifest_path: Option<&Path>,
    clippy: bool,
) -> Result<()> {
    let mut results = Vec::new();

    let mut test_args = vec!["test".to_string()];
    if let Some(package) = package {
        test_args.push("-p".to_string());
        test_args.push(package.to_string());
    }
    if let Some(manifest_path) = manifest_path {
        test_args.push("--manifest-path".to_string());
        test_args.push(manifest_path.display().to_string());
    }
    if let Some(test_name) = test_name {
        test_args.push(test_name.to_string());
    }
    results.push(run_cargo_json(&test_args)?);

    if clippy {
        let mut clippy_args = vec!["clippy".to_string()];
        if let Some(package) = package {
            clippy_args.push("-p".to_string());
            clippy_args.push(package.to_string());
        }
        if let Some(manifest_path) = manifest_path {
            clippy_args.push("--manifest-path".to_string());
            clippy_args.push(manifest_path.display().to_string());
        }
        clippy_args.push("--".to_string());
        clippy_args.push("-D".to_string());
        clippy_args.push("warnings".to_string());
        results.push(run_cargo_json(&clippy_args)?);
    }

    let ok = results
        .iter()
        .all(|result| result.get("success").and_then(|value| value.as_bool()) == Some(true));
    let output = serde_json::json!({
        "ok": ok,
        "kind": "ai_check",
        "results": results,
    });
    print_json_and_exit_on_failure(output, ok)
}

fn cmd_ai_validate_game_data(path: &Path, scene: Option<&str>) -> Result<()> {
    let output = validate_game_data(path, scene);
    let ok = output
        .get("ok")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    print_json_and_exit_on_failure(output, ok)
}

fn cmd_ai_validate_voxel_game(path: &Path) -> Result<()> {
    let output = validate_voxel_game(path);
    let ok = output
        .get("ok")
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    print_json_and_exit_on_failure(output, ok)
}

fn validate_voxel_game(path: &Path) -> serde_json::Value {
    let mut checks = Vec::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let package_dir = path.to_path_buf();
    let cargo_toml = package_dir.join("Cargo.toml");
    let lib_rs = package_dir.join("src/lib.rs");
    let main_rs = package_dir.join("src/main.rs");
    let config_path = package_dir.join("assets/voxel_knight.game.json");

    for (name, file, detail) in [
        ("cargo_manifest", &cargo_toml, "Cargo.toml exists"),
        ("library_entrypoint", &lib_rs, "src/lib.rs exists"),
        ("binary_entrypoint", &main_rs, "src/main.rs exists"),
        (
            "voxel_config",
            &config_path,
            "assets/voxel_knight.game.json exists",
        ),
    ] {
        let ok = file.is_file();
        checks.push(validation_check(name, "error", ok, Some(file), detail));
        if !ok {
            errors.push(format!("Missing required file: {}", file.display()));
        }
    }

    let mut config_summary = serde_json::Value::Null;
    if config_path.is_file() {
        match std::fs::read_to_string(&config_path).ok().and_then(|text| {
            serde_json::from_str::<forge_voxel_knight_game::VoxelKnightConfig>(&text).ok()
        }) {
            Some(config) => {
                let radius_ok = config.world_radius <= 8;
                checks.push(validation_check(
                    "world_radius_budget",
                    "error",
                    radius_ok,
                    Some(&config_path),
                    "world_radius is bounded for AI smoke tests",
                ));
                if !radius_ok {
                    errors.push("world_radius must be <= 8".to_string());
                }

                let has_materials = !config.materials.is_empty();
                checks.push(validation_check(
                    "materials_present",
                    "error",
                    has_materials,
                    Some(&config_path),
                    "procedural material map is non-empty",
                ));
                if !has_materials {
                    errors.push("materials map cannot be empty".to_string());
                }

                let has_enemy = !config.enemies.is_empty();
                checks.push(validation_check(
                    "enemies_present",
                    "error",
                    has_enemy,
                    Some(&config_path),
                    "at least one enemy is configured",
                ));
                if !has_enemy {
                    errors.push("at least one enemy must be configured".to_string());
                }

                let sounds = config.sound_library();
                let generated_sounds = sounds
                    .sounds
                    .values()
                    .filter(|sound| sound.clip.is_empty() && sound.procedural.is_some())
                    .count();
                let sounds_ok = generated_sounds == sounds.len() && sounds.len() >= 8;
                checks.push(validation_check(
                    "procedural_sounds",
                    "error",
                    sounds_ok,
                    Some(&config_path),
                    "all built-in sounds are generated in memory",
                ));
                if !sounds_ok {
                    errors.push("voxel knight sounds must be fully procedural".to_string());
                }

                config_summary = serde_json::json!({
                    "title": config.title,
                    "seed": config.seed,
                    "world_radius": config.world_radius,
                    "materials": config.materials.len(),
                    "allies": config.allies.len(),
                    "enemies": config.enemies.len(),
                    "generated_sounds": generated_sounds,
                });
            }
            None => {
                checks.push(validation_check(
                    "voxel_config_parses",
                    "error",
                    false,
                    Some(&config_path),
                    "voxel config parses as VoxelKnightConfig",
                ));
                errors.push(format!(
                    "Voxel config failed to parse: {}",
                    config_path.display()
                ));
            }
        }
    }

    let files = collect_regular_files(&package_dir);
    let forbidden_extensions = [
        "wav", "ogg", "mp3", "flac", "png", "jpg", "jpeg", "gltf", "glb", "fbx", "uasset", "mhpkg",
    ];
    let forbidden_assets: Vec<_> = files
        .iter()
        .filter(|file| {
            file.extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| {
                    forbidden_extensions
                        .iter()
                        .any(|blocked| ext.eq_ignore_ascii_case(blocked))
                })
                .unwrap_or(false)
        })
        .map(|file| file.display().to_string())
        .collect();
    checks.push(validation_check(
        "no_external_assets",
        "error",
        forbidden_assets.is_empty(),
        Some(&package_dir),
        "no model, texture, image, or audio assets are checked in",
    ));
    if !forbidden_assets.is_empty() {
        errors.push(format!(
            "Forbidden external assets found: {}",
            forbidden_assets.join(", ")
        ));
    }

    let ok = errors.is_empty();
    if !package_dir.exists() {
        warnings.push(format!(
            "Path does not exist yet: {}",
            package_dir.display()
        ));
    }
    serde_json::json!({
        "ok": ok,
        "kind": "ai_voxel_game_validation",
        "target": package_dir.display().to_string(),
        "config": config_summary,
        "checks": checks,
        "errors": errors,
        "warnings": warnings,
        "forbidden_assets": forbidden_assets,
        "next_commands": [
            "cargo test -p forge-voxel-knight-game",
            "cargo run -p forge-voxel-knight-game --bin forge-voxel-knight -- --headless-frames 120"
        ],
    })
}

fn collect_regular_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_regular_files_inner(root, &mut files);
    files
}

fn collect_regular_files_inner(path: &Path, files: &mut Vec<PathBuf>) {
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.is_file() {
        files.push(path.to_path_buf());
        return;
    }
    if !metadata.is_dir() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for entry in entries.flatten() {
        collect_regular_files_inner(&entry.path(), files);
    }
}

fn validate_game_data(path: &Path, scene_override: Option<&str>) -> serde_json::Value {
    let (project_root, manifest_path) = resolve_game_data_paths(path);
    let mut checks = Vec::new();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut config_json = serde_json::Value::Null;
    let mut selected_scene = serde_json::Value::Null;
    let mut scene_files = Vec::new();
    let mut script_files = Vec::new();
    let mut prefab_files = Vec::new();

    let manifest_exists = manifest_path.is_file();
    checks.push(validation_check(
        "project_manifest_exists",
        "error",
        manifest_exists,
        Some(&manifest_path),
        "project.ron is present",
    ));
    if !manifest_exists {
        errors.push(format!(
            "Project manifest not found: {}",
            manifest_path.display()
        ));
    }

    let mut selected_scene_path = None;
    if manifest_exists {
        match forge_scene::load_ron_file::<ProjectConfig>(&manifest_path, "project manifest") {
            Ok(config) => {
                let name_ok = !config.name.trim().is_empty();
                checks.push(validation_check(
                    "project_name",
                    "error",
                    name_ok,
                    Some(&manifest_path),
                    "project name is non-empty",
                ));
                if !name_ok {
                    errors.push("Project name cannot be empty".to_string());
                }

                let version_ok = !config.version.trim().is_empty();
                checks.push(validation_check(
                    "project_version",
                    "error",
                    version_ok,
                    Some(&manifest_path),
                    "project version is non-empty",
                ));
                if !version_ok {
                    errors.push("Project version cannot be empty".to_string());
                }

                let default_scene_ok = !config.default_scene.trim().is_empty();
                checks.push(validation_check(
                    "default_scene",
                    "error",
                    default_scene_ok,
                    Some(&manifest_path),
                    "default_scene is non-empty",
                ));
                if !default_scene_ok {
                    errors.push("Project default_scene cannot be empty".to_string());
                }

                let default_scene_relative = !Path::new(&config.default_scene).is_absolute();
                checks.push(validation_check(
                    "default_scene_relative",
                    "error",
                    default_scene_relative,
                    Some(&manifest_path),
                    "default_scene is project-relative",
                ));
                if !default_scene_relative {
                    errors.push(
                        "Project default_scene must be relative to the project root".to_string(),
                    );
                }

                let scene_text = scene_override.unwrap_or(&config.default_scene);
                let scene_path = resolve_project_data_path(&project_root, scene_text);
                selected_scene_path = Some(scene_path.clone());
                let output_name = config.resolved_output_name();
                selected_scene = serde_json::json!({
                    "requested": scene_text,
                    "source": if scene_override.is_some() { "override" } else { "project.default_scene" },
                    "path": scene_path.display().to_string(),
                });
                config_json = serde_json::json!({
                    "name": config.name,
                    "version": config.version,
                    "engine_version": config.engine_version,
                    "default_scene": config.default_scene,
                    "output_name": output_name,
                });
            }
            Err(error) => {
                checks.push(validation_check(
                    "project_manifest_parses",
                    "error",
                    false,
                    Some(&manifest_path),
                    format!("project.ron parse failed: {error}"),
                ));
                errors.push(format!("Project manifest parse failed: {error}"));
            }
        }
    }

    let scenes_dir = project_root.join("scenes");
    let scenes_dir_exists = scenes_dir.is_dir();
    checks.push(validation_check(
        "scenes_dir",
        "warning",
        scenes_dir_exists,
        Some(&scenes_dir),
        "scenes/ directory exists",
    ));
    if !scenes_dir_exists {
        warnings.push(format!(
            "Expected scenes directory is missing: {}",
            scenes_dir.display()
        ));
    }

    if let Some(scene_path) = &selected_scene_path {
        let summary =
            validate_scene_file(scene_path, true, &mut checks, &mut errors, &mut warnings);
        if let Some(object) = selected_scene.as_object_mut() {
            object.insert("summary".to_string(), summary.clone());
        }
        scene_files.push(summary);
    }

    if scenes_dir_exists {
        match find_scene_files(&scenes_dir) {
            Ok(found) => {
                if found.is_empty() {
                    warnings.push(format!(
                        "No .scene.ron files found in {}",
                        scenes_dir.display()
                    ));
                }
                for scene_path in found {
                    if selected_scene_path
                        .as_ref()
                        .map(|selected| same_path(selected, &scene_path))
                        .unwrap_or(false)
                    {
                        continue;
                    }
                    scene_files.push(validate_scene_file(
                        &scene_path,
                        false,
                        &mut checks,
                        &mut errors,
                        &mut warnings,
                    ));
                }
            }
            Err(error) => {
                checks.push(validation_check(
                    "scene_discovery",
                    "error",
                    false,
                    Some(&scenes_dir),
                    format!("failed to discover scenes: {error}"),
                ));
                errors.push(format!("Failed to discover scenes: {error}"));
            }
        }
    }

    validate_scripts_dir(
        &project_root.join("scripts"),
        &mut checks,
        &mut warnings,
        &mut script_files,
    );
    validate_prefabs_dir(
        &project_root.join("prefabs"),
        &mut checks,
        &mut errors,
        &mut warnings,
        &mut prefab_files,
    );

    let assets_dir = project_root.join("assets");
    let assets_dir_exists = assets_dir.is_dir();
    checks.push(validation_check(
        "assets_dir",
        "warning",
        assets_dir_exists,
        Some(&assets_dir),
        "assets/ directory exists",
    ));
    if !assets_dir_exists {
        warnings.push(format!(
            "Expected assets directory is missing: {}",
            assets_dir.display()
        ));
    }

    let ok = errors.is_empty();
    serde_json::json!({
        "ok": ok,
        "kind": "ai_game_data_validation",
        "target": path.display().to_string(),
        "project_root": project_root.display().to_string(),
        "manifest": manifest_path.display().to_string(),
        "config": config_json,
        "selected_scene": selected_scene,
        "checks": checks,
        "errors": errors,
        "warnings": warnings,
        "files": {
            "scenes": scene_files,
            "scripts": script_files,
            "prefabs": prefab_files,
        },
        "next_commands": ai_validation_next_commands(&project_root, scene_override),
    })
}

fn resolve_game_data_paths(path: &Path) -> (PathBuf, PathBuf) {
    let looks_like_ron_file = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.eq_ignore_ascii_case("ron"))
        .unwrap_or(false);

    if path.is_file() || (looks_like_ron_file && !path.is_dir()) {
        let root = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();
        (root, path.to_path_buf())
    } else {
        (path.to_path_buf(), path.join("project.ron"))
    }
}

fn resolve_project_data_path(project_root: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        project_root.join(path)
    }
}

fn validation_check(
    name: &str,
    severity: &str,
    ok: bool,
    path: Option<&Path>,
    detail: impl Into<String>,
) -> serde_json::Value {
    let mut check = serde_json::json!({
        "name": name,
        "severity": severity,
        "ok": ok,
        "detail": detail.into(),
    });
    if let (Some(path), Some(object)) = (path, check.as_object_mut()) {
        object.insert(
            "path".to_string(),
            serde_json::json!(path.display().to_string()),
        );
    }
    check
}

fn validate_scene_file(
    path: &Path,
    selected: bool,
    checks: &mut Vec<serde_json::Value>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> serde_json::Value {
    let exists = path.is_file();
    checks.push(validation_check(
        if selected {
            "selected_scene_exists"
        } else {
            "scene_exists"
        },
        "error",
        exists,
        Some(path),
        "scene file exists",
    ));
    if !exists {
        errors.push(format!("Scene file not found: {}", path.display()));
        return serde_json::json!({
            "path": path.display().to_string(),
            "selected": selected,
            "ok": false,
            "error": "file not found",
        });
    }

    match forge_scene::load_scene(path) {
        Ok(scene) => {
            let top_level_entities = scene.entities.len();
            let entity_count = scene_entity_count(&scene);
            let component_count = scene_component_count(&scene);
            let has_camera = scene_has_component(&scene, "Camera");
            let has_spawn_point = scene_has_component(&scene, "SpawnPoint");
            checks.push(validation_check(
                if selected {
                    "selected_scene_parses"
                } else {
                    "scene_parses"
                },
                "error",
                true,
                Some(path),
                format!("scene parsed with {entity_count} entities"),
            ));
            if selected && !has_camera {
                warnings.push(format!(
                    "Selected scene has no Camera component: {}",
                    path.display()
                ));
            }
            serde_json::json!({
                "path": path.display().to_string(),
                "selected": selected,
                "ok": true,
                "top_level_entities": top_level_entities,
                "entities": entity_count,
                "components": component_count,
                "has_camera": has_camera,
                "has_spawn_point": has_spawn_point,
            })
        }
        Err(error) => {
            checks.push(validation_check(
                if selected {
                    "selected_scene_parses"
                } else {
                    "scene_parses"
                },
                "error",
                false,
                Some(path),
                format!("scene parse failed: {error}"),
            ));
            errors.push(format!(
                "Scene parse failed for {}: {error}",
                path.display()
            ));
            serde_json::json!({
                "path": path.display().to_string(),
                "selected": selected,
                "ok": false,
                "error": error.to_string(),
            })
        }
    }
}

fn validate_scripts_dir(
    scripts_dir: &Path,
    checks: &mut Vec<serde_json::Value>,
    warnings: &mut Vec<String>,
    script_files: &mut Vec<serde_json::Value>,
) {
    let scripts_dir_exists = scripts_dir.is_dir();
    checks.push(validation_check(
        "scripts_dir",
        "warning",
        scripts_dir_exists,
        Some(scripts_dir),
        "scripts/ directory exists",
    ));
    if !scripts_dir_exists {
        warnings.push(format!(
            "Expected scripts directory is missing: {}",
            scripts_dir.display()
        ));
        return;
    }

    match find_files_with_suffix(scripts_dir, ".rhai") {
        Ok(found) => {
            if found.is_empty() {
                warnings.push(format!(
                    "No Rhai scripts found in {}",
                    scripts_dir.display()
                ));
            }
            for script_path in found {
                let readable = std::fs::read_to_string(&script_path);
                let ok = readable.is_ok();
                checks.push(validation_check(
                    "script_readable",
                    "warning",
                    ok,
                    Some(&script_path),
                    "Rhai script is readable",
                ));
                if let Err(error) = readable {
                    warnings.push(format!(
                        "Script could not be read {}: {}",
                        script_path.display(),
                        error
                    ));
                }
                script_files.push(serde_json::json!({
                    "path": script_path.display().to_string(),
                    "ok": ok,
                }));
            }
        }
        Err(error) => {
            checks.push(validation_check(
                "script_discovery",
                "warning",
                false,
                Some(scripts_dir),
                format!("failed to discover scripts: {error}"),
            ));
            warnings.push(format!("Failed to discover scripts: {error}"));
        }
    }
}

fn validate_prefabs_dir(
    prefabs_dir: &Path,
    checks: &mut Vec<serde_json::Value>,
    errors: &mut Vec<String>,
    warnings: &mut Vec<String>,
    prefab_files: &mut Vec<serde_json::Value>,
) {
    if !prefabs_dir.exists() {
        return;
    }
    let prefabs_dir_exists = prefabs_dir.is_dir();
    checks.push(validation_check(
        "prefabs_dir",
        "warning",
        prefabs_dir_exists,
        Some(prefabs_dir),
        "prefabs/ directory exists",
    ));
    if !prefabs_dir_exists {
        warnings.push(format!(
            "prefabs path is not a directory: {}",
            prefabs_dir.display()
        ));
        return;
    }

    match find_files_with_suffix(prefabs_dir, ".prefab.ron") {
        Ok(found) => {
            for prefab_path in found {
                match load_prefab_like_entity_count(&prefab_path) {
                    Ok(entity_count) => {
                        checks.push(validation_check(
                            "prefab_parses",
                            "error",
                            true,
                            Some(&prefab_path),
                            format!("prefab-like file parsed with {entity_count} entities"),
                        ));
                        prefab_files.push(serde_json::json!({
                            "path": prefab_path.display().to_string(),
                            "ok": true,
                            "entities": entity_count,
                        }));
                    }
                    Err(error) => {
                        checks.push(validation_check(
                            "prefab_parses",
                            "error",
                            false,
                            Some(&prefab_path),
                            format!("prefab parse failed: {error}"),
                        ));
                        errors.push(format!(
                            "Prefab parse failed for {}: {}",
                            prefab_path.display(),
                            error
                        ));
                        prefab_files.push(serde_json::json!({
                            "path": prefab_path.display().to_string(),
                            "ok": false,
                            "error": error.to_string(),
                        }));
                    }
                }
            }
        }
        Err(error) => {
            checks.push(validation_check(
                "prefab_discovery",
                "error",
                false,
                Some(prefabs_dir),
                format!("failed to discover prefabs: {error}"),
            ));
            errors.push(format!("Failed to discover prefabs: {error}"));
        }
    }
}

fn load_prefab_like_entity_count(path: &Path) -> Result<usize> {
    match forge_scene::load_prefab(path) {
        Ok(prefab) => Ok(1 + prefab.children.iter().map(entity_tree_count).sum::<usize>()),
        Err(prefab_error) => {
            match forge_scene::load_ron_file::<forge_scene::EntityDescriptor>(
                path,
                "entity descriptor prefab",
            ) {
                Ok(entity) => Ok(entity_tree_count(&entity)),
                Err(entity_error) => {
                    match forge_scene::load_ron_file::<CompatEntityDescriptor>(
                        path,
                        "compat entity descriptor prefab",
                    ) {
                        Ok(entity) => Ok(compat_entity_tree_count(&entity)),
                        Err(compat_error) => anyhow::bail!(
                            "as Prefab: {prefab_error}; as EntityDescriptor: {entity_error}; as compat EntityDescriptor: {compat_error}"
                        ),
                    }
                }
            }
        }
    }
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename = "EntityDescriptor")]
struct CompatEntityDescriptor {
    #[serde(default, deserialize_with = "deserialize_compat_entity_name")]
    name: String,
    #[serde(default)]
    components: Vec<forge_scene::ComponentDescriptor>,
    #[serde(default)]
    children: Vec<CompatEntityDescriptor>,
}

fn deserialize_compat_entity_name<'de, D>(deserializer: D) -> std::result::Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum CompatName {
        String(String),
        Option(Option<String>),
    }

    Ok(
        match <CompatName as serde::Deserialize>::deserialize(deserializer)? {
            CompatName::String(value) => value,
            CompatName::Option(value) => value.unwrap_or_default(),
        },
    )
}

fn find_files_with_suffix(dir: &Path, suffix: &str) -> Result<Vec<PathBuf>> {
    let mut results = Vec::new();
    if !dir.exists() {
        return Ok(results);
    }
    if dir.is_file() {
        if dir.to_string_lossy().ends_with(suffix) {
            results.push(dir.to_path_buf());
        }
        return Ok(results);
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            results.extend(find_files_with_suffix(&path, suffix)?);
        } else if path.to_string_lossy().ends_with(suffix) {
            results.push(path);
        }
    }
    results.sort();
    Ok(results)
}

fn same_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

fn scene_entity_count(scene: &forge_scene::Scene) -> usize {
    scene.entities.iter().map(entity_tree_count).sum()
}

fn scene_component_count(scene: &forge_scene::Scene) -> usize {
    scene.entities.iter().map(entity_tree_component_count).sum()
}

fn scene_has_component(scene: &forge_scene::Scene, type_name: &str) -> bool {
    scene
        .entities
        .iter()
        .any(|entity| entity_tree_has_component(entity, type_name))
}

fn entity_tree_count(entity: &forge_scene::EntityDescriptor) -> usize {
    1 + entity.children.iter().map(entity_tree_count).sum::<usize>()
}

fn compat_entity_tree_count(entity: &CompatEntityDescriptor) -> usize {
    let _ = (&entity.name, &entity.components);
    1 + entity
        .children
        .iter()
        .map(compat_entity_tree_count)
        .sum::<usize>()
}

fn entity_tree_component_count(entity: &forge_scene::EntityDescriptor) -> usize {
    entity.components.len()
        + entity
            .children
            .iter()
            .map(entity_tree_component_count)
            .sum::<usize>()
}

fn entity_tree_has_component(entity: &forge_scene::EntityDescriptor, type_name: &str) -> bool {
    entity
        .components
        .iter()
        .any(|component| component.type_name == type_name)
        || entity
            .children
            .iter()
            .any(|child| entity_tree_has_component(child, type_name))
}

fn ai_validation_next_commands(project_root: &Path, scene_override: Option<&str>) -> Vec<String> {
    let mut run = format!(
        "forge ai run --project {} --frames 120 --spawn-player --floor-y 0",
        project_root.display()
    );
    if let Some(scene) = scene_override {
        run.push_str(" --scene ");
        run.push_str(scene);
    }
    vec![
        format!("forge ai validate-game-data {}", project_root.display()),
        run,
        format!(
            "forge ai check --manifest-path {}",
            project_root.join("Cargo.toml").display()
        ),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AiGameKind {
    VoxelPlanetRts,
    ForgeBladeguard,
}

impl AiGameKind {
    fn name(self) -> &'static str {
        match self {
            Self::VoxelPlanetRts => "voxel_planet_rts",
            Self::ForgeBladeguard => "forge_bladeguard",
        }
    }
}

struct AiSession {
    app: forge_app::App,
    project_root: Option<PathBuf>,
    scene_path: Option<PathBuf>,
    game: Option<AiGameKind>,
}

impl AiSession {
    fn new() -> Self {
        let mut app = forge_app::App::new();
        configure_ai_headless_app(&mut app);
        Self {
            app,
            project_root: None,
            scene_path: None,
            game: None,
        }
    }

    fn new_voxel_planet_rts() -> Self {
        let mut app = forge_app::App::new();
        voxel_planet_rts::configure_headless_app(&mut app);
        app.step(1);
        Self {
            app,
            project_root: None,
            scene_path: None,
            game: Some(AiGameKind::VoxelPlanetRts),
        }
    }

    fn new_forge_bladeguard() -> Self {
        let mut app = forge_app::App::new();
        forge_bladeguard_game::configure_headless_app(&mut app);
        app.step(1);
        Self {
            app,
            project_root: None,
            scene_path: None,
            game: Some(AiGameKind::ForgeBladeguard),
        }
    }

    fn reset_empty(&mut self) {
        *self = match self.game {
            Some(AiGameKind::VoxelPlanetRts) => Self::new_voxel_planet_rts(),
            Some(AiGameKind::ForgeBladeguard) => Self::new_forge_bladeguard(),
            None => Self::new(),
        };
    }

    fn load_startup_scene(
        &mut self,
        project: Option<&Path>,
        scene: Option<&str>,
    ) -> Result<PathBuf> {
        let scene_path = match project {
            Some(project_path) => {
                let project = ForgeProject::load(project_path)
                    .map_err(|error| anyhow::anyhow!("Failed to open project: {}", error))?;
                let project_root = project.root().to_path_buf();
                let scene_path = resolve_scene_path(&project, scene);
                self.project_root = Some(project_root);
                scene_path
            }
            None => scene
                .map(PathBuf::from)
                .ok_or_else(|| anyhow::anyhow!("load_scene requires either project or scene"))?,
        };
        self.load_scene_path(&scene_path)?;
        Ok(scene_path)
    }

    fn load_scene_path(&mut self, scene_path: &Path) -> Result<usize> {
        if !scene_path.exists() {
            anyhow::bail!("Scene file not found: {}", scene_path.display());
        }
        let scene = forge_scene::load_scene(scene_path)
            .with_context(|| format!("Failed to load scene: {}", scene_path.display()))?;
        let entity_count = scene.entities.len();
        forge_scene::SceneSpawner::new()
            .spawn_scene(self.app.world_mut(), &scene)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        self.scene_path = Some(scene_path.to_path_buf());
        Ok(entity_count)
    }

    fn set_floor(&mut self, y: f32) {
        if let Some(pw) = self
            .app
            .world_mut()
            .resource_mut::<forge_physics::PhysicsWorld>()
        {
            pw.add_static_halfspace_floor(y);
        }
    }

    fn spawn_player_from_str(&mut self, position: &str) -> Result<u32> {
        self.spawn_player(parse_vec3_csv(position)?)
    }

    fn spawn_player_from_request(&mut self, request: &serde_json::Value) -> Result<u32> {
        let position = parse_position_field(request, "position")?.unwrap_or(forge_math::Vec3::ZERO);
        self.spawn_player(position)
    }

    fn spawn_player(&mut self, position: forge_math::Vec3) -> Result<u32> {
        let player_class = forge_physics::PlayerClass::default();
        let spawn_opts = forge_physics::SpawnPlayerOpts {
            camera_mode_override: Some(forge_physics::CameraMode::FirstPerson),
            yaw: 0.0,
        };
        let entity = forge_physics::spawn_player_entity(
            self.app.world_mut(),
            position,
            &player_class,
            &spawn_opts,
        );
        Ok(entity.index())
    }

    fn queue_replay(&mut self, mut replay: forge_input::replay::InputReplay) -> usize {
        let base_frame = self
            .app
            .world()
            .resource::<forge_input::replay::InputReplayQueue>()
            .map(|queue| queue.current_frame)
            .unwrap_or(0);
        let frame_count = replay.frames.len();
        for frame in &mut replay.frames {
            frame.frame = frame.frame.saturating_add(base_frame);
        }

        if let Some(queue) = self
            .app
            .world_mut()
            .resource_mut::<forge_input::replay::InputReplayQueue>()
        {
            queue.replay.frames.extend(replay.frames);
        } else {
            self.app
                .insert_resource(forge_input::replay::InputReplayQueue {
                    replay,
                    current_frame: 0,
                });
        }
        frame_count
    }

    fn refresh_observation(&mut self) {
        ai_sync_game_camera_state_system(self.app.world_mut());
        ai_sync_rts_camera_obs_system(self.app.world_mut());
        forge_physics::character_obs_bridge_system(self.app.world_mut());
        forge_physics::camera_obs_bridge_system(self.app.world_mut());
        forge_observe::observation_update_system(self.app.world_mut());
        ai_sync_rts_observation_extras(self.app.world_mut());
    }

    fn observation(&mut self) -> Result<forge_observe::Observation> {
        self.refresh_observation();
        current_observation(&self.app)
    }

    fn simulation_tick(&self) -> u64 {
        simulation_tick(&self.app)
    }

    fn queue_current_frame(&self) -> u32 {
        self.app
            .world()
            .resource::<forge_input::replay::InputReplayQueue>()
            .map(|queue| queue.current_frame)
            .unwrap_or(0)
    }

    fn handle_request(&mut self, request: serde_json::Value) -> serde_json::Value {
        let id = request.get("id").cloned();
        let response = match self.handle_request_inner(&request) {
            Ok(response) => response,
            Err(error) => serde_json::json!({
                "ok": false,
                "error": error.to_string(),
                "simulation_tick": self.simulation_tick(),
            }),
        };
        with_request_id(response, id)
    }

    fn handle_request_inner(&mut self, request: &serde_json::Value) -> Result<serde_json::Value> {
        let cmd = ai_request_command(request)
            .ok_or_else(|| anyhow::anyhow!("Missing string field: cmd"))?;

        match cmd {
            "help" => Ok(serde_json::json!({
                "ok": true,
                "kind": "ai_help",
                "commands": ai_serve_command_names(),
                "examples": [
                    {"cmd": "spawn_player", "position": [0, 0, 0]},
                    {"cmd": "set_floor", "y": 0},
                    {"cmd": "hold_key", "key": "KeyW", "frames": 60},
                    {"cmd": "spawn_rts_unit", "name": "Scout", "faction": 1, "position": [4, 0, 4]},
                    {"cmd": "select_units", "faction": 1},
                    {"cmd": "issue_move_order", "target": [12, 0, 12]},
                    {"cmd": "query_rts"},
                    {"cmd": "query_game"},
                    {"cmd": "bladeguard_aim"},
                    {"cmd": "bladeguard_slash", "step_frames": 8},
                    {"cmd": "query_bladeguard"},
                    {"cmd": "step", "frames": 60},
                    {"cmd": "observe"}
                ],
            })),
            "ping" => Ok(serde_json::json!({
                "ok": true,
                "kind": "pong",
                "simulation_tick": self.simulation_tick(),
            })),
            "observe" => Ok(self.observe_response("ai_observe")?),
            "step" => {
                let frames = json_u32(request, "frames").unwrap_or(1);
                self.app.step(frames);
                let mut response = self.observe_response("ai_step")?;
                response["frames"] = serde_json::json!(frames);
                Ok(response)
            }
            "hold_key" => {
                let key = json_str(request, "key")
                    .or_else(|| json_str(request, "code"))
                    .unwrap_or("KeyW");
                let frames = json_u32(request, "frames")
                    .or_else(|| json_u32(request, "hold_frames"))
                    .unwrap_or(1);
                let queued_frames =
                    self.queue_replay(forge_input::replay::InputReplay::hold_key(key, frames));
                let step_frames = json_u32(request, "step_frames").unwrap_or(0);
                if step_frames > 0 {
                    self.app.step(step_frames);
                }
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_input_queued",
                    "queued_frames": queued_frames,
                    "queue_current_frame": self.queue_current_frame(),
                    "step_frames": step_frames,
                    "simulation_tick": self.simulation_tick(),
                    "observation": self.observation()?,
                }))
            }
            "inject_input" => {
                let replay = replay_from_json(request)?;
                let queued_frames = self.queue_replay(replay);
                let step_frames = json_u32(request, "step_frames").unwrap_or(0);
                if step_frames > 0 {
                    self.app.step(step_frames);
                }
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_input_queued",
                    "queued_frames": queued_frames,
                    "queue_current_frame": self.queue_current_frame(),
                    "step_frames": step_frames,
                    "simulation_tick": self.simulation_tick(),
                    "observation": self.observation()?,
                }))
            }
            "spawn_player" => {
                let entity = self.spawn_player_from_request(request)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_player_spawned",
                    "entity": entity,
                    "simulation_tick": self.simulation_tick(),
                    "observation": self.observation()?,
                }))
            }
            "set_floor" => {
                let y = json_f32(request, "y")
                    .or_else(|| json_f32(request, "floor_y"))
                    .unwrap_or(0.0);
                self.set_floor(y);
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_floor_set",
                    "y": y,
                    "simulation_tick": self.simulation_tick(),
                }))
            }
            "load_scene" => {
                let clear = json_bool(request, "clear").unwrap_or(false);
                if clear {
                    self.reset_empty();
                }
                let project_path = json_str(request, "project").map(PathBuf::from);
                let scene = json_str(request, "scene").or_else(|| json_str(request, "path"));
                let scene_path = self.load_startup_scene(project_path.as_deref(), scene)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_scene_loaded",
                    "scene": scene_path.display().to_string(),
                    "simulation_tick": self.simulation_tick(),
                    "observation": self.observation()?,
                }))
            }
            "reset" => {
                self.reset_empty();
                if let Some(y) = json_f32(request, "floor_y").or_else(|| json_f32(request, "y")) {
                    self.set_floor(y);
                }
                let project_path = json_str(request, "project").map(PathBuf::from);
                let scene = json_str(request, "scene").or_else(|| json_str(request, "path"));
                let loaded_scene = if project_path.is_some() || scene.is_some() {
                    Some(self.load_startup_scene(project_path.as_deref(), scene)?)
                } else {
                    None
                };
                let spawned_player = if json_bool(request, "spawn_player").unwrap_or(false) {
                    Some(self.spawn_player_from_request(request)?)
                } else {
                    None
                };
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_reset",
                    "scene": loaded_scene.map(|path| path.display().to_string()),
                    "spawned_player": spawned_player,
                    "simulation_tick": self.simulation_tick(),
                    "observation": self.observation()?,
                }))
            }
            "set_time_scale" => {
                let scale = json_f32(request, "scale").unwrap_or(1.0).max(0.0);
                self.app.insert_resource(forge_app::TimeScale(scale));
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_time_scale_set",
                    "scale": scale,
                    "simulation_tick": self.simulation_tick(),
                }))
            }
            "create_walk_grid" => {
                let width = json_u32(request, "width").unwrap_or(64).max(1);
                let height = json_u32(request, "height").unwrap_or(width).max(1);
                let cell = json_f32(request, "cell").unwrap_or(1.0).max(0.01);
                let mut grid = forge_navigation::WalkGrid::flat(width, height, cell);
                if let Some(origin) = parse_vec2_field(request, "origin")? {
                    grid.origin = origin;
                }
                self.app.insert_resource(grid);
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_walk_grid_created",
                    "width": width,
                    "height": height,
                    "cell": cell,
                    "origin": self.app.world().resource::<forge_navigation::WalkGrid>()
                        .map(|grid| [grid.origin.x, grid.origin.y])
                        .unwrap_or([0.0, 0.0]),
                    "simulation_tick": self.simulation_tick(),
                }))
            }
            "set_walkable" => {
                let changed = set_walkable_from_request(self.app.world_mut(), request)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_walk_grid_updated",
                    "changed": changed,
                    "simulation_tick": self.simulation_tick(),
                }))
            }
            "spawn_rts_unit" => {
                let entity = spawn_rts_unit_from_request(self.app.world_mut(), request)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_rts_unit_spawned",
                    "entity": entity,
                    "simulation_tick": self.simulation_tick(),
                    "rts": rts_snapshot_json(self.app.world()),
                }))
            }
            "select_units" => {
                let selected = select_units_from_request(self.app.world_mut(), request)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_rts_selection",
                    "selected": selected,
                    "simulation_tick": self.simulation_tick(),
                    "rts": rts_snapshot_json(self.app.world()),
                }))
            }
            "issue_move_order" | "move_selected" => {
                let result = issue_move_order_from_request(self.app.world_mut(), request)?;
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_rts_move_order",
                    "ordered": result.0,
                    "target": result.1,
                    "simulation_tick": self.simulation_tick(),
                    "rts": rts_snapshot_json(self.app.world()),
                }))
            }
            "query_rts" | "observe_rts" => Ok(serde_json::json!({
                "ok": true,
                "kind": "ai_rts_state",
                "simulation_tick": self.simulation_tick(),
                "rts": rts_snapshot_json(self.app.world()),
                "observation": self.observation()?,
            })),
            "bladeguard_aim" | "fps_aim" | "aim_at_enemy" => {
                if self.game != Some(AiGameKind::ForgeBladeguard) {
                    anyhow::bail!("bladeguard_aim requires ai serve --game forge_bladeguard");
                }
                let target_id = json_u32(request, "target_id")
                    .or_else(|| json_u32(request, "enemy_id"))
                    .or_else(|| json_u32(request, "target"));
                let aim = forge_bladeguard_game::aim_at_enemy(self.app.world_mut(), target_id);
                Ok(serde_json::json!({
                    "ok": aim.aimed,
                    "kind": "ai_bladeguard_aim",
                    "aim": aim,
                    "simulation_tick": self.simulation_tick(),
                    "snapshot": forge_bladeguard_game::snapshot(self.app.world()),
                    "observation": self.observation()?,
                }))
            }
            "bladeguard_slash" | "swing_sword" | "fps_fire" | "fire_weapon" => {
                if self.game != Some(AiGameKind::ForgeBladeguard) {
                    anyhow::bail!("bladeguard_slash requires ai serve --game forge_bladeguard");
                }
                let report = forge_bladeguard_game::swing_sword(self.app.world_mut());
                let step_frames = json_u32(request, "step_frames").unwrap_or(1);
                if step_frames > 0 {
                    self.app.step(step_frames);
                }
                Ok(serde_json::json!({
                    "ok": report.fired,
                    "kind": "ai_bladeguard_slash",
                    "report": report,
                    "step_frames": step_frames,
                    "simulation_tick": self.simulation_tick(),
                    "snapshot": forge_bladeguard_game::snapshot(self.app.world()),
                    "observation": self.observation()?,
                }))
            }
            "bladeguard_recover" | "recover_stamina" | "fps_reload" | "reload_weapon" => {
                if self.game != Some(AiGameKind::ForgeBladeguard) {
                    anyhow::bail!("bladeguard_recover requires ai serve --game forge_bladeguard");
                }
                let started = forge_bladeguard_game::start_reload(self.app.world_mut());
                let step_frames = json_u32(request, "step_frames").unwrap_or(0);
                if step_frames > 0 {
                    self.app.step(step_frames);
                }
                Ok(serde_json::json!({
                    "ok": started,
                    "kind": "ai_bladeguard_recover",
                    "started": started,
                    "step_frames": step_frames,
                    "simulation_tick": self.simulation_tick(),
                    "snapshot": forge_bladeguard_game::snapshot(self.app.world()),
                    "observation": self.observation()?,
                }))
            }
            "query_bladeguard" | "observe_bladeguard" | "query_fps" | "observe_fps" => {
                if self.game != Some(AiGameKind::ForgeBladeguard) {
                    anyhow::bail!("query_bladeguard requires ai serve --game forge_bladeguard");
                }
                Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_bladeguard_state",
                    "game": "forge_bladeguard",
                    "simulation_tick": self.simulation_tick(),
                    "snapshot": forge_bladeguard_game::snapshot(self.app.world()),
                    "observation": self.observation()?,
                }))
            }
            "query_game" | "query_voxel_planet_rts" => match self.game {
                Some(AiGameKind::VoxelPlanetRts) => Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_game_state",
                    "game": AiGameKind::VoxelPlanetRts.name(),
                    "simulation_tick": self.simulation_tick(),
                    "snapshot": voxel_planet_rts::snapshot(self.app.world()),
                    "observation": self.observation()?,
                })),
                Some(AiGameKind::ForgeBladeguard) => Ok(serde_json::json!({
                    "ok": true,
                    "kind": "ai_game_state",
                    "game": AiGameKind::ForgeBladeguard.name(),
                    "simulation_tick": self.simulation_tick(),
                    "snapshot": forge_bladeguard_game::snapshot(self.app.world()),
                    "observation": self.observation()?,
                })),
                None => anyhow::bail!("query_game requires ai serve --game <game>"),
            },
            "list_entities" => Ok(serde_json::json!({
                "ok": true,
                "kind": "ai_entities",
                "entities": list_entity_names(self.app.world()),
                "simulation_tick": self.simulation_tick(),
            })),
            "quit" | "exit" | "stop" => Ok(serde_json::json!({
                "ok": true,
                "kind": "ai_serve_stopped",
                "simulation_tick": self.simulation_tick(),
            })),
            other => Err(anyhow::anyhow!("Unknown ai serve command: {other}")),
        }
    }

    fn observe_response(&mut self, kind: &str) -> Result<serde_json::Value> {
        Ok(serde_json::json!({
            "ok": true,
            "kind": kind,
            "simulation_tick": self.simulation_tick(),
            "queue_current_frame": self.queue_current_frame(),
            "observation": self.observation()?,
        }))
    }
}

fn configure_ai_headless_app(app: &mut forge_app::App) {
    app.insert_resource(forge_app::FixedDt(Some(1.0 / 60.0)));
    app.insert_resource(forge_input::InputState::new());
    app.insert_resource(forge_input::default_player_bindings());
    app.insert_resource(forge_gameplay::SelectionSet::new());
    app.insert_resource(forge_gameplay::controllers::rts::RtsDragSelect::default());
    app.insert_resource(forge_gameplay::controllers::rts::RtsSelectionGroups::default());
    app.insert_resource(forge_scripting::ScriptEngine::new());
    app.insert_resource(forge_scripting::ScriptingActive);
    app.insert_resource(forge_observe::EventBuffer::new());
    app.insert_resource(forge_observe::Flags::default());
    app.insert_resource(forge_renderer::GameCameraState {
        active: true,
        mode: forge_renderer::GameCameraMode::FirstPerson,
        player_position: forge_math::Vec3::ZERO,
        yaw: 0.0,
        pitch: 0.0,
        ..forge_renderer::GameCameraState::default()
    });

    forge_physics::PhysicsPlugin.build(app.world_mut());
    app.insert_resource(forge_physics::PhysicsActive);
    app.world_mut()
        .resource_mut::<forge_app::PlayModeState>()
        .expect("App::new inserts PlayModeState")
        .mode = forge_app::PlayMode::Playing;

    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        ai_input_replay_then_map_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_gameplay::controllers::fps::character_controller_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_physics::ground_detection_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_physics::physics_update_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_gameplay::controllers::rts::rts_camera_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_gameplay::controllers::rts::rts_selection_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_gameplay::controllers::rts::rts_command_system,
    );
    app.add_system_to_stage(
        forge_app::stage_label::PRE_UPDATE,
        forge_gameplay::controllers::rts::rts_pathfind_system,
    );
    app.add_system(ai_script_update_system);
    app.add_system(ai_sync_game_camera_state_system);
    // Do not run `game_camera_system` in the headless AI loop. The standard
    // player helper attaches an active Camera to the player entity; that system
    // would write camera eye placement back into the same Transform the
    // character controller uses as the body position. For AI verification the
    // camera observation bridge is enough and keeps player motion authoritative.
    app.add_system(forge_physics::character_obs_bridge_system);
    app.add_system(forge_physics::camera_obs_bridge_system);
}

fn ai_input_replay_then_map_system(world: &mut forge_app::World) {
    let mut queue = world
        .resource::<forge_input::replay::InputReplayQueue>()
        .cloned()
        .unwrap_or_default();
    if let Some(state) = world.resource_mut::<forge_input::InputState>() {
        state.begin_frame();
        forge_input::replay::apply_input_replay_system(&mut queue, state);
    }
    world.insert_resource(queue);

    let Some(mut map) = world.remove_resource::<forge_input::InputMap>() else {
        return;
    };
    if let Some(input) = world.resource::<forge_input::InputState>() {
        map.update(input);
    }
    world.insert_resource(map);
}

fn ai_script_update_system(world: &mut forge_app::World) {
    let dt = world
        .resource::<forge_core::Time>()
        .map(|time| time.delta_seconds() as f64)
        .unwrap_or(1.0 / 60.0);
    forge_scripting::systems::script_update_system(world, dt);
}

fn ai_sync_game_camera_state_system(world: &mut forge_app::World) {
    let state = {
        let mut q = forge_app::forge_ecs::QueryState::<(
            &forge_physics::CharacterController,
            &forge_math::Transform,
        )>::new(world);
        let mut result: Option<forge_renderer::GameCameraState> = None;
        q.for_each(world, |(controller, transform)| {
            result = Some(forge_renderer::GameCameraState {
                active: true,
                mode: controller.camera_mode.into(),
                player_position: transform.translation,
                yaw: controller.yaw,
                pitch: controller.pitch,
                eye_height: controller.eye_height,
                distance: controller.camera_distance,
                height_offset: controller.camera_height_offset,
                ..forge_renderer::GameCameraState::default()
            });
        });
        result
    };

    if let Some(state) = state {
        world.insert_resource(state);
    }
}

fn ai_sync_rts_camera_obs_system(world: &mut forge_app::World) {
    let camera = {
        let mut q = forge_app::forge_ecs::QueryState::<
            &forge_gameplay::controllers::rts::RtsCameraController,
        >::new(world);
        let mut result = None;
        q.for_each(world, |ctrl| {
            let (sy, cy) = ctrl.yaw.sin_cos();
            let (sp, cp) = ctrl.pitch.sin_cos();
            let fwd = forge_math::Vec3::new(cy * cp, sp, sy * cp);
            let eye = ctrl.pivot - fwd * ctrl.altitude;
            result = Some(forge_observe::system::CameraObsState {
                pos: [eye.x, eye.y, eye.z],
                fwd: [fwd.x, fwd.y, fwd.z],
                mode: "TopDown".to_string(),
            });
        });
        result
    };
    if let Some(camera) = camera {
        world.insert_resource(camera);
    }
}

fn ai_sync_rts_observation_extras(world: &mut forge_app::World) {
    let selection = world
        .resource::<forge_gameplay::SelectionSet>()
        .map(|set| set.entities().iter().map(|e| e.index()).collect::<Vec<_>>())
        .unwrap_or_default();
    let entities_visible = {
        let mut q =
            forge_app::forge_ecs::QueryState::<&forge_gameplay::controllers::rts::RtsUnit>::new(
                world,
            );
        q.collect(world).len() as u32
    };
    if let Some(obs) = world.resource_mut::<forge_observe::Observation>() {
        obs.selection = selection;
        obs.entities_visible = entities_visible;
    }
}

fn rts_snapshot_json(world: &forge_app::World) -> serde_json::Value {
    let selected = world
        .resource::<forge_gameplay::SelectionSet>()
        .map(|set| set.entities().to_vec())
        .unwrap_or_default();

    let units = {
        let mut q = forge_app::forge_ecs::QueryState::<(
            forge_app::forge_ecs::Entity,
            &forge_gameplay::controllers::rts::RtsUnit,
            &forge_math::Transform,
            Option<&forge_gameplay::Health>,
            Option<&forge_gameplay::CommandQueue>,
            Option<&forge_navigation::NavAgent>,
            Option<&forge_scene::EntityName>,
        )>::new(world);
        let mut units = q
            .collect(world)
            .into_iter()
            .map(|(entity, unit, transform, health, queue, agent, name)| {
                serde_json::json!({
                    "id": entity.index(),
                    "name": name.map(|n| n.0.clone()),
                    "faction": unit.faction,
                    "move_speed": unit.move_speed,
                    "selection_radius": unit.selection_radius,
                    "pos": vec3_json(transform.translation),
                    "health": health.map(|h| serde_json::json!({
                        "current": h.current,
                        "max": h.max,
                        "fraction": h.fraction(),
                    })),
                    "order": queue.and_then(|q| q.current.as_ref()).map(order_json),
                    "queued_orders": queue.map(|q| q.queue.len()).unwrap_or(0),
                    "nav": agent.map(|a| serde_json::json!({
                        "path_len": a.path.len(),
                        "waypoint_index": a.index,
                        "idle": a.is_idle(),
                    })),
                    "selected": selected.contains(&entity),
                })
            })
            .collect::<Vec<_>>();
        units.sort_by_key(|unit| {
            unit.get("id")
                .and_then(|id| id.as_u64())
                .unwrap_or_default()
        });
        units
    };

    let wallets = {
        let mut q = forge_app::forge_ecs::QueryState::<(
            forge_app::forge_ecs::Entity,
            &forge_gameplay::Faction,
            &forge_gameplay::ResourceWallet,
            Option<&forge_scene::EntityName>,
        )>::new(world);
        let mut wallets = q
            .collect(world)
            .into_iter()
            .map(|(entity, faction, wallet, name)| {
                serde_json::json!({
                    "id": entity.index(),
                    "name": name.map(|n| n.0.clone()),
                    "faction": faction.0,
                    "primary": wallet.get(forge_gameplay::ResourceKind::Primary),
                    "secondary": wallet.get(forge_gameplay::ResourceKind::Secondary),
                    "tertiary": wallet.get(forge_gameplay::ResourceKind::Tertiary),
                })
            })
            .collect::<Vec<_>>();
        wallets.sort_by_key(|wallet| {
            wallet
                .get("faction")
                .and_then(|id| id.as_u64())
                .unwrap_or_default()
        });
        wallets
    };

    let resources = {
        let mut q = forge_app::forge_ecs::QueryState::<(
            forge_app::forge_ecs::Entity,
            &forge_math::Transform,
            &forge_gameplay::ResourceNode,
            Option<&forge_scene::EntityName>,
        )>::new(world);
        let mut resources = q
            .collect(world)
            .into_iter()
            .map(|(entity, transform, node, name)| {
                serde_json::json!({
                    "id": entity.index(),
                    "name": name.map(|n| n.0.clone()),
                    "kind": format!("{:?}", node.kind),
                    "remaining": node.remaining,
                    "pos": vec3_json(transform.translation),
                })
            })
            .collect::<Vec<_>>();
        resources.sort_by_key(|resource| {
            resource
                .get("id")
                .and_then(|id| id.as_u64())
                .unwrap_or_default()
        });
        resources
    };

    let grid = world.resource::<forge_navigation::WalkGrid>().map(|grid| {
        serde_json::json!({
            "width": grid.width,
            "height": grid.height,
            "cell": grid.cell,
            "origin": [grid.origin.x, grid.origin.y],
        })
    });

    serde_json::json!({
        "units": units,
        "selected": selected.iter().map(|e| e.index()).collect::<Vec<_>>(),
        "wallets": wallets,
        "resources": resources,
        "walk_grid": grid,
    })
}

fn spawn_rts_unit_from_request(
    world: &mut forge_app::World,
    request: &serde_json::Value,
) -> Result<u32> {
    let position = parse_position_field(request, "position")?.unwrap_or(forge_math::Vec3::ZERO);
    let faction = json_u32(request, "faction").unwrap_or(1);
    let speed = json_f32(request, "speed")
        .or_else(|| json_f32(request, "move_speed"))
        .unwrap_or(4.0)
        .max(0.1);
    let radius = json_f32(request, "radius")
        .or_else(|| json_f32(request, "selection_radius"))
        .unwrap_or(0.6)
        .max(0.05);
    let health = json_f32(request, "health").unwrap_or(100.0).max(1.0);
    let name = json_str(request, "name")
        .map(str::to_string)
        .unwrap_or_else(|| format!("RTS Unit {}", world.entity_count()));

    let entity = world.spawn((
        forge_scene::EntityName(name),
        forge_math::Transform::from_translation(position),
        forge_gameplay::controllers::rts::RtsUnit {
            faction,
            move_speed: speed,
            selection_radius: radius,
        },
        forge_gameplay::Selectable { radius },
        forge_navigation::NavAgent::new(speed, radius),
        forge_gameplay::CommandQueue::default(),
        forge_gameplay::Faction(faction as u16),
        forge_gameplay::Health::new(health),
    ));

    if json_bool(request, "attack").unwrap_or(false)
        || json_f32(request, "attack_damage").is_some()
        || json_f32(request, "attack_range").is_some()
    {
        world.insert(
            entity,
            forge_gameplay::Attack::new(
                json_f32(request, "attack_range").unwrap_or(5.0),
                json_f32(request, "attack_damage").unwrap_or(10.0),
                json_f32(request, "attack_cooldown").unwrap_or(1.0),
            ),
        );
    }

    if json_bool(request, "selected").unwrap_or(false) {
        set_selection(world, vec![entity], false);
    }

    Ok(entity.index())
}

fn set_walkable_from_request(
    world: &mut forge_app::World,
    request: &serde_json::Value,
) -> Result<usize> {
    let value = json_bool(request, "walkable")
        .or_else(|| json_bool(request, "value"))
        .unwrap_or(true);
    let mut cells = Vec::new();

    if let Some(raw_cells) = request.get("cells").and_then(|value| value.as_array()) {
        for raw_cell in raw_cells {
            cells.push(parse_cell(raw_cell)?);
        }
    }
    if let (Some(x), Some(z)) = (json_u32(request, "x"), json_u32(request, "z")) {
        cells.push((x, z));
    }
    if let (Some(min), Some(max)) = (
        request.get("min").map(parse_cell).transpose()?,
        request.get("max").map(parse_cell).transpose()?,
    ) {
        let min_x = min.0.min(max.0);
        let max_x = min.0.max(max.0);
        let min_z = min.1.min(max.1);
        let max_z = min.1.max(max.1);
        for z in min_z..=max_z {
            for x in min_x..=max_x {
                cells.push((x, z));
            }
        }
    }

    let Some(grid) = world.resource_mut::<forge_navigation::WalkGrid>() else {
        anyhow::bail!("No WalkGrid resource. Call create_walk_grid first.");
    };
    for cell in &cells {
        grid.set_walkable(*cell, value);
    }
    Ok(cells.len())
}

fn select_units_from_request(
    world: &mut forge_app::World,
    request: &serde_json::Value,
) -> Result<Vec<u32>> {
    let ids = json_u32_array(request, "ids")
        .or_else(|| json_u32_array(request, "entities"))
        .unwrap_or_default();
    let name_contains = json_str(request, "name_contains")
        .or_else(|| json_str(request, "name"))
        .map(|name| name.to_ascii_lowercase());
    let explicit_faction = json_u32(request, "faction");
    let all = json_bool(request, "all").unwrap_or(false);
    let clear = json_bool(request, "clear").unwrap_or(true);
    let limit = json_u32(request, "limit").map(|n| n as usize);
    let local_faction = world
        .resource::<forge_gameplay::FactionTable>()
        .and_then(|table| table.local_player)
        .map(|faction| faction.0 as u32);
    let faction = explicit_faction.or_else(|| {
        if ids.is_empty() && name_contains.is_none() && !all {
            local_faction
        } else {
            None
        }
    });

    let mut q = forge_app::forge_ecs::QueryState::<(
        forge_app::forge_ecs::Entity,
        &forge_gameplay::controllers::rts::RtsUnit,
        Option<&forge_scene::EntityName>,
    )>::new(world);
    let mut selected = q
        .collect(world)
        .into_iter()
        .filter(|(entity, unit, name)| {
            let id_match = ids.is_empty() || ids.contains(&entity.index());
            let faction_match = faction.map(|f| unit.faction == f).unwrap_or(true);
            let name_match = name_contains
                .as_ref()
                .map(|needle| {
                    name.map(|n| n.0.to_ascii_lowercase().contains(needle))
                        .unwrap_or(false)
                })
                .unwrap_or(true);
            id_match && faction_match && name_match
        })
        .map(|(entity, _, _)| entity)
        .collect::<Vec<_>>();
    selected.sort_by_key(|entity| entity.index());
    if let Some(limit) = limit {
        selected.truncate(limit);
    }

    let selected_ids = selected
        .iter()
        .map(|entity| entity.index())
        .collect::<Vec<_>>();
    set_selection(world, selected, clear);
    Ok(selected_ids)
}

fn issue_move_order_from_request(
    world: &mut forge_app::World,
    request: &serde_json::Value,
) -> Result<(Vec<u32>, [f32; 3])> {
    let target = match parse_position_field(request, "target")? {
        Some(target) => target,
        None => parse_position_field(request, "position")?
            .ok_or_else(|| anyhow::anyhow!("issue_move_order requires target: [x, y, z]"))?,
    };
    let append = json_bool(request, "append").unwrap_or(false);
    let entities = rts_order_entities_from_request(world, request);
    if entities.is_empty() {
        anyhow::bail!("No RTS units matched for move order");
    }

    for entity in &entities {
        if !world.has::<forge_gameplay::CommandQueue>(*entity) {
            world.insert(*entity, forge_gameplay::CommandQueue::default());
        }
    }

    let count = entities.len() as i32;
    let cols = (count as f32).sqrt().ceil() as i32;
    let spacing = json_f32(request, "spacing").unwrap_or(2.0).max(0.0);

    for (i, entity) in entities.iter().enumerate() {
        let row = i as i32 / cols;
        let col = i as i32 % cols;
        let offset = forge_math::Vec3::new(
            (col - cols / 2) as f32 * spacing,
            0.0,
            (row - (count + cols - 1) / cols / 2) as f32 * spacing,
        );
        let dest = target + offset;
        if let Some(queue) = world.get_mut::<forge_gameplay::CommandQueue>(*entity) {
            if append {
                queue.push(forge_gameplay::Order::MoveTo(dest));
            } else {
                queue.replace(forge_gameplay::Order::MoveTo(dest));
            }
        }
        if let Some(agent) = world.get_mut::<forge_navigation::NavAgent>(*entity) {
            agent.clear_path();
            agent.repath_cooldown = 0.0;
        }
    }

    Ok((
        entities.iter().map(|entity| entity.index()).collect(),
        vec3_json(target),
    ))
}

fn rts_order_entities_from_request(
    world: &forge_app::World,
    request: &serde_json::Value,
) -> Vec<forge_app::forge_ecs::Entity> {
    let ids = json_u32_array(request, "ids")
        .or_else(|| json_u32_array(request, "entities"))
        .unwrap_or_default();
    let faction = json_u32(request, "faction");
    if !ids.is_empty() || faction.is_some() {
        let mut q = forge_app::forge_ecs::QueryState::<(
            forge_app::forge_ecs::Entity,
            &forge_gameplay::controllers::rts::RtsUnit,
        )>::new(world);
        let mut entities = q
            .collect(world)
            .into_iter()
            .filter(|(entity, unit)| {
                (ids.is_empty() || ids.contains(&entity.index()))
                    && faction.map(|f| unit.faction == f).unwrap_or(true)
            })
            .map(|(entity, _)| entity)
            .collect::<Vec<_>>();
        entities.sort_by_key(|entity| entity.index());
        return entities;
    }

    world
        .resource::<forge_gameplay::SelectionSet>()
        .map(|set| {
            set.entities()
                .iter()
                .copied()
                .filter(|entity| world.has::<forge_gameplay::controllers::rts::RtsUnit>(*entity))
                .collect()
        })
        .unwrap_or_default()
}

fn set_selection(
    world: &mut forge_app::World,
    entities: Vec<forge_app::forge_ecs::Entity>,
    clear: bool,
) {
    let old_selection = world
        .resource::<forge_gameplay::SelectionSet>()
        .map(|set| set.entities().to_vec())
        .unwrap_or_default();
    if clear {
        for entity in old_selection {
            let _ = world.remove::<forge_gameplay::Selected>(entity);
        }
    }
    if world.resource::<forge_gameplay::SelectionSet>().is_none() {
        world.insert_resource(forge_gameplay::SelectionSet::new());
    }
    if let Some(set) = world.resource_mut::<forge_gameplay::SelectionSet>() {
        if clear {
            set.clear();
        }
        for entity in &entities {
            set.add(*entity);
        }
    }
    for entity in entities {
        let _ = world.insert(entity, forge_gameplay::Selected);
    }
}

fn order_json(order: &forge_gameplay::Order) -> serde_json::Value {
    match order {
        forge_gameplay::Order::MoveTo(target) => {
            serde_json::json!({"type": "MoveTo", "target": vec3_json(*target)})
        }
        forge_gameplay::Order::AttackMove(target) => {
            serde_json::json!({"type": "AttackMove", "target": vec3_json(*target)})
        }
        forge_gameplay::Order::Attack(target) => {
            serde_json::json!({"type": "Attack", "target": target.index()})
        }
        forge_gameplay::Order::Gather(target) => {
            serde_json::json!({"type": "Gather", "target": target.index()})
        }
        forge_gameplay::Order::Build(build) => serde_json::json!({
            "type": "Build",
            "prefab": build.prefab,
            "site": vec3_json(build.site),
        }),
        forge_gameplay::Order::Hold => serde_json::json!({"type": "Hold"}),
        forge_gameplay::Order::Stop => serde_json::json!({"type": "Stop"}),
    }
}

fn vec3_json(v: forge_math::Vec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

fn current_observation(app: &forge_app::App) -> Result<forge_observe::Observation> {
    app.world()
        .resource::<forge_observe::Observation>()
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("Observation resource is missing"))
}

fn ai_serve_command_names() -> &'static [&'static str] {
    &[
        "help",
        "ping",
        "observe",
        "step",
        "hold_key",
        "inject_input",
        "spawn_player",
        "set_floor",
        "load_scene",
        "reset",
        "set_time_scale",
        "create_walk_grid",
        "set_walkable",
        "spawn_rts_unit",
        "select_units",
        "issue_move_order",
        "query_rts",
        "bladeguard_aim",
        "bladeguard_slash",
        "bladeguard_recover",
        "query_bladeguard",
        "query_game",
        "list_entities",
        "quit",
    ]
}

fn write_json_line(writer: &mut impl Write, value: &serde_json::Value) -> Result<()> {
    writeln!(writer, "{}", serde_json::to_string(value)?)?;
    writer.flush()?;
    Ok(())
}

fn ai_request_command(request: &serde_json::Value) -> Option<&str> {
    request
        .get("cmd")
        .or_else(|| request.get("command"))
        .and_then(|value| value.as_str())
}

fn with_request_id(
    mut response: serde_json::Value,
    id: Option<serde_json::Value>,
) -> serde_json::Value {
    if let (Some(id), Some(map)) = (id, response.as_object_mut()) {
        map.insert("id".to_string(), id);
    }
    response
}

fn json_str<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(|value| value.as_str())
}

fn json_bool(value: &serde_json::Value, key: &str) -> Option<bool> {
    value.get(key).and_then(|value| value.as_bool())
}

fn json_u32(value: &serde_json::Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(|value| value.as_u64())
        .map(|value| value as u32)
}

fn json_u32_array(value: &serde_json::Value, key: &str) -> Option<Vec<u32>> {
    value.get(key).and_then(|value| {
        value.as_array().map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_u64().map(|id| id as u32))
                .collect()
        })
    })
}

fn json_f32(value: &serde_json::Value, key: &str) -> Option<f32> {
    value
        .get(key)
        .and_then(|value| value.as_f64())
        .map(|value| value as f32)
}

fn observed_player_pos(obs: &forge_observe::Observation) -> Option<[f32; 3]> {
    obs.player.as_ref().map(|player| player.pos)
}

fn simulation_tick(app: &forge_app::App) -> u64 {
    app.world()
        .resource::<forge_app::SimulationTick>()
        .map(|tick| tick.0)
        .unwrap_or(0)
}

fn parse_vec3_csv(value: &str) -> Result<forge_math::Vec3> {
    let parts: Vec<&str> = value.split(',').map(str::trim).collect();
    if parts.len() != 3 {
        anyhow::bail!("Expected x,y,z vector, got '{}'", value);
    }
    let x = parts[0].parse::<f32>()?;
    let y = parts[1].parse::<f32>()?;
    let z = parts[2].parse::<f32>()?;
    Ok(forge_math::Vec3::new(x, y, z))
}

fn parse_position_field(value: &serde_json::Value, key: &str) -> Result<Option<forge_math::Vec3>> {
    let Some(raw) = value.get(key) else {
        return Ok(None);
    };
    if let Some(text) = raw.as_str() {
        return parse_vec3_csv(text).map(Some);
    }
    let Some(arr) = raw.as_array() else {
        anyhow::bail!("{key} must be either \"x,y,z\" or [x, y, z]");
    };
    if arr.len() != 3 {
        anyhow::bail!("{key} must have exactly 3 elements");
    }
    let x = arr[0]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("{key}[0] must be a number"))? as f32;
    let y = arr[1]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("{key}[1] must be a number"))? as f32;
    let z = arr[2]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("{key}[2] must be a number"))? as f32;
    Ok(Some(forge_math::Vec3::new(x, y, z)))
}

fn parse_vec2_field(value: &serde_json::Value, key: &str) -> Result<Option<forge_math::Vec2>> {
    let Some(raw) = value.get(key) else {
        return Ok(None);
    };
    if let Some(text) = raw.as_str() {
        let parts: Vec<&str> = text.split(',').map(str::trim).collect();
        if parts.len() != 2 {
            anyhow::bail!("{key} must be either \"x,z\" or [x, z]");
        }
        return Ok(Some(forge_math::Vec2::new(
            parts[0].parse::<f32>()?,
            parts[1].parse::<f32>()?,
        )));
    }
    let Some(arr) = raw.as_array() else {
        anyhow::bail!("{key} must be either \"x,z\" or [x, z]");
    };
    if arr.len() != 2 {
        anyhow::bail!("{key} must have exactly 2 elements");
    }
    let x = arr[0]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("{key}[0] must be a number"))? as f32;
    let z = arr[1]
        .as_f64()
        .ok_or_else(|| anyhow::anyhow!("{key}[1] must be a number"))? as f32;
    Ok(Some(forge_math::Vec2::new(x, z)))
}

fn parse_cell(value: &serde_json::Value) -> Result<(u32, u32)> {
    if let Some(arr) = value.as_array() {
        if arr.len() != 2 {
            anyhow::bail!("grid cell arrays must be [x, z]");
        }
        let x = arr[0]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("grid cell x must be an unsigned integer"))?
            as u32;
        let z = arr[1]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("grid cell z must be an unsigned integer"))?
            as u32;
        return Ok((x, z));
    }
    let Some(object) = value.as_object() else {
        anyhow::bail!("grid cell must be [x, z] or {{\"x\": ..., \"z\": ...}}");
    };
    let x = object
        .get("x")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| anyhow::anyhow!("grid cell missing unsigned integer x"))? as u32;
    let z = object
        .get("z")
        .and_then(|value| value.as_u64())
        .ok_or_else(|| anyhow::anyhow!("grid cell missing unsigned integer z"))? as u32;
    Ok((x, z))
}

fn replay_from_json(request: &serde_json::Value) -> Result<forge_input::replay::InputReplay> {
    let mut replay = forge_input::replay::InputReplay::default();

    if let Some(path) = json_str(request, "replay_path").or_else(|| json_str(request, "replay")) {
        let file_replay = forge_input::replay::InputReplay::load(path)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        replay.frames.extend(file_replay.frames);
    }

    if let Some(keys) = request.get("keys").and_then(|value| value.as_array()) {
        for key_event in keys {
            let code = json_str(key_event, "code")
                .or_else(|| json_str(key_event, "key"))
                .ok_or_else(|| anyhow::anyhow!("key event missing code"))?;
            let state = json_str(key_event, "state").unwrap_or("Down");
            let frame = json_u32(key_event, "frame").unwrap_or(0);
            match state {
                "Down" => {
                    replay.frames.push(forge_input::replay::InputFrame {
                        frame,
                        keys_down: vec![code.to_string()],
                        ..Default::default()
                    });
                    if let Some(hold_frames) = json_u32(key_event, "hold_frames") {
                        replay.frames.push(forge_input::replay::InputFrame {
                            frame: frame.saturating_add(hold_frames),
                            keys_up: vec![code.to_string()],
                            ..Default::default()
                        });
                    }
                }
                "Up" => replay.frames.push(forge_input::replay::InputFrame {
                    frame,
                    keys_up: vec![code.to_string()],
                    ..Default::default()
                }),
                other => anyhow::bail!("invalid key state '{other}', expected Down or Up"),
            }
        }
    }

    if let Some(mouse_events) = request.get("mouse").and_then(|value| value.as_array()) {
        for mouse_event in mouse_events {
            let frame = json_u32(mouse_event, "frame").unwrap_or(0);
            if let Some(button) = json_str(mouse_event, "button") {
                let state = json_str(mouse_event, "state").unwrap_or("Down");
                match state {
                    "Down" => {
                        replay.frames.push(forge_input::replay::InputFrame {
                            frame,
                            mouse_down: vec![button.to_string()],
                            ..Default::default()
                        });
                        if let Some(hold_frames) = json_u32(mouse_event, "hold_frames") {
                            replay.frames.push(forge_input::replay::InputFrame {
                                frame: frame.saturating_add(hold_frames),
                                mouse_up: vec![button.to_string()],
                                ..Default::default()
                            });
                        }
                    }
                    "Up" => replay.frames.push(forge_input::replay::InputFrame {
                        frame,
                        mouse_up: vec![button.to_string()],
                        ..Default::default()
                    }),
                    other => {
                        anyhow::bail!("invalid mouse state '{other}', expected Down or Up");
                    }
                }
            }

            if json_f32(mouse_event, "dx").is_some() || json_f32(mouse_event, "dy").is_some() {
                let dx = json_f32(mouse_event, "dx").unwrap_or(0.0);
                let dy = json_f32(mouse_event, "dy").unwrap_or(0.0);
                replay.frames.push(forge_input::replay::InputFrame {
                    frame,
                    mouse_dx: dx,
                    mouse_dy: dy,
                    ..Default::default()
                });
            }
        }
    }

    Ok(replay)
}

fn list_entity_names(world: &forge_app::World) -> Vec<serde_json::Value> {
    let mut query = forge_app::forge_ecs::QueryState::<(
        forge_app::forge_ecs::Entity,
        &forge_scene::EntityName,
    )>::new(world);
    let mut entities = Vec::new();
    query.for_each(world, |(entity, name)| {
        entities.push(serde_json::json!({
            "id": entity.index(),
            "name": name.0,
        }));
    });
    entities
}

fn run_cargo_json(args: &[String]) -> Result<serde_json::Value> {
    let start = std::time::Instant::now();
    let output = Command::new("cargo")
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .with_context(|| format!("Failed to run cargo {}", args.join(" ")))?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    Ok(serde_json::json!({
        "command": std::iter::once("cargo".to_string()).chain(args.iter().cloned()).collect::<Vec<_>>(),
        "success": output.status.success(),
        "exit_code": output.status.code(),
        "duration_ms": start.elapsed().as_millis(),
        "stdout_tail": tail_chars(&stdout, 12000),
        "stderr_tail": tail_chars(&stderr, 12000),
    }))
}

fn tail_chars(value: &str, max_chars: usize) -> String {
    let char_count = value.chars().count();
    if char_count <= max_chars {
        return value.to_string();
    }
    value.chars().skip(char_count - max_chars).collect()
}

fn print_json_and_exit_on_failure(value: serde_json::Value, ok: bool) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(&value)?);
    if !ok {
        std::process::exit(1);
    }
    Ok(())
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

    #[test]
    fn resolve_template_dir_accepts_ai_friendly_aliases() {
        assert_eq!(resolve_template_dir("fps"), Some("first_person"));
        assert_eq!(resolve_template_dir("bladeguard"), Some("first_person"));
        assert_eq!(resolve_template_dir("fp_melee"), Some("first_person"));
        assert!(AVAILABLE_TEMPLATES.contains(&"bladeguard"));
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
    fn validate_game_data_accepts_project_dir_and_manifest_path() {
        let dir = unique_temp_dir("validate").join("validated_game");
        cmd_new(&dir, "default").unwrap();

        let output = validate_game_data(&dir, None);
        assert_eq!(output["ok"].as_bool(), Some(true), "{output:#}");
        assert_eq!(output["kind"].as_str(), Some("ai_game_data_validation"));
        assert_eq!(output["config"]["name"].as_str(), Some("validated_game"));
        assert!(
            output["files"]["scenes"]
                .as_array()
                .map(|scenes| {
                    scenes
                        .iter()
                        .any(|scene| scene["selected"].as_bool() == Some(true))
                })
                .unwrap_or(false),
            "selected scene summary missing: {output:#}"
        );

        let manifest_output = validate_game_data(&dir.join("project.ron"), None);
        assert_eq!(
            manifest_output["ok"].as_bool(),
            Some(true),
            "{manifest_output:#}"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    #[test]
    fn validate_game_data_reports_bad_scene() {
        let dir = unique_temp_dir("validate_bad_scene").join("bad_scene_game");
        cmd_new(&dir, "default").unwrap();
        std::fs::write(dir.join("scenes/main.scene.ron"), "not valid scene ron").unwrap();

        let output = validate_game_data(&dir, None);
        assert_eq!(output["ok"].as_bool(), Some(false), "{output:#}");
        assert!(
            output["errors"]
                .as_array()
                .map(|errors| errors.iter().any(|error| error
                    .as_str()
                    .map(|error| error.contains("Scene parse failed"))
                    .unwrap_or(false)))
                .unwrap_or(false),
            "scene parse error missing: {output:#}"
        );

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
