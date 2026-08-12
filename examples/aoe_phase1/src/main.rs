//! Age of Empires Phase 1 — binary entry point.

use forge_app::App;
use forge_window::WinitRunner;
use tracing::info;

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    let args: Vec<String> = std::env::args().collect();
    let headless_frames = args
        .windows(2)
        .find(|p| p[0] == "--headless-frames")
        .and_then(|p| p[1].parse::<u32>().ok());

    let mut app = App::new();

    if let Some(frames) = headless_frames {
        aoe_phase1::configure_headless_app(&mut app);
        app.step(frames);
        let snap = aoe_phase1::snapshot(app.world());
        println!("{}", serde_json::to_string_pretty(&snap).unwrap());
        return;
    }

    info!(
        "Starting AoE Phase 1 — WASD pan | scroll zoom | left-click select | right-click order | T to train"
    );
    aoe_phase1::configure_rendered_app(&mut app);
    app.run_with(WinitRunner);
}
