//! Which text runs start a table cell.
//!
//! A PDF has no cells: a row of a table without lines is only runs of text with gaps between them, and
//! a gap up to an em and a half wide joins the runs on both sides into one line, as justified prose does.
//! What tells a cell is that a row next to it has one at the same place (#7086, #3744).

use super::interp::Shown;

/// The upright rules a page draws, from left to right: a table's cells can stand closer than words do in a
/// stretched line, but a rule between two is never inside a sentence.
#[derive(Default)]
pub(super) struct Walls(Vec<[f64; 4]>);

impl Walls {
    pub(super) fn of(doc: &pdfcraft_cos::Document, page: usize) -> Self {
        let mut walls = crate::page_rules(doc, page).unwrap_or_default();
        walls.retain(|r| r[3] - r[1] > r[2] - r[0]);
        walls.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Self(walls)
    }

    /// Whether one stands between text that ends at `left` and text of `size` on `baseline` that starts at `right`.
    pub(super) fn part(&self, left: f64, right: f64, baseline: f64, size: f64) -> bool {
        let from = self.0.partition_point(|w| w[0] < left - 1.0);
        self.0.iter().skip(from).take_while(|w| w[0] <= right + 0.5).any(|w| w[1] < baseline && w[3] > baseline + size * 0.5)
    }
}

/// The narrowest gap before a cell, in font sizes.
const GAP: f64 = 0.6;
/// How far apart two rows of one table may be, in font sizes, and how many rows down one is looked for.
const REACH: f64 = 12.0;
const ROWS: usize = 3;
/// How near two edges are when they line up, in points.
const NEAR: f64 = 0.5;

/// A run set off from the one before it, with those that follow it closely, along and across its baseline.
struct Cell {
    at: usize,
    start: f64,
    end: f64,
    across: f64,
    size: f64,
}

impl Cell {
    fn middle(&self) -> f64 {
        (self.start + self.end) / 2.0
    }
}

/// For each run of `shown`, whether it starts a table cell: it is a text object of its own, set off
/// from the one before it on its row, and a row near it has a run set off the same way that starts, ends
/// or is centred at the same place. All the runs set off in the shorter of the two rows must line up:
/// loosely justified words now and then stand under one another too.
pub(super) fn starts(shown: &[Shown]) -> Vec<bool> {
    let mut out = vec![false; shown.len()];
    let rows = rows(shown);
    for (i, row) in rows.iter().enumerate() {
        for other in rows.iter().skip(i.saturating_add(1)).take(ROWS) {
            let (Some(a), Some(b)) = (row.first(), other.first()) else { continue };
            let apart = (a.across - b.across).abs();
            if apart < a.size * 0.6 || apart > a.size * REACH {
                continue;
            }
            let (short, long) = if row.len() <= other.len() { (row, other) } else { (other, row) };
            let pairs: Option<Vec<(usize, usize)>> = short.iter().map(|c| Some((c.at, partner(c, long)?))).collect();
            for at in pairs.into_iter().flatten().flat_map(|(a, b)| [a, b]) {
                if let Some(cell) = out.get_mut(at) {
                    *cell = true;
                }
            }
        }
    }
    out
}

/// The runs set off on each row that has any, left to right.
fn rows(shown: &[Shown]) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    let mut row: Vec<Cell> = Vec::new();
    let mut previous: Option<&Shown> = None;
    for (at, run) in shown.iter().enumerate().filter(|(_, s)| !s.text.trim().is_empty() && s.state.vertical.is_none()) {
        let (dir, start, end, across) = run.span();
        let size = run.size.max(1.0);
        let gap = previous.and_then(|p| {
            let (other, _, end, level) = p.span();
            let same = (dir.0 - other.0).abs() < 1e-3 && (dir.1 - other.1).abs() < 1e-3 && (across - level).abs() < size * 0.3;
            same.then_some(start - end).filter(|g| *g > -size)
        });
        match gap {
            None => rows.extend(Some(std::mem::take(&mut row)).filter(|r| !r.is_empty())),
            Some(g) if g > size * GAP && previous.is_some_and(|p| p.bt != run.bt && !leads_in(&p.text)) => {
                row.push(Cell { at, start, end, across, size });
            }
            Some(_) => {
                if let Some(cell) = row.last_mut() {
                    cell.end = cell.end.max(end);
                }
            }
        }
        previous = Some(run);
    }
    rows.extend(Some(row).filter(|r| !r.is_empty()));
    rows
}

/// The cell of `row` that lines up with `cell` at either edge or in the middle.
fn partner(cell: &Cell, row: &[Cell]) -> Option<usize> {
    let near = |edge: fn(&Cell) -> f64| {
        let at = edge(cell);
        // Cells go left to right, so each of their edges does.
        let first = row.partition_point(|c| edge(c) < at - NEAR);
        row.get(first).filter(|c| (edge(c) - at).abs() <= NEAR).map(|c| c.at)
    };
    near(|c| c.start).or_else(|| near(|c| c.end)).or_else(|| near(Cell::middle))
}

/// Text whose gap after it says nothing about a table: the marker of a list item, or the dots before a
/// page number.
fn leads_in(text: &str) -> bool {
    let text = text.trim();
    let marker = !text.contains(char::is_whitespace) && text.chars().count() <= 6 && super::regions::opens_with_marker(text);
    marker || text.ends_with("..") || text.ends_with('…')
}
