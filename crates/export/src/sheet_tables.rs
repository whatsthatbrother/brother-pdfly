//! The tables of a page for a spreadsheet, where a value in the wrong column is a wrong value.
//!
//! `layout::tables` knows a column by the left edge its cells share, which numbers set to the right and headings set
//! in the middle don't have. Here a page is looked at twice: first for the grids its ruled lines draw, whose cells
//! say what stands in them, then for rows of text that keep the same gaps free, one under another.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::flow::bullet_items;
use super::layout::{Block, MAX_COLS, Page, RULE_BUDGET, paragraphs};

/// Text of one cell, and the cells of the sheet it takes.
#[derive(Clone, Debug)]
pub(crate) struct SheetCell {
    /// Its text and how that looks: the first piece's.
    pub(crate) block: Option<Block>,
    /// The blocks of the page it is made of.
    pub(crate) ids: Vec<usize>,
    pub(crate) row: usize,
    pub(crate) column: usize,
    /// How many rows and columns it covers.
    pub(crate) span: [usize; 2],
    /// Which lines the page draws around it: top, left, bottom, right.
    pub(crate) edges: [bool; 4],
}

#[derive(Clone, Debug)]
pub(crate) struct SheetTable {
    pub(crate) rect: [f64; 4],
    /// The left edge of each column.
    pub(crate) columns: Vec<f64>,
    /// Where the text of each column ends, or its line stands.
    pub(crate) ends: Vec<f64>,
    pub(crate) rows: usize,
    pub(crate) cells: Vec<SheetCell>,
}

/// A line this thick or thinner (points) is a rule.
const THIN: f64 = 3.0;
/// How near two rules meet, or are one drawn twice, in points.
const NEAR: f64 = 3.0;
/// A gap wider than this, in font sizes, parts two cells; a narrower one is a space.
const CELL_GAP: f64 = 0.5;
/// Past this gap, in font sizes, text of one row that is in no table is not one sentence.
const TEXT_GAP: f64 = 1.0;
/// The farthest two rows of a table without lines stand apart, in font sizes.
const ROW_GAP: f64 = 3.0;
/// The farthest apart, in font sizes from middle to middle, a cell's own lines are.
const LEADING: f64 = 1.35;
/// The most rows a grid may have.
const MAX_ROWS: usize = 5_000;

/// The tables of `page`, and what is left of its text: a block for what stands together on a row.
pub(crate) fn find(page: &Page) -> (Vec<SheetTable>, Vec<Block>) {
    let blocks = &page.blocks;
    let flat = |b: &Block| b.rotation.abs() <= 0.1 && b.rect.iter().all(|v| v.is_finite()) && !b.text.trim().is_empty();
    let mut free: Vec<bool> = blocks.iter().map(flat).collect();
    let rules = Rules::of(&page.rules);
    let mut tables = Vec::new();
    let mut budget = RULE_BUDGET;
    for grid in grids(&rules, &mut budget) {
        budget = budget.saturating_sub(blocks.len());
        if budget == 0 {
            break;
        }
        tables.extend(grid.table(blocks, &mut free));
    }
    let ids: Vec<usize> = (0..blocks.len()).filter(|i| free.get(*i) == Some(&true)).collect();
    let rows: Vec<Vec<Piece>> = rows_of(blocks, ids).into_iter().map(|row| pieces(blocks, &row, &rules)).collect();
    let rows = with_bullets(blocks, rows);
    let mut at = 0;
    while at < rows.len() {
        let end = region(&rows, at);
        if let Some((table, used)) = rows.get(at..end).and_then(|rows| table_of(blocks, rows)) {
            tables.push(table);
            for i in rows.iter().skip(at).take(used).flatten().flat_map(|piece| &piece.blocks) {
                if let Some(slot) = free.get_mut(*i) {
                    *slot = false;
                }
            }
            at += used.max(1);
        } else {
            at = end.max(at + 1);
        }
    }
    let mut rest: Vec<Block> = blocks.iter().filter(|b| !flat(b)).cloned().collect();
    for row in rows {
        let left = row.into_iter().filter(|piece| piece.blocks.iter().all(|i| free.get(*i) == Some(&true)));
        let mut joined: Vec<Piece> = Vec::new();
        for piece in left {
            match joined.last_mut().filter(|last| !piece.walled && piece.rect[0] - last.rect[2] <= piece.size * TEXT_GAP) {
                Some(last) => last.join(piece),
                None => joined.push(piece),
            }
        }
        rest.extend(joined.iter().filter_map(|piece| whole(blocks, &piece.blocks)));
    }
    (tables, rest)
}

/// Text that stands together on a row.
#[derive(Clone, Debug)]
struct Piece {
    blocks: Vec<usize>,
    rect: [f64; 4],
    size: f64,
    /// An upright rule parts it from what is before it.
    walled: bool,
}

