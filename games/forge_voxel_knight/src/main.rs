use forge_app::App;
use forge_window::WinitRunner;
use std::path::PathBuf;
use tracing::info;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    if let Some(output_dir) = character_preview_output_dir(&args) {
        match forge_voxel_knight_game::write_character_preview_images(&output_dir) {
            Ok(paths) => {
                println!(
                    "Wrote {} character preview images to {}",
                    paths.len(),
                    output_dir.display()
                );
                for path in paths {
                    println!("{}", path.display());
                }
            }
            Err(err) => {
                eprintln!(
                    "Failed to write character previews to {}: {err}",
                    output_dir.display()
                );
                std::process::exit(1);
            }
        }
        return;
    }

    let headless_frames = args
        .windows(2)
        .find(|pair| pair[0] == "--headless-frames")
        .and_then(|pair| pair[1].parse::<u32>().ok());

    let autostart = args.iter().any(|a| a == "--autostart");
    let observe = args.iter().any(|a| a == "--observe");

    if let Some(frames) = headless_frames {
        let mut app = App::new();
        forge_voxel_knight_game::configure_headless_app(&mut app);

        // One warmup update so setup_world + startup systems run.
        app.update();

        // --autostart: transition MainMenu → Running before stepping.
        if autostart {
            forge_voxel_knight_game::start_match(app.world_mut());
        }

        app.step(frames);

        if observe {
            // Print the full forge-observe dump (entities + orientation + events + manifests).
            let dump = forge_observe::observe_dump(app.world());
            println!("{}", serde_json::to_string_pretty(&dump).unwrap());
        } else {
            // Default: bespoke game snapshot.
            let snapshot = forge_voxel_knight_game::snapshot(app.world());
            println!("{}", serde_json::to_string_pretty(&snapshot).unwrap());
        }
        return;
    }

    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    info!("Starting Forge Voxel Knight");
    let mut app = App::new();
    forge_voxel_knight_game::configure_rendered_app(&mut app);
    app.run_with(WinitRunner.with_hud());
}

fn character_preview_output_dir(args: &[String]) -> Option<PathBuf> {
    let default_dir = PathBuf::from("target/character_previews/forge_voxel_knight");

    args.iter().enumerate().find_map(|(index, arg)| {
        if arg != "--character-previews" {
            return None;
        }

        Some(
            args.get(index + 1)
                .filter(|next| !next.starts_with("--"))
                .map(PathBuf::from)
                .unwrap_or_else(|| default_dir.clone()),
        )
    })
}
