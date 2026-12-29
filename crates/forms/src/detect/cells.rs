//! The cells of a ruled form: the smallest rectangles its horizontal and vertical lines enclose, and the empty part of
//! each that a reader writes in. Most official forms are drawn this way, with a small label in the corner of a cell.

use super::{MAX_DETECTION_BOXES, Shapes, Word, mid};

/// How near two lines meet, or are one drawn twice, in points.
const NEAR: f64 = 2.0;
/// Lines looked at in each direction.
const MAX_LINES: usize = 3000;
/// Steps of the search for cells on one page.
const MAX_STEPS: usize = 4_000_000;
/// A cell to write in is this high; a lower one holds no line of text and a higher one frames a part of the form.
const HEIGHT: std::ops::RangeInclusive<f64> = 8.0..=72.0;
/// The least room for an answer, under its label or beside it.
const MIN_ROOM: f64 = 7.5;

/// A line at `at`, from `from` to `to` along its direction.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Line {
    at: f64,
    from: f64,
    to: f64,
}

/// `lines` with those on one straight run joined, by place.
fn joined(mut lines: Vec<Line>) -> Vec<Line> {
    lines.retain(|l| l.at.is_finite() && l.from.is_finite() && l.to.is_finite() && l.to - l.from > 1.0);
    lines.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
    lines.truncate(MAX_LINES * 4);
    // Lines a hair apart are one: they take the place of the first.
    let mut place = f64::NEG_INFINITY;
    for l in &mut lines {
        if l.at - place > NEAR / 2.0 {
            place = l.at;
        }
        l.at = place;
    }
    lines.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
    let mut out: Vec<Line> = Vec::new();
    for l in lines {
        match out.last_mut() {
            Some(last) if last.at == l.at && l.from <= last.to + NEAR => last.to = last.to.max(l.to),
            _ => out.push(l),
        }
    }
    out.truncate(MAX_LINES);
    out
}

/// The page's lines, the sides of its boxes among them: horizontal and vertical.
struct Lines {
    across: Vec<Line>,
    up: Vec<Line>,
}

impl Lines {
    fn of(shapes: &Shapes) -> Self {
        let boxes = || shapes.boxes.iter().take(MAX_DETECTION_BOXES);
        let sides = |r: &[f64; 4]| [Line { at: r[1], from: r[0], to: r[2] }, Line { at: r[3], from: r[0], to: r[2] }];
        let ends = |r: &[f64; 4]| [Line { at: r[0], from: r[1], to: r[3] }, Line { at: r[2], from: r[1], to: r[3] }];
        let across = shapes.rules.iter().map(|r| Line { at: r[1], from: r[0], to: r[2] }).chain(boxes().flat_map(sides)).collect();
        let up = shapes.verticals.iter().map(|r| Line { at: r[0], from: r[1], to: r[3] }).chain(boxes().flat_map(ends)).collect();
        let mut lines = Self { across: joined(across), up: joined(up) };
        lines.close_ends();
        lines
    }

    /// Many tables have no line down their outer sides: where two level lines, one over the other, end at one place and
    /// a line inside joins them, their end is a side too.
    fn close_ends(&mut self) {
        let mut ends = Vec::new();
        for (n, low) in self.across.iter().enumerate() {
            let same = |a: f64, b: f64| (a - b).abs() <= NEAR;
            let over = self.across.iter().skip(n + 1).take_while(|l| l.at - low.at <= *HEIGHT.end());
            for high in over.filter(|l| l.at - low.at >= *HEIGHT.start()) {
                let inside = |v: &&Line| v.at > low.from + NEAR && v.at < low.to - NEAR && v.from <= low.at + NEAR && v.to >= high.at - NEAR;
                let (left, right) = (same(low.from, high.from), same(low.to, high.to));
                if (left || right) && self.up.iter().any(|v| inside(&v)) {
                    ends.extend([(left, low.from), (right, low.to)].into_iter().filter(|(is, _)| *is).map(|(_, at)| Line {
                        at,
                        from: low.at,
                        to: high.at,
                    }));
                }
            }
            if ends.len() > MAX_LINES {
                break;
            }
        }
        if !ends.is_empty() {
            ends.extend(self.up.iter().copied());
            self.up = joined(ends);
        }
    }