impl Piece {
    fn join(&mut self, other: Self) {
        self.rect = union(self.rect, other.rect);
        self.blocks.extend(other.blocks);
    }
}

fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn middle(rect: [f64; 4]) -> f64 {
    (rect[1] + rect[3]) / 2.0
}

fn size_of(b: &Block) -> f64 {
    if b.size.is_finite() { b.size.max(1.0) } else { 11.0 }
}

/// `ids` in rows from the top, each from the left.
pub(crate) fn rows_of(blocks: &[Block], ids: Vec<usize>) -> Vec<Vec<usize>> {
    let mut found: Vec<(usize, [f64; 4])> = ids.into_iter().filter_map(|i| Some((i, blocks.get(i)?.rect))).collect();
    found.sort_by(|a, b| middle(b.1).total_cmp(&middle(a.1)));
    /// Blocks by their left edge, and the box of the first.
    type Found = (Vec<(usize, f64)>, [f64; 4]);
    let mut rows: Vec<Found> = Vec::new();
    for (i, rect) in found {
        let same = |of: [f64; 4]| of[3].min(rect[3]) - of[1].max(rect[1]) > 0.5 * (of[3] - of[1]).min(rect[3] - rect[1]);
        match rows.last_mut().filter(|(_, first)| same(*first)) {
            Some((row, _)) => row.push((i, rect[0])),
            None => rows.push((vec![(i, rect[0])], rect)),
        }
    }
    rows.into_iter()
        .map(|(mut row, _)| {
            row.sort_by(|a, b| a.1.total_cmp(&b.1));
            row.into_iter().map(|(i, _)| i).collect()
        })
        .collect()
}

/// A row's blocks put together where only a space parts them.
fn pieces(blocks: &[Block], row: &[usize], rules: &Rules) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for (i, b) in row.iter().filter_map(|i| Some((*i, blocks.get(*i)?))) {
        let size = size_of(b);
        let walled = out.last().is_some_and(|last| rules.between(last.rect[2], b.rect[0], middle(b.rect)));
        let piece = Piece { blocks: vec![i], rect: b.rect, size, walled };
        match out.last_mut().filter(|last| !walled && b.rect[0] - last.rect[2] <= size * CELL_GAP) {
            Some(last) => last.join(piece),
            None => out.push(piece),
        }
    }
    out
}

/// A list's bullets belong to their items: beside them they would be a column.
fn with_bullets(blocks: &[Block], rows: Vec<Vec<Piece>>) -> Vec<Vec<Piece>> {
    let bullets: HashSet<usize> = bullet_items(blocks).into_iter().map(|(bullet, _)| bullet).collect();
    let join = |row: Vec<Piece>| {
        let mut out: Vec<Piece> = Vec::with_capacity(row.len());
        for piece in row {
            let after = |last: &&mut Piece| matches!(last.blocks.as_slice(), [one] if bullets.contains(one));
            match out.last_mut().filter(after) {
                Some(last) => last.join(piece),
                None => out.push(piece),
            }
        }
        out
    };
    rows.into_iter().map(join).collect()
}

/// `ids` as one block: their text as it reads, row after row, and the look of the first.
fn whole(blocks: &[Block], ids: &[usize]) -> Option<Block> {
    let ordered = rows_of(blocks, ids.to_vec()).into_iter().flatten();
    let own: Vec<Block> = ordered.filter_map(|i| blocks.get(i).cloned()).collect();
    let first = own.first()?;
    let rect = own.iter().map(|b| b.rect).reduce(union)?;
    let mut text = String::new();
    for run in paragraphs(&own, &[], &[]).into_iter().map(|runs| runs.iter().map(|run| run.text.as_str()).collect::<String>()) {
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(run.trim());
    }
    Some(Block { text, rect, paragraph: None, space_around: [false; 2], ..first.clone() })
}

// ---- Tables with lines ----

/// A page's rules, upright and level.
struct Rules {
    /// From left to right.
    upright: Vec<[f64; 4]>,
    /// From the bottom up.
    level: Vec<[f64; 4]>,
}

impl Rules {
    fn of(rules: &[[f64; 4]]) -> Self {
        let sound = || rules.iter().copied().filter(|r| r.iter().all(|v| v.is_finite()));
        let mut upright: Vec<[f64; 4]> = sound().filter(|r| r[2] - r[0] <= THIN && r[3] - r[1] > THIN).collect();
        let mut level: Vec<[f64; 4]> = sound().filter(|r| r[3] - r[1] <= THIN && r[2] - r[0] > THIN).collect();
        upright.sort_by(|a, b| a[0].total_cmp(&b[0]));
        level.sort_by(|a, b| a[1].total_cmp(&b[1]));
        Self { upright, level }
    }

