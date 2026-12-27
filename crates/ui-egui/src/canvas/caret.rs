//! Caret browsing (#7850): a text cursor in the page's text that the arrow keys move and Shift selects with, as F7 gives
//! in a browser. The caret stands beside a glyph of the page's text layer; what it selects is the view's own text
//! selection, so Copy, the marking tools and the selection bar work on it as on one drawn with the mouse.

use craft::pages::ui::{PageTextSource as _, TextSelection, TextSpan};
use egui::{Key, Modifiers};
use pdfcraft_render::{PageText, TextGlyph};

use super::selection::AppText;
use super::{DocView, PageSession, Pos2, Rect};
use craft::behavior::kurbo;

/// Where the caret stands: before glyph `glyph` of page `page`, or after it, which is only ever the end of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Place {
    page: usize,
    glyph: usize,
    after: bool,
}

/// A page's first or last place, waited for until the page's text is read.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edge {
    Start,
    End,
}

/// One view's caret.
#[derive(Clone, Debug, Default)]
pub(crate) struct Caret {
    at: Option<Place>,
    /// Where the selection being made with Shift began.
    anchor: Option<Place>,
    /// The horizontal place Up and Down keep to, in view space.
    goal: Option<f32>,
    /// The page whose text the caret is to enter once it is read, and at which end.
    landing: Option<(usize, Edge, bool)>,
    /// The selection the caret made: another one is the mouse's, which the caret then follows.
    made: Option<TextSelection>,
    /// When it last moved: it shows steady for a moment, then blinks.
    moved: f64,
    /// The page had the keyboard for the caret in the last pass.
    ready: bool,
    /// The moves asked for since.
    steps: Vec<(Step, bool)>,
    /// Show the caret's place once it has been drawn.
    reveal: bool,
}

/// What a key asks the caret to do.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Left,
    Right,
    WordLeft,
    WordRight,
    Up,
    Down,
    LineStart,
    LineEnd,
}

/// Where a step leads.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    Here(usize, bool),
    /// Off the page's text, back or on.
    Before,
    Beyond,
}

fn blank(text: &PageText, i: usize) -> bool {
    text.glyphs.get(i).is_none_or(|g| g.text.trim().is_empty())
}

/// The place left of `glyph` as the caret names it.
fn step(text: &PageText, glyph: usize, after: bool, step: Step, goal: f32) -> Next {
    let len = text.glyphs.len();
    let line = text.line_at(glyph).unwrap_or((glyph, glyph));
    match step {
        Step::Right if after => next_glyph(glyph, len),
        Step::Right if glyph == line.1 => Next::Here(glyph, true),
        Step::Right => Next::Here(glyph + 1, false),
        Step::Left if after => Next::Here(glyph, false),
        Step::Left if glyph == 0 => Next::Before,
        Step::Left => Next::Here(glyph - 1, glyph == line.0),
        Step::WordRight => {
            let mut to = if blank(text, glyph) { glyph + 1 } else { text.word_at(glyph).map_or(glyph, |(_, last)| last) + 1 };
            while to < len && blank(text, to) {
                to += 1;
            }
            if to < len { Next::Here(to, false) } else { Next::Beyond }
        }
        Step::WordLeft => {
            let mut to = if after { glyph + 1 } else { glyph };
            while to > 0 && blank(text, to - 1) {
                to -= 1;
            }
            if to == 0 { Next::Before } else { Next::Here(text.word_at(to - 1).map_or(to - 1, |(first, _)| first), false) }
        }
        Step::LineStart => Next::Here(line.0, false),
        Step::LineEnd => Next::Here(line.1, true),
        Step::Up | Step::Down => beside_line(text, line, step == Step::Down, goal),
    }
}

fn next_glyph(glyph: usize, len: usize) -> Next {
    if glyph + 1 < len { Next::Here(glyph + 1, false) } else { Next::Beyond }
}

