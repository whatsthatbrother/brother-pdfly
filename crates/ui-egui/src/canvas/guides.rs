//! The grid (View ▸ Show/Hide ▸ Grid), the guides and snapping to both.
//!
//! The grid starts at the page's top left corner as shown, like the rulers. Guides are dragged out of the rulers or
//! made with New Guide, belong to one page, turn with it, and last as long as the document is open: neither is part
//! of the file, and neither prints. Snapping moves what is dragged to the nearest line; Ctrl (⌃ on macOS) held drags
//! freely.

use craft::behavior::geometry::{SnapKind, SnapOptions, SnapTarget};
use craft::behavior::hit::HitShape;
use craft::behavior::press::PressPhase;
use craft::behavior::{Axis, CanvasView, CursorIcon};
use craft::keymap::Mods;
use craft::pages::ui::PlacedPage;
use craft::pages::ui::view::PageSnap;
use craft::ui::canvas::{Snap, ToolContext, ToolPointer};
use craft::ui::runtime::env::Env;
use egui::{Pos2, Rect, Stroke, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use super::page_parts::{Owner, PageLayer, PagePart, PagePress};
use super::{PageGeometry, PageSession};

/// How far from a guide, in pixels, a press still takes it.
const REACH: f32 = 3.0;
/// The closest two lines of the grid are drawn, in pixels; a finer grid draws every second line, or every fourth, …
const CLOSEST: f64 = 5.0;
/// The most lines each way a page's grid has.
const MOST: usize = 2000;

/// How far apart the grid's lines are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridStep {
    Mm5,
    #[default]
    Mm10,
    Mm20,
    InEighth,
    InQuarter,
    InHalf,
    In1,
}

impl GridStep {
    pub const ALL: [(GridStep, &'static str, &'static str); 7] = [
        (GridStep::Mm5, "mm5", "5 mm"),
        (GridStep::Mm10, "mm10", "10 mm"),
        (GridStep::Mm20, "mm20", "20 mm"),
        (GridStep::InEighth, "in_eighth", "1/8 in"),
        (GridStep::InQuarter, "in_quarter", "1/4 in"),
        (GridStep::InHalf, "in_half", "1/2 in"),
        (GridStep::In1, "in1", "1 in"),
    ];

    /// In points.
    pub fn points(self) -> f64 {
        const MM: f64 = 72.0 / 25.4;
        match self {
            GridStep::Mm5 => 5.0 * MM,
            GridStep::Mm10 => 10.0 * MM,
            GridStep::Mm20 => 20.0 * MM,
            GridStep::InEighth => 9.0,
            GridStep::InQuarter => 18.0,
            GridStep::InHalf => 36.0,
            GridStep::In1 => 72.0,
        }
    }
}

/// A guide of a page: `at` points from its left edge (vertical) or its top (horizontal), before the view's rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub page: usize,
    pub vertical: bool,
    pub at: f64,
}

/// A line across a page as shown: upright or level, and its distance from the page's shown left or top edge.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    upright: bool,
    at: f64,
}

fn shown(guide: &Guide, rotation: u16, (w, h): (f32, f32)) -> Shown {
    let (w, h) = (f64::from(w), f64::from(h));
    let (upright, at) = match (rotation % 360, guide.vertical) {
        (90, true) => (false, guide.at),
        (90, false) => (true, h - guide.at),
        (180, true) => (true, w - guide.at),
        (180, false) => (false, h - guide.at),
        (270, true) => (false, w - guide.at),
        (270, false) => (true, guide.at),
        (_, vertical) => (vertical, guide.at),
    };
    Shown { upright, at }
}

/// The guide `line` shows on `page`: [`shown`]'s other way round.
fn guide_at(page: usize, line: Shown, rotation: u16, (w, h): (f32, f32)) -> Guide {
    let (w, h) = (f64::from(w), f64::from(h));
    let (vertical, at) = match (rotation % 360, line.upright) {
        (90, false) => (true, line.at),
        (90, true) => (false, h - line.at),
        (180, true) => (true, w - line.at),
        (180, false) => (false, h - line.at),
        (270, false) => (true, w - line.at),
        (270, true) => (false, line.at),
        (_, upright) => (upright, line.at),
    };
    Guide { page, vertical, at }
}

