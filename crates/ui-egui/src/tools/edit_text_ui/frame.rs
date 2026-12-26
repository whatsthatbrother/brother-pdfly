//! Where the open paragraph's text lies on screen: laid out level, then turned as the page shows it (#5763).

use egui::{Pos2, Rect, Vec2, vec2};

/// The box of a paragraph on screen as its text sees it: from its own top left, along its rows and down them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TextFrame {
    /// The text's top left on screen.
    pub origin: Pos2,
    /// Along the rows and across them, in screen pixels.
    pub size: Vec2,
    /// Quarter turns clockwise.
    turn: u8,
}

impl TextFrame {
    /// The frame of text turned `turn` quarters clockwise that fills `rect`.
    pub(super) fn new(rect: Rect, turn: u8) -> Self {
        let turn = turn % 4;
        let origin = match turn {
            1 => rect.right_top(),
            2 => rect.right_bottom(),
            3 => rect.left_bottom(),
            _ => rect.left_top(),
        };
        let size = if turn % 2 == 1 { vec2(rect.height(), rect.width()) } else { rect.size() };
        TextFrame { origin, size, turn }
    }

    /// A step in the text, on screen.
    fn turned(self, v: Vec2) -> Vec2 {
        match self.turn {
            1 => vec2(-v.y, v.x),
            2 => -v,
            3 => vec2(v.y, -v.x),
            _ => v,
        }
    }

    pub(super) fn to_screen(self, v: Vec2) -> Pos2 {
        self.origin + self.turned(v)
    }

    /// A point on screen as a step from the text's top left.
    pub(super) fn text_point(self, p: Pos2) -> Vec2 {
        TextFrame { turn: (4 - self.turn) % 4, ..self }.turned(p - self.origin)
    }

    /// Where a box of `size` from the text's top left is on screen.
    pub(super) fn covers(self, size: Vec2) -> Rect {
        Rect::from_two_pos(self.origin, self.to_screen(size))
    }

    /// How far the text can run along its rows before it leaves `page`.
    pub(super) fn room(self, page: Rect) -> f32 {
        match self.turn {
            1 => page.bottom() - self.origin.y,
            2 => self.origin.x - page.left(),
            3 => self.origin.y - page.top(),
            _ => page.right() - self.origin.x,
        }
    }

    /// Clockwise, in radians.
    pub(super) fn angle(self) -> f32 {
        f32::from(self.turn) * std::f32::consts::FRAC_PI_2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    /// #5763: at every turn the text's box is the paragraph's, and a point comes back from the screen.
    #[test]
    fn a_turned_frame_covers_its_paragraph() {
        let rect = Rect::from_min_max(pos2(10.0, 20.0), pos2(40.0, 220.0));
        for turn in 0..4 {
            let frame = TextFrame::new(rect, turn);
            assert_eq!(frame.covers(frame.size), rect, "{turn}");
            assert_eq!(frame.text_point(frame.to_screen(vec2(3.0, 7.0))), vec2(3.0, 7.0), "{turn}");
            assert_eq!(frame.room(rect), frame.size.x, "{turn}");
        }
        let up = TextFrame::new(rect, 3);
        assert_eq!(up.to_screen(vec2(50.0, 0.0)), pos2(10.0, 170.0), "it runs up the page from its bottom");
    }
}
