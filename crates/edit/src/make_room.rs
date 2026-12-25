//! Room under a paragraph that an edit made taller. The paragraphs right below it move down by what
//! it grew, as far as the free space on the page takes the push up; another column of text beside them
//! stays. Where they alone would leave something behind (the other cells of a table, a rule, a picture, a
//! link or a field), all of it goes down together ([`open_up`]). The page's end, or something that can't
//! move, stops it, and the caller says that the text now runs over what is below.

mod open_up;
#[cfg(test)]
mod tests;

use pdfcraft_content::{Matrix, Op};
use pdfcraft_cos::{Document, Object};

use crate::EditError;
use crate::text::{BlockStyle, LineEdit, TextBlock, TextLine, rewrite_block, text_blocks, text_lines, translate_blocks};

/// What became of the paragraphs below an edited one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// It took no room from them.
    Enough,
    /// This many paragraphs moved down, and links, fields or comments with them or not.
    Made { paragraphs: usize, annotations: bool },
    /// They could not move, and the edited paragraph runs into them.
    Missing,
    /// It is as tall as it was, and now covers text beside it.
    Beside,
}

/// The page's margin the moved text keeps, in points, where the page's text kept it before.
const MARGIN: f64 = 36.0;

/// How many shapes of a page are looked at; a page with more keeps its paragraphs where they are.
const MAX_SHAPES: usize = 50_000;

/// How far down an edited paragraph now reaches.
struct Grown {
    rect: [f64; 4],
    /// Its last baseline.
    baseline: f64,
}

/// What [`settle`] found: what became of the page, or that the paragraph now reads as one with text below it,
/// which has to go down before the paragraph grows.
enum Settled {
    Room(Room),
    Joined(Grown),
}

/// Rewrites paragraph `block` of `page`, which is `source` among the page's `lines`, and makes room for it.
pub fn rewrite_in_room(
    doc: &mut Document,
    page: usize,
    block: usize,
    text: &str,
    style: &BlockStyle,
    (lines, source): (&[TextLine], &TextBlock),
) -> Result<(LineEdit, Room), EditError> {
    let original = doc.clone();
    let rewritten = rewrite_block(doc, page, block, Some(text), style)?;
    let grown = match settle(doc, page, lines, source)? {
        Settled::Room(room) => return Ok((rewritten, room)),
        Settled::Joined(grown) => grown,
    };
    // Paragraphs without space between them: the new row lies on the first one of the next, and the two can't be
    // told apart any more. Before the edit they could.
    let mut parted = original;
    let blocks = text_blocks(&parted, page)?;
    let edit = open_up::Edited {
        lines,
        blocks: &blocks,
        own: &std::iter::once(block).collect(),
        rect: grown.rect,
        was: last_baseline(lines, source.lines.iter().copied()),
        now: grown.baseline,
        size: source.size,
    };
    let room = push_down(&mut parted, page, &edit, source)?;
    if !matches!(room, Room::Made { .. }) {
        return Ok((rewritten, Room::Missing));
    }
    let rewritten = rewrite_block(&mut parted, page, block, Some(text), style)?;
    *doc = parted;
    Ok((rewritten, room))
}

fn last_baseline(lines: &[TextLine], of: impl Iterator<Item = usize>) -> f64 {
    of.filter_map(|i| lines.get(i)).map(|l| l.baseline()[1]).fold(f64::INFINITY, f64::min)
}

