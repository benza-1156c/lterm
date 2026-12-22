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

    let viewport = egui::ViewportBuilder::default()
        .with_title("lterm")
        .with_inner_size(session.window_size.unwrap_or([1000.0, 620.0]))
        .with_min_inner_size([420.0, 240.0]);

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "lterm",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, config, session)))),
    )
    .map_err(|err| anyhow::anyhow!("failed to start lterm: {err}"))
}
