//! Pages set in columns: which of a page's blocks belong to a column that is read to its end before
//! the next one starts (upstream report #3682).
//!
//! The order of blocks (`arrange`) goes down a column where nothing beside the next paragraph says
//! otherwise, and otherwise across, as a table or a form reads. Two columns of prose whose paragraphs
//! happen to start at the same heights, or with a picture's worth of space in one of them, then read
//! alternately. [`groups`] finds the empty strip between columns of prose first, and gives each
//! column as a group to be ordered on its own. A page with no such strip is one group.

/// A block of lines: its box (y down), how many lines it has and how high its lines are.
#[derive(Clone, Copy, Debug)]
pub(super) struct Block {
    pub(super) rect: [f32; 4],
    pub(super) lines: usize,
    pub(super) h: f32,
}

/// Pages of more blocks than this keep the order they have: tables and forms, not prose.
const MAX_BLOCKS: usize = 600;
/// How deep columns are looked for inside columns.
const MAX_DEPTH: usize = 4;
/// A column of prose has at least this many lines, ...
const MIN_LINES: usize = 4;
/// ... at least this many times as wide as they are high, ...
const MIN_WIDTH: f32 = 8.0;
/// ... and this share of them in paragraphs of two lines or more. A table's cells and a form's
/// labels are mostly single lines.
const PROSE: f32 = 0.7;
/// The strip between columns is at least this many line heights wide.
const GUTTER: f32 = 0.8;

/// `all` (indices into `blocks`) in groups to be read one after another.
pub(super) fn groups(blocks: &[Block], all: &[usize]) -> Vec<Vec<usize>> {
    let mut out = Vec::new();
    split(blocks, all, 0, &mut out);
    out
}

fn split(blocks: &[Block], all: &[usize], depth: usize, out: &mut Vec<Vec<usize>>) {
    let bands = if depth < MAX_DEPTH && all.len() <= MAX_BLOCKS { best_cut(blocks, all) } else { None };
    let Some(bands) = bands else {
        push(out, all.to_vec());
        return;
    };
    // What no strip divides stays together, as it was, with whatever follows it.
    let mut rest: Vec<usize> = Vec::new();
    for band in bands {
        match band {
            Band::Columns(left, right) => {
                push(out, std::mem::take(&mut rest));
                split(blocks, &left, depth.saturating_add(1), out);
                split(blocks, &right, depth.saturating_add(1), out);
            }
            Band::Whole(blocks) => rest.extend(blocks),
        }
    }
    push(out, rest);
}

fn push(out: &mut Vec<Vec<usize>>, group: Vec<usize>) {
    if !group.is_empty() {
        out.push(group);
    }
}

/// A stretch of the page, top to bottom, at one place of the strip.
enum Band {
    Columns(Vec<usize>, Vec<usize>),
    Whole(Vec<usize>),
}

/// The page cut by the strip that parts the most lines of prose; `None` when there is no such strip.
fn best_cut(blocks: &[Block], all: &[usize]) -> Option<Vec<Band>> {
    let rect = |i: usize| blocks.get(i).map_or([0.0; 4], |b| b.rect);
    // A strip starts where a block ends.
    let mut edges: Vec<f32> = all.iter().map(|&i| rect(i)[2]).filter(|x| x.is_finite()).collect();
    edges.sort_by(f32::total_cmp);
    edges.dedup_by(|a, b| (*a - *b).abs() < 1.0);
    let mut best: Option<(usize, Vec<Band>)> = None;
    for x in edges {
        let bands = cut_at(blocks, all, x + 0.5);
        let prose: usize = bands
            .iter()
            .map(|b| match b {
                Band::Columns(l, r) => l.iter().chain(r).filter_map(|&i| blocks.get(i)).map(|b| b.lines).sum(),
                Band::Whole(_) => 0,
            })
            .sum();
        if prose > best.as_ref().map_or(0, |b| b.0) {
            best = Some((prose, bands));
        }
    }
    best.map(|b| b.1)
}

/// The bands of the page at `x`: between the blocks that reach across it, the blocks left and right
/// of it.
fn cut_at(blocks: &[Block], all: &[usize], x: f32) -> Vec<Band> {
    let mut sorted: Vec<(usize, &Block)> = all.iter().filter_map(|&i| blocks.get(i).map(|b| (i, b))).collect();
    let middle = |b: &Block| b.rect[1] + b.rect[3];
    sorted.sort_by(|a, b| middle(a.1).total_cmp(&middle(b.1)));
    let mut out = Vec::new();
    let (mut left, mut right): (Vec<usize>, Vec<usize>) = Default::default();
    let close = |left: &mut Vec<usize>, right: &mut Vec<usize>, out: &mut Vec<Band>| {
        let (l, r) = (std::mem::take(left), std::mem::take(right));
        out.push(if are_columns(blocks, &l, &r) { Band::Columns(l, r) } else { Band::Whole(l.into_iter().chain(r).collect()) });
    };
    for (i, b) in sorted {
        if b.rect[2] <= x {
            left.push(i);
        } else if b.rect[0] >= x {
            right.push(i);
        } else {
            close(&mut left, &mut right, &mut out);
            out.push(Band::Whole(vec![i]));
        }
    }
    close(&mut left, &mut right, &mut out);
    out
}

/// Whether the blocks `left` and `right` of a strip are columns of prose, not the cells of a table.
fn are_columns(blocks: &[Block], left: &[usize], right: &[usize]) -> bool {
    let of = |side: &[usize]| -> Vec<Block> { side.iter().filter_map(|&i| blocks.get(i).copied()).collect() };
    let (l, r) = (of(left), of(right));
    let lines = |side: &[Block], keep: &dyn Fn(&Block) -> bool| side.iter().filter(|b| keep(b)).map(|b| b.lines).sum::<usize>();
    let prose = |side: &[Block], least: usize| {
        let all = lines(side, &|_| true);
        let wide = lines(side, &|b| b.lines >= least && b.rect[2] - b.rect[0] >= MIN_WIDTH * b.h);
        all >= MIN_LINES && wide as f32 >= PROSE * all as f32
    };
    let edge = l.iter().map(|b| b.rect[2]).fold(f32::NEG_INFINITY, f32::max);
    let start = r.iter().map(|b| b.rect[0]).fold(f32::INFINITY, f32::min);
    let h = l.iter().chain(&r).map(|b| b.h).fold(0.0, f32::max);
    // They stand beside each other, not one below the other.
    let span = |side: &[Block]| side.iter().fold([f32::INFINITY, f32::NEG_INFINITY], |s, b| [s[0].min(b.rect[1]), s[1].max(b.rect[3])]);
    let (ls, rs) = (span(&l), span(&r));
    let shared = ls[1].min(rs[1]) - ls[0].max(rs[0]);
    // Every paragraph has one starting beside it, as the cells of a table's rows have: only longer
    // paragraphs than cells usually hold are then taken for columns.
    let beside = |b: &Block, side: &[Block]| side.iter().any(|o| (o.rect[1] - b.rect[1]).abs() < 0.5 * b.h.max(o.h));
    let in_rows = l.iter().all(|b| beside(b, &r)) && r.iter().all(|b| beside(b, &l));
    let least = if in_rows { 3 } else { 2 };
    start - edge >= GUTTER * h && shared > 0.5 * (ls[1] - ls[0]).min(rs[1] - rs[0]) && prose(&l, least) && prose(&r, least)
}