/// Makes room for paragraph `source` of `page`, which was among the lines `before` and has been
/// rewritten since.
fn settle(doc: &mut Document, page: usize, before: &[TextLine], source: &TextBlock) -> Result<Settled, EditError> {
    if source.invisible || source.rows.is_empty() {
        return Ok(Settled::Room(Room::Enough));
    }
    if source.rotation.abs() > 0.01 {
        // Nothing moves for turned text; what a longer one now covers is told. The boxes of slanting text say too
        // little of where it is.
        let across = (source.rotation / 90.0).round() * 90.0;
        let after = if (source.rotation - across).abs() < 0.01 { text_lines(doc, page)? } else { Vec::new() };
        let covers = covers_beside(before, source, &after, &edited_lines(before, source, &after), 0.0);
        return Ok(Settled::Room(if covers { Room::Beside } else { Room::Enough }));
    }
    let after = text_lines(doc, page)?;
    let edited = edited_lines(before, source, &after);
    let Some(now) = edited.iter().filter_map(|i| after.get(*i)).filter(|l| l.upright()).map(|l| l.rect).reduce(union) else {
        return Ok(Settled::Room(Room::Enough));
    };
    let (old_bottom, bottom) = (source.rect[1], now[1]);
    let grown = old_bottom - bottom;
    if !grown.is_finite() || grown < source.size * 0.5 {
        return Ok(Settled::Room(if covers_beside(before, source, &after, &edited, 0.6) { Room::Beside } else { Room::Enough }));
    }
    let blocks = text_blocks(doc, page)?;
    let own: std::collections::BTreeSet<usize> =
        blocks.iter().enumerate().filter(|(_, b)| b.lines.iter().any(|i| edited.contains(i))).map(|(i, _)| i).collect();
    let baseline = last_baseline(&after, edited.iter().copied());
    let strange = |i: &usize| !edited.contains(i) && after.get(*i).is_some_and(|l| l.rect[3] <= old_bottom + source.size * 0.35);
    if own.iter().filter_map(|i| blocks.get(*i)).flat_map(|b| &b.lines).any(strange) {
        return Ok(Settled::Joined(Grown { rect: now, baseline }));
    }
    let was = last_baseline(before, source.lines.iter().copied());
    let edit = open_up::Edited { lines: &after, blocks: &blocks, own: &own, rect: now, was, now: baseline, size: source.size };
    push_down(doc, page, &edit, source).map(Settled::Room)
}

/// Moves what is below the edited paragraph down by what it grew.
fn push_down(doc: &mut Document, page: usize, edit: &open_up::Edited<'_>, source: &TextBlock) -> Result<Room, EditError> {
    let (blocks, now) = (edit.blocks, edit.rect);
    let (old_bottom, bottom) = (source.rect[1], now[1]);
    let grown = old_bottom - bottom;
    let column = union(source.rect, now);
    let size = source.size;
    let mut below: Vec<(usize, &TextBlock)> = blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| !edit.own.contains(i) && b.rect[3] <= old_bottom + size * 0.35 && b.rect[0] < column[2] && b.rect[2] > column[0])
        .collect();
    below.sort_by(|a, b| b.1.rect[3].total_cmp(&a.1.rect[3]));
    // Each paragraph down the column that the one above, once moved, would run into.
    let mut chain: Vec<(usize, &TextBlock)> = Vec::new();
    let (mut was, mut pushed) = (old_bottom, bottom);
    for (index, b) in below {
        let gap = (was - b.rect[3]).max(0.0);
        // Nearer than a blank line, the two would read as one paragraph.
        if pushed - b.rect[3] >= gap.min(b.size) {
            break;
        }
        chain.push((index, b));
        (was, pushed) = (was.min(b.rect[1]), pushed.min(b.rect[1] - grown));
    }
    let Some(band) = chain.iter().map(|(_, b)| b.rect).reduce(union) else {
        if !open_up::edge_under(doc, page, edit, old_bottom)? {
            return Ok(Room::Enough);
        }
        return Ok(open_up::open_up(doc, page, edit, None)?.unwrap_or(Room::Missing));
    };
    // From where the paragraph ended to where the last of them would.
    let reach = [band[0].min(column[0]), band[1] - grown, band[2].max(column[2]), old_bottom.max(band[3])];
    let indexes: Vec<usize> = chain.iter().map(|(index, _)| *index).collect();
    let moves = |i: &usize| edit.own.contains(i) || indexes.contains(i);
    let beside: Vec<&TextBlock> = blocks
        .iter()
        .enumerate()
        .filter(|(i, _)| !moves(i))
        .map(|(_, b)| b)
        .filter(|b| b.rect[1] < reach[3] - 0.5 && b.rect[3] > reach[1] + 0.5)
        .collect();
    let moving: Vec<&TextBlock> = chain.iter().map(|(_, b)| *b).collect();
    let column_apart = other_column(&beside, &moving, column, grown, size);
    let still = chain.iter().any(|(_, b)| b.invisible || b.clips || b.rotation.abs() > 0.01);
    if !beside.is_empty() && !column_apart || still || !room_on_page(doc, page, edit.lines, reach) || drawn_in(doc, page, reach)? {
        // Beside another column, only this one is opened up.
        let across = (!beside.is_empty() && column_apart).then_some([reach[0] - size * 0.5, reach[2] + size * 0.5]);
        return Ok(open_up::open_up(doc, page, edit, across)?.unwrap_or(Room::Missing));
    }
    let mut moved = doc.clone();
    if translate_blocks(&mut moved, page, &indexes, [0.0, -grown]).is_err() {
        return Ok(Room::Missing);
    }
    // The page still has the same paragraphs, so a paragraph's number means the one it did.
    let now = text_blocks(&moved, page)?;
    if !now.iter().map(|b| &b.editor_text).eq(blocks.iter().map(|b| &b.editor_text)) {
        return Ok(Room::Missing);
    }
    *doc = moved;
    Ok(Room::Made { paragraphs: indexes.len(), annotations: false })
}