    /// Whether an upright one stands between `left` and `right` at the height `y`.
    fn between(&self, left: f64, right: f64, y: f64) -> bool {
        let from = self.upright.partition_point(|r| r[0] < left - 1.0);
        self.upright.iter().skip(from).take_while(|r| r[0] <= right + 0.5).any(|r| r[1] < y && y < r[3])
    }
}

/// A grid of rules that touch.
struct Grid {
    /// The columns' edges from the left, and the rows' from the top.
    xs: Vec<f64>,
    ys: Vec<f64>,
    /// Per row, whether a line stands at each of `xs`.
    walls: Vec<Vec<bool>>,
    /// Per one of `ys`, whether a line lies over each column.
    floors: Vec<Vec<bool>>,
}

/// The one `at` belongs to, of things joined into groups.
fn root(of: &mut [usize], mut at: usize) -> usize {
    while let Some(up) = of.get(at).copied().filter(|up| *up != at) {
        let next = of.get(up).copied().unwrap_or(up);
        if let Some(slot) = of.get_mut(at) {
            *slot = next;
        }
        at = next;
    }
    at
}

/// The grids `rules` draw that have two columns or more, the smallest first, as one can stand in another's cell.
fn grids(rules: &Rules, budget: &mut usize) -> Vec<Grid> {
    let uprights = rules.upright.len();
    let mut of: Vec<usize> = (0..uprights + rules.level.len()).collect();
    for (v, up) in rules.upright.iter().enumerate() {
        let from = rules.level.partition_point(|h| h[1] < up[1] - NEAR);
        for (h, _) in rules.level.iter().enumerate().skip(from).take_while(|(_, h)| h[1] <= up[3] + NEAR) {
            *budget = budget.saturating_sub(1);
            if *budget == 0 {
                return Vec::new();
            }
            if rules.level.get(h).is_some_and(|h| h[0] - NEAR <= up[2] && up[0] <= h[2] + NEAR) {
                let (a, b) = (root(&mut of, v), root(&mut of, uprights + h));
                if let Some(slot) = of.get_mut(a) {
                    *slot = b;
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, [Vec<[f64; 4]>; 2]> = BTreeMap::new();
    for (at, rule) in rules.upright.iter().chain(&rules.level).enumerate() {
        let [upright, level] = groups.entry(root(&mut of, at)).or_default();
        if at < uprights { upright.push(*rule) } else { level.push(*rule) }
    }
    let mut out: Vec<Grid> = groups.into_values().filter_map(|[upright, level]| Grid::of(&upright, &level, budget)).collect();
    let area = |g: &Grid| {
        let long = |v: &[f64]| v.first().zip(v.last()).map_or(0.0, |(a, b)| (b - a).abs());
        long(&g.xs) * long(&g.ys)
    };
    out.sort_by(|a, b| area(a).total_cmp(&area(b)));
    out
}

/// `values` from the least, those next to each other as one.
fn edges(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() <= NEAR);
    values
}

/// Where in `edges` (from the least) `value` is, give or take.
fn nearest(edges: &[f64], value: f64) -> usize {
    let at = edges.partition_point(|e| *e < value);
    let before = at.checked_sub(1).filter(|b| edges.get(at).zip(edges.get(*b)).is_none_or(|(after, before)| value - before <= after - value));
    before.unwrap_or(at)
}

/// The text of a grid's cells by their row and column, and how many rows and columns each covers.
type Filled = BTreeMap<(usize, usize), (Vec<usize>, [usize; 2])>;

impl Grid {
    fn of(upright: &[[f64; 4]], level: &[[f64; 4]], budget: &mut usize) -> Option<Self> {
        if upright.is_empty() || level.is_empty() {
            return None;
        }
        // A table can go on past its last line: to the ends of the lines that cross it.
        let least = |v: &mut dyn Iterator<Item = f64>| v.fold(f64::MAX, f64::min);
        let most = |v: &mut dyn Iterator<Item = f64>| v.fold(f64::MIN, f64::max);
        let xs = edges(
            upright
                .iter()
                .map(|r| (r[0] + r[2]) / 2.0)
                .chain([least(&mut level.iter().map(|r| r[0])), most(&mut level.iter().map(|r| r[2]))])
                .collect(),
        );
        let mut ys = edges(
            level
                .iter()
                .map(|r| (r[1] + r[3]) / 2.0)
                .chain([least(&mut upright.iter().map(|r| r[1])), most(&mut upright.iter().map(|r| r[3]))])
                .collect(),
        );
        let (columns, rows) = (xs.len().checked_sub(1)?, ys.len().checked_sub(1)?);
        *budget = budget.saturating_sub(upright.len().saturating_mul(rows).saturating_add(level.len().saturating_mul(columns)));
        if !(2..=MAX_COLS).contains(&columns) || !(1..=MAX_ROWS).contains(&rows) || *budget == 0 {
            return None;
        }
        let centres = |v: &[f64]| -> Vec<f64> { v.windows(2).map(|w| w.iter().sum::<f64>() / 2.0).collect() };
        let (across, down) = (centres(&xs), centres(&ys));
        let mut walls = vec![vec![false; columns + 1]; rows];
        for r in upright {
            let x = nearest(&xs, (r[0] + r[2]) / 2.0);
            for (row, _) in walls.iter_mut().zip(&down).filter(|(_, y)| r[1] <= **y && **y <= r[3]) {
                row.get_mut(x).into_iter().for_each(|on| *on = true);
            }
        }
        let mut floors = vec![vec![false; columns]; rows + 1];
        for r in level {
            let y = nearest(&ys, (r[1] + r[3]) / 2.0);
            let Some(floor) = floors.get_mut(y) else { continue };
            for (on, _) in floor.iter_mut().zip(&across).filter(|(_, x)| r[0] <= **x && **x <= r[2]) {
                *on = true;
            }
        }
        // From the top.
        ys.reverse();
        walls.reverse();
        floors.reverse();
        Some(Self { xs, ys, walls, floors })
    }

    fn wall(&self, row: usize, x: usize) -> bool {
        self.walls.get(row).and_then(|w| w.get(x)).copied().unwrap_or(true)
    }

    fn floor(&self, y: usize, column: usize) -> bool {
        self.floors.get(y).and_then(|f| f.get(column)).copied().unwrap_or(true)
    }

    /// The row and column a block stands in.
    fn place(&self, b: &Block) -> Option<(usize, usize)> {
        // Text that runs over its cell's end is still the cell's it starts in.
        let x = b.rect[0] + ((b.rect[2] - b.rect[0]) / 2.0).min(size_of(b));
        let y = middle(b.rect);
        let column = self.xs.partition_point(|e| *e <= x).checked_sub(1)?;
        let row = self.ys.partition_point(|e| *e >= y).checked_sub(1)?;
        (column + 1 < self.xs.len() && row + 1 < self.ys.len()).then_some((row, column))
    }

    /// The first row and column of the cell that has `(row, column)` in it: no line parts them.
    fn home(&self, (mut row, mut column): (usize, usize)) -> (usize, usize) {
        loop {
            if column > 0 && !self.wall(row, column) {
                column -= 1;
            } else if row > 0 && !self.floor(row, column) {
                row -= 1;
            } else {
                return (row, column);
            }
        }
    }

    /// How many rows and columns the cell that starts at `(row, column)` covers.
    fn span(&self, (row, column): (usize, usize)) -> [usize; 2] {
        let (rows, columns) = (self.walls.len(), self.xs.len().saturating_sub(1));
        let wide = (column + 1..columns).take_while(|x| !self.wall(row, *x)).count() + 1;
        let open = |y: usize| (column..column + wide).all(|c| !self.floor(y, c)) && (column + 1..column + wide).all(|x| !self.wall(y, x));
        let deep = (row + 1..rows).take_while(|y| open(*y)).count() + 1;
        [deep, wide]
    }

    /// Whether text stands side by side in the cell that covers several columns: then it is no one cell, and its
    /// lines were only left out.
    fn beside(&self, blocks: &[Block], ids: &[usize]) -> bool {
        rows_of(blocks, ids.to_vec()).iter().any(|row| {
            row.windows(2).any(|pair| {
                let [Some(a), Some(b)] = [pair.first(), pair.last()].map(|i| i.and_then(|i| blocks.get(*i))) else { return false };
                b.rect[0] - a.rect[2] > size_of(b) * CELL_GAP && self.place(a).map(|p| p.1) != self.place(b).map(|p| p.1)
            })
        })
    }

    fn table(&self, blocks: &[Block], free: &mut [bool]) -> Option<SheetTable> {
        let mut found: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
        for (i, b) in blocks.iter().enumerate().filter(|(i, _)| free.get(*i) == Some(&true)) {
            if let Some(at) = self.place(b) {
                found.entry(self.home(at)).or_default().push(i);
            }
        }
        let mut cells: Filled = BTreeMap::new();
        for (at, ids) in found {
            let span = self.span(at);
            if span != [1, 1] && self.beside(blocks, &ids) {
                for i in ids {
                    if let Some(own) = blocks.get(i).and_then(|b| self.place(b)) {
                        cells.entry(own).or_insert_with(|| (Vec::new(), [1, 1])).0.push(i);
                    }
                }
            } else {
                cells.entry(at).or_insert_with(|| (Vec::new(), span)).0.extend(ids);
            }
        }
        let used: BTreeSet<usize> = cells.keys().map(|at| at.1).collect();
        if used.len() < 2 {
            return None;
        }
        let table = self.filled(blocks, &cells);
        let rows: BTreeSet<usize> = table.cells.iter().filter(|c| c.block.is_some()).map(|c| c.row).collect();
        if rows.len() < 2 {
            return None;
        }
        for i in cells.into_values().flat_map(|(ids, _)| ids) {
            free.get_mut(i).into_iter().for_each(|f| *f = false);
        }
        Some(table)
    }

    /// The table with `cells` in its places. A row between two lines that holds several rows of text becomes as many.
    fn filled(&self, blocks: &[Block], cells: &Filled) -> SheetTable {
        let (rows, columns) = (self.walls.len(), self.xs.len().saturating_sub(1));
        let mut covered = vec![vec![false; columns]; rows];
        for ((row, column), (_, span)) in cells {
            for line in covered.iter_mut().skip(*row).take(span[0]) {
                line.iter_mut().skip(*column).take(span[1]).for_each(|on| *on = true);
            }
        }
        // Where each row of the grid starts in the sheet, and the rows of text it is split into.
        let mut starts = Vec::with_capacity(rows + 1);
        let mut splits: Vec<Vec<f64>> = Vec::with_capacity(rows);
        let mut next = 0;
        let mut deep = vec![false; rows];
        for ((row, _), (_, span)) in cells.iter().filter(|(_, (_, span))| span[0] > 1) {
            deep.iter_mut().skip(*row).take(span[0]).for_each(|on| *on = true);
        }
        let mut own: Vec<Vec<&[usize]>> = vec![Vec::new(); rows];
        for ((row, _), (ids, _)) in cells {
            own.get_mut(*row).into_iter().for_each(|r| r.push(ids));
        }
        for (own, deep) in own.iter().zip(deep) {
            starts.push(next);
            let split = if deep { Vec::new() } else { text_rows(blocks, own) };
            next += split.len().max(1);
            splits.push(split);
        }
        starts.push(next);
        let start = |row: usize| starts.get(row).copied().unwrap_or(next);
        let mut out = Vec::new();
        for ((row, column), (ids, [deep, wide])) in cells {
            let edges = [self.floor(*row, *column), self.wall(*row, *column), self.floor(row + deep, *column), self.wall(*row, column + wide)];
            let split = splits.get(*row).map(Vec::as_slice).unwrap_or_default();
            if split.len() < 2 {
                let span = [start(row + deep) - start(*row), *wide];
                out.push(SheetCell { block: whole(blocks, ids), ids: ids.clone(), row: start(*row), column: *column, span, edges });
                continue;
            }
            let mut parts: Vec<Vec<usize>> = vec![Vec::new(); split.len()];
            for i in ids {
                let Some(b) = blocks.get(*i) else { continue };
                let part = split.partition_point(|top| middle(b.rect) < *top).saturating_sub(1);
                parts.get_mut(part).into_iter().for_each(|p| p.push(*i));
            }
            let last = parts.len() - 1;
            for (part, ids) in parts.iter().enumerate() {
                let edges = [edges[0] && part == 0, edges[1], edges[2] && part == last, edges[3]];
                out.push(SheetCell {
                    block: whole(blocks, ids),
                    ids: ids.clone(),
                    row: start(*row) + part,
                    column: *column,
                    span: [1, *wide],
                    edges,
                });
            }
        }
        for (row, line) in covered.iter().enumerate() {
            for (column, _) in line.iter().enumerate().filter(|(_, on)| !**on) {
                let edges = [self.floor(row, column), self.wall(row, column), self.floor(row + 1, column), self.wall(row, column + 1)];
                let count = start(row + 1) - start(row);
                for part in 0..count {
                    let edges = [edges[0] && part == 0, edges[1], edges[2] && part + 1 == count, edges[3]];
                    out.push(SheetCell { block: None, ids: Vec::new(), row: start(row) + part, column, span: [1, 1], edges });
                }
            }
        }
        let side = |v: &[f64], last: bool| if last { v.last() } else { v.first() }.copied().unwrap_or_default();
        let rect = [side(&self.xs, false), side(&self.ys, true), side(&self.xs, true), side(&self.ys, false)];
        SheetTable {
            rect,
            columns: self.xs.iter().take(columns).copied().collect(),
            ends: self.xs.iter().skip(1).copied().collect(),
            rows: next,
            cells: out,
        }
    }
}

/// Whether `text` is a value: a number, an amount, a date.
fn is_value(text: &str) -> bool {
    let (mut digits, mut letters) = (0usize, 0usize);
    for c in text.chars() {
        digits += usize::from(c.is_numeric());
        letters += usize::from(c.is_alphabetic());
    }
    digits > 0 && letters <= digits.max(3)
}

/// The rows of text that stand between two lines of a grid, by the height each starts under: none when the cells
/// only hold text that wraps. `cells` are the texts of the cells beside each other.
fn text_rows(blocks: &[Block], cells: &[&[usize]]) -> Vec<f64> {
    if cells.len() < 2 {
        return Vec::new();
    }
    let cell_of: HashMap<usize, usize> = cells.iter().enumerate().flat_map(|(c, ids)| ids.iter().map(move |i| (*i, c))).collect();
    let lines = rows_of(blocks, cells.iter().flat_map(|ids| ids.iter().copied()).collect());
    let heights: Vec<([f64; 4], f64, bool)> = lines
        .iter()
        .filter_map(|line| {
            let own = || line.iter().filter_map(|i| blocks.get(*i));
            let rect = own().map(|b| b.rect).reduce(union)?;
            let mut beside: Vec<usize> = line.iter().filter_map(|i| cell_of.get(i).copied()).collect();
            beside.sort_unstable();
            beside.dedup();
            Some((rect, own().map(size_of).fold(1.0, f64::max), beside.len() > 1))
        })
        .collect();
    let shared: Vec<&([f64; 4], f64, bool)> = heights.iter().filter(|h| h.2).collect();
    if shared.len() < 2 {
        return Vec::new();
    }
    let step = shared.windows(2).map(|w| middle(w[0].0) - middle(w[1].0)).fold(f64::MAX, f64::min);
    let size = shared.iter().map(|h| h.1).fold(1.0, f64::max);
    // A column of values under each other is one value a row; its heading may stand above them.
    let values = cells.iter().any(|ids| {
        let own = rows_of(blocks, ids.to_vec());
        let is = |line: &Vec<usize>| line.iter().filter_map(|i| blocks.get(*i)).all(|b| is_value(&b.text));
        own.len() >= 2 && own.iter().skip(1).all(is)
    });
    if !(values || step > size * 1.5 || shared.len() >= 4) {
        return Vec::new();
    }
    let mut out: Vec<f64> = Vec::new();
    let mut last: Option<f64> = None;
    for (rect, size, shared) in &heights {
        // A line on its own right under another is the rest of that cell's text.
        let goes_on = !shared && last.is_some_and(|above| above - middle(*rect) <= size * LEADING);
        if !goes_on {
            out.push(middle(*rect) + size * 0.3);
        }
        last = Some(middle(*rect));
    }
    out
}

// ---- Tables without lines ----

fn row_rect(row: &[Piece]) -> [f64; 4] {
    row.iter().map(|p| p.rect).reduce(union).unwrap_or_default()
}

fn row_size(row: &[Piece]) -> f64 {
    row.iter().map(|p| p.size).fold(1.0, f64::max)
}

/// Where the rows that may be a table with row `from` end: they stand as close as the rows before them, and no three
/// in a row have but one text.
fn region(rows: &[Vec<Piece>], from: usize) -> usize {
    if rows.get(from).is_none_or(|row| row.len() < 2) {
        return from + 1;
    }
    let mut widest: Option<f64> = None;
    let mut alone = 0;
    let mut end = from + 1;
    for (at, pair) in rows.windows(2).enumerate().skip(from) {
        let [above, below] = pair else { break };
        let size = row_size(below).max(row_size(above));
        let gap = row_rect(above)[1] - row_rect(below)[3];
        if gap > size * ROW_GAP || widest.is_some_and(|w| gap > w.max(size * 0.5) * 1.8 + size * 0.3) {
            break;
        }
        widest = Some(widest.map_or(gap, |w| w.max(gap)));
        if below.len() > 1 {
            alone = 0;
            end = at + 2;
        } else {
            alone += 1;
            if alone > 2 {
                break;
            }
        }
    }
    // What is left of the last row's text.
    while let Some([above, below]) = rows.get(end - 1..=end)
        && continues(above, below)
    {
        end += 1;
    }
    end
}

/// Whether `row` is but the rest of a text in the row `above` it.
fn continues(above: &[Piece], row: &[Piece]) -> bool {
    let [one] = row else { return false };
    let near = above.iter().any(|p| p.rect[0] < one.rect[2] && one.rect[0] < p.rect[2] && middle(p.rect) - middle(one.rect) <= one.size * LEADING);
    near && (one.size - row_size(above)).abs() < 0.5
}

/// The columns `rows` keep: where text stands in them, from the left. Text over two of them is a heading's.
fn columns_of(rows: &[Vec<Piece>]) -> Option<Vec<[f64; 2]>> {
    let mut spans: Vec<[f64; 2]> = rows.iter().filter(|row| row.len() > 1).flatten().map(|p| [p.rect[0], p.rect[2]]).collect();
    spans.sort_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])));
    let mut columns: Vec<[f64; 2]> = Vec::new();
    for span in spans {
        let from = columns.partition_point(|c| c[1] <= span[0]);
        let to = columns.partition_point(|c| c[0] < span[1]);
        match to.saturating_sub(from) {
            0 if columns.len() >= MAX_COLS => return None,
            0 => columns.insert(from, span),
            1 => columns.get_mut(from).into_iter().for_each(|c| *c = [c[0].min(span[0]), c[1].max(span[1])]),
            _ => {}
        }
    }
    // Two columns no row has both of are one, with short texts at either end.
    let mut at = 0;
    while let Some([a, b]) = columns.get(at..at + 2).and_then(|pair| <[[f64; 2]; 2]>::try_from(pair).ok()) {
        let has = |row: &[Piece], c: [f64; 2]| row.iter().any(|p| p.rect[0] < c[1] && c[0] < p.rect[2]);
        if rows.iter().any(|row| row.len() > 1 && has(row, a) && has(row, b)) {
            at += 1;
        } else {
            columns.remove(at + 1);
            columns.get_mut(at).into_iter().for_each(|c| *c = [a[0].min(b[0]), a[1].max(b[1])]);
        }
    }
    Some(columns)
}

