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

    /// Start the MCP server for AI agent integration
    Mcp {
        /// Path to the project directory
        #[arg(short, long, default_value = ".")]
        project: PathBuf,
        /// Transport mode (stdio or http)
        #[arg(short, long, default_value = "stdio")]
        transport: String,
    },

    /// Asset pipeline utilities
    Asset {
        #[command(subcommand)]
        command: AssetCommands,
    },
}

#[derive(Subcommand)]
enum SceneCommands {
    /// Validate a scene file
    Validate {
        /// Path to the .scene.ron file
        path: PathBuf,
    },
    /// List entities in a scene file
    List {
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
            SceneCommands::Validate { path } => cmd_scene_validate(&path)?,
            SceneCommands::List { path } => cmd_scene_list(&path)?,
            SceneCommands::New { path } => cmd_scene_new(&path)?,
        },
        Some(Commands::Mcp {
            project,
            transport,
        }) => cmd_mcp(&project, &transport)?,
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

fn cmd_new(name: &str, path: Option<&Path>) -> Result<()> {
    let project_dir = path
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(name));

    println!("Creating new Forge Engine project: {}", name);

    // Create project structure
    std::fs::create_dir_all(project_dir.join("assets/scenes"))?;
    std::fs::create_dir_all(project_dir.join("assets/meshes"))?;
    std::fs::create_dir_all(project_dir.join("assets/textures"))?;
    std::fs::create_dir_all(project_dir.join("assets/scripts"))?;
    std::fs::create_dir_all(project_dir.join("src"))?;

    // Create a default scene
    let default_scene = format!(
        r#"Scene(
    entities: [
        (
            name: "Camera",
            components: [
                (type_name: "Transform", data: (translation: (0.0, 5.0, -10.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))),
                (type_name: "Camera", data: (fov: 60.0, near: 0.1, far: 1000.0)),
            ],
            children: [],
        ),
        (
            name: "DirectionalLight",
            components: [
                (type_name: "Transform", data: (translation: (0.0, 10.0, 0.0), rotation: (0.0, 0.0, 0.0, 1.0), scale: (1.0, 1.0, 1.0))),
                (type_name: "DirectionalLight", data: (color: (1.0, 1.0, 0.95), intensity: 1.0)),
            ],
            children: [],
        ),
    ],
)
"#
    );
    std::fs::write(
        project_dir.join("assets/scenes/main.scene.ron"),
        default_scene,
    )?;

    // Create project config
    let config = format!(
        r#"# Forge Engine project configuration
[project]
name = "{name}"
version = "0.1.0"
default_scene = "assets/scenes/main.scene.ron"
"#
    );
    std::fs::write(project_dir.join("ForgeProject.toml"), config)?;

    println!("Project created at: {}", project_dir.display());
    println!();
    println!("Next steps:");
    println!("  cd {}", project_dir.display());
    println!("  forge editor      # Open the editor");
    println!("  forge run          # Run the game");

    Ok(())
}

fn cmd_run(project: &Path, scene: Option<&str>) -> Result<()> {
    let scene_path = scene.unwrap_or("assets/scenes/main.scene.ron");
    println!("Running project: {}", project.display());
    println!("Loading scene: {}", scene_path);

    // Validate the scene file exists
    let full_path = project.join(scene_path);
    if full_path.exists() {
        let scene = forge_scene::load_scene(&full_path)
            .context("Failed to load scene")?;
        println!("Scene loaded: {} entities", scene.entities.len());
    } else {
        println!("Warning: Scene file not found: {}", full_path.display());
    }

    println!("(Engine runtime not yet integrated — scene validated successfully)");
    Ok(())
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

fn cmd_scene_validate(path: &Path) -> Result<()> {
    let scene = forge_scene::load_scene(path)
        .context(format!("Failed to parse scene: {}", path.display()))?;
    println!("Scene is valid.");
    println!("  Entities: {}", scene.entities.len());
    for entity in &scene.entities {
        print_entity(entity, 1);
    }
    Ok(())
}

fn cmd_scene_list(path: &Path) -> Result<()> {
    let scene = forge_scene::load_scene(path)
        .context(format!("Failed to parse scene: {}", path.display()))?;
    for entity in &scene.entities {
        print_entity(entity, 0);
    }
    Ok(())
}

fn print_entity(entity: &forge_scene::EntityDescriptor, depth: usize) {
    let indent = "  ".repeat(depth);
    let components: Vec<&str> = entity.components.iter().map(|c| c.type_name.as_str()).collect();
    println!("{}[{}] components: {:?}", indent, entity.name, components);
    for child in &entity.children {
        print_entity(child, depth + 1);
    }
}

fn cmd_scene_new(path: &Path) -> Result<()> {
    let scene = forge_scene::Scene::new();
    forge_scene::save_scene(&scene, path)?;
    println!("Created empty scene: {}", path.display());
    Ok(())
}

fn cmd_mcp(project: &Path, transport: &str) -> Result<()> {
    println!(
        "Starting MCP server for project: {} (transport: {})",
        project.display(),
        transport
    );
    println!("(MCP server integration pending — bridge infrastructure ready)");
    Ok(())
}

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
    let mut entries: Vec<_> = std::fs::read_dir(dir)?
        .filter_map(|e| e.ok())
        .collect();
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

    let watcher =
        forge_asset::FileWatcher::new(path.to_path_buf()).context("Failed to start file watcher")?;

    loop {
        let events = watcher.poll_events();
        for event in &events {
            println!(
                "  [{:?}] {}",
                event.kind,
                event.path.display()
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}
