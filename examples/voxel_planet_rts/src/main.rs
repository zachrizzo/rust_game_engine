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
        .find(|pair| pair[0] == "--headless-frames")
        .and_then(|pair| pair[1].parse::<u32>().ok());

    let mut app = App::new();
    if let Some(frames) = headless_frames {
        voxel_planet_rts::configure_headless_app(&mut app);
        app.step(frames);
        let snapshot = voxel_planet_rts::snapshot(app.world());
        println!("{}", serde_json::to_string_pretty(&snapshot).unwrap());
        return;
    }

    info!("Starting Forge Engine - Tiny Empires RTS");
    voxel_planet_rts::configure_rendered_app(&mut app);
    app.run_with(WinitRunner);
}