/// A guide being dragged: where the pointer has it, and which guide it is (`None` for a new one).
#[derive(Clone, Copy, Debug)]
pub(crate) struct GuideDrag {
    moved: Option<usize>,
    /// Upright on screen.
    upright: bool,
    pos: Pos2,
}

/// The guides of a document's view, and the snapping of this pass for what a press drags.
#[derive(Default)]
pub(crate) struct Guides {
    pub list: Vec<Guide>,
    drag: Option<GuideDrag>,
    /// The canvas's snapping and view, while snapping is on.
    pub snap: Option<(Snap, CanvasView)>,
}

impl Guides {
    /// How far a box at `rect` (screen) goes for a drag by `delta`: `delta`, or to the line its edge or middle is near.
    pub(crate) fn snapped(&self, rect: Rect, delta: Vec2, mods: Mods) -> Vec2 {
        let Some((snap, view)) = &self.snap else { return delta };
        let to = rect.translate(delta);
        let (a, b) = (view.to_doc(to.min), view.to_doc(to.max));
        let (offset, _) = snap.rect(craft::behavior::kurbo::Rect::from_points(a, b), mods);
        let moved = view.to_screen(a + offset) - view.to_screen(a);
        delta + moved
    }
}

/// [`Guides::snapped`] for a tool on the canvas, which has the snapping at hand.
pub(crate) fn snapped_in(cx: &mut ToolContext<'_>, rect: Rect, delta: Vec2) -> Vec2 {
    let Some(view) = cx.space().map(|space| space.view) else { return delta };
    let to = rect.translate(delta);
    let (a, b) = (view.to_doc(to.min), view.to_doc(to.max));
    let offset = cx.snap_rect(craft::behavior::kurbo::Rect::from_points(a, b));
    delta + (view.to_screen(a + offset) - view.to_screen(a))
}

/// `pointer` at the point it draws to: the crossing or the line it is near.
pub(crate) fn drawn(cx: &ToolContext<'_>, pointer: &ToolPointer) -> ToolPointer {
    let mut pointer = *pointer;
    if let Some(view) = cx.space().map(|space| space.view) {
        pointer.pos = view.to_screen(cx.snap(view.to_doc(pointer.pos)));
    }
    pointer
}

/// The lines of the grid across a page `length` points long.
fn grid_lines(step: f64, length: f64) -> impl Iterator<Item = f64> {
    let count = if step > 0.0 && length.is_finite() { ((length / step).floor().max(0.0) as usize).min(MOST) } else { 0 };
    (1..=count).map(move |i| i as f64 * step)
}

/// The page's size as shown, `size` turned by the view's rotation.
fn shown_size(rotation: u16, (w, h): (f32, f32)) -> (f64, f64) {
    if rotation % 180 == 90 { (h.into(), w.into()) } else { (w.into(), h.into()) }
}

/// What the pages `placed` snap to: the lines of the grid when `grid` gives its step, and their guides.
pub(super) fn page_snap(placed: &[PlacedPage], sizes: &[(f32, f32)], rotation: u16, grid: Option<f64>, guides: &[Guide]) -> PageSnap {
    // The lines drawn are the only targets: no smart guides, page edges or other objects.
    let mut options = SnapOptions::default();
    options.on = true;
    options.guides = true;
    options.grid = true;
    let line = |upright: bool, position: f64, kind| SnapTarget::new(if upright { Axis::Y } else { Axis::X }, position, kind);
    placed.iter().fold(PageSnap::new(options), |snap, page| {
        let size = sizes.get(page.page).copied().unwrap_or_default();
        let (w, h) = shown_size(rotation, size);
        let mut targets = Vec::new();
        if let Some(step) = grid {
            targets.extend(grid_lines(step, w).map(|at| line(true, at, SnapKind::Grid)));
            targets.extend(grid_lines(step, h).map(|at| line(false, at, SnapKind::Grid)));
        }
        targets.extend(guides.iter().filter(|g| g.page == page.page).map(|g| {
            let shown = shown(g, rotation, size);
            line(shown.upright, shown.at, SnapKind::Guide)
        }));
        snap.page(page.page, targets)
    })
}

