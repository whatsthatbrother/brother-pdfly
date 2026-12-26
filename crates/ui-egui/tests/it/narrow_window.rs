//! The bars in a window of half a screen (Windows' Snap): nothing is cut off by what stands beside it.

use egui_kittest::{Harness, kittest::Queryable as _};
use pdfcraft_ui_egui::PdfCraftApp;

fn window(width: f32) -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(egui::vec2(width, 700.0)).build_eframe(|cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "plan.pdf", None, crate::support::fixtures::pdf_pages(3)).unwrap();
        app
    });
    h.run_steps(5);
    h
}

#[test]
fn labels_in_the_bars_give_way_in_a_narrow_window() {
    let wide = window(1280.0);
    let name = |h: &Harness<'static, PdfCraftApp>| h.query_all_by_label_contains(pdfcraft_brand::NAME).map(|n| n.rect().height()).fold(0.0, f32::max);
    let one_line = name(&wide);
    assert!(wide.query_by_label_contains("Works offline").is_some() && one_line > 0.0);
    for width in [960.0, 840.0, 720.0, 640.0, 560.0] {
        let h = window(width);
        let last = h.get_by_label("Convert").rect();
        if let Some(note) = h.query_by_label_contains("Works offline") {
            assert!(note.rect().left() >= last.right(), "at {width} the note covers the modes: {last:?}, {:?}", note.rect());
        }
        assert!(name(&h) <= one_line + 1.0, "at {width} the app's name wraps");
    }
}
