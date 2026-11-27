mod app;
mod audio;
mod library;
mod lyrics;
mod theme;
mod util;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Marble")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([640.0, 420.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Marble",
        native_options,
        Box::new(|cc| Ok(Box::new(app::Marble::new(cc)))),
    )
}