/// The box around the glyphs `first..=last`.
fn bounds(text: &PageText, (first, last): (usize, usize)) -> Option<[f32; 4]> {
    let around = |a: [f32; 4], b: [f32; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    text.glyphs.get(first..=last)?.iter().map(|g| g.rect).reduce(around)
}

/// The place in the nearest line under (or over) `line`: one that `goal` stands over goes before one beside it, so the
/// caret stays in its column.
fn beside_line(text: &PageText, line: (usize, usize), down: bool, goal: f32) -> Next {
    let off = if down { Next::Beyond } else { Next::Before };
    let Some(from) = bounds(text, line) else { return off };
    let (middle, height) = ((from[1] + from[3]) * 0.5, (from[3] - from[1]).max(1.0));
    let mut best: Option<((usize, usize), f32)> = None;
    let mut first = 0;
    while let Some(span) = text.line_at(first) {
        first = span.1 + 1;
        let Some(b) = bounds(text, span).filter(|_| span != line) else { continue };
        let away = if down { (b[1] + b[3]) * 0.5 - middle } else { middle - (b[1] + b[3]) * 0.5 };
        // A line level with this one is beside it, not under it.
        if away < height * 0.4 {
            continue;
        }
        let aside = (b[0] - goal).max(goal - b[2]).max(0.0);
        let far = away + aside * 2.0;
        if best.is_none_or(|(_, least)| far < least) {
            best = Some((span, far));
        }
    }
    best.map_or(off, |(span, _)| on_line(text, span, goal))
}

/// Where a caret before (or after) `glyph` stands: on its left (right), the other way round in text that runs left.
fn edge(glyph: &TextGlyph, after: bool) -> f32 {
    if after == (glyph.direction[0] >= 0.0) { glyph.rect[2] } else { glyph.rect[0] }
}

/// The place on `line` nearest to `x`.
fn on_line(text: &PageText, line: (usize, usize), x: f32) -> Next {
    let away = |i: usize, after: bool| text.glyphs.get(i).map_or(f32::INFINITY, |g| (edge(g, after) - x).abs());
    let nearest = (line.0..=line.1).min_by(|a, b| away(*a, false).total_cmp(&away(*b, false))).unwrap_or(line.0);
    if away(line.1, true) < away(nearest, false) { Next::Here(line.1, true) } else { Next::Here(nearest, false) }
}

/// The selection from `anchor` to `head`, whose glyphs a run names from its first to its last; `None` between two places
/// with nothing between them. `texts` tells how many glyphs a page has.
fn selection(anchor: Place, head: Place, glyphs_on: impl Fn(usize) -> usize) -> Option<TextSelection> {
    // A place as the number of glyphs of its page before it.
    let before = |p: Place| p.glyph + usize::from(p.after);
    let (start, end) = if (anchor.page, before(anchor)) <= (head.page, before(head)) { (anchor, head) } else { (head, anchor) };
    let (mut from, mut to) = ((start.page, before(start)), (end.page, before(end)));
    // The run ends on the glyph before `end`, which is on an earlier page when `end` starts its own.
    while to.1 == 0 && to.0 > from.0 {
        to = (to.0 - 1, glyphs_on(to.0 - 1));
    }
    while from.0 < to.0 && from.1 >= glyphs_on(from.0) {
        from = (from.0 + 1, 0);
    }
    if from >= to {
        return None;
    }
    let (first, last) = (from, (to.0, to.1 - 1));
    let (a, h) = if start == anchor { (first, last) } else { (last, first) };
    Some(TextSelection::new(a.0, TextSpan::run(a.1, h.0, h.1)))
}

/// The step `key` asks for: as in a text editor on this system.
fn step_of(key: Key, mods: Modifiers) -> Option<Step> {
    let mac = cfg!(target_os = "macos");
    let word = if mac { mods.alt } else { mods.command };
    if mods.alt && !mac {
        return None;
    }
    Some(match key {
        Key::ArrowLeft if mac && mods.command => Step::LineStart,
        Key::ArrowRight if mac && mods.command => Step::LineEnd,
        Key::ArrowLeft if word => Step::WordLeft,
        Key::ArrowRight if word => Step::WordRight,
        Key::ArrowLeft => Step::Left,
        Key::ArrowRight => Step::Right,
        Key::ArrowUp if !mods.command => Step::Up,
        Key::ArrowDown if !mods.command => Step::Down,
        Key::Home if !mods.command => Step::LineStart,
        Key::End if !mods.command => Step::LineEnd,
        _ => return None,
    })
}

/// Takes the keys that move the caret out of `events`.
fn take_steps(events: &mut Vec<egui::Event>) -> Vec<(Step, bool)> {
    let mut steps = Vec::new();
    events.retain(|event| match event {
        egui::Event::Key { key, pressed: true, modifiers, .. } => match step_of(*key, *modifiers) {
            Some(step) => {
                steps.push((step, modifiers.shift));
                false
            }
            None => true,
        },
        _ => true,
    });
    steps
}

impl Caret {
    fn set(&mut self, place: Place, extend: bool, session_glyphs: impl Fn(usize) -> usize) -> Option<TextSelection> {
        let from = self.at.unwrap_or(place);
        self.anchor = extend.then(|| self.anchor.unwrap_or(from));
        self.at = Some(place);
        self.made = self.anchor.and_then(|anchor| selection(anchor, place, session_glyphs));
        self.made
    }

    /// Follows a selection drawn with the mouse, so Shift goes on from its end.
    fn follow(&mut self, drawn: Option<TextSelection>) {
        if drawn == self.made {
            return;
        }
        self.made = drawn;
        self.goal = None;
        let Some(TextSelection { page, span: TextSpan::Run { anchor, head, head_page, .. }, .. }) = drawn else {
            self.anchor = None;
            return;
        };
        let forward = (page, anchor) <= (head_page, head);
        self.anchor = Some(Place { page, glyph: anchor, after: !forward });
        self.at = Some(Place { page: head_page, glyph: head, after: forward });
    }
}

/// The caret's rectangle in view space: the edge of its glyph.
fn caret_rect(text: &PageText, place: Place) -> Option<[f32; 4]> {
    let glyph = text.glyphs.get(place.glyph)?;
    let x = edge(glyph, place.after);
    Some([x, glyph.rect[1], x, glyph.rect[3]])
}

impl PageSession {
    fn glyphs_on(&self, page: usize) -> usize {
        self.texts.get(&page).map_or(0, |t| t.glyphs.len())
    }

    /// Puts the caret at `place`, selecting up to it when `extend`.
    fn put_caret(&mut self, place: Place, extend: bool) {
        let mut caret = std::mem::take(&mut self.caret);
        self.text.selection = caret.set(place, extend, |page| self.glyphs_on(page));
        self.caret = caret;
    }
}

impl DocView {
    /// Takes the arrow keys from the window's input before the runtime hands them to the page, which would scroll with
    /// them. Only while the last pass drew the caret and the keyboard is still the page's.
    pub(crate) fn caret_keys(&mut self, ctx: &egui::Context, events: &mut Vec<egui::Event>) {
        let focused = ctx.memory(|m| m.focused());
        if self.session.caret.ready && (focused.is_none() || focused == self.canvas_id) {
            self.session.caret.steps.extend(take_steps(events));
        }
    }

    /// The caret gives the arrow keys back: it isn't drawn in this pass.
    pub(super) fn rest_caret(&mut self) {
        self.session.caret.ready = false;
    }

    /// Caret browsing, before the page view is drawn: moves the caret as the keys asked. `ready` while the page has the
    /// keyboard.
    pub(super) fn move_caret(&mut self, ctx: &egui::Context, ready: bool) {
        self.session.caret.follow(self.session.text.selection);
        self.land_caret(ctx);
        self.session.caret.ready = ready;
        for (step, extend) in std::mem::take(&mut self.session.caret.steps) {
            self.step_caret(step, extend);
            self.session.caret.moved = ctx.input(|i| i.time);
        }
    }

    /// Puts a caret that has no place yet at the start of the page being read, or one that left its page at the end it
    /// enters the next one by, once the page's text is read. A page without text is passed over.
    fn land_caret(&mut self, ctx: &egui::Context) {
        let landing = match (self.session.caret.landing, self.session.caret.at) {
            (Some(landing), _) => landing,
            (None, None) => (self.view.current, Edge::Start, false),
            (None, Some(_)) => return,
        };
        let (page, edge, extend) = landing;
        let glyphs = self.session.glyphs_on(page);
        if glyphs == 0 {
            let read = self.session.texts.contains_key(&page) || self.session.text_failed.contains(&page);
            if read && self.session.caret.landing.is_some() {
                self.leave_page(page, edge == Edge::Start, extend);
            }
            return;
        }
        self.session.caret.landing = None;
        let text = self.session.texts.get(&page).cloned().unwrap_or_default();
        // Up and Down keep their place across the page's edge.
        let goal = self.session.caret.goal;
        let line = text.line_at(if edge == Edge::Start { 0 } else { glyphs - 1 });
        let next = match (goal, line) {
            (Some(x), Some(line)) => on_line(&text, line, x),
            _ => Next::Here(if edge == Edge::Start { 0 } else { glyphs - 1 }, edge == Edge::End),
        };
        if let Next::Here(glyph, after) = next {
            self.session.put_caret(Place { page, glyph, after }, extend);
            self.session.caret.moved = ctx.input(|i| i.time);
        }
    }

    /// Sends the caret off `page` to the next or the previous one.
    fn leave_page(&mut self, page: usize, on: bool, extend: bool) {
        let to = if on { Some(page + 1).filter(|p| *p < self.page_count()) } else { page.checked_sub(1) };
        self.session.caret.landing = to.map(|to| (to, if on { Edge::Start } else { Edge::End }, extend));
        if let Some(to) = to {
            self.go_to_page(to);
            self.session.caret.reveal = true;
        }
    }

    fn step_caret(&mut self, wanted: Step, extend: bool) {
        let Some(at) = self.session.caret.at else { return };
        let Some(text) = self.session.texts.get(&at.page).cloned() else {
            // Its page was scrolled away and its text let go: come back to it first.
            self.go_to_page(at.page);
            return;
        };
        if self.session.caret.landing.is_some() {
            return;
        }
        // An arrow without Shift leaves a selection by its end on that side, as in an editor.
        if let (Some(anchor), Step::Left | Step::Right, false) = (self.session.caret.anchor, wanted, extend) {
            let to = if wanted == Step::Left { anchor.min(at) } else { anchor.max(at) };
            self.session.put_caret(to, false);
            self.session.caret.reveal = true;
            return;
        }
        let vertical = matches!(wanted, Step::Up | Step::Down);
        let x = caret_rect(&text, at).map_or(0.0, |r| r[0]);
        let goal = if vertical { *self.session.caret.goal.get_or_insert(x) } else { x };
        if !vertical {
            self.session.caret.goal = None;
        }
        match step(&text, at.glyph, at.after, wanted, goal) {
            Next::Here(glyph, after) => {
                self.session.put_caret(Place { page: at.page, glyph, after }, extend);
                self.session.caret.reveal = true;
            }
            Next::Before => self.leave_page(at.page, false, extend),
            Next::Beyond => self.leave_page(at.page, true, extend),
        }
    }

    /// Puts the caret where the text was clicked.
    pub(super) fn click_caret(&mut self, pos: Pos2) {
        let Some(placed) = self.session.placed.iter().find(|placed| placed.rect.contains(pos)).cloned() else { return };
        let Some(text) = self.session.texts.get(&placed.page).cloned() else { return };
        let at = placed.to_page(pos);
        let size = self.page_sizes.get(placed.page).copied().unwrap_or_default();
        let shown = AppText::new(&text, i32::from(self.view.rotation), size, 0);
        let Some(glyph) = shown.glyph_at(at) else { return };
        let x = shown.view_rect(kurbo::Rect::from_points(at, at))[0];
        let Some(g) = text.glyphs.get(glyph) else { return };
        let place = match ((edge(g, true) - x).abs() < (edge(g, false) - x).abs(), text.line_at(glyph)) {
            (true, Some((_, last))) if last == glyph => (glyph, true),
            (true, _) => (glyph + 1, false),
            (false, _) => (glyph, false),
        };
        self.session.caret.goal = None;
        self.session.caret.landing = None;
        self.session.put_caret(Place { page: placed.page, glyph: place.0, after: place.1 }, false);
    }

    /// Draws the caret, and brings it into view after a key moved it.
    pub(super) fn show_caret(&mut self, ui: &egui::Ui, viewport: Rect, info: &pdfcraft_render::DocInfo, steady: bool) {
        let Some(at) = self.session.caret.at else { return };
        let Some(text) = self.session.texts.get(&at.page) else { return };
        let Some(r) = caret_rect(text, at) else { return };
        let on_screen = self.session.placed.iter().find(|placed| placed.page == at.page).map(|placed| {
            let size = self.page_sizes.get(at.page).copied().unwrap_or_default();
            let shown = AppText::new(text, i32::from(self.view.rotation), size, 0).shown_rect(r);
            Rect::from_two_pos(placed.to_screen(shown.origin()), placed.to_screen(kurbo::Point::new(shown.x1, shown.y1)))
        });
        if std::mem::take(&mut self.session.caret.reveal) && on_screen.is_none_or(|rect| !viewport.shrink(8.0).contains_rect(rect)) {
            if let Some(page) = info.pages.get(at.page) {
                let quad = page.view_rect_to_quad(r);
                self.reveal_rect(at.page, [quad[0], quad[1], quad[6], quad[7]].map(|v| v as f32), info);
                ui.ctx().request_repaint();
            }
            return;
        }
        let Some(rect) = on_screen else { return };
        let now = ui.input(|i| i.time);
        let since = now - self.session.caret.moved;
        const BLINK: f64 = 0.53;
        let phase = since / BLINK;
        if steady || (phase as i64) % 2 == 0 {
            // Light under dark: it shows on a page and on a picture of any colour.
            let painter = ui.painter_at(viewport);
            painter.line_segment([rect.min, rect.max], egui::Stroke::new(4.0, egui::Color32::WHITE));
            painter.line_segment([rect.min, rect.max], egui::Stroke::new(2.0, egui::Color32::BLACK));
        }
        if !steady {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((phase.floor() + 1.0) * BLINK - since));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of text at (x, y): each letter 10 wide and 10 high, a blank between words.
    fn page(lines: &[(f32, f32, &str)]) -> PageText {
        let mut text = PageText::default();
        for (n, (x, y, line)) in lines.iter().enumerate() {
            let mut space = false;
            for (i, c) in line.chars().enumerate() {
                if c == ' ' {
                    space = true;
                    continue;
                }
                let left = x + 10.0 * i as f32;
                text.glyphs.push(TextGlyph {
                    rect: [left, *y, left + 10.0, y + 10.0],
                    text: c.to_string(),
                    quad: Default::default(),
                    direction: [1.0, 0.0],
                });
                text.line_of.push(n as u32);
                text.space_before.push(std::mem::take(&mut space));
            }
        }
        text
    }

    fn walk(text: &PageText, from: (usize, bool), steps: &[Step]) -> Next {
        let mut at = from;
        for s in steps {
            let goal = caret_rect(text, Place { page: 0, glyph: at.0, after: at.1 }).unwrap()[0];
            match step(text, at.0, at.1, *s, goal) {
                Next::Here(glyph, after) => at = (glyph, after),
                off => return off,
            }
        }
        Next::Here(at.0, at.1)
    }

    #[test]
    fn the_caret_walks_letters_words_and_lines() {
        // Glyphs: "one" 0..3, "two" 3..6, second line "three" 6..11.
        let text = page(&[(0.0, 0.0, "one two"), (0.0, 20.0, "three")]);
        assert_eq!(walk(&text, (4, false), &[Step::Right, Step::Right]), Next::Here(5, true), "the line's end");
        assert_eq!(walk(&text, (5, true), &[Step::Right]), Next::Here(6, false));
        assert_eq!(walk(&text, (6, false), &[Step::Left]), Next::Here(5, true));
        assert_eq!(walk(&text, (0, false), &[Step::WordRight, Step::WordRight]), Next::Here(6, false));
        assert_eq!(walk(&text, (8, false), &[Step::WordLeft, Step::WordLeft]), Next::Here(3, false));
        assert_eq!(walk(&text, (10, false), &[Step::LineStart]), Next::Here(6, false));
        assert_eq!(walk(&text, (0, false), &[Step::Left]), Next::Before);
        assert_eq!(walk(&text, (10, true), &[Step::Right]), Next::Beyond);
        assert_eq!(walk(&text, (6, false), &[Step::Down]), Next::Beyond);
    }

    #[test]
    fn up_and_down_stay_in_their_column() {
        // Two columns; the right one's second line is a little higher than the left one's.
        let text = page(&[(0.0, 0.0, "aaaa"), (0.0, 20.0, "bbbb"), (200.0, 0.0, "cccc"), (200.0, 18.0, "dddd")]);
        assert_eq!(walk(&text, (1, false), &[Step::Down]), Next::Here(5, false));
        assert_eq!(walk(&text, (9, false), &[Step::Down]), Next::Here(13, false));
        assert_eq!(walk(&text, (13, false), &[Step::Up]), Next::Here(9, false));
    }

    #[test]
    fn a_selection_holds_the_glyphs_between_its_two_places() {
        let place = |page, glyph, after| Place { page, glyph, after };
        let glyphs = |_| 10;
        let run = |a, b| selection(a, b, glyphs).map(|s| (s.page, s.span));
        assert_eq!(run(place(0, 2, false), place(0, 5, false)), Some((0, TextSpan::run(2, 0, 4))));
        assert_eq!(run(place(0, 5, false), place(0, 2, false)), Some((0, TextSpan::run(4, 0, 2))), "backwards");
        assert_eq!(run(place(0, 9, true), place(1, 0, false)), None, "nothing between the pages");
        assert_eq!(run(place(0, 8, false), place(1, 0, false)), Some((0, TextSpan::run(8, 0, 9))));
        assert_eq!(run(place(1, 3, false), place(0, 9, false)), Some((1, TextSpan::run(2, 0, 9))));
        assert_eq!(run(place(0, 4, false), place(0, 4, false)), None);
    }
}
