//! A page taken apart for the writers that keep how it looks: its tables, its paragraphs with the rows they stand on, and
//! its pictures.

use std::collections::{HashMap, HashSet};

use crate::as_word::marker_of;
use crate::layout::{Block, Image, Page, Run, Table, flowing_paragraphs, para_level, tables};
use crate::sheet_tables::{SheetCell, SheetTable, find, rows_of};

/// What a page shows besides its paragraphs. Empty for a page only its paragraphs are known of.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    /// The page's text as it stands on its rows, not yet put into paragraphs.
    pub pieces: Vec<Block>,
    /// The font family of each piece, and of each of the page's blocks; empty where it isn't known.
    pub piece_fonts: Vec<String>,
    pub block_fonts: Vec<String>,
    /// The boxes the page fills and the lines it draws, with their colours (sRGB), in the order they are painted.
    pub areas: Vec<([f64; 4], [f64; 3])>,
    pub lines: Vec<([f64; 4], [f64; 3])>,
    /// Where the page has links to the web, and their addresses.
    pub links: Vec<([f64; 4], String)>,
}

pub(crate) enum What<'a, 't> {
    Text {
        runs: Vec<Run<'t>>,
        level: u8,
    },
    Grid(SheetTable),
    /// Found by the paragraphs alone.
    Table(Table),
    Picture(&'a Image),
}

pub(crate) struct Part<'a, 't> {
    pub(crate) rect: [f64; 4],
    /// Its rows of text, from the top.
    pub(crate) rows: Vec<Row>,
    pub(crate) what: What<'a, 't>,
}

#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) rect: [f64; 4],
    /// Its letters, without spaces, and the width its first word takes.
    pub(crate) letters: usize,
    pub(crate) first_word: f64,
}

pub(crate) fn letters(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

pub(crate) fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

pub(crate) fn holds(r: [f64; 4], p: [f64; 2], give: f64) -> bool {
    r[0] - give <= p[0] && p[0] <= r[2] + give && r[1] - give <= p[1] && p[1] <= r[3] + give
}

pub(crate) fn centre(r: [f64; 4]) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// A page's text taken apart: its tables, the blocks that are in none, and their fonts.
pub(crate) struct Taken {
    pub(crate) grids: Vec<SheetTable>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) fonts: Vec<String>,
}

/// Whether the rows are those of a table of contents: dots lead from most titles to their page. A spreadsheet has use for
/// them as cells; elsewhere they are lines of text.
fn is_contents(grid: &SheetTable) -> bool {
    let leads = |cell: &&SheetCell| {
        let text = cell.block.as_ref().map_or("", |b| b.text.as_str());
        text.chars().rev().filter(|c| !c.is_whitespace()).take_while(|c| matches!(c, '.' | '\u{2026}' | '\u{B7}')).count() >= 4
    };
    let rows: HashSet<usize> = grid.cells.iter().filter(leads).map(|cell| cell.row).collect();
    rows.len() * 2 > grid.rows
}