    /// The smallest rectangles the lines enclose, each once.
    fn cells(&self) -> Vec<[f64; 4]> {
        let mut steps = 0usize;
        let mut out = Vec::new();
        // Down the page: the line under a corner is the next one that reaches it.
        let mut across: Vec<Line> = self.across.clone();
        across.sort_by(|a, b| b.at.total_cmp(&a.at));
        for (row, top) in across.iter().enumerate() {
            let right_of = |v: &&Line| v.at >= top.from - NEAR && v.at <= top.to + NEAR && v.to >= top.at - NEAR && v.from < top.at - NEAR;
            let hanging: Vec<&Line> = self.up.iter().filter(right_of).collect();
            steps += self.up.len();
            for (n, left) in hanging.iter().enumerate() {
                'corner: for bottom in across.iter().skip(row + 1) {
                    steps += 1;
                    if top.at - bottom.at <= NEAR || bottom.from > left.at + NEAR || bottom.to < left.at + NEAR {
                        continue;
                    }
                    if left.from > bottom.at + NEAR {
                        break;
                    }
                    for right in hanging.iter().skip(n + 1) {
                        steps += 1;
                        if right.at - left.at <= NEAR || right.from > bottom.at + NEAR {
                            continue;
                        }
                        if bottom.to >= right.at - NEAR {
                            out.push([left.at, bottom.at, right.at, top.at]);
                            break 'corner;
                        }
                        break;
                    }
                }
                if steps > MAX_STEPS {
                    return out;
                }
            }
        }
        out
    }
}

/// A cell of the form, and the words in it.
struct Cell<'a> {
    rect: [f64; 4],
    words: Vec<&'a Word>,
}

/// What the cells left and right of one hold: in a table of data they have text too.
#[derive(Clone, Copy)]
struct Beside {
    text: bool,
    /// The next one is there for the answer.
    empty: bool,
}

/// A place to write.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Room {
    pub(super) rect: [f64; 4],
    /// The label printed in its own cell.
    pub(super) label: Option<String>,
}

fn inside(point: [f64; 2], r: [f64; 4]) -> bool {
    point[0] > r[0] && point[0] < r[2] && point[1] > r[1] && point[1] < r[3]
}

fn middle(r: [f64; 4]) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, mid(r)]
}

/// A word that belongs to the answer's cell rather than says what it is for: the cents, a currency, a percent sign.
fn unit(text: &str) -> bool {
    matches!(text.trim_matches(['(', ')']), "" | "+" | "-" | "–" | "−" | "±" | "=" | "00" | ".00" | ",00" | "." | "," | "$" | "€" | "£" | "%")
}

/// The number of a line of the form, `12` or `4a`.
fn line_number(text: &str) -> bool {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    (1..=2).contains(&digits) && text.chars().count() <= digits + 1
}

/// The empty part of a cell, when it is one to write in.
fn room(cell: &Cell, beside: Beside) -> Option<Room> {
    let r = cell.rect;
    let w = r[2] - r[0];
    let inner = |r: [f64; 4]| [r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0];
    if cell.words.is_empty() {
        return (w >= 14.0).then(|| Room { rect: inner(r), label: None });
    }
    // Between cents and a line's number, the widest part free.
    if cell.words.iter().all(|w| unit(&w.text) || (!beside.text && line_number(&w.text))) {
        let mut spans: Vec<[f64; 2]> = cell.words.iter().map(|w| [w.rect[0], w.rect[2]]).collect();
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let (mut from, mut best) = (r[0], [0.0, 0.0]);
        for [a, b] in spans.into_iter().chain([[r[2], r[2]]]) {
            if a - from > best[1] - best[0] {
                best = [from, a];
            }
            from = from.max(b);
        }
        return (best[1] - best[0] >= 24.0 && best[1] - best[0] >= w * 0.4)
            .then(|| Room { rect: inner([best[0], r[1], best[1], r[3]]), label: None });
    }
    let low = cell.words.iter().map(|w| w.rect[1]).fold(f64::INFINITY, f64::min);
    let high = cell.words.iter().map(|w| w.rect[3]).fold(f64::NEG_INFINITY, f64::max);
    let (under, over) = (low - r[1], r[3] - high);
    let text = || super::clean(&reading(&cell.words));
    if under >= MIN_ROOM && under > over + 3.0 && under >= (high - low) * 0.45 {
        return Some(Room { rect: inner([r[0], r[1], r[2], low]), label: Some(text()) });
    }
    // Beside a short label at the left end of its cell, unless the next cell is where the answer goes.
    let right = cell.words.iter().map(|w| w.rect[2]).fold(f64::NEG_INFINITY, f64::max);
    let left = cell.words.iter().map(|w| w.rect[0]).fold(f64::INFINITY, f64::min);
    let one_line = high - low < 14.0;
    let asks = cell.words.iter().max_by(|a, b| a.rect[2].total_cmp(&b.rect[2])).is_some_and(|w| w.text.trim_end().ends_with([':', '#', '$']));
    let free = r[2] - right;
    let short = asks || (cell.words.len() <= 4 && !beside.empty && !beside.text);
    if one_line && short && left - r[0] < 12.0 && free >= 40.0 && free >= w * if asks { 0.3 } else { 0.5 } {
        return Some(Room { rect: inner([right + 1.0, r[1], r[2], r[3]]), label: Some(text()) });
    }
    None
}

