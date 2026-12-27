//! The grid, the guides and snapping to them (View ▸ Show/Hide).

use egui::{Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use pdfcraft_ui_egui::PdfCraftApp;
use pdfcraft_ui_egui::canvas::guides::GridStep;

use crate::support::AppHarness as _;

/// One empty page of 300 by 200 points.
const TEXT_FIXTURE: &[u8] = b"%PDF-1.7
1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj
2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj
3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] >> endobj
trailer << /Root 1 0 R >>";
/// Half an inch, in points.
const STEP: f64 = 36.0;

fn harness() -> Harness<'static, PdfCraftApp> {
    let mut h = Harness::builder().with_size(crate::support::WINDOW).build_eframe(move |cc| {
        crate::support::install_runtime(&cc.egui_ctx);
        let mut app = crate::control::new_app();
        app.set_option(&egui::Context::default(), "language", "en").unwrap();
        app.open_bytes(&egui::Context::default(), "text.pdf", None, TEXT_FIXTURE.to_vec()).expect("opens");
        app.set_option(&egui::Context::default(), "left", "closed").unwrap();
        app.set_option(&egui::Context::default(), "zoom", "150").unwrap();
        app.grid_step = GridStep::InHalf;
        app
    });
    h.run_steps(4);
    crate::support::settle(&mut h);
    h
}

/// The point `x` from the left and `y` from the top of page 1 (300 by 200 points), on screen.
fn at(h: &Harness<'static, PdfCraftApp>, x: f32, y: f32) -> Pos2 {
    let r = h.state().views[0].page_screen_rect(0).expect("page 1 on screen");
    pos2(r.left() + x / 300.0 * r.width(), r.top() + y / 200.0 * r.height())
}

fn drag(h: &mut Harness<'static, PdfCraftApp>, from: Pos2, to: Pos2) {
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for k in 1..=4 {
        h.hover_at(from + (to - from) * (k as f32 / 4.0));
        h.run_steps(1);
    }
    h.drop_at(to);
    h.run_steps(3);
}

/// The last comment's box, from the page's left and top.
fn last(h: &Harness<'static, PdfCraftApp>) -> [f64; 4] {
    let id = h.state().views[0].id;
    let [x0, y0, x1, y1] = h.state().session.get(id).unwrap().info.annotations.last().expect("a comment").rect.map(f64::from);
    [x0, 200.0 - y1, x1, 200.0 - y0]
}

fn draw(h: &mut Harness<'static, PdfCraftApp>, from: (f32, f32), to: (f32, f32)) {
    h.set_option("quick", "square").unwrap();
    let (a, b) = (at(h, from.0, from.1), at(h, to.0, to.1));
    drag(h, a, b);
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.8
}

/// A box drawn near the lines of the grid lies on them, and moved near others it goes to those with its size kept. With
/// snapping off it stays where the pointer drew it.
#[test]
fn a_comment_is_drawn_and_moved_onto_the_grid() {
    let mut h = harness();
    draw(&mut h, (38.0, 74.0), (142.0, 142.0));
    assert!(!near(last(&h)[0], STEP), "snapping is off at first: {:?}", last(&h));
    // A press on its corner would reshape it.
    let ctx = h.ctx.clone();
    h.state_mut().undo(&ctx);
    assert!(h.execute("view.grid") && h.execute("view.snap"));
    h.run_steps(2);
    draw(&mut h, (38.0, 74.0), (142.0, 142.0));
    let drawn = last(&h);
    assert!(drawn.iter().zip([STEP, 2.0 * STEP, 4.0 * STEP, 4.0 * STEP]).all(|(a, b)| near(*a, b)), "{drawn:?}");

    h.set_option("quick", "select").unwrap();
    let (a, b) = (at(&h, 36.0, 100.0), at(&h, 74.5, 98.0));
    drag(&mut h, a, b);
    let moved = last(&h);
    assert!(near(moved[0], 2.0 * STEP) && near(moved[2] - moved[0], drawn[2] - drawn[0]) && near(moved[1], 2.0 * STEP), "{moved:?}");
}

/// A guide dragged out of the ruler takes what is drawn near it, and is gone once dragged off the page.
#[test]
fn a_guide_comes_from_the_ruler_and_leaves_by_the_edge() {
    let mut h = harness();
    assert!(h.execute("view.rulers") && h.execute("view.snap"));
    h.run_steps(3);
    let page = h.state().views[0].page_screen_rect(0).unwrap();
    let ruler = pos2(page.center().x, h.state().views[0].viewport_rect().min.y - 8.0);
    let on_page = at(&h, 150.0, 50.0);
    drag(&mut h, ruler, on_page);
    draw(&mut h, (60.0, 52.0), (120.0, 120.0));
    assert!(near(last(&h)[1], 50.0), "{:?}", last(&h));

    h.set_option("quick", "select").unwrap();
    let from = at(&h, 200.0, 50.0);
    let off = pos2(from.x, ruler.y);
    drag(&mut h, from, off);
    draw(&mut h, (160.0, 52.0), (220.0, 120.0));
    assert!(!near(last(&h)[1], 50.0), "{:?}", last(&h));
}

/// New Guide places one by its distance, without the pointer.
#[test]
fn a_guide_is_made_by_its_distance() {
    let mut h = harness();
    h.state_mut().units = pdfcraft_ui_egui::units::Unit::Points;
    assert!(h.execute("view.snap") && h.execute("view.new_guide"));
    h.run_steps(3);
    h.get_by_label("OK").click();
    h.run_steps(3);
    draw(&mut h, (74.0, 30.0), (130.0, 90.0));
    assert!(near(last(&h)[0], 72.0), "{:?}", last(&h));
    assert!(h.execute("view.clear_guides"));
    h.run_steps(2);
    draw(&mut h, (74.0, 110.0), (130.0, 160.0));
    assert!(!near(last(&h)[0], 72.0), "{:?}", last(&h));
}