/// The columns `[first, last]` a text stands in.
fn within(columns: &[[f64; 2]], rect: [f64; 4]) -> [usize; 2] {
    let last = columns.len().saturating_sub(1);
    let from = columns.partition_point(|c| c[1] <= rect[0]).min(last);
    let to = columns.partition_point(|c| c[0] < rect[2]).saturating_sub(1);
    [from, to.clamp(from, last)]
}

/// Text in columns, as an article is set: most of what stands in two or more of them are sentences, or one is filled
/// from edge to edge, line after line, beside a figure.
fn is_prose(blocks: &[Block], rows: &[Vec<Piece>], columns: &[[f64; 2]]) -> bool {
    #[derive(Clone, Default)]
    struct Kept {
        pieces: usize,
        words: usize,
        full: usize,
    }
    let mut kept = vec![Kept::default(); columns.len()];
    for piece in rows.iter().filter(|row| row.len() > 1).flatten() {
        let at = within(columns, piece.rect)[0];
        let Some((column, kept)) = columns.get(at).zip(kept.get_mut(at)) else { continue };
        let words = piece.blocks.iter().filter_map(|i| blocks.get(*i)).map(|b| b.text.split_whitespace().count()).sum::<usize>();
        kept.pieces += 1;
        kept.words += words;
        kept.full += usize::from(words >= 5 && piece.rect[2] - piece.rect[0] >= (column[1] - column[0]) * 0.93);
    }
    kept.iter().any(|k| k.full >= 4 && k.full * 2 > k.pieces) || kept.iter().filter(|k| k.pieces > 1 && k.words >= k.pieces * 5).count() >= 2
}