/// The tables of the page's pieces, and its paragraphs without them. A paragraph that runs into a table gives it the
/// pieces that are the table's; where the two don't hold the same letters, the table is left to the paragraphs.
pub(crate) fn take(page: &Page, details: &Details, skip: &HashSet<usize>) -> Taken {
    // The paragraph each piece is part of: the least one around it.
    let mut by_top: Vec<usize> = (0..page.blocks.len()).collect();
    by_top.sort_by(|a, b| {
        let top = |i: &usize| page.blocks.get(*i).map_or(0.0, |b| b.rect[3]);
        top(b).total_cmp(&top(a))
    });
    let area = |b: &Block| (b.rect[2] - b.rect[0]) * (b.rect[3] - b.rect[1]);
    let mut budget = 8_000_000usize;
    let mut owner: Vec<Option<usize>> = Vec::with_capacity(details.pieces.len());
    for piece in &details.pieces {
        let at = centre(piece.rect);
        let above = by_top.iter().take_while(|i| page.blocks.get(**i).is_some_and(|b| b.rect[3] >= at[1] - 1.0));
        let mut best: Option<usize> = None;
        for &i in above {
            budget = budget.saturating_sub(1);
            let Some(b) = page.blocks.get(i).filter(|b| holds(b.rect, at, 1.0)) else { continue };
            if best.and_then(|i| page.blocks.get(i)).is_none_or(|old| area(b) < area(old)) {
                best = Some(i);
            }
        }
        owner.push(best);
    }
    let whole = || Taken {
        grids: Vec::new(),
        blocks: page.blocks.iter().enumerate().filter(|(i, _)| !skip.contains(i)).map(|(_, b)| b.clone()).collect(),
        fonts: (0..page.blocks.len()).filter(|i| !skip.contains(i)).map(|i| details.block_fonts.get(i).cloned().unwrap_or_default()).collect(),
    };
    if budget == 0 {
        return whole();
    }
    let mut own: Vec<Vec<usize>> = vec![Vec::new(); page.blocks.len()];
    for (piece, block) in owner.iter().enumerate() {
        if let Some(list) = block.and_then(|b| own.get_mut(b)) {
            list.push(piece);
        }
    }
    let count = |ids: &[usize]| ids.iter().filter_map(|i| details.pieces.get(*i)).map(|p| letters(&p.text)).sum::<usize>();
    let sound: Vec<bool> = page.blocks.iter().zip(&own).map(|(b, ids)| letters(&b.text) == count(ids)).collect();
    // The tables of the pieces the heads don't have.
    let kept: Vec<usize> = (0..details.pieces.len()).filter(|i| !owner.get(*i).copied().flatten().is_some_and(|b| skip.contains(&b))).collect();
    let blocks = kept.iter().filter_map(|i| details.pieces.get(*i).cloned()).collect();
    let (found, _) = find(&Page { blocks, rules: page.rules.clone(), images: Vec::new(), ..page.clone() });
    let mut taken = vec![false; details.pieces.len()];
    let mut grids = Vec::new();
    for mut grid in found {
        for cell in &mut grid.cells {
            cell.ids = cell.ids.iter().filter_map(|i| kept.get(*i).copied()).collect();
        }
        let ids: Vec<usize> = grid.cells.iter().flat_map(|c| c.ids.iter().copied()).collect();
        // A table without lines that takes the middle out of a paragraph beside it is none.
        let ruled = grid.cells.iter().any(|c| c.edges.contains(&true));
        if !ruled && is_contents(&grid) {
            continue;
        }
        let mut of: HashMap<usize, usize> = HashMap::new();
        for i in &ids {
            if let (Some(b), Some(piece)) = (owner.get(*i).copied().flatten(), details.pieces.get(*i)) {
                *of.entry(b).or_default() += letters(&piece.text);
            }
        }
        let torn = of.iter().any(|(b, inside)| {
            let all = page.blocks.get(*b).map_or(0, |b| letters(&b.text));
            all.saturating_sub(*inside) > 40.max(*inside)
        });
        if !is_list(&grid) && (ruled || !torn) && ids.iter().all(|i| owner.get(*i).copied().flatten().is_some_and(|b| sound.get(b) == Some(&true))) {
            ids.iter().for_each(|i| {
                taken.get_mut(*i).into_iter().for_each(|t| *t = true);
            });
            grids.push(grid);
        }
    }
    let mut out = Taken { grids, blocks: Vec::new(), fonts: Vec::new() };
    for (i, block) in page.blocks.iter().enumerate().filter(|(i, _)| !skip.contains(i)) {
        let ids = own.get(i).map(Vec::as_slice).unwrap_or_default();
        let left: Vec<usize> = ids.iter().copied().filter(|p| taken.get(*p) != Some(&true)).collect();
        if left.len() == ids.len() {
            out.blocks.push(block.clone());
            out.fonts.push(details.block_fonts.get(i).cloned().unwrap_or_default());
            continue;
        }
        for piece in rows_of(&details.pieces, left).into_iter().flatten() {
            if let Some(b) = details.pieces.get(piece) {
                out.blocks.push(Block { paragraph: None, ..b.clone() });
                out.fonts.push(details.piece_fonts.get(piece).cloned().unwrap_or_default());
            }
        }
    }
    out
}

/// Whether a table without lines is but a list, its numbers or bullets in the first of two columns.
pub(crate) fn is_list(grid: &SheetTable) -> bool {
    let marks = grid.cells.iter().filter(|c| c.column == 0).filter_map(|c| c.block.as_ref());
    let mark = |text: &str| marker_of(&format!("{} x", text.trim())).is_some_and(|(_, cut)| cut == text.trim().chars().count() + 1);
    grid.columns.len() == 2 && !grid.cells.iter().any(|c| c.edges.contains(&true)) && marks.into_iter().all(|b| mark(&b.text))
}