/// `line` across the page at `rect`, whose shown size is `size`, on screen.
fn segment(rect: Rect, (w, h): (f64, f64), line: Shown) -> [Pos2; 2] {
    if line.upright {
        let x = rect.min.x + (line.at / w.max(1.0)) as f32 * rect.width();
        [pos2(x, rect.min.y), pos2(x, rect.max.y)]
    } else {
        let y = rect.min.y + (line.at / h.max(1.0)) as f32 * rect.height();
        [pos2(rect.min.x, y), pos2(rect.max.x, y)]
    }
}

/// Draws the grid of the pages.
pub(super) fn paint_grid(ui: &egui::Ui, clip: Rect, placed: &[PlacedPage], sizes: &[(f32, f32)], rotation: u16, step: f64) {
    let env = Env::of(ui);
    let [r, g, b, a] = env.tokens.color.accent.solid.0;
    let stroke = Stroke::new(env.tokens.stroke.thin.max(1.0), egui::Color32::from_rgba_unmultiplied(r, g, b, a).gamma_multiply(0.3));
    for page in placed {
        let size = shown_size(rotation, sizes.get(page.page).copied().unwrap_or_default());
        let scale = f64::from(page.rect.width()) / size.0.max(1.0);
        if !(scale.is_finite() && scale > 0.0) {
            continue;
        }
        let mut step = step;
        while step * scale < CLOSEST {
            step *= 2.0;
        }
        let area = page.rect.intersect(clip);
        let painter = ui.painter().with_clip_rect(area);
        for (upright, length) in [(true, size.0), (false, size.1)] {
            for at in grid_lines(step, length) {
                let ends = segment(page.rect, size, Shown { upright, at });
                if area.expand(1.0).intersects(Rect::from_two_pos(ends[0], ends[1])) {
                    painter.line_segment(ends, stroke);
                }
            }
        }
    }
}

/// Draws the guides of the pages, the dragged one where the pointer has it.
pub(super) fn paint_guides(ui: &egui::Ui, clip: Rect, guides: &Guides, placed: &[PlacedPage], sizes: &[(f32, f32)], rotation: u16) {
    if guides.list.is_empty() && guides.drag.is_none() {
        return;
    }
    let env = Env::of(ui);
    let [r, g, b, a] = env.tokens.color.accent.solid.0;
    let stroke = Stroke::new(env.tokens.stroke.thin.max(1.0), egui::Color32::from_rgba_unmultiplied(r, g, b, a));
    let painter = ui.painter().with_clip_rect(clip);
    let held = guides.drag.and_then(|d| d.moved);
    for (_, guide) in guides.list.iter().enumerate().filter(|(i, _)| Some(*i) != held) {
        let Some(page) = placed.iter().find(|p| p.page == guide.page) else { continue };
        let size = sizes.get(page.page).copied().unwrap_or_default();
        painter.line_segment(segment(page.rect, shown_size(rotation, size), shown(guide, rotation, size)), stroke);
    }
    if let Some(GuideDrag { upright, pos, .. }) = guides.drag {
        let ends = if upright { [pos2(pos.x, clip.min.y), pos2(pos.x, clip.max.y)] } else { [pos2(clip.min.x, pos.y), pos2(clip.max.x, pos.y)] };
        painter.line_segment(ends, stroke);
    }
}

/// The parts that take a press on a guide: a thin strip along each.
pub(super) fn parts(out: &mut Vec<PagePart>, session: &PageSession, placed: &[PlacedPage], geo: PageGeometry<'_>) {
    for (index, guide) in session.guides.list.iter().enumerate() {
        let Some(page) = placed.iter().find(|p| p.page == guide.page) else { continue };
        let size = geo.sizes.get(page.page).copied().unwrap_or_default();
        let line = shown(guide, geo.rotation, size);
        let ends = segment(page.rect, shown_size(geo.rotation, size), line);
        let strip = Rect::from_two_pos(ends[0], ends[1]).expand2(if line.upright { vec2(REACH, 0.0) } else { vec2(0.0, REACH) });
        let cursor = if line.upright { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical };
        out.push(PagePart::new(Owner::Guide { index }, page.page, HitShape::Rect(strip), PageLayer::Handle).cursor(cursor));
    }
}

