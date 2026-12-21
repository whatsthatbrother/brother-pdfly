//! Brother Workly Office Setup: one window in three steps (choose the apps, install them, launch them), in English
//! and Albanian, in the suite's warm paper look. The work itself is [`install`]: each app's own Windows Installer
//! package, run in the background.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod install;
mod text;
mod ui;

fn main() -> eframe::Result {
    let preview = std::env::args().any(|a| a == "--preview");
    let icon = image::load_from_memory(include_bytes!("../../../assets/brand/workly-mark-256.png"))
        .map(|img| {
            let rgba = img.to_rgba8();
            egui::IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
        })
        .ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(pdfcraft_brand::SUITE.to_owned() + " Setup")
        .with_inner_size([920.0, 640.0])
        .with_min_inner_size([760.0, 600.0])
        .with_decorations(false)
        .with_transparent(false);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("brother-workly-setup", options, Box::new(move |cc| Ok(Box::new(ui::Setup::new(&cc.egui_ctx, preview)))))
}