/// Whether a row of the edited text, drawn as tall as it was, covers text beside it that the paragraph's rows
/// stood clear of. The two are in one row when they share `level` of the height of the lower one.
fn covers_beside(before: &[TextLine], source: &TextBlock, after: &[TextLine], edited: &std::collections::HashSet<usize>, level: f64) -> bool {
    let covers = |own: &TextLine, l: &TextLine, by: f64| {
        let (a, b) = (own.rect, l.rect);
        a[2].min(b[2]) - a[0].max(b[0]) > source.size * by
            && a[3].min(b[3]) - a[1].max(b[1]) > ((b[3] - b[1]).min(a[3] - a[1]) * level).max(source.size * by)
    };
    let was: Vec<&TextLine> = source.lines.iter().filter_map(|i| before.get(*i)).collect();
    let now: Vec<&TextLine> = edited.iter().filter_map(|i| after.get(*i)).collect();
    let others = after.iter().enumerate().filter(|(i, l)| !edited.contains(i) && !l.text.trim().is_empty());
    others.map(|(_, l)| l).any(|l| now.iter().any(|own| covers(own, l, 0.2)) && !was.iter().any(|own| covers(own, l, 0.1)))
}

/// Where the cell of the one-row paragraph `b` ends, so that a longer text wraps in it: at the rule or the edge
/// of the shading on its right, with the margin it has on its left, or short of the text beside it.
pub(crate) fn cell_end(ops: &[Op], b: &TextBlock, lines: &[TextLine]) -> Option<f64> {
    let size = b.size;
    let baseline = b.lines.first().and_then(|i| lines.get(*i))?.baseline()[1];
    let edges = open_up::upright_edges(ops, baseline + size * 0.2);
    // A box drawn tight around the text, as a highlight is, is no cell.
    let tight = |r: [f64; 4]| b.rect[0] - r[0] < size * 0.35 && r[2] - b.rect[2] < size * 0.35 && r[0] <= b.rect[0] + 1.0 && r[2] >= b.rect[2] - 1.0;
    let left = edges.iter().filter(|(x, _)| *x <= b.rect[0] + 1.0).map(|(x, _)| *x).next_back();
    let right =
        edges.iter().find(|(x, r)| *x >= b.rect[2] - 1.0 && !tight(*r)).map(|(x, _)| x - left.map_or(size * 0.3, |l| b.rect[0] - l).clamp(1.0, size));
    let beside = lines.iter().enumerate().filter(|(i, l)| !b.lines.contains(i) && (l.baseline()[1] - baseline).abs() < size * 0.3);
    // Text right after it runs on from it.
    let text = beside.map(|(_, l)| l.rect[0]).filter(|x| *x > b.rect[2] + size).map(|x| x - size * 0.5).reduce(f64::min);
    right.into_iter().chain(text).chain(column_end(b, lines)).reduce(f64::min).map(|end| end.max(b.rect[2]))
}