/// The rows of the pieces that stand in `rect`.
pub(crate) fn rows_in(details: &Details, by_height: &[(f64, usize)], rect: [f64; 4]) -> Vec<Row> {
    let from = by_height.partition_point(|(y, _)| *y < rect[1] - 1.0);
    let ids = by_height.iter().skip(from).take_while(|(y, _)| *y <= rect[3] + 1.0).map(|(_, i)| *i);
    let ids = ids.filter(|i| details.pieces.get(*i).is_some_and(|p| holds(rect, centre(p.rect), 1.0))).collect();
    rows_of(&details.pieces, ids).iter().filter_map(|row| row_of(&details.pieces, row)).collect()
}

pub(crate) fn row_of(pieces: &[Block], ids: &[usize]) -> Option<Row> {
    let own = || ids.iter().filter_map(|i| pieces.get(*i));
    let first = own().next()?;
    let (all, word) = (first.text.chars().count().max(1), first.text.split_whitespace().next().map_or(0, |w| w.chars().count()));
    Some(Row {
        rect: own().map(|p| p.rect).reduce(union)?,
        letters: own().map(|p| letters(&p.text)).sum(),
        first_word: (first.rect[2] - first.rect[0]) * word as f64 / all as f64,
    })
}

/// Whether the text could have gone on in `row`, up to `right`, but the page starts the next one: a line that ends there.
pub(crate) fn breaks(row: &Row, next: &Row, width: f64, size: f64) -> bool {
    row.rect[2] - row.rect[0] + next.first_word + size * 0.8 < width
}

/// The parts of a page's body, apart from its heads. With `guess`, texts that share their left edges are a table too, as
/// they are where only the paragraphs are known.
pub(crate) fn parts_of<'a, 't>(
    page: &'a Page,
    details: &Details,
    taken: &'t Taken,
    grids: Vec<SheetTable>,
    body: f64,
    guess: bool,
) -> Vec<Part<'a, 't>> {
    let mut by_height: Vec<(f64, usize)> = details.pieces.iter().enumerate().map(|(i, p)| (centre(p.rect)[1], i)).collect();
    by_height.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (old, consumed) = if guess { tables(&taken.blocks, &page.rules) } else { Default::default() };
    let mut parts: Vec<Part> = grids.into_iter().map(|grid| Part { rect: grid.rect, rows: Vec::new(), what: What::Grid(grid) }).collect();
    parts.extend(old.into_iter().map(|table| Part { rect: table.rect, rows: Vec::new(), what: What::Table(table) }));
    for runs in flowing_paragraphs(&taken.blocks, &consumed, body) {
        let Some(rect) = runs.iter().map(|run| run.block.rect).reduce(union) else { continue };
        let mut rows = rows_in(details, &by_height, rect);
        if rows.is_empty() {
            rows.push(Row { rect, letters: 0, first_word: 0.0 });
        }
        let level = para_level(&runs, body);
        parts.push(Part { rect, rows, what: What::Text { runs, level } });
    }
    parts = run_on(parts);
    parts.extend(page.images.iter().filter(|im| !im.bytes.is_empty()).map(|im| Part { rect: im.rect, rows: Vec::new(), what: What::Picture(im) }));
    parts
}

/// Text that goes on in another look from the middle of a paragraph's last line is the rest of that paragraph.
pub(crate) fn run_on<'a, 't>(parts: Vec<Part<'a, 't>>) -> Vec<Part<'a, 't>> {
    let mut out: Vec<Part> = Vec::with_capacity(parts.len());
    for part in parts {
        let What::Text { runs, level: 0 } = &part.what else {
            out.push(part);
            continue;
        };
        let (Some(size), Some(row)) = (runs.first().map(|r| r.block.size), part.rows.first()) else {
            out.push(part);
            continue;
        };
        let start = [row.rect[0], centre(row.rect)[1]];
        let before = out.iter_mut().rev().take(12).find(|q| {
            let What::Text { runs, level: 0 } = &q.what else { return false };
            let alike = runs.last().is_some_and(|r| (r.block.size - size).abs() <= 0.6);
            let last = q.rows.last().map(|r| r.rect).unwrap_or_default();
            alike && q.rows.len() > 1 && last[1] <= start[1] && start[1] <= last[3] && q.rect[0] + size < start[0] && start[0] <= q.rect[2] + size
        });
        let Some(before) = before else {
            out.push(part);
            continue;
        };
        if let (What::Text { runs: all, .. }, What::Text { runs, .. }) = (&mut before.what, part.what) {
            if let Some(end) = all.last_mut().filter(|r| !r.text.ends_with(char::is_whitespace)) {
                end.text.push(' ');
            }
            all.extend(runs);
        }
        before.rect = union(before.rect, part.rect);
        before.rows.extend(part.rows.into_iter().skip(1));
    }
    out
}
