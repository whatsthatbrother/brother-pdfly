//! How a table's cells look, for the writers that keep it: where their text stands, and the colours of their lines and of
//! what is behind them.

use std::collections::HashMap;

use craft_wordmodel::props::Align;

use crate::as_docx::rgb8;
use crate::layout::{Block, Page};
use crate::page_parts::{Details, Row, breaks, centre, holds, row_of};
use crate::sheet_tables::{SheetCell, SheetTable, rows_of};

/// The colour painted behind `rect`, unless it is the page's own.
pub(crate) fn behind(page: &Page, details: &Details, rect: [f64; 4]) -> Option<[u8; 3]> {
    let at = centre(rect);
    let own = page.background.map_or([255; 3], rgb8);
    let color = details.areas.iter().rev().find(|(area, _)| holds(*area, at, 0.0)).map(|(_, color)| rgb8(*color))?;
    (color != own && color != [255; 3]).then_some(color)
}

/// The colour most of the lines in `rect` have, but for black.
pub(crate) fn line_color(details: &Details, rect: [f64; 4]) -> Option<[u8; 3]> {
    let mut found: HashMap<[u8; 3], usize> = HashMap::new();
    for (line, color) in details.lines.iter().filter(|(line, _)| holds(rect, centre(*line), 2.0)) {
        *found.entry(rgb8(*color)).or_default() += ((line[2] - line[0]).max(line[3] - line[1])) as usize + 1;
    }
    let (color, _) = found.into_iter().max_by_key(|(color, long)| (*long, *color))?;
    (color != [0; 3]).then_some(color)
}

/// The text of a cell between `room`'s edges, a line's end where the page ends one early, and the piece each part is of.
pub(crate) fn cell_runs(details: &Details, cell: &SheetCell, room: [f64; 2]) -> Vec<(String, usize)> {
    let ids = rows_of(&details.pieces, cell.ids.clone());
    let rows: Vec<Row> = ids.iter().filter_map(|row| row_of(&details.pieces, row)).collect();
    let mut out = Vec::new();
    let mut last: Option<&Block> = None;
    for (at, row) in ids.iter().enumerate() {
        let above = at.checked_sub(1).and_then(|i| rows.get(i)).zip(rows.get(at));
        for (n, i) in row.iter().enumerate() {
            let Some(b) = details.pieces.get(*i) else { continue };
            let start = match last {
                Some(_) if n == 0 && above.is_some_and(|(a, r)| breaks(a, r, room[1] - room[0], b.size)) => "\n",
                Some(before) if n == 0 && !before.text.ends_with('-') => " ",
                Some(before) if n > 0 && (before.space_around[1] || b.space_around[0] || b.rect[0] - before.rect[2] > b.size * 0.12) => " ",
                _ => "",
            };
            out.push((format!("{start}{}", b.text), *i));
            last = Some(b);
        }
    }
    out
}

/// What a table looks like as a whole.
pub(crate) struct GridLook {
    /// The page draws lines in it.
    pub(crate) ruled: bool,
    /// Where each column starts, and the last one ends.
    pub(crate) bounds: Vec<f64>,
    /// How the text of each cell stands.
    pub(crate) align: Vec<Option<Align>>,
    /// How far up the page the text of each row starts.
    pub(crate) tops: Vec<Option<f64>>,
}

impl GridLook {
    pub(crate) fn of(grid: &SheetTable, details: &Details) -> Self {
        let ruled = grid.cells.iter().any(|c| c.edges.contains(&true));
        // Without lines, a column ends in the middle of the space before the next.
        let bound = |c: usize| match grid.columns.get(c) {
            Some(left) if ruled || c == 0 => *left,
            Some(left) => (left + grid.ends.get(c - 1).copied().unwrap_or(*left).min(*left)) / 2.0,
            None => grid.rect[2],
        };
        let bounds = (0..=grid.columns.len()).map(bound).collect();
        let mut tops: Vec<Option<f64>> = vec![None; grid.rows + 1];
        for cell in &grid.cells {
            if let (Some(b), Some(top)) = (&cell.block, tops.get_mut(cell.row)) {
                *top = Some(top.map_or(b.rect[3], |t| t.max(b.rect[3])));
            }
        }
        let mut out = Self { ruled, bounds, align: Vec::new(), tops };
        out.align = out.aligned(grid, details);
        out
    }

    /// The edges the text of a cell stands between.
    pub(crate) fn room(&self, grid: &SheetTable, column: usize, span: usize) -> [f64; 2] {
        let bound = |c: usize| self.bounds.get(c).copied().unwrap_or(grid.rect[2]);
        if self.ruled {
            return [bound(column), bound(column + span)];
        }
        let end = grid.ends.get((column + span).saturating_sub(1)).copied().unwrap_or(grid.rect[2]);
        [grid.columns.get(column).copied().unwrap_or(grid.rect[0]), end]
    }

    /// How the text of each cell stands. One that fills its column stands as the others in it do.
    fn aligned(&self, grid: &SheetTable, details: &Details) -> Vec<Option<Align>> {
        let mut out = Vec::with_capacity(grid.cells.len());
        let mut votes: HashMap<(usize, Option<Align>), usize> = HashMap::new();
        for cell in &grid.cells {
            let rows: Vec<Row> = rows_of(&details.pieces, cell.ids.clone()).iter().filter_map(|row| row_of(&details.pieces, row)).collect();
            let room = self.room(grid, cell.column, cell.span[1].max(1));
            let fills = matches!(rows.as_slice(), [row] if (row.rect[2] - row.rect[0]) >= (room[1] - room[0]) - 4.0);
            let align = in_cell(&rows, room);
            if !rows.is_empty() && !fills && cell.span[1] <= 1 {
                *votes.entry((cell.column, align)).or_default() += 1;
            }
            out.push((cell.column, align, fills));
        }
        let count = |column: usize, align: Option<Align>| votes.get(&(column, align)).copied().unwrap_or(0);
        let most = |column: usize| [Some(Align::Right), Some(Align::Center), None].into_iter().max_by_key(|a| count(column, *a)).flatten();
        out.into_iter().map(|(column, align, fills)| if fills { most(column) } else { align }).collect()
    }
}

/// Where the text of a cell stands between `room`'s edges.
fn in_cell(rows: &[Row], room: [f64; 2]) -> Option<Align> {
    let space = |r: &Row| [(r.rect[0] - room[0]).max(0.0), (room[1] - r.rect[2]).max(0.0)];
    if rows.is_empty() {
        return None;
    }
    let all = |is: &dyn Fn([f64; 2]) -> bool| rows.iter().map(space).all(is);
    if all(&|[a, b]| (a - b).abs() <= 3.0) && rows.iter().map(space).any(|[a, _]| a > 6.0) {
        Some(Align::Center)
    } else if all(&|[a, b]| b <= 8.0 && a > b + 3.0) {
        Some(Align::Right)
    } else {
        None
    }
}
