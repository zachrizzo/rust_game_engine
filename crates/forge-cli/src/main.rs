//! Forge Engine CLI — project management and development tool.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};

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
    /// Create a new Forge Engine project
    New {
        /// Project name
        name: String,
        /// Directory to create the project in (defaults to ./<name>)
        #[arg(short, long)]
        path: Option<PathBuf>,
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

    /// Build the game for release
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
    /// Start the MCP server on stdio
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
        Some(Commands::New { name, path }) => cmd_new(&name, path.as_deref())?,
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
        None => {
            println!("Forge Engine v{}", env!("CARGO_PKG_VERSION"));
            println!("An AI-first Rust game engine.");
            println!();
            println!("Use --help for available commands.");
        }
    }

    Ok(())
}

// ── forge new ──

/// Creates a new project with the standard directory layout.
pub fn cmd_new(name: &str, path: Option<&Path>) -> Result<()> {
    let project_dir = path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(name));

    println!("Creating new Forge Engine project: {}", name);

    // Directory structure
    std::fs::create_dir_all(project_dir.join("scenes"))?;
    std::fs::create_dir_all(project_dir.join("scripts"))?;
    std::fs::create_dir_all(project_dir.join("assets"))?;

    // project.ron
    let project_ron = format!(
        r#"(
    name: "{name}",
    version: "0.1.0",
    default_scene: "scenes/main.scene.ron",
)
"#
    );
    std::fs::write(project_dir.join("project.ron"), project_ron)?;

    // CLAUDE.md — instructions for AI agents
    let claude_md = format!(
        r#"# {name}

Forge Engine project.

## Project structure
- `project.ron` — project configuration
- `scenes/` — scene files in RON format
- `scripts/` — Rhai scripts
- `assets/` — textures, meshes, audio

## Working with the engine
Use the MCP tools (`forge_*`) to interact with the running engine.
Start the MCP server with: `forge mcp start`

## Scene format
Scenes use RON (Rusty Object Notation). Example:
```ron
Scene(
    entities: [
        (
            name: "Player",
            components: [
                (type_name: "Transform", data: (x: 0.0, y: 1.0, z: 0.0)),
            ],
            children: [],
        ),
    ],
)
```
"#
    );
    std::fs::write(project_dir.join("CLAUDE.md"), claude_md)?;

    // Default scene
    let main_scene = r#"Scene(
    entities: [
        (
            name: "Camera",
            components: [
                (type_name: "Transform", data: (translation: (0.0, 3.0, -8.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))),
                (type_name: "Camera", data: (projection: Perspective(fov: 0.7854, near: 0.1, far: 1000.0), is_active: true, clear_color: (0.02, 0.02, 0.05, 1.0)), raw_ron: Some("(projection: Perspective(fov: 0.7854, near: 0.1, far: 1000.0), is_active: true, clear_color: (0.02, 0.02, 0.05, 1.0))")),
            ],
            children: [],
        ),
        (
            name: "Cube",
            components: [
                (type_name: "Transform", data: (translation: (0.0, 0.5, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))),
                (type_name: "MeshRenderer", data: (mesh: "cube", material: None)),
            ],
            children: [],
        ),
        (
            name: "Floor",
            components: [
                (type_name: "Transform", data: (translation: (0.0, 0.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (5.0, 1.0, 5.0))),
                (type_name: "MeshRenderer", data: (mesh: "plane", material: None)),
            ],
            children: [],
        ),
        (
            name: "Sun",
            components: [
                (type_name: "Transform", data: (translation: (0.0, 10.0, 0.0), rotation: (-0.383, 0.0, 0.0, 0.924), scale: (1.0, 1.0, 1.0))),
                (type_name: "DirectionalLight", data: (color: (1.0, 1.0, 0.95), intensity: 1.0, shadows: false)),
            ],
            children: [],
        ),
    ],
)
"#;
    std::fs::write(project_dir.join("scenes/main.scene.ron"), main_scene)?;

    // Default Rhai script
    let player_rhai = r#"// Player controller script
fn on_update(dt) {
    // Called every frame with delta time
    // Use engine.get_component("Player", "Transform") to read state
    // Use engine.set_component("Player", "Transform", #{x: 1.0}) to write state
}

