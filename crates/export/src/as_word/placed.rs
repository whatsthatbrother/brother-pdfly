//! A page in Word's own terms: margins, columns, alignment, indents, lists, notes and tables, read from where its text
//! stands. A reader who edits the document moves text and not boxes, and it still looks like the page.
//!
//! [`super::super::layout`] says which text is one paragraph; [`Details`] says where each of its rows stands, which font
//! it is in and what is painted behind it.

use std::collections::{HashMap, HashSet};

use craft_wordmodel::para::{COLUMN_BREAK, NoteKind};
use craft_wordmodel::props::{
    Align, Border, BorderStyle, Borders, CellProps, HeightRule, LineSpacing, NumRef, RowProps, TableProps, VMerge, VertAlign,
};
use craft_wordmodel::section::{Columns, SectionStart};
use craft_wordmodel::{Block as Placed, CharProps, InlineObject, ParaProps, Paragraph, PartKind, Rgb, SectionProps};

use super::heads::Heads;
use super::lists::{Marker, marker_of};
use super::{Builder, chr, exact_1pt, picture, positioned, push_text, section};
use crate::as_docx::rgb8;
use crate::layout::{Block, Image, Page, Run, Table, flowing_paragraphs, para_level, reading_order, runs_right_to_left, tables};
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
}

/// The least space, in points, between two columns.
const GUTTER: f64 = 8.0;
/// How near two edges are the same, in points.
const NEAR: f64 = 2.5;
/// The least width of a text column, and the fewest rows of one.
const COLUMN_WIDTH: f64 = 90.0;
const COLUMN_ROWS: usize = 4;
/// The most parts of a page laid out this way; a page of more is written part after part.
const MAX_PARTS: usize = 2000;
/// The room left at the foot of a page, so that text a little longer in another font still ends on it.
const FOOT: f64 = 36.0;
/// A page of as many pictures is a drawing: they and the text keep their places.
pub(super) const MANY_PICTURES: usize = 8;
/// The most cells of a page's side-by-side parts.
const MAX_SIDE: usize = 400;

