#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dpapi;
mod gemini;
mod models;
mod storage;
mod ui;
mod updater;

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/logo.png"))
        .ok()?
        .to_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    updater::cleanup_old_binary();

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("YKS Studio")
        .with_inner_size([1360.0, 880.0])
        .with_min_inner_size([960.0, 680.0]);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "YKS Studio",
        options,
        Box::new(|cc| Ok(Box::new(app::YksStudioApp::new(cc)))),
    )
}