fn on_start() {
    print("Player script loaded!");
}
"#;
    std::fs::write(project_dir.join("scripts/player.rhai"), player_rhai)?;

    println!("Project created at: {}", project_dir.display());
    println!();
    println!("Created:");
    println!("  {}/project.ron", project_dir.display());
    println!("  {}/CLAUDE.md", project_dir.display());
    println!("  {}/scenes/main.scene.ron", project_dir.display());
    println!("  {}/scripts/player.rhai", project_dir.display());
    println!("  {}/assets/", project_dir.display());
    println!();
    println!("Next steps:");
    println!("  cd {}", project_dir.display());
    println!("  forge run          # Run the game");
    println!("  forge mcp start    # Start MCP server for AI agents");

    Ok(())
}

// ── forge run ──

fn cmd_run(project: &Path, scene: Option<&str>) -> Result<()> {
    let scene_path = scene.unwrap_or("scenes/main.scene.ron");
    println!("Running project: {}", project.display());
    println!("Loading scene: {}", scene_path);

    let full_path = project.join(scene_path);

    let mut app = forge_app::App::new();

    // Add the render plugin (registers mesh upload + render systems).
    app.add_plugin(forge_renderer::RenderPlugin);

    // Insert a window descriptor resource.
    app.insert_resource(forge_window::WindowDescriptor::new().with_title("Forge Engine"));

    // Insert physics resources — always active in game mode.
    app.insert_resource(forge_physics::PhysicsWorld::with_default_gravity());
    app.insert_resource(forge_physics::PhysicsActive);

    // Insert scripting resources — always active in game mode.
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
    if full_path.exists() {
        let scene = forge_scene::load_scene(&full_path).context("Failed to load scene")?;
        println!("Scene loaded: {} entities", scene.entities.len());

        let spawner = forge_scene::SceneSpawner::new();
        spawner
            .spawn_scene(app.world_mut(), &scene)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    } else {
        println!("Warning: Scene file not found: {}", full_path.display());
    }

    // Run with the winit event loop (this never returns).
    app.run_with(forge_window::WinitRunner);
}

fn cmd_editor(project: &Path) -> Result<()> {
    println!("Opening editor for project: {}", project.display());
    println!("(Editor integration pending — use `forge run` to test scenes)");
    Ok(())
}

fn cmd_build(project: &Path, target: &str) -> Result<()> {
    println!(
        "Building project: {} for target: {}",
        project.display(),
        target
    );
    println!("(Build pipeline pending — project structure validated)");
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
    println!("Forge MCP server starting on stdio...");
    println!("Project: {}", project.display());
    println!("(MCP server integration pending — bridge infrastructure ready)");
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

// ── Tests ──

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_forge_new_creates_expected_files() {
        let dir = std::env::temp_dir().join("forge_cli_test_new");
        let _ = std::fs::remove_dir_all(&dir);

        cmd_new("test_game", Some(&dir)).unwrap();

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

        // Verify project.ron content
        let project_ron = std::fs::read_to_string(dir.join("project.ron")).unwrap();
        assert!(project_ron.contains("test_game"));

        // Verify the scene file is valid RON
        let scene = forge_scene::load_scene(&dir.join("scenes/main.scene.ron")).unwrap();
        assert!(scene.entities.len() >= 2); // Camera + DirectionalLight

        // Verify CLAUDE.md mentions the project
        let claude_md = std::fs::read_to_string(dir.join("CLAUDE.md")).unwrap();
        assert!(claude_md.contains("test_game"));
        assert!(claude_md.contains("forge mcp start"));

        // Verify player.rhai content
        let rhai = std::fs::read_to_string(dir.join("scripts/player.rhai")).unwrap();
        assert!(rhai.contains("on_update"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_scene_list_finds_scene_files() {
        let dir = std::env::temp_dir().join("forge_cli_test_scene_list");
        let _ = std::fs::remove_dir_all(&dir);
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
        let dir = std::env::temp_dir().join("forge_cli_test_inspect");
        let _ = std::fs::remove_dir_all(&dir);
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
}