enum What<'a, 't> {
    Text {
        runs: Vec<Run<'t>>,
        level: u8,
    },
    Grid(SheetTable),
    /// Found by the paragraphs alone.
    Table(Table),
    Picture(&'a Image),
}

struct Part<'a, 't> {
    rect: [f64; 4],
    /// Its rows of text, from the top.
    rows: Vec<Row>,
    what: What<'a, 't>,
}

#[derive(Clone, Debug)]
struct Row {
    rect: [f64; 4],
    /// Its letters, without spaces, and the width its first word takes.
    letters: usize,
    first_word: f64,
}

/// Parts that stand under each other over the same columns.
struct Band<'a, 't> {
    columns: Vec<[f64; 2]>,
    parts: Vec<Vec<Part<'a, 't>>>,
    top: f64,
    bottom: f64,
    /// Its columns are text's, and not only things side by side.
    text: bool,
}

fn letters(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn holds(r: [f64; 4], p: [f64; 2], give: f64) -> bool {
    r[0] - give <= p[0] && p[0] <= r[2] + give && r[1] - give <= p[1] && p[1] <= r[3] + give
}

fn centre(r: [f64; 4]) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// A page's text taken apart: its tables, the blocks that are in none, and their fonts.
struct Taken {
    grids: Vec<SheetTable>,
    blocks: Vec<Block>,
    fonts: Vec<String>,
}

/// The tables of the page's pieces, and its paragraphs without them. A paragraph that runs into a table gives it the
/// pieces that are the table's; where the two don't hold the same letters, the table is left to the paragraphs.
fn take(page: &Page, details: &Details, skip: &HashSet<usize>) -> Taken {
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
fn is_list(grid: &SheetTable) -> bool {
    let marks = grid.cells.iter().filter(|c| c.column == 0).filter_map(|c| c.block.as_ref());
    let mark = |text: &str| marker_of(&format!("{} x", text.trim())).is_some_and(|(_, cut)| cut == text.trim().chars().count() + 1);
    grid.columns.len() == 2 && !grid.cells.iter().any(|c| c.edges.contains(&true)) && marks.into_iter().all(|b| mark(&b.text))
}

/// The rows of the pieces that stand in `rect`.
fn rows_in(details: &Details, by_height: &[(f64, usize)], rect: [f64; 4]) -> Vec<Row> {
    let from = by_height.partition_point(|(y, _)| *y < rect[1] - 1.0);
    let ids = by_height.iter().skip(from).take_while(|(y, _)| *y <= rect[3] + 1.0).map(|(_, i)| *i);
    let ids = ids.filter(|i| details.pieces.get(*i).is_some_and(|p| holds(rect, centre(p.rect), 1.0))).collect();
    rows_of(&details.pieces, ids).iter().filter_map(|row| row_of(&details.pieces, row)).collect()
}

fn row_of(pieces: &[Block], ids: &[usize]) -> Option<Row> {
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
fn breaks(row: &Row, next: &Row, width: f64, size: f64) -> bool {
    row.rect[2] - row.rect[0] + next.first_word + size * 0.8 < width
}

/// How a paragraph of `rows` stands between `frame`'s edges.
struct Stand {
    align: Option<Align>,
    left: f64,
    first: f64,
}

fn stand(rows: &[Row], frame: [f64; 2]) -> Stand {
    let none = Stand { align: None, left: 0.0, first: 0.0 };
    let Some(first) = rows.first() else { return none };
    let width = frame[1] - frame[0];
    let near = |all: &mut dyn Iterator<Item = f64>, of: f64, give: f64| all.map(|v| (v - of).abs()).fold(0.0, f64::max) <= give;
    let middle = (frame[0] + frame[1]) / 2.0;
    let off = first.rect[0] - frame[0];
    let centred = near(&mut rows.iter().map(|r| (r.rect[0] + r.rect[2]) / 2.0), middle, NEAR + width * 0.005);
    let widest = rows.iter().map(|r| r.rect[2] - r.rect[0]).fold(0.0, f64::max);
    if centred && (off > 12.0 || rows.len() > 1 && !near(&mut rows.iter().map(|r| r.rect[0]), first.rect[0], NEAR)) && widest < width - 6.0 {
        return Stand { align: Some(Align::Center), ..none };
    }
    let to_right = near(&mut rows.iter().map(|r| r.rect[2]), frame[1], NEAR);
    if to_right && off > width * 0.25 && (rows.len() == 1 || !near(&mut rows.iter().map(|r| r.rect[0]), first.rect[0], NEAR)) {
        return Stand { align: Some(Align::Right), ..none };
    }
    // The rows after the first tell the indent, and those before the last whether both edges are straight.
    let left = rows.get(1).map_or(first.rect[0], |r| r.rect[0]);
    let straight = rows.len() >= 3
        && near(&mut rows.iter().take(rows.len() - 1).map(|r| r.rect[2]), first.rect[2], 1.0)
        && near(&mut rows.iter().skip(1).map(|r| r.rect[0]), left, 1.0);
    let small = |v: f64| if v.abs() <= NEAR { 0.0 } else { v };
    Stand { align: straight.then_some(Align::Justify), left: small(left - frame[0]).max(0.0), first: small(first.rect[0] - left) }
}

/// The parts of a page's body, apart from its heads.
fn parts_of<'a, 't>(page: &'a Page, details: &Details, taken: &'t Taken, grids: Vec<SheetTable>, body: f64) -> Vec<Part<'a, 't>> {
    let mut by_height: Vec<(f64, usize)> = details.pieces.iter().enumerate().map(|(i, p)| (centre(p.rect)[1], i)).collect();
    by_height.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (old, consumed) = tables(&taken.blocks, &page.rules);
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
fn run_on<'a, 't>(parts: Vec<Part<'a, 't>>) -> Vec<Part<'a, 't>> {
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

/// The stretches of `spans` that touch or overlap, from the left.
fn columns(spans: impl Iterator<Item = [f64; 2]>) -> Vec<[f64; 2]> {
    let mut spans: Vec<[f64; 2]> = spans.collect();
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<[f64; 2]> = Vec::new();
    for span in spans {
        match out.last_mut().filter(|last| span[0] < last[1] + GUTTER) {
            Some(last) => last[1] = last[1].max(span[1]),
            None => out.push(span),
        }
    }
    out
}

/// The parts of the page from the top, in bands over the same columns.
fn bands<'a, 't>(mut parts: Vec<Part<'a, 't>>) -> Vec<Band<'a, 't>> {
    parts.sort_by(|a, b| b.rect[3].total_cmp(&a.rect[3]).then(a.rect[0].total_cmp(&b.rect[0])));
    let mut strips: Vec<Vec<Part>> = Vec::new();
    let mut low = f64::INFINITY;
    for part in parts {
        let next = part.rect[3] <= low + 1.0;
        low = if next { part.rect[1] } else { low.min(part.rect[1]) };
        match strips.last_mut().filter(|_| !next) {
            Some(strip) => strip.push(part),
            None => strips.push(vec![part]),
        }
    }
    let mut out: Vec<Band> = Vec::new();
    let mut strips = strips.into_iter().peekable();
    while let Some(strip) = strips.next() {
        let own = columns(strip.iter().map(|p| [p.rect[0], p.rect[2]]));
        let (top, bottom) = strip.iter().fold((f64::MIN, f64::MAX), |(t, b), p| (t.max(p.rect[3]), b.min(p.rect[1])));
        let joins = out.last_mut().filter(|band| band.columns.len() > 1).and_then(|band| {
            let place = |span: &[f64; 2]| band.columns.iter().position(|c| c[0] - NEAR <= span[0] && span[1] <= c[1] + GUTTER * 0.5);
            // One column alone goes on only when its text fills it, or the band goes on after it.
            let after = strips.peek().map(|next| columns(next.iter().map(|p| [p.rect[0], p.rect[2]])));
            let goes_on = after.is_some_and(|after| after.len() == band.columns.len() && after.iter().all(|span| place(span).is_some()));
            let fills = strip.iter().all(|part| {
                let Some(column) = place(&[part.rect[0], part.rect[2]]).and_then(|at| band.columns.get(at)) else { return false };
                part.rows.len() > 1 && part.rows.iter().any(|row| row.rect[2] >= column[1] - (column[1] - column[0]) * 0.12)
            });
            (own.iter().all(|span| place(span).is_some()) && (own.len() > 1 || goes_on || fills)).then_some(band)
        });
        let band = match joins {
            Some(band) => band,
            None => {
                let parts = own.iter().map(|_| Vec::new()).collect();
                out.push(Band { columns: own, parts, top, bottom, text: false });
                let Some(band) = out.last_mut() else { continue };
                band
            }
        };
        band.bottom = band.bottom.min(bottom);
        for part in strip {
            let at = band.columns.iter().rposition(|c| c[0] - NEAR <= part.rect[0]).unwrap_or(0);
            if let Some((column, list)) = band.columns.get_mut(at).zip(band.parts.get_mut(at)) {
                *column = [column[0].min(part.rect[0]), column[1].max(part.rect[2])];
                list.push(part);
            }
        }
    }
    for band in &mut out {
        let is_text = |(column, parts): (&[f64; 2], &Vec<Part>)| {
            let rows: usize = parts.iter().map(|p| p.rows.len()).sum();
            column[1] - column[0] >= COLUMN_WIDTH && rows >= COLUMN_ROWS && parts.iter().any(|p| p.rows.len() >= 3)
        };
        band.text = band.columns.len() > 1 && band.columns.len() <= 4 && band.columns.iter().zip(&band.parts).all(is_text);
    }
    out
}

/// Where the page's text stands, from edge to edge.
fn frame_of(bands: &[Band], page: &Page) -> [f64; 4] {
    let parts = || bands.iter().flat_map(|b| b.parts.iter().flatten());
    // The lines of a table stand a little out of the text above and below it.
    let text = parts().filter(|p| matches!(p.what, What::Text { .. })).map(|p| p.rect).reduce(union);
    let near = |a: f64, b: f64| if (a - b).abs() <= 8.0 { b } else { a };
    let around = parts().map(|p| p.rect).reduce(union).map(|r| text.map_or(r, |t| [near(r[0], t[0]), r[1], near(r[2], t[2]), r[3]]));
    let [x0, y0, x1, y1] = around.unwrap_or([72.0, 72.0, page.width - 72.0, page.height - 72.0]);
    // A page with little on it still has room for a line of text.
    let wide = page.width * 0.5;
    let x1 = if x1 - x0 < wide { (x0 + wide).max(page.width - x0.max(0.0)).min(page.width - 14.0) } else { x1 };
    [x0.clamp(0.0, page.width * 0.6), y0.clamp(0.0, page.height), x1.clamp(page.width * 0.3, page.width), y1.clamp(0.0, page.height)]
}

/// The notes at the foot of a page, by the number they start with.
type Notes = HashMap<String, u32>;

/// Writes the parts of one page.
struct Writer<'b, 'a> {
    b: &'b mut Builder<'a>,
    page: &'a Page,
    details: &'b Details,
    fonts: HashMap<*const Block, &'b str>,
    notes: Notes,
    /// The numbers that start a list's item because another follows or precedes them.
    numbered: HashSet<*const Block>,
    /// Pictures that text runs beside, to be hung on the next paragraph.
    beside: Vec<&'a Image>,
    /// Those of them that hang on none yet.
    loose: Vec<&'a Image>,
    /// What is written stands in a table's cell.
    in_cell: bool,
}

impl<'a> Writer<'_, 'a> {
    /// `runs` in their own look, `cut` of their first characters left out, with a line's end after each count of letters
    /// in `ends`.
    fn runs(&mut self, p: &mut Paragraph, runs: &[Run<'_>], mut cut: usize, ends: &[usize]) {
        let mut seen = 0;
        let mut ends = ends.iter().copied().peekable();
        for (at, run) in runs.iter().enumerate() {
            let mut text = String::with_capacity(run.text.len());
            for c in run.text.chars() {
                if cut > 0 {
                    cut -= 1;
                    seen += usize::from(!c.is_whitespace());
                    continue;
                }
                if ends.peek().is_some_and(|end| *end <= seen) && !c.is_whitespace() {
                    ends.next();
                    text.truncate(text.trim_end().len());
                    text.push('\n');
                }
                seen += usize::from(!c.is_whitespace());
                text.push(c);
            }
            let b = run.block;
            let mut props = chr(b.size, b.bold, b.italic, b.color);
            props.font = self.fonts.get(&std::ptr::from_ref(b)).filter(|f| !f.is_empty()).map(|f| (*f).to_owned());
            // A heading's style is bold.
            props.bold = Some(b.bold).filter(|bold| *bold || p.props.style.is_some());
            let beside = at.checked_sub(1).and_then(|i| runs.get(i)).or_else(|| runs.get(at + 1)).map(|r| r.block);
            if let Some(raised) = beside.and_then(|by| raised(b, by)) {
                (props.vert_align, props.size) = (Some(raised.0), Some(raised.1));
                if let Some(id) = self.notes.get(text.trim()).copied().filter(|_| raised.0 == VertAlign::Superscript) {
                    p.push_object(InlineObject::NoteRef { kind: NoteKind::Footnote, id, custom: String::new() }, &props);
                    if text.ends_with(char::is_whitespace) {
                        push_text(p, " ", CharProps { vert_align: None, ..props });
                    }
                    continue;
                }
            }
            push_text(p, &text, props);
        }
    }

    /// The colour painted behind `rect`, unless it is the page's own.
    fn behind(&self, rect: [f64; 4]) -> Option<Rgb> {
        let at = centre(rect);
        let own = self.page.background.map_or([255; 3], rgb8);
        let color = self.details.areas.iter().rev().find(|(area, _)| holds(*area, at, 0.0)).map(|(_, color)| rgb8(*color))?;
        (color != own && color != [255; 3]).then_some(Rgb(color[0], color[1], color[2]))
    }

    fn text(&mut self, runs: &[Run<'_>], level: u8, rows: &[Row], frame: [f64; 2], gap: f64) -> Paragraph {
        let mut p = Paragraph::new();
        if matches!(level, 1..=6) {
            p.props.style = Some(format!("Heading{level}"));
        }
        let rtl = runs_right_to_left(runs.iter().map(|r| r.text.as_str()));
        p.props.bidi = rtl.then_some(true);
        let size = runs.first().map_or(11.0, |r| r.block.size).max(1.0);
        let stand = stand(rows, frame);
        let marker = if level == 0 && !rtl { self.list(&mut p, runs, rows, frame) } else { None };
        // An indent only means one where the text starts at the left.
        if !rtl || stand.align.is_some_and(|a| a != Align::Right) {
            p.props.align = stand.align;
        }
        if marker.is_none() && !rtl && matches!(stand.align, None | Some(Align::Justify)) {
            p.props.indent_left = (stand.left > 0.0).then_some(stand.left as f32);
            p.props.indent_first = (stand.first != 0.0).then_some(stand.first as f32);
        }
        // Rows as far apart as the page has them, and the space above that is left.
        let high = rows.first().map_or(size, |r| r.rect[3] - r.rect[1]);
        let pitch =
            rows.first().zip(rows.last()).filter(|_| rows.len() > 1).map(|(a, b)| (centre(a.rect)[1] - centre(b.rect)[1]) / (rows.len() - 1) as f64);
        let pitch = pitch.filter(|p| (size * 0.8..size * 4.0).contains(p));
        p.props.line_spacing = Some(pitch.map_or(LineSpacing::Multiple(1.0), |p| LineSpacing::AtLeast(p as f32)));
        let over = gap - pitch.map_or(0.0, |p| (p - high).max(0.0));
        p.props.space_before = Some(over.clamp(0.0, 400.0) as f32);
        p.props.space_after = Some(0.0);
        let around = rows.iter().map(|r| r.rect).reduce(union).unwrap_or_default();
        p.props.shading = self.behind(around);
        // Where the page ends a line, one ends here, if the rows hold the same letters.
        let known: usize = rows.iter().map(|r| r.letters).sum();
        let mut ends = Vec::new();
        if known == runs.iter().map(|r| letters(&r.text)).sum::<usize>() {
            let width = frame[1] - frame[0] - stand.left;
            let mut seen = 0;
            for pair in rows.windows(2) {
                let [row, next] = pair else { continue };
                seen += row.letters;
                if breaks(row, next, width, size) {
                    ends.push(seen);
                }
            }
        }
        // A line that ends early would be stretched to both edges.
        if !ends.is_empty() && p.props.align == Some(Align::Justify) {
            p.props.align = None;
        }
        self.runs(&mut p, runs, marker.unwrap_or(0), &ends);
        p
    }

    /// Makes `p` a list's item when it starts as one: how many characters of its mark the list writes itself.
    fn list(&mut self, p: &mut Paragraph, runs: &[Run<'_>], rows: &[Row], frame: [f64; 2]) -> Option<usize> {
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let (marker, cut) = marker_of(&text)?;
        let first = runs.first()?.block;
        if matches!(marker, Marker::Number { .. } | Marker::Dash(_)) && !self.numbered.contains(&std::ptr::from_ref(first)) {
            return None;
        }
        let at = rows.first()?.rect[0];
        let after = runs.get(1).filter(|_| letters(&runs.first().map(|r| r.text.clone()).unwrap_or_default()) <= 4).map(|r| r.block.rect[0]);
        let text_at = rows.get(1).map(|r| r.rect[0]).filter(|x| *x > at + 2.0).or(after).unwrap_or(at + first.size * 1.6);
        let (left, hang) = ((text_at - frame[0]).clamp(0.0, 400.0), (text_at - at).clamp(4.0, 90.0));
        let num = self.b.lists.number(&mut self.b.doc, &marker, at, [left, hang])?;
        p.props.numbering = Some(NumRef { num, level: 0 });
        p.props.indent_left = Some(left as f32);
        p.props.indent_first = Some(-hang as f32);
        Some(cut)
    }

    /// Writes `parts`, which stand under each other between `frame`'s edges, the first one `gap` under what is above it.
    fn column(&mut self, parts: Vec<Part<'a, '_>>, frame: [f64; 2], top: f64, sec: &SectionProps, out: &mut Vec<Placed>) {
        let mut y = top;
        for part in parts {
            let gap = (y - part.rect[3]).max(0.0);
            y = part.rect[1];
            match part.what {
                What::Text { runs, level } => {
                    // Beside a picture the text has the room the picture leaves.
                    let mut own = frame;
                    for im in &self.beside {
                        if im.rect[1] < part.rect[3] && part.rect[1] < im.rect[3] && part.rows.iter().all(|r| r.rect[3] > im.rect[1]) {
                            if centre(im.rect)[0] < centre(part.rect)[0] { own[0] = own[0].max(im.rect[2]) } else { own[1] = own[1].min(im.rect[0]) }
                        }
                    }
                    let shift = own[0] - frame[0];
                    let mut p = self.text(&runs, level, &part.rows, if own[1] - own[0] > 20.0 { own } else { frame }, gap);
                    if shift > 0.0 && part.rows.first().is_some_and(|r| r.rect[0] - own[0] < 24.0) {
                        // The room beside the picture starts where the picture ends.
                        p.props.indent_left = p.props.indent_left.filter(|_| p.props.numbering.is_some());
                    }
                    self.hang(&mut p, part.rect);
                    out.push(Placed::Para(p));
                }
                What::Grid(grid) => {
                    apart(out, gap);
                    out.push(Placed::Table(self.grid(&grid, frame)));
                }
                What::Table(table) => {
                    apart(out, gap);
                    out.push(Placed::Table(super::table(&table)));
                }
                What::Picture(im) => {
                    let Some(media) = self.b.add_media(im) else { continue };
                    let mut p = picture(media, im, sec);
                    let row = Row { rect: im.rect, letters: 0, first_word: 0.0 };
                    let stand = stand(std::slice::from_ref(&row), frame);
                    p.props.align = stand.align;
                    p.props.indent_left = (stand.align.is_none() && stand.left > 0.0 && im.rect[2] <= frame[1] + 1.0).then_some(stand.left as f32);
                    p.props.space_before = Some(gap.min(400.0) as f32);
                    p.props.space_after = Some(0.0);
                    p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
                    self.hang(&mut p, part.rect);
                    out.push(Placed::Para(p));
                }
            }
        }
    }

    /// Hangs on `p`, which stands at `rect`, the pictures it runs beside, where the page has them.
    fn hang(&mut self, p: &mut Paragraph, rect: [f64; 4]) {
        use craft_wordmodel::para::{Anchor, Float, Wrap};
        // Word keeps what hangs in a table's cell in the cell.
        if self.in_cell {
            return;
        }
        let (next_to, later): (Vec<&Image>, Vec<&Image>) = std::mem::take(&mut self.loose).into_iter().partition(|im| im.rect[3] > rect[1]);
        self.loose = later;
        for im in next_to {
            let Some(media) = self.b.add_media(im) else { continue };
            let float = Float {
                wrap: Wrap::Square,
                h_rel: Anchor::Page,
                v_rel: Anchor::Page,
                x: im.rect[0] as f32,
                y: (self.page.height - im.rect[3]) as f32,
                dist: 6.0,
                ..Float::default()
            };
            let (w, h) = ((im.rect[2] - im.rect[0]) as f32, (im.rect[3] - im.rect[1]) as f32);
            let object = InlineObject::Image { media, w, h, alt: String::new(), float, crop: [0.0; 4], fx: Default::default(), ole: None };
            p.push_object(object, &CharProps::default());
        }
    }

    /// The colour most of the lines in `rect` have.
    fn line_color(&self, rect: [f64; 4]) -> Option<Rgb> {
        let mut found: HashMap<[u8; 3], usize> = HashMap::new();
        for (line, color) in self.details.lines.iter().filter(|(line, _)| holds(rect, centre(*line), 2.0)) {
            *found.entry(rgb8(*color)).or_default() += ((line[2] - line[0]).max(line[3] - line[1])) as usize + 1;
        }
        let (color, _) = found.into_iter().max_by_key(|(color, long)| (*long, *color))?;
        (color != [0; 3]).then_some(Rgb(color[0], color[1], color[2]))
    }

    /// How the text of each cell stands. One that fills its column stands as the others in it do.
    fn aligned(&self, grid: &SheetTable, room: &dyn Fn(usize, usize) -> [f64; 2]) -> Vec<Option<Align>> {
        let mut out = Vec::with_capacity(grid.cells.len());
        let mut votes: HashMap<(usize, Option<Align>), usize> = HashMap::new();
        for cell in &grid.cells {
            let rows: Vec<Row> = rows_of(&self.details.pieces, cell.ids.clone()).iter().filter_map(|row| row_of(&self.details.pieces, row)).collect();
            let room = room(cell.column, cell.span[1].max(1));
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

    /// The text of a cell between `room`'s edges.
    fn cell_text(&mut self, cell: &SheetCell, room: [f64; 2], align: Option<Align>) -> Paragraph {
        let details = self.details;
        let ids = rows_of(&details.pieces, cell.ids.clone());
        let rows: Vec<Row> = ids.iter().filter_map(|row| row_of(&details.pieces, row)).collect();
        let mut p = Paragraph::new();
        p.props.space_after = Some(0.0);
        p.props.line_spacing = Some(LineSpacing::Multiple(1.0));
        p.props.align = align;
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
                let mut props = chr(b.size, b.bold, b.italic, b.color);
                props.font = details.piece_fonts.get(*i).filter(|f| !f.is_empty()).cloned();
                push_text(&mut p, &format!("{start}{}", b.text), props);
                last = Some(b);
            }
        }
        p.props.bidi = cell.block.as_ref().is_some_and(|b| runs_right_to_left([b.text.as_str()])).then_some(true);
        p
    }

    fn grid(&mut self, grid: &SheetTable, frame: [f64; 2]) -> craft_wordmodel::Table {
        let width = |a: f64, b: f64| (((b - a).max(8.0) * 20.0).round().clamp(60.0, 31680.0) / 20.0) as f32;
        let count = grid.columns.len();
        let ruled = grid.cells.iter().any(|c| c.edges.contains(&true));
        // Without lines, a column ends in the middle of the space before the next.
        let right = |c: usize| match grid.columns.get(c) {
            Some(left) if ruled || c == 0 => *left,
            Some(left) => (left + grid.ends.get(c - 1).copied().unwrap_or(*left).min(*left)) / 2.0,
            None => grid.rect[2],
        };
        let widths: Vec<f32> = (0..count).map(|c| width(right(c), right(c + 1))).collect();
        let color = self.line_color(grid.rect);
        // What stands at each place: a cell, the rest of one above it, or nothing.
        let mut places: Vec<Vec<Option<(usize, bool)>>> = vec![vec![None; count]; grid.rows];
        for (i, cell) in grid.cells.iter().enumerate() {
            for (down, row) in places.iter_mut().skip(cell.row).take(cell.span[0].max(1)).enumerate() {
                if let Some(place @ None) = row.get_mut(cell.column) {
                    *place = Some((i, down > 0));
                }
            }
        }
        let room = |column: usize, span: usize| {
            let end = grid.ends.get(column + span - 1).copied().unwrap_or(grid.rect[2]);
            if ruled { [right(column), right(column + span)] } else { [grid.columns.get(column).copied().unwrap_or(grid.rect[0]), end] }
        };
        let aligned = self.aligned(grid, &room);
        // How far down the page the text of each row starts.
        let mut tops: Vec<Option<f64>> = vec![None; grid.rows + 1];
        for cell in &grid.cells {
            if let (Some(b), Some(top)) = (&cell.block, tops.get_mut(cell.row)) {
                *top = Some(top.map_or(b.rect[3], |t| t.max(b.rect[3])));
            }
        }
        let shade = |w: &Self, cell: &SheetCell| cell.block.as_ref().and_then(|b| w.behind(b.rect));
        let mut rows = Vec::with_capacity(places.len());
        for row in places {
            let own: Vec<&SheetCell> = row.iter().flatten().filter_map(|(i, _)| grid.cells.get(*i)).collect();
            // An empty cell has the colour the others of its row share.
            let mut shades = own.iter().filter(|c| c.block.is_some()).map(|c| shade(self, c));
            let shared = shades.next().flatten().filter(|first| shades.all(|s| s == Some(*first)));
            let bold = own.iter().filter_map(|c| c.block.as_ref()).all(|b| b.bold);
            let head = rows.is_empty() && grid.rows > 2 && (bold || shared.is_some()) && own.iter().any(|c| c.block.is_some());
            let mut cells = Vec::with_capacity(row.len());
            let mut column = 0;
            while column < count {
                let found = row.get(column).copied().flatten().and_then(|(i, rest)| Some((grid.cells.get(i)?, rest)));
                let span = found.map_or(1, |(cell, _)| cell.span[1].clamp(1, count - column));
                let line = |on: bool| Some(if on { Border { style: BorderStyle::Single, width: 0.5, color, space: 0.0 } } else { Border::default() });
                let edges = found.map_or([false; 4], |(cell, _)| cell.edges);
                let props = CellProps {
                    width: Some(widths.iter().skip(column).take(span).sum()),
                    span: span as u32,
                    vmerge: match found {
                        Some((_, true)) => VMerge::Continue,
                        Some((cell, false)) if cell.span[0] > 1 => VMerge::Restart,
                        _ => VMerge::None,
                    },
                    shading: found.and_then(|(cell, _)| shade(self, cell)).or(shared),
                    borders: ruled.then(|| Borders {
                        top: line(edges[0]),
                        left: line(edges[1]),
                        bottom: line(edges[2]),
                        right: line(edges[3]),
                        ..Borders::default()
                    }),
                    ..CellProps::default()
                };
                let text = match found {
                    Some((cell, false)) if !cell.ids.is_empty() => {
                        let room = room(column, span);
                        let align = row.get(column).copied().flatten().and_then(|(i, _)| aligned.get(i).copied().flatten());
                        let mut p = self.cell_text(cell, room, align);
                        if !ruled {
                            let at = |space: f64| Some(space as f32).filter(|x| *x > 0.5);
                            p.props.indent_left = at(room[0] - right(column)).filter(|_| align != Some(Align::Right));
                            p.props.indent_right = at(right(column + span) - room[1]).filter(|_| align.is_some());
                        }
                        p
                    }
                    _ => Paragraph { props: ParaProps { space_after: Some(0.0), ..ParaProps::default() }, ..Paragraph::new() },
                };
                cells.push(craft_wordmodel::Cell { props, blocks: vec![craft_wordmodel::para_block(text)], ..Default::default() });
                column += span;
            }
            let at = rows.len();
            let high = tops.get(at).copied().flatten().zip(tops.get(at + 1).copied().flatten()).map(|(a, b)| (a - b) as f32);
            let height = high.filter(|h| (6.0..300.0).contains(h));
            rows.push(craft_wordmodel::Row {
                props: RowProps { header: head, height, height_rule: HeightRule::AtLeast, ..RowProps::default() },
                cells,
                ..Default::default()
            });
        }
        let margin = if ruled { 4.0 } else { 0.0 };
        let props = TableProps {
            indent: Some((right(0) - frame[0]).clamp(-72.0, 1000.0) as f32),
            fixed: true,
            cell_margins: Some([1.0, margin, 1.0, margin]),
            borders: Some(Borders::default()),
            ..TableProps::default()
        };
        craft_wordmodel::Table { props, grid: widths, rows, ..Default::default() }
    }

    /// Things that stand side by side, as a table without lines.
    fn side(&mut self, band: Band<'a, '_>, frame: [f64; 2], sec: &SectionProps) -> craft_wordmodel::Table {
        let count = band.columns.len();
        // Each column goes from the middle of the space before it to that after it.
        let middle = |a: usize| band.columns.get(a).zip(band.columns.get(a + 1)).map(|(a, b)| (a[1] + b[0]) / 2.0);
        let edges: Vec<f64> = std::iter::once(frame[0].min(band.columns.first().map_or(frame[0], |c| c[0])))
            .chain((0..count.saturating_sub(1)).filter_map(middle))
            .chain([frame[1].max(band.columns.last().map_or(frame[1], |c| c[1]))])
            .collect();
        let mut widths = Vec::with_capacity(count);
        let mut cells = Vec::with_capacity(count);
        for (parts, pair) in band.parts.into_iter().zip(edges.windows(2)) {
            let &[left, right] = pair else { continue };
            let width = (((right - left).max(8.0) * 20.0).round().clamp(60.0, 31680.0) / 20.0) as f32;
            let mut blocks = Vec::new();
            self.in_cell = true;
            self.column(parts, [left, right], band.top, sec, &mut blocks);
            self.in_cell = false;
            if !matches!(blocks.last(), Some(Placed::Para(_))) {
                blocks.push(Placed::Para(Paragraph { props: exact_1pt(), ..Paragraph::new() }));
            }
            widths.push(width);
            let props = CellProps { width: Some(width), ..CellProps::default() };
            cells.push(craft_wordmodel::Cell { props, blocks: blocks.into_iter().map(std::sync::Arc::new).collect(), ..Default::default() });
        }
        let props = TableProps { fixed: true, cell_margins: Some([0.0; 4]), borders: Some(Borders::default()), ..TableProps::default() };
        craft_wordmodel::Table { props, grid: widths, rows: vec![craft_wordmodel::Row { cells, ..Default::default() }], ..Default::default() }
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

/// Whether `b` is set above or below the line of `by`, and the size its text has there.
fn raised(b: &Block, by: &Block) -> Option<(VertAlign, f32)> {
    if b.size > by.size * 0.85 || !(b.size > 0.0 && by.size.is_finite()) || b.text.trim().chars().count() > 6 {
        return None;
    }
    let (low, high) = (b.rect[1] - by.rect[1], by.rect[3] - b.rect[3]);
    // One that is taller than its neighbour's row says nothing.
    let one_row = by.rect[3] - by.rect[1] <= by.size * 1.8;
    let side = if one_row && low > high + by.size * 0.12 {
        VertAlign::Superscript
    } else if one_row && high > low + by.size * 0.12 {
        VertAlign::Subscript
    } else {
        return None;
    };
    Some((side, by.size as f32))
}

/// Tables that touch become one table: a paragraph keeps them apart, and the space above one is its own.
fn apart(out: &mut Vec<Placed>, gap: f64) {
    if gap > 1.5 || matches!(out.last(), Some(Placed::Table(_))) {
        let spacing = LineSpacing::Exactly(gap.clamp(1.0, 400.0) as f32);
        out.push(Placed::Para(Paragraph { props: ParaProps { line_spacing: Some(spacing), ..exact_1pt() }, ..Paragraph::new() }));
    }
}

/// The notes at the foot of the page that a raised number in its text points to: taken out of `parts`.
fn notes_of<'a, 't>(parts: &mut Vec<Part<'a, 't>>, page: &Page, body: f64) -> Vec<(String, Part<'a, 't>)> {
    let mut called: HashSet<String> = HashSet::new();
    for part in parts.iter() {
        let What::Text { runs, .. } = &part.what else { continue };
        for (at, run) in runs.iter().enumerate().skip(1) {
            let by = runs.get(at - 1).map(|r| r.block);
            if by.and_then(|by| raised(run.block, by)).is_some_and(|r| r.0 == VertAlign::Superscript) {
                called.insert(run.text.trim().to_owned());
            }
        }
    }
    let number = |part: &Part| -> Option<String> {
        let What::Text { runs, level: 0 } = &part.what else { return None };
        let first = runs.first().filter(|_| part.rect[3] < page.height * 0.5)?;
        let small = first.text.trim();
        let digits = |t: &str| !t.is_empty() && t.len() <= 3 && t.bytes().all(|b| b.is_ascii_digit());
        // The number is a run of its own, or the note starts with it, set smaller than the page's text.
        let start = first.text.trim_start();
        let long = start.bytes().take_while(u8::is_ascii_digit).count();
        let own = start.get(..long).filter(|w| digits(w) && first.block.size < body * 0.95);
        let mark = if digits(small) && runs.len() > 1 { small } else { own? };
        called.contains(mark).then(|| mark.to_owned())
    };
    let mut found = Vec::new();
    // Only what has nothing but notes under it.
    parts.sort_by(|a, b| b.rect[3].total_cmp(&a.rect[3]));
    while let Some(mark) = parts.last().and_then(number).filter(|mark| !found.iter().any(|(m, _)| m == mark)) {
        found.extend(parts.pop().map(|part| (mark, part)));
    }
    found
}

/// The numbers and dashes that start a list: another item of the same kind is near them.
fn listed(parts: &[Part]) -> HashSet<*const Block> {
    let mut items: Vec<(Marker, f64, *const Block)> = Vec::new();
    for part in parts {
        let What::Text { runs, level: 0 } = &part.what else { continue };
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        if let (Some((marker, _)), Some(first)) = (marker_of(&text), runs.first()) {
            items.push((marker, part.rect[0], std::ptr::from_ref(first.block)));
        }
    }
    let mut last: HashMap<(String, i64), (u32, usize)> = HashMap::new();
    let mut out = HashSet::new();
    for (at, (marker, x, block)) in items.iter().enumerate() {
        let key = (marker.kind(), (x / 6.0).round() as i64);
        let value = marker.value();
        if let Some((_, before)) = last.get(&key).filter(|(old, _)| value == old + 1 || matches!(marker, Marker::Dash(_))) {
            out.insert(*block);
            out.extend(items.get(*before).map(|item| item.2));
        }
        last.insert(key, (value, at));
    }
    out
}

/// Pictures that text stands beside, taken out of `parts`: the text runs around them.
fn beside<'a>(parts: &mut Vec<Part<'a, '_>>) -> Vec<&'a Image> {
    let next_to = |im: &Image, part: &Part| {
        matches!(part.what, What::Text { .. })
            && part.rows.iter().any(|row| {
                let high = row.rect[3].min(im.rect[3]) - row.rect[1].max(im.rect[1]);
                let clear = row.rect[2] <= im.rect[0] + 1.0 || row.rect[0] >= im.rect[2] - 1.0;
                clear && high > 0.5 * (row.rect[3] - row.rect[1])
            })
    };
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(part) = parts.get(at) {
        match part.what {
            What::Picture(im) if out.len() < 20 && parts.iter().any(|p| next_to(im, p)) => {
                out.push(im);
                parts.remove(at);
            }
            _ => at += 1,
        }
    }
    out
}

/// Writes `page` into `b`'s body; the section its last part is in is left to the caller to end. `None` when the page
/// can't flow, or has too many parts to be laid out.
pub(super) fn place<'a>(b: &mut Builder<'a>, page: &'a Page, details: &Details, heads: &Heads) -> Option<SectionProps> {
    if details.pieces.is_empty() || page.blocks.len() > MAX_PARTS {
        return None;
    }
    // Text over a picture is told by its rows: a paragraph's box may only go around it.
    if page.images.len() >= MANY_PICTURES || positioned(&Page { blocks: details.pieces.clone(), ..page.clone() }) {
        return None;
    }
    let mut taken = take(page, details, heads.blocks(b.page));
    let grids = std::mem::take(&mut taken.grids);
    let body = crate::layout::body_size(std::slice::from_ref(page));
    let fonts = taken.blocks.iter().map(std::ptr::from_ref).zip(taken.fonts.iter().map(String::as_str)).collect();
    // The text lives as long as this call: the pictures, which the document keeps, are the page's.
    let mut parts = parts_of(page, details, &taken, grids, body);
    let found = notes_of(&mut parts, page, body);
    let numbered = listed(&parts);
    let mut beside = beside(&mut parts);
    // So do pictures that stand with the running heads, where no text of the page's own does.
    let (high, low) =
        parts.iter().filter(|p| !matches!(p.what, What::Picture(_))).fold((f64::MIN, f64::MAX), |(h, l), p| (h.max(p.rect[3]), l.min(p.rect[1])));
    if !heads.blocks(b.page).is_empty() {
        parts.retain(|part| match part.what {
            What::Picture(im) if im.rect[1] >= high.max(page.height * 0.85) || im.rect[3] <= low.min(page.height * 0.15) => {
                beside.push(im);
                false
            }
            _ => true,
        });
    }
    let mut w = Writer { b, page, details, fonts, notes: Notes::new(), numbered, loose: beside.clone(), in_cell: false, beside };
    for (mark, part) in found.into_iter().rev() {
        let What::Text { runs, level } = &part.what else { continue };
        let cut = runs.iter().flat_map(|r| r.text.chars()).take_while(|c| c.is_whitespace() || c.is_ascii_digit()).count();
        let mut p = w.text(runs, *level, &part.rows, [part.rect[0], part.rect[2]], 0.0);
        // Digits and spaces only, so the text can be cut there.
        let start: usize = p.plain_text().chars().take(cut).map(char::len_utf8).sum();
        let _ = p.delete(0, start);
        let id = w.b.doc.add_part(PartKind::Footnote, vec![craft_wordmodel::para_block(p)]);
        w.notes.insert(mark, id);
    }
    let bands = bands(parts);
    let frame = frame_of(&bands, page);
    let mut sec = SectionProps {
        margin_left: frame[0] as f32,
        // A line that just fits must still fit where the letters are a hair wider.
        margin_right: (page.width - frame[2] - 1.0).max(0.0) as f32,
        margin_top: (page.height - frame[3]).max(0.0) as f32,
        margin_bottom: frame[1].min(FOOT) as f32,
        ..section(page)
    };
    heads.put(w.b, page, details, &mut sec);
    let mut top = frame[3];
    let mut open = false;
    for band in bands {
        let across = [frame[0], frame[2]];
        let (start, bottom) = (top, band.bottom);
        top = bottom;
        let mut out = Vec::new();
        if band.text {
            // The columns are a section of their own.
            if open {
                w.b.end_page(sec.clone());
                sec.start = SectionStart::Continuous;
            }
            let spaces = band.columns.windows(2).map(|p| p.last().map_or(0.0, |b| b[0]) - p.first().map_or(0.0, |a| a[1])).chain([0.0]);
            let widths: Vec<(f32, f32)> = band.columns.iter().zip(spaces).map(|(c, space)| ((c[1] - c[0]) as f32, space.max(0.0) as f32)).collect();
            let mut own = sec.clone();
            own.margin_left = band.columns.first().map_or(sec.margin_left, |c| c[0] as f32);
            own.margin_right = band.columns.last().map_or(sec.margin_right, |c| (page.width - c[1]).max(0.0) as f32);
            own.columns = Columns { count: widths.len() as u32, space: widths.first().map_or(18.0, |w| w.1), separator: false, widths };
            let gap = (start - band.top).max(0.0);
            let mut short = false;
            for (column, parts) in band.columns.iter().zip(band.parts) {
                let end = parts.iter().map(|p| p.rect[1]).fold(f64::MAX, f64::min);
                let mut own_out = Vec::new();
                // The space above the columns is above each of them.
                w.column(parts, *column, band.top + gap, &own, &mut own_out);
                // Word goes on into the next column by itself, and a line more or less does no harm then. It is told to
                // only where the page leaves a column well before its end.
                if short {
                    let mut p = Paragraph { props: exact_1pt(), ..Paragraph::new() };
                    p.push_text(&COLUMN_BREAK.to_string(), &CharProps::default());
                    match own_out.first_mut() {
                        Some(Placed::Para(first)) => {
                            // At its start, which no text can refuse.
                            let _ = first.insert_text(0, &COLUMN_BREAK.to_string(), &CharProps::default());
                        }
                        _ => own_out.insert(0, Placed::Para(p)),
                    }
                }
                out.append(&mut own_out);
                short = end - band.bottom > (band.top - band.bottom) * 0.2;
            }
            w.b.body.append(&mut out);
            w.b.end_page(own);
            sec.start = SectionStart::Continuous;
            open = false;
        } else if band.columns.len() > 1
            && band.parts.iter().flatten().count() <= MAX_SIDE
            && !band.parts.iter().flatten().any(|p| matches!(p.what, What::Grid(_) | What::Table(_)))
        {
            apart(&mut out, start - band.top);
            let table = w.side(band, across, &sec);
            out.push(Placed::Table(table));
            w.b.body.append(&mut out);
            open = true;
        } else {
            let parts: Vec<([f64; 4], f64, Part)> = band.parts.into_iter().flatten().map(|part| (part.rect, body, part)).collect();
            w.column(reading_order(page, parts), across, start, &sec, &mut out);
            w.b.body.append(&mut out);
            open = true;
        }
    }
    // Pictures beside nothing but what stands side by side.
    if !w.loose.is_empty() {
        let mut p = Paragraph { props: exact_1pt(), ..Paragraph::new() };
        w.hang(&mut p, [0.0, f64::NEG_INFINITY, 0.0, 0.0]);
        w.b.body.push(Placed::Para(p));
    }
    Some(sec)
}

#[cfg(test)]
mod tests;
