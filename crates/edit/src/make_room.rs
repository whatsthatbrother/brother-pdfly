//! Room under a paragraph that an edit made taller. The paragraphs right below it move down by what
//! it grew, as far as the free space on the page takes the push up. They move only where nothing
//! else would be left behind or run into: text beside them (a table, another column), a rule, a
//! picture, a link or a field, or the page's end stops it, and the caller says that the text now
//! runs over what is below.

use pdfcraft_content::{Matrix, Op};
use pdfcraft_cos::{Document, Object};

use crate::EditError;
use crate::text::{TextBlock, TextLine, text_blocks, text_lines, translate_blocks};

/// What became of the paragraphs below an edited one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// It took no room from them.
    Enough,
    /// This many paragraphs moved down.
    Made(usize),
    /// They could not move, and the edited paragraph runs into them.
    Missing,
}

/// The page's margin the moved text keeps, in points, where the page's text kept it before.
const MARGIN: f64 = 36.0;

/// How many shapes of a page are looked at; a page with more keeps its paragraphs where they are.
const MAX_SHAPES: usize = 50_000;

/// Makes room for paragraph `source` of `page`, which was among the lines `before` and has been
/// rewritten since.
pub fn make_room(doc: &mut Document, page: usize, before: &[TextLine], source: &TextBlock) -> Result<Room, EditError> {
    if source.rotation.abs() > 0.01 || source.invisible || source.rows.is_empty() {
        return Ok(Room::Enough);
    }
    let after = text_lines(doc, page)?;
    let edited = edited_lines(before, source, &after);
    let Some(now) = edited.iter().filter_map(|i| after.get(*i)).filter(|l| l.upright()).map(|l| l.rect).reduce(union) else {
        return Ok(Room::Enough);
    };
    let (old_bottom, bottom) = (source.rect[1], now[1]);
    let grown = old_bottom - bottom;
    if !grown.is_finite() || grown < source.size * 0.5 {
        return Ok(Room::Enough);
    }
    let column = union(source.rect, now);
    let size = source.size;
    let blocks = text_blocks(doc, page)?;
    let own = |b: &TextBlock| b.lines.iter().any(|i| edited.contains(i));
    let mut below: Vec<(usize, &TextBlock)> = blocks
        .iter()
        .enumerate()
        .filter(|(_, b)| !own(b) && b.rect[3] <= old_bottom + size * 0.35 && b.rect[0] < column[2] && b.rect[2] > column[0])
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
    let Some(band) = chain.iter().map(|(_, b)| b.rect).reduce(union) else { return Ok(Room::Enough) };
    // From where the paragraph ended to where the last of them would.
    let reach = [band[0].min(column[0]), band[1] - grown, band[2].max(column[2]), old_bottom.max(band[3])];
    let indexes: Vec<usize> = chain.iter().map(|(index, _)| *index).collect();
    let moves = |b: &TextBlock| own(b) || chain.iter().any(|(_, c)| std::ptr::eq(*c, b));
    let beside = blocks.iter().filter(|b| !moves(b)).any(|b| b.rect[1] < reach[3] - 0.5 && b.rect[3] > reach[1] + 0.5);
    let still = chain.iter().any(|(_, b)| b.invisible || b.clips || b.rotation.abs() > 0.01);
    if beside || still || !room_on_page(doc, page, &after, reach) || drawn_in(doc, page, reach)? {
        return Ok(Room::Missing);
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
    Ok(Room::Made(indexes.len()))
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
