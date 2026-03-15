//! Forge Engine CLI
use clap::Parser;

#[derive(Parser)]
#[command(name = "forge", about = "Forge Engine CLI")]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Create a new Forge Engine project
    New { name: String },
    /// Run the game
    Run,
    /// Open the editor
    Editor,
    /// Build the game for release
    Build,
}

fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();
    match cli.command {
        Some(Commands::New { name }) => {
            println!("Creating new Forge Engine project: {}", name);
        }
        Some(Commands::Run) => println!("Running game..."),
        Some(Commands::Editor) => println!("Opening editor..."),
        Some(Commands::Build) => println!("Building game..."),
        None => println!("Forge Engine v0.1.0 — use --help for commands"),
    }
}
