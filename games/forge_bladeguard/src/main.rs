use forge_app::App;
use forge_window::WinitRunner;
use tracing::info;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let headless_frames = args
        .windows(2)
        .find(|pair| pair[0] == "--headless-frames")
        .and_then(|pair| pair[1].parse::<u32>().ok());

    let mut app = App::new();
    if let Some(frames) = headless_frames {
        forge_bladeguard_game::configure_headless_app(&mut app);
        app.step(frames);
        let snapshot = forge_bladeguard_game::snapshot(app.world());
        println!("{}", serde_json::to_string_pretty(&snapshot).unwrap());
        return;
    }

    tracing_subscriber::fmt()
        .with_env_filter("forge=info,wgpu=warn,naga=warn")
        .init();

    info!("Starting Forge Bladeguard");
    forge_bladeguard_game::configure_rendered_app(&mut app);
    app.run_with(WinitRunner.with_hud());
}
