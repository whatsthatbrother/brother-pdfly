//! The magnifier (View ▸ Show/Hide ▸ Magnifier): a window beside the pointer that shows the page under it larger, drawn
//! at that size rather than stretched, so small print and thin lines are sharp.

use craft::ui::primitives::textures::{Priority, TextureState, TextureStoreOptions, ThumbRequest, ThumbnailOptions, Thumbnails};
use craft::ui::runtime::env::Env;
use egui::{Color32, Order, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use pdfcraft_engine::Session;

use super::DocView;
use super::pictures::{DocPages, Piece};

/// The window's sides, in points.
const SIDE: f32 = 260.0;
/// How far from the pointer it stands.
const GAP: f32 = 28.0;
/// The side of one piece of the enlarged page, in points: only the pieces in the window are drawn.
const PIECE: f32 = 260.0;
/// The longest a page's side is taken to be when enlarged, in points: past this it stays at that size.
const LONGEST: f32 = 60_000.0;

/// How many times larger than on the page the magnifier can show it.
pub const TIMES: [u8; 5] = [2, 3, 4, 6, 8];

/// Where the window stands for a pointer at `at`: below and to the right, or on the other side where that leaves `area`.
fn window(at: Pos2, area: Rect) -> Rect {
    let side = SIDE.min(area.width()).min(area.height()).max(1.0);
    let place = |at: f32, min: f32, max: f32| if at + GAP + side <= max { at + GAP } else { (at - GAP - side).max(min) };
    Rect::from_min_size(pos2(place(at.x, area.min.x, area.max.x), place(at.y, area.min.y, area.max.y)), Vec2::splat(side))
}

/// The pieces of a page of `size` (enlarged, in points) that `seen`, a part of it, touches: each piece's column, row and
/// place on the enlarged page.
fn pieces(size: Vec2, seen: Rect) -> Vec<(u32, u32, Rect)> {
    let page = Rect::from_min_size(Pos2::ZERO, size);
    let seen = seen.intersect(page);
    if !seen.is_positive() {
        return Vec::new();
    }
    let (first, last) = ((seen.min / PIECE).floor(), (seen.max / PIECE).ceil());
    let range = |from: f32, to: f32| from as u32..to as u32;
    range(first.y, last.y)
        .flat_map(|row| range(first.x, last.x).map(move |column| (column, row)))
        .map(|(column, row)| (column, row, Rect::from_min_size(pos2(column as f32 * PIECE, row as f32 * PIECE), Vec2::splat(PIECE)).intersect(page)))
        .filter(|(_, _, piece)| piece.is_positive())
        .collect()
}

/// Shows the magnifier over `area` for a pointer at `at` on one of the pages of `view`, `times` as large as on the page.
pub(super) fn show(ui: &egui::Ui, session: &Session, view: &DocView, times: u8, area: Rect, at: Pos2, paper: Color32) {
    let Some(page) = view.session.placed.iter().find(|page| page.rect.contains(at)) else { return };
    let env = Env::of(ui);
    let colour = |[r, g, b, a]: [u8; 4]| Color32::from_rgba_unmultiplied(r, g, b, a);
    let window = window(at, area);
    let layer = egui::LayerId::new(Order::Foreground, egui::Id::unique("magnifier"));
    let painter = ui.ctx().layer_painter(layer).with_clip_rect(window);
    painter.rect_filled(window, 0.0, colour(env.tokens.color.surface.sunken.0));

    // The enlarged page, with the point under the pointer in the middle of the window.
    let longest = page.rect.width().max(page.rect.height()).max(1.0);
    let times = f32::from(times).min((LONGEST / longest).max(1.0));
    let size = page.rect.size() * times;
    let origin = window.center() - (at - page.rect.min) * times;
    painter.rect_filled(Rect::from_min_size(origin, size), 0.0, paper);
    let ctx = ui.ctx();
    let source = DocPages::new(session, view.id).rotated(view.view.rotation).revisions(&view.revisions);
    let store: Thumbnails<Piece> = Thumbnails::in_context(ctx, "magnifier", ThumbnailOptions::new().store(TextureStoreOptions::pages()));
    for (column, row, piece) in pieces(size, window.translate(-origin.to_vec2())) {
        let region = Rect::from_min_max(pos2(piece.min.x / size.x, piece.min.y / size.y), pos2(piece.max.x / size.x, piece.max.y / size.y));
        let request = ThumbRequest::exact(piece.width().max(piece.height()), ctx.pixels_per_point()).region(region);
        let key = Piece { page: page.page, column, row };
        if let TextureState::Ready(picture) = store.state(ctx, &source, &key, &request, Priority::VISIBLE) {
            painter.image(picture.id, piece.translate(origin.to_vec2()), picture.uv(), Color32::WHITE);
        }
    }

    // Where the pointer is.
    let ink = Stroke::new(env.tokens.stroke.thin.max(1.0), colour(env.tokens.color.accent.solid.0));
    for arm in [vec2(6.0, 0.0), vec2(0.0, 6.0)] {
        painter.line_segment([window.center() - arm, window.center() + arm], ink);
    }
    let edge = Stroke::new(ink.width, colour(env.tokens.color.text.normal.0));
    painter.rect_stroke(window, 0.0, edge, egui::StrokeKind::Inside);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window never leaves the area or covers the pointer, whichever corner the pointer is in.
    #[test]
    fn the_window_stays_in_the_area_and_off_the_pointer() {
        let area = Rect::from_min_size(pos2(100.0, 50.0), vec2(1000.0, 700.0));
        for at in [area.min, area.max, area.center(), pos2(area.max.x, area.min.y), pos2(area.min.x, area.max.y)] {
            let window = window(at, area);
            assert!(area.contains_rect(window) && !window.contains(at), "{at:?}: {window:?}");
        }
    }

    /// The pieces cover what the window sees of the page, and none lies off the page.
    #[test]
    fn the_pieces_cover_what_is_seen() {
        let size = vec2(1000.0, 700.0);
        let seen = Rect::from_min_size(pos2(850.0, 500.0), Vec2::splat(SIDE));
        let page = Rect::from_min_size(Pos2::ZERO, size);
        let found = pieces(size, seen);
        assert!(found.iter().all(|(_, _, piece)| page.contains_rect(*piece)));
        let covered: f32 = found.iter().map(|(_, _, piece)| piece.intersect(seen).area()).sum();
        assert!((covered - seen.intersect(page).area()).abs() < 1.0);
        assert!(pieces(size, seen.translate(vec2(5000.0, 0.0))).is_empty());
    }
}
