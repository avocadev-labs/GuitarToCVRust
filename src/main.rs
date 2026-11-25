//! GuitarToCV entry point: window setup only; everything else lives in the library.

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1000.0, 760.0]).with_title("GuitarToCV"),
        ..Default::default()
    };
    eframe::run_native(
        "GuitarToCV",
        options,
        Box::new(|cc| Ok(Box::new(guitar_to_cv::ui::app::GuitarToCvApp::new(cc)))),
    )
}