/// Where the column of the one-row paragraph `b` ends, when other text stands to the right of it in the rows
/// around: at the right edge of the text over or under it.
fn column_end(b: &TextBlock, lines: &[TextLine]) -> Option<f64> {
    /// How far up and down the page the rows around go, in text sizes.
    const AROUND: f64 = 12.0;
    let near = |l: &&TextLine| l.upright() && l.rect[1] < b.rect[3] + b.size * AROUND && l.rect[3] > b.rect[1] - b.size * AROUND;
    let around = || lines.iter().enumerate().filter(|(i, _)| !b.lines.contains(i)).map(|(_, l)| l).filter(near);
    let next = around().map(|l| l.rect[0]).filter(|x| *x >= b.rect[2] - 1.0).reduce(f64::min)?;
    // A column is as wide as running text.
    let own = around().filter(|l| l.rect[0] < b.rect[2] && l.rect[2] <= next && l.rect[2] - l.rect[0] >= b.size * 15.0);
    own.map(|l| l.rect[2]).reduce(f64::max).filter(|end| *end >= b.rect[2] - 1.0)
}

/// Whether the paragraphs `beside` those that move down are another column's text, which stays: clear of them
/// all the way, and not in their rows, as the cells of a table are.
fn other_column(beside: &[&TextBlock], moving: &[&TextBlock], paragraph: [f64; 4], grown: f64, size: f64) -> bool {
    let wide = paragraph[2] - paragraph[0] >= size * 12.0;
    let swept = moving.iter().map(|b| [b.rect[0], b.rect[1] - grown, b.rect[2], b.rect[3]]).chain([paragraph]);
    let clear = |b: &TextBlock| {
        swept.clone().filter(|r| b.rect[1] < r[3] && b.rect[3] > r[1]).all(|r| b.rect[0] >= r[2] + size * 0.5 || b.rect[2] <= r[0] - size * 0.5)
    };
    let in_row = |b: &TextBlock| moving.iter().any(|m| (m.rect[3] - b.rect[3]).abs() <= size * 0.2);
    wide && beside.iter().all(|b| clear(b) && !in_row(b))
}