/// Cuts texts that stand so near that they read as one where every row has them apart: a date set to the right of
/// its column beside a name set to the left of the next.
fn cut_close(blocks: &[Block], rows: &mut [Vec<Piece>], columns: &[[f64; 2]]) -> bool {
    let mut cuts = Vec::new();
    // Read as one, they stand over both columns where a heading has shown the two.
    let mut alike: BTreeMap<[usize; 2], Vec<&Piece>> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.len() > 1) {
        for piece in row {
            alike.entry(within(columns, piece.rect)).or_default().push(piece);
        }
    }
    let clear = |piece: &Piece, x: f64| piece.blocks.iter().filter_map(|i| blocks.get(*i)).all(|b| b.rect[2] <= x + 0.1 || b.rect[0] >= x - 0.1);
    for own in alike.into_values() {
        let gaps = |piece: &Piece| -> Vec<[f64; 2]> {
            let pairs = piece.blocks.windows(2).filter_map(|pair| Some((blocks.get(*pair.first()?)?, blocks.get(*pair.last()?)?)));
            let bare = |a: &Block, b: &Block| !a.space_around[1] && !b.space_around[0] && b.rect[0] - a.rect[2] > size_of(b) * 0.1;
            pairs.filter(|(a, b)| bare(a, b)).map(|(a, b)| [a.rect[2], b.rect[0]]).collect()
        };
        let all: Vec<Vec<[f64; 2]>> = own.iter().map(|piece| gaps(piece)).collect();
        let Some(tried) = all.iter().find(|gaps| !gaps.is_empty()).filter(|_| own.len() >= 3) else { continue };
        for gap in tried.iter().take(MAX_COLS) {
            let shared = all.iter().flatten().filter(|g| g[0] < gap[1] && gap[0] < g[1]).fold(*gap, |s, g| [s[0].max(g[0]), s[1].min(g[1])]);
            let x = (shared[0] + shared[1]) / 2.0;
            let apart = all.iter().filter(|gaps| gaps.iter().any(|g| g[0] < x && x < g[1])).count();
            if shared[0] < shared[1] && own.iter().all(|piece| clear(piece, x)) && apart * 5 >= own.len() * 4 {
                cuts.push(x);
            }
        }
    }
    // Where the other rows show the columns, numbers that stand each in its own are cut in any row.
    let mut own: Vec<Vec<f64>> = Vec::with_capacity(rows.len());
    for row in rows.iter() {
        let over = row.iter().filter(|piece| within(columns, piece.rect)[0] < within(columns, piece.rect)[1]);
        let pairs = over.flat_map(|piece| piece.blocks.windows(2)).filter_map(|pair| Some((blocks.get(*pair.first()?)?, blocks.get(*pair.last()?)?)));
        let bare = |a: &Block, b: &Block| !a.space_around[1] && !b.space_around[0] && is_value(&a.text) && is_value(&b.text);
        let apart = |a: &Block, b: &Block| bare(a, b) && within(columns, a.rect)[1] < within(columns, b.rect)[0];
        own.push(pairs.filter(|(a, b)| a.rect[2] < b.rect[0] && apart(a, b)).map(|(a, b)| (a.rect[2] + b.rect[0]) / 2.0).collect());
    }
    let any = !cuts.is_empty() || own.iter().any(|own| !own.is_empty());
    for (row, own) in rows.iter_mut().zip(&own) {
        for x in cuts.iter().chain(own) {
            let Some(at) = row.iter().position(|p| p.rect[0] < *x && *x < p.rect[2]) else { continue };
            let Some(piece) = row.get(at).filter(|piece| clear(piece, *x)).cloned() else { continue };
            let side = |right: bool| {
                let own: Vec<usize> =
                    piece.blocks.iter().copied().filter(|i| blocks.get(*i).is_some_and(|b| (b.rect[0] >= *x - 0.1) == right)).collect();
                let rect = own.iter().filter_map(|i| blocks.get(*i)).map(|b| b.rect).reduce(union)?;
                Some(Piece { blocks: own, rect, ..piece.clone() })
            };
            if let (Some(left), Some(right)) = (side(false), side(true)) {
                row.splice(at..=at, [left, right]);
            }
        }
    }
    any
}