/// The words of a label as they are read: by line, then along it.
fn reading(words: &[&Word]) -> String {
    let mut words = words.to_vec();
    words.sort_by(|a, b| if (mid(a.rect) - mid(b.rect)).abs() > 3.0 { mid(b.rect).total_cmp(&mid(a.rect)) } else { a.rect[0].total_cmp(&b.rect[0]) });
    words.iter().filter(|w| !unit(&w.text)).map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}

/// The cells `shapes` draws, whatever is in them.
pub(super) fn all(shapes: &Shapes) -> Vec<[f64; 4]> {
    Lines::of(shapes).cells()
}

/// Whether the level line `r` is the upper or lower side of one of `cells`.
pub(super) fn on_edge(cells: &[[f64; 4]], r: [f64; 4]) -> bool {
    let side = |y: f64| (y - r[1]).abs() <= NEAR;
    cells.iter().take(MAX_LINES).any(|c| (side(c[1]) || side(c[3])) && c[0] < r[2] - NEAR && c[2] > r[0] + NEAR)
}

/// The places to write that `cells` leave between `words`. A cell the page fills with grey or a dark colour is none.
pub(super) fn rooms(cells: &[[f64; 4]], shapes: &Shapes, words: &[Word]) -> Vec<Room> {
    let sized = cells.iter().copied().filter(|r| HEIGHT.contains(&(r[3] - r[1])) && r[2] - r[0] >= 14.0).take(MAX_DETECTION_BOXES);
    let cells: Vec<Cell> = sized
        .filter(|r| !shapes.shaded(*r) && !shapes.crossed(*r))
        .map(|rect| Cell { rect, words: words.iter().filter(|w| inside(middle(w.rect), rect)).collect() })
        .collect();
    let mut out = Vec::new();
    for cell in &cells {
        let r = cell.rect;
        let level = |c: &&Cell| c.rect[1] <= mid(r) && c.rect[3] >= mid(r);
        let next = || cells.iter().filter(level).filter(|c| (c.rect[0] - r[2]).abs() <= NEAR);
        let before = || cells.iter().filter(level).filter(|c| (c.rect[2] - r[0]).abs() <= NEAR);
        let says = |c: &Cell| c.words.iter().any(|w| !unit(&w.text));
        let beside = Beside { text: next().chain(before()).any(says), empty: next().any(|c| !says(c)) };
        // Over an empty cell of its own width, a text is the heading of a column and not a question.
        let under = |c: &Cell| (c.rect[3] - r[1]).abs() <= NEAR && (c.rect[0] - r[0]).abs() <= NEAR && (c.rect[2] - r[2]).abs() <= NEAR;
        if says(cell) && cells.iter().any(|c| under(c) && !says(c)) {
            continue;
        }
        let Some(mut room) = room(cell, beside) else { continue };
        if room.label.is_none() {
            room.label = heading(&cells, r);
        }
        out.push(room);
    }
    out
}

/// What the column over an empty cell is called: the text of the nearest cell above that has any.
fn heading(cells: &[Cell], r: [f64; 4]) -> Option<String> {
    let above = cells.iter().filter(|c| {
        let shared = c.rect[2].min(r[2]) - c.rect[0].max(r[0]);
        c.rect[1] >= r[3] - NEAR && shared > (r[2] - r[0]) * 0.6 && c.words.iter().any(|w| !unit(&w.text))
    });
    let nearest = above.min_by(|a, b| a.rect[1].total_cmp(&b.rect[1]))?;
    Some(super::clean(&reading(&nearest.words))).filter(|l| !l.is_empty())
}