/// A press on a guide: a drag moves it, and one that ends off the pages removes it.
pub(super) fn press(session: &mut PageSession, press: &PagePress, geo: PageGeometry<'_>) {
    let Owner::Guide { index } = press.owner else { return };
    let Some(guide) = session.guides.list.get(index).copied() else { return };
    let size = geo.sizes.get(guide.page).copied().unwrap_or_default();
    let upright = shown(&guide, geo.rotation, size).upright;
    match press.phase {
        PressPhase::DragStart { pos, .. } | PressPhase::Drag { pos, .. } => {
            session.guides.drag = Some(GuideDrag { moved: Some(index), upright, pos });
        }
        PressPhase::Release { pos, click, .. } => {
            session.guides.drag = None;
            if !click {
                session.guides.list.remove(index);
                drop_at(session, upright, pos, geo.sizes, geo.rotation);
            }
        }
        PressPhase::Cancel { .. } => session.guides.drag = None,
        _ => {}
    }
}

/// Leaves a guide where the pointer let it go, on the page there.
fn drop_at(session: &mut PageSession, upright: bool, pos: Pos2, sizes: &[(f32, f32)], rotation: u16) {
    let Some(page) = session.placed.iter().find(|p| p.rect.contains(pos)) else { return };
    let size = sizes.get(page.page).copied().unwrap_or_default();
    let (w, h) = shown_size(rotation, size);
    let at = if upright {
        f64::from((pos.x - page.rect.min.x) / page.rect.width().max(1.0)) * w
    } else {
        f64::from((pos.y - page.rect.min.y) / page.rect.height().max(1.0)) * h
    };
    let guide = guide_at(page.page, Shown { upright, at }, rotation, size);
    session.guides.list.push(guide);
}

/// The ruler strips of `outer` round `pages`, where a drag brings out a guide: a level one from the top, an upright one
/// from the left.
pub(super) fn from_rulers(ui: &egui::Ui, outer: Rect, pages: Rect, session: &mut PageSession, sizes: &[(f32, f32)], rotation: u16) {
    let strips = [
        (false, "guide-top", Rect::from_min_max(pos2(pages.min.x, outer.min.y), pos2(outer.max.x, pages.min.y))),
        (true, "guide-left", Rect::from_min_max(pos2(outer.min.x, pages.min.y), pos2(pages.min.x, outer.max.y))),
    ];
    for (upright, id, strip) in strips {
        let icon = if upright { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical };
        let response = ui.interact(strip, ui.scope_id().with(id), egui::Sense::drag()).on_hover_and_drag_cursor(icon);
        let Some(pos) = response.interact_pointer_pos() else { continue };
        if response.dragged() {
            session.guides.drag = Some(GuideDrag { moved: None, upright, pos });
        } else if response.drag_stopped() {
            session.guides.drag = None;
            if pages.contains(pos) {
                drop_at(session, upright, pos, sizes, rotation);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Guide, guide_at, shown};

    /// A guide dropped on a turned page is read back at the same place, and turning the view takes it along.
    #[test]
    fn a_guide_turns_with_its_page() {
        let size = (600.0, 800.0);
        for rotation in [0, 90, 180, 270] {
            for vertical in [true, false] {
                let guide = Guide { page: 0, vertical, at: 100.0 };
                let line = shown(&guide, rotation, size);
                assert_eq!(guide_at(0, line, rotation, size), guide);
                assert_eq!(line.upright == vertical, rotation % 180 == 0);
            }
        }
        // A quarter turn clockwise brings the left edge to the top: 100 from it stays 100 from it.
        assert_eq!(shown(&Guide { page: 0, vertical: true, at: 100.0 }, 90, size).at, 100.0);
        assert_eq!(shown(&Guide { page: 0, vertical: false, at: 100.0 }, 90, size).at, 700.0);
    }
}