/// `rows` as a table when they are one, and how many of them it takes.
fn table_of(blocks: &[Block], rows: &[Vec<Piece>]) -> Option<(SheetTable, usize)> {
    let mut rows = rows.to_vec();
    let mut columns = columns_of(&rows)?;
    if columns.len() >= 2 && cut_close(blocks, &mut rows, &columns) {
        columns = columns_of(&rows)?;
    }
    let full = rows.iter().filter(|row| row.len() > 1).count();
    let in_half = (0..columns.len())
        .filter(|c| rows.iter().filter(|row| row.len() > 1 && row.iter().any(|p| within(&columns, p.rect)[0] == *c)).count() * 2 >= full)
        .count();
    let needed = if columns.len() >= 3 { 2 } else { 3 };
    if columns.len() < 2 || full < needed || in_half < 2 || is_prose(blocks, &rows, &columns) {
        return None;
    }
    // Text on its own right under another is the rest of it, unless every row stands as near.
    let steps: Vec<f64> =
        rows.windows(2).filter(|w| w.iter().all(|row| row.len() > 1)).map(|w| middle(row_rect(&w[0])) - middle(row_rect(&w[1]))).collect();
    let step = steps.iter().copied().fold(f64::MAX, f64::min);
    let mut cells: Vec<([usize; 3], Vec<usize>)> = Vec::new();
    let mut count = 0;
    for (at, row) in rows.iter().enumerate() {
        let above = at.checked_sub(1).and_then(|a| rows.get(a));
        let rest = above.is_some_and(|above| {
            let near = middle(row_rect(above)) - middle(row_rect(row));
            continues(above, row) && (near < step * 0.9 || row.iter().any(|p| within(&columns, p.rect)[0] > 0))
        });
        count += usize::from(!rest);
        for piece in row {
            let [from, to] = within(&columns, piece.rect);
            let row = count.saturating_sub(1);
            match cells.iter_mut().rev().take(MAX_COLS).find(|(place, _)| place[0] == row && place[1] <= from && from <= place[2]) {
                Some((_, ids)) => ids.extend(&piece.blocks),
                None => cells.push(([row, from, to], piece.blocks.clone())),
            }
        }
    }
    let cell = |([row, from, to], ids): ([usize; 3], Vec<usize>)| SheetCell {
        block: whole(blocks, &ids),
        ids,
        row,
        column: from,
        span: [1, to - from + 1],
        edges: [false; 4],
    };
    let rect = rows.iter().map(|row| row_rect(row)).reduce(union)?;
    let cells = cells.into_iter().map(cell).collect();
    Some((
        SheetTable { rect, columns: columns.iter().map(|c| c[0]).collect(), ends: columns.iter().map(|c| c[1]).collect(), rows: count, cells },
        rows.len(),
    ))
}