fn union(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn crosses(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// The lines of `after` that are not one of `before` left as it was: what the edit of `source` wrote.
fn edited_lines(before: &[TextLine], source: &TextBlock, after: &[TextLine]) -> std::collections::HashSet<usize> {
    let key = |l: &TextLine| (l.text.clone(), l.font.clone(), l.rect.map(|v| (v * 100.0).round() as i64));
    let mut untouched = std::collections::HashMap::new();
    for (_, line) in before.iter().enumerate().filter(|(i, _)| !source.lines.contains(i)) {
        *untouched.entry(key(line)).or_insert(0_usize) += 1;
    }
    let mut own = std::collections::HashSet::new();
    for (i, line) in after.iter().enumerate() {
        match untouched.get_mut(&key(line)) {
            Some(count) if *count > 0 => *count -= 1,
            _ => {
                own.insert(i);
            }
        }
    }
    own
}

/// Whether the page still has its bottom margin with text down to `reach`, and no comment, link or
/// field is there.
fn room_on_page(doc: &Document, page: usize, lines: &[TextLine], reach: [f64; 4]) -> bool {
    let Some(p) = pdfcraft_model::pages(doc).into_iter().nth(page) else { return false };
    let bottom = p.crop(doc)[1];
    let lowest = lines.iter().map(|l| l.rect[1]).fold(f64::INFINITY, f64::min);
    if reach[1] < (bottom + MARGIN).min(lowest) {
        return false;
    }
    let annotations = p.dict.get(b"Annots").map(|a| doc.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    !annotations.iter().any(|a| {
        let rect = doc.dict(a).and_then(|d| d.get(b"Rect").map(|r| doc.resolve(r))).and_then(|r| r.as_array().cloned()).unwrap_or_default();
        let v: Vec<f64> = rect.iter().filter_map(|n| doc.resolve(n).as_f64()).collect();
        let [a, b, c, d] = v.as_slice() else { return true };
        crosses([a.min(*c), b.min(*d), a.max(*c), b.max(*d)], reach)
    })
}

/// Whether the page draws anything but text that reaches into `reach` without holding all of it (a
/// background does), or clips to a box that ends in it. What can't be told counts as drawn.
fn drawn_in(doc: &Document, page: usize, reach: [f64; 4]) -> Result<bool, EditError> {
    let ends_in = |r: [f64; 4]| crosses(r, reach) && !(r[0] <= reach[0] && r[1] <= reach[1] && r[2] >= reach[2] && r[3] >= reach[3]);
    let added = crate::list_added(doc);
    if added.iter().any(|a| a.page == page) {
        return Ok(true);
    }
    let pages = pdfcraft_model::pages(doc);
    let p = pages.get(page).ok_or(EditError::NoSuchPage(page))?;
    let streams = crate::text::content_streams(doc, &p.dict)?;
    let pieces = crate::text::joined(&streams);
    let ops = pieces.parse().ops;
    if streams.iter().any(|s| s.read != crate::text::Read::Whole) || ops.iter().any(|o| o.is("BI") || o.is("sh")) {
        return Ok(true);
    }
    let Some(shapes) = shapes(&ops) else { return Ok(true) };
    let pictures = if ops.iter().any(|o| o.is("Do")) { crate::page_images(doc, page)? } else { Vec::new() };
    let listed = ops.iter().filter(|o| o.is("Do")).count() == pictures.len();
    Ok(!listed || shapes.into_iter().chain(pictures.iter().map(|i| i.rect)).any(ends_in))
}

/// The boxes of the paths `ops` paint or clip to, in user space. `None` past [`MAX_SHAPES`] or for one
/// that isn't finite.
fn shapes(ops: &[Op]) -> Option<Vec<[f64; 4]>> {
    let (mut out, mut path): (Vec<[f64; 4]>, Option<[f64; 4]>) = (Vec::new(), None);
    let (mut ctm, mut saved, mut clips) = (Matrix::IDENTITY, Vec::new(), false);
    for op in ops {
        let values: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
        match op.op.as_slice() {
            b"q" if saved.len() < MAX_SHAPES => saved.push(ctm),
            b"q" => return None,
            b"Q" => ctm = saved.pop().unwrap_or(ctm),
            b"cm" => ctm = Matrix::from_operands(&op.operands)?.then(&ctm),
            b"m" | b"l" | b"c" | b"v" | b"y" | b"re" => {
                let corners = match (op.is("re"), values.as_slice()) {
                    (true, [x, y, w, h]) => vec![(*x, *y), (x + w, *y), (x + w, y + h), (*x, y + h)],
                    (true, _) => return None,
                    (false, points) => points.as_chunks::<2>().0.iter().map(|[x, y]| (*x, *y)).collect(),
                };
                for (x, y) in corners {
                    let (x, y) = ctm.apply(x, y);
                    if !x.is_finite() || !y.is_finite() {
                        return None;
                    }
                    path = Some(path.map_or([x, y, x, y], |p| union(p, [x, y, x, y])));
                }
            }
            b"W" | b"W*" => clips = true,
            b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                // A rule has no height of its own: it is as thick as its line.
                let grown = path.take().map(|[a, b, c, d]| [a - 0.5, b - 0.5, c + 0.5, d + 0.5]);
                if !op.is("n") || clips {
                    out.extend(grown);
                }
                clips = false;
                if out.len() > MAX_SHAPES {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some(out)
}
