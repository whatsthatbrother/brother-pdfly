//! Takes a path apart into parts that can be painted one by one with the same result, so a mark on
//! one line of a table doesn't take the lines it doesn't touch (upstream report #7300).

use std::ops::Range;

use pdfcraft_content::Op;

/// Rounds of splitting by gaps before what is left counts as one part.
const MAX_ROUNDS: usize = 32;

/// A part of a path: the operators it takes and the box its paint can reach.
pub(super) struct Part {
    pub ranges: Vec<Range<usize>>,
    pub reach: [f64; 4],
    /// Whether it holds the path's last subpath, the one `s` and `b` close.
    pub last: bool,
}

struct Sub {
    index: usize,
    range: Range<usize>,
    reach: [f64; 4],
}

pub(super) fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// The painting operator `o` without the closing of the last subpath.
pub(super) fn left_open(o: &[u8]) -> &'static str {
    match o {
        b"S" | b"s" => "S",
        b"B" | b"b" => "B",
        b"B*" | b"b*" => "B*",
        b"f*" => "f*",
        _ => "f",
    }
}

/// The parts of the path `body`, painted by `o`; `boxes` holds each operator's box and `painted`
/// grows a subpath's box by its stroke. None when an operator's points can't be read or a subpath
/// goes on from another's start, as after `re`: then the parts can't be told apart.
///
/// Subpaths that only stroke, and rectangles that all turn one way under the nonzero rule, paint
/// alone. Others can cut holes in each other, so those whose boxes meet stay in one part.
pub(super) fn parts(body: &[Op], boxes: &[Option<[f64; 4]>], o: &[u8], painted: impl Fn(Range<usize>, [f64; 4]) -> [f64; 4]) -> Vec<Part> {
    let Some(subs) = subpaths(body, boxes, painted) else { return Vec::new() };
    let count = subs.len();
    let groups = if matches!(o, b"S" | b"s") || (matches!(o, b"f" | b"F") && one_way(body)) {
        subs.into_iter().map(|s| vec![s]).collect()
    } else {
        apart(subs)
    };
    let part = |mut group: Vec<Sub>| {
        group.sort_by_key(|s| s.index);
        let reach = group.iter().map(|s| s.reach).reduce(union)?;
        let last = group.last()?.index + 1 == count;
        Some(Part { ranges: group.into_iter().map(|s| s.range).collect(), reach, last })
    };
    groups.into_iter().filter_map(part).collect()
}

fn subpaths(body: &[Op], boxes: &[Option<[f64; 4]>], painted: impl Fn(Range<usize>, [f64; 4]) -> [f64; 4]) -> Option<Vec<Sub>> {
    let mut starts = Vec::new();
    // Whether the subpath can still take a segment.
    let mut open = false;
    for (i, op) in body.iter().enumerate() {
        match op.op.as_slice() {
            b"m" | b"re" => {
                starts.push(i);
                open = op.op.as_slice() == b"m";
            }
            b"l" | b"c" | b"v" | b"y" if open => {}
            b"h" if !starts.is_empty() => {
                open = false;
                continue;
            }
            _ => return None,
        }
        (*boxes.get(i)?)?;
    }
    let ends = starts.iter().skip(1).copied().chain([body.len()]);
    let sub = |(index, (start, end)): (usize, (usize, usize))| {
        let own = boxes.get(start..end)?.iter().flatten().copied().reduce(union)?;
        let reach = painted(start..end, own);
        reach.iter().all(|v| v.is_finite()).then_some(Sub { index, range: start..end, reach })
    };
    starts.iter().copied().zip(ends).enumerate().map(sub).collect()
}

/// Whether the path is rectangles only, all drawn in one direction: under the nonzero rule none
/// takes anything away from another.
fn one_way(body: &[Op]) -> bool {
    let turns = body.iter().map(|op| match op.op.as_slice() {
        b"re" => op.nums::<4>().map(|[_, _, w, h]| (w < 0.0) != (h < 0.0)),
        _ => None,
    });
    let mut first = None;
    turns.into_iter().all(|t| t.is_some_and(|t| *first.get_or_insert(t) == t))
}

/// Groups of subpaths with a gap between them, found by splitting across and down in turn.
fn apart(subs: Vec<Sub>) -> Vec<Vec<Sub>> {
    let mut groups = vec![subs];
    for round in 0..MAX_ROUNDS {
        let before = groups.len();
        groups = groups.into_iter().flat_map(|g| split(g, round % 2)).collect();
        // Neither direction split anything.
        if round % 2 == 1 && groups.len() == before {
            break;
        }
    }
    groups
}

fn split(mut group: Vec<Sub>, axis: usize) -> Vec<Vec<Sub>> {
    let (low, high) = (|s: &Sub| s.reach[axis], |s: &Sub| s.reach[axis + 2]);
    group.sort_by(|a, b| low(a).total_cmp(&low(b)));
    let mut out: Vec<Vec<Sub>> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for sub in group {
        let (from, to) = (low(&sub), high(&sub));
        match out.last_mut() {
            Some(open) if from <= end => open.push(sub),
            _ => out.push(vec![sub]),
        }
        end = end.max(to);
    }
    out
}
