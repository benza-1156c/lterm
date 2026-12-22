mod app;
mod config;
mod platform;
mod session;
mod term;
mod ui;

use anyhow::Result;
use eframe::egui;

fn main() -> Result<()> {
    let config = config::Config::load();
    let session = session::SessionState::load();

    // On Wayland we draw our own title bar (tabs + window controls).
    let custom_frame = std::env::var_os("WAYLAND_DISPLAY").is_some();

    let viewport = egui::ViewportBuilder::default()
        .with_title("lterm")
        .with_app_id("lterm")
        .with_decorations(!custom_frame)
        .with_inner_size(session.window_size.unwrap_or([1000.0, 620.0]))
        .with_min_inner_size([420.0, 240.0]);

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        "lterm",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, config, session, custom_frame)))),
    )
    .map_err(|err| anyhow::anyhow!("failed to start lterm: {err}"))
}
