//! Room under a paragraph in a table, or above a rule or a picture: the page is opened up at the foot of
//! the paragraph's row. What is below goes down, as far as the free space takes the push up: text,
//! rules, shading, pictures and links together. What passes the foot of the row, as a table's upright
//! rules and a cell's shading do, gets longer.

use std::collections::{BTreeSet, HashMap};

use pdfcraft_content::{Matrix, Op, num};
use pdfcraft_cos::{Dict, Document, Object};

use super::{MARGIN, MAX_SHAPES, Room, crosses, union};
use crate::EditError;
use crate::text::{TextBlock, TextLine, text_blocks, translate_blocks};

/// The page after the edit, and where the edited paragraph stood and stands.
pub(super) struct Edited<'a> {
    pub lines: &'a [TextLine],
    pub blocks: &'a [TextBlock],
    /// The indexes of the edited paragraph's blocks.
    pub own: &'a BTreeSet<usize>,
    pub rect: [f64; 4],
    /// Its last baseline before the edit and after it.
    pub was: f64,
    pub now: f64,
    pub size: f64,
}

/// Where the page is opened: what stands between `floor` and `cut` goes down by `shift`.
struct Opening {
    cut: f64,
    floor: f64,
    shift: f64,
    /// The column it is opened in, from left to right; the whole page's width when `None`.
    across: Option<[f64; 2]>,
}

impl Opening {
    fn moves(&self, y: f64) -> bool {
        self.floor < y && y < self.cut
    }

    /// Whether a box is in the column at all, and whether it is there whole.
    fn holds(&self, r: [f64; 4]) -> (bool, bool) {
        self.across.map_or((true, true), |[left, right]| (r[0] < right && r[2] > left, r[0] >= left && r[2] <= right))
    }
}

/// A part of a path the page draws: the operator, and its points in user space.
struct Step {
    op: usize,
    points: Vec<[f64; 2]>,
}

/// A path the page paints or clips to.
struct Shape {
    steps: Vec<Step>,
    rect: [f64; 4],
    /// It has a curve or a slanting line, which can't get longer without changing its look.
    slants: bool,
}

/// Opens the page up under the paragraph, over its whole width or only in the column `across`. `None` when
/// something stands in the way.
pub(super) fn open_up(doc: &mut Document, page: usize, edited: &Edited<'_>, across: Option<[f64; 2]>) -> Result<Option<Room>, EditError> {
    if crate::list_added(doc).iter().any(|a| a.page == page) {
        return Ok(None);
    }
    let pages = pdfcraft_model::pages(doc);
    let p = pages.get(page).ok_or(EditError::NoSuchPage(page))?;
    let (page_obj, page_dict, bottom) = (p.obj, p.dict.clone(), p.crop(doc)[1]);
    let streams = crate::text::content_streams(doc, &page_dict)?;
    let pieces = crate::text::joined(&streams);
    let ops = pieces.parse().ops;
    if streams.iter().any(|s| s.read != crate::text::Read::Whole) || ops.iter().any(|o| o.is("BI") || o.is("sh")) {
        return Ok(None);
    }
    let Some((mut shapes, matrices)) = shapes(&ops) else { return Ok(None) };
    shapes.retain(|s| !underlines(s.rect, edited));
    let drawn: Vec<usize> = ops.iter().enumerate().filter(|(_, o)| o.is("Do")).map(|(i, _)| i).collect();
    let pictures: Vec<[f64; 4]> = if drawn.is_empty() { Vec::new() } else { crate::page_images(doc, page)?.iter().map(|i| i.rect).collect() };
    let Some(notes) = annotations(doc, &page_dict).filter(|_| pictures.len() == drawn.len()) else { return Ok(None) };

    let Some(mut opening) = row_foot(edited, across) else { return Ok(None) };
    let others = || edited.blocks.iter().enumerate().filter(|(i, _)| !edited.own.contains(i)).map(|(_, b)| b);
    if opening.shift < edited.size * 0.5 {
        // The row was tall enough for it: a cell beside it is taller.
        return Ok((!others().any(|b| overlaps(b.rect, edited.rect))).then_some(Room::Enough));
    }
    let boxes = others().filter(|b| below(b, edited.lines, opening.cut)).map(|b| b.rect);
    let notes_boxes = notes.iter().map(|n| n.rect).filter(|r| (r[1] + r[3]) / 2.0 < opening.cut);
    let Some(features) = features(&opening, boxes.chain(notes_boxes), &shapes, &pictures, edited.rect, bottom) else { return Ok(None) };
    let Some(floor) = floor(&opening, features, edited.size, bottom + MARGIN) else { return Ok(None) };
    opening.floor = floor;

    let moving: Vec<usize> = (0..edited.blocks.len())
        .filter(|i| !edited.own.contains(i))
        .filter(|i| edited.blocks.get(*i).is_some_and(|b| opening.holds(b.rect).0 && below(b, edited.lines, opening.cut) && b.rect[3] > floor))
        .collect();
    if !fits(edited, &moving, opening.shift) {
        return Ok(None);
    }
    let mut moved = doc.clone();
    let own_clips = clips_of_moving_text(doc, page, &moving, (&streams, &pieces, &ops))?;
    let Some(mut patches) = move_shapes(&opening, &ops, &shapes, &matrices, &own_clips) else { return Ok(None) };
    if !move_pictures(&opening, &ops, (&drawn, &pictures), &matrices, edited.rect, &mut patches) {
        return Ok(None);
    }
    if !patches.is_empty() {
        let data = crate::text::splice(&pieces, &ops, |i| patches.remove(&i).map_or((Vec::new(), true), |v| (v, false)));
        let contents = crate::text::rewritten_contents(&mut moved, &streams, data)?;
        moved.update_dict(page_obj, |d| d.set(b"Contents".to_vec(), contents))?;
    }
    // The page keeps its paragraphs through both steps, so that their numbers mean the ones they did.
    let same = |doc: &Document| -> Result<bool, EditError> {
        Ok(text_blocks(doc, page)?.iter().map(|b| &b.editor_text).eq(edited.blocks.iter().map(|b| &b.editor_text)))
    };
    if !same(&moved)? || translate_blocks(&mut moved, page, &moving, [0.0, -opening.shift]).is_err() || !same(&moved)? {
        return Ok(None);
    }
    let Some(annotations) = move_annotations(&mut moved, &opening, &notes)? else { return Ok(None) };
    *doc = moved;
    Ok(Some(Room::Made { paragraphs: moving.len(), annotations }))
}

/// Whether the page draws an edge where the paragraph has grown to, as the rule under a table's last row.
pub(super) fn edge_under(doc: &Document, page: usize, edited: &Edited<'_>, old_bottom: f64) -> Result<bool, EditError> {
    let pages = pdfcraft_model::pages(doc);
    let p = pages.get(page).ok_or(EditError::NoSuchPage(page))?;
    let streams = crate::text::content_streams(doc, &p.dict)?;
    let strip = [edited.rect[0], edited.rect[1], edited.rect[2], old_bottom];
    let Some((shapes, _)) = shapes(&crate::text::joined(&streams).parse().ops) else { return Ok(false) };
    let edge = |s: &Shape| {
        let within = |r: [f64; 4]| r[0] < strip[2] && r[2] > strip[0];
        within(s.rect) && s.steps.iter().flat_map(|s| &s.points).any(|p| strip[1] < p[1] && p[1] < strip[3])
    };
    Ok(shapes.iter().any(|s| edge(s) && !underlines(s.rect, edited)))
}

/// Whether the shape `r` is the line under a row of the edited paragraph, which the edit drew.
fn underlines(r: [f64; 4], edited: &Edited<'_>) -> bool {
    let own = edited.own.iter().filter_map(|i| edited.blocks.get(*i)).flat_map(|b| &b.lines).filter_map(|i| edited.lines.get(*i));
    let under = |l: &TextLine| (l.baseline()[1] - l.size * 0.12 - r[1]).abs() < l.size * 0.05 && r[0] < l.rect[2] && r[2] > l.rect[0];
    r[3] - r[1] < 1.0 && own.into_iter().any(|l| under(l) && r[0] >= edited.rect[0] - 1.0 && r[2] <= edited.rect[2] + 1.0)
}

/// The first and the last baseline of a paragraph.
fn baselines(b: &TextBlock, lines: &[TextLine]) -> Option<[f64; 2]> {
    let on: Vec<f64> = b.lines.iter().filter_map(|i| lines.get(*i)).map(|l| l.baseline()[1]).collect();
    Some([on.iter().copied().reduce(f64::max)?, on.iter().copied().reduce(f64::min)?])
}

fn below(b: &TextBlock, lines: &[TextLine], cut: f64) -> bool {
    baselines(b, lines).is_some_and(|[first, _]| first < cut)
}

/// Whether two boxes share more than an edge.
fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    crosses([a[0] + 0.5, a[1] + 0.5, a[2] - 0.5, a[3] - 0.5], b)
}

/// The foot of the paragraph's row, which is lower where a cell beside it is taller, and how far what is
/// below has to go.
fn row_foot(edited: &Edited<'_>, across: Option<[f64; 2]>) -> Option<Opening> {
    /// How far under a baseline the row ends: past an underline, short of the rule under a cell.
    const UNDER: f64 = 0.17;
    let mut opening = Opening { cut: edited.was, floor: f64::NEG_INFINITY, shift: 0.0, across };
    let rows: Vec<[f64; 2]> = edited
        .blocks
        .iter()
        .enumerate()
        .filter(|(i, b)| !edited.own.contains(i) && opening.holds(b.rect).0)
        .filter_map(|(_, b)| baselines(b, edited.lines))
        .collect();
    let slack = edited.size * 0.3;
    while let Some([_, last]) = rows.iter().find(|[first, last]| *first >= opening.cut - slack && *last < opening.cut - slack) {
        opening.cut = *last;
    }
    // Baselines a hair apart are one row's.
    let level = rows.iter().flatten().copied().filter(|y| (y - opening.cut).abs() <= slack).fold(opening.cut, f64::min);
    opening.shift = opening.cut - edited.now;
    opening.cut = level - edited.size * UNDER;
    [opening.cut, opening.shift].iter().all(|v| v.is_finite()).then_some(opening)
}

/// What stands below the cut: its top, its foot, and whether it can move.
type Feature = (f64, f64, bool);

/// Everything below the cut in the column. `None` for a picture that passes the cut.
fn features(
    opening: &Opening,
    boxes: impl Iterator<Item = [f64; 4]>,
    shapes: &[Shape],
    pictures: &[[f64; 4]],
    paragraph: [f64; 4],
    bottom: f64,
) -> Option<Vec<Feature>> {
    let cut = opening.cut;
    let whole = |r: [f64; 4]| opening.holds(r);
    let mut out: Vec<Feature> = boxes.filter(|r| whole(*r).0).map(|r| (r[3].min(cut), r[1], whole(r).1)).collect();
    for shape in shapes.iter().filter(|s| whole(s.rect).0) {
        let r = shape.rect;
        if r[3] < cut {
            out.push((r[3], r[1], whole(r).1));
            continue;
        }
        // One that passes the cut counts only where it has an edge: a frame has room inside it. The page's
        // own background ends at its foot.
        let edges = shape.steps.iter().flat_map(|s| &s.points).map(|p| p[1]).filter(|y| *y < cut && *y > bottom + 1.0);
        out.extend(edges.map(|y| (y, y, whole(r).1)));
    }
    for r in pictures.iter().filter(|r| whole(**r).0) {
        if r[3] < cut {
            out.push((r[3], r[1], whole(*r).1));
        } else if r[1] < cut && !backs(*r, paragraph) {
            return None;
        }
    }
    Some(out)
}

/// Whether the picture `r` is behind the whole paragraph.
fn backs(r: [f64; 4], paragraph: [f64; 4]) -> bool {
    r[0] <= paragraph[0] && r[1] <= paragraph[1] && r[2] >= paragraph[2] && r[3] >= paragraph[3]
}

/// The height below which nothing has to move: in the first gap that takes the push up and leaves a line free.
/// `None` when what is above it can't move, or would leave the page's margin.
fn floor(opening: &Opening, mut features: Vec<Feature>, size: f64, margin: f64) -> Option<f64> {
    features.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut low = opening.cut;
    for (top, foot, can_move) in features {
        if low - top >= opening.shift + size {
            return Some((low - opening.shift - size * 0.5).max(top + size * 0.25));
        }
        if !can_move {
            return None;
        }
        low = low.min(foot);
    }
    (low == opening.cut || low - opening.shift >= margin).then_some(low - size * 0.25)
}

/// Whether the paragraph and those that move land on none that stays.
fn fits(edited: &Edited<'_>, moving: &[usize], shift: f64) -> bool {
    let target = |i: usize, b: &TextBlock| {
        let down = if moving.contains(&i) { shift } else { 0.0 };
        [b.rect[0], b.rect[1] - down, b.rect[2], b.rect[3] - down]
    };
    let stays: Vec<[f64; 4]> =
        edited.blocks.iter().enumerate().filter(|(i, _)| !edited.own.contains(i) && !moving.contains(i)).map(|(_, b)| b.rect).collect();
    edited.blocks.iter().enumerate().filter(|(i, _)| !edited.own.contains(i)).all(|(i, b)| {
        let to = target(i, b);
        let still = moving.contains(&i) && (b.invisible || b.clips || b.rotation.abs() > 0.01);
        let lands = moving.contains(&i) && stays.iter().any(|r| overlaps(to, *r) && !overlaps(b.rect, *r));
        !still && !lands && !overlaps(to, edited.rect)
    })
}

/// The operators of the clips that hold only text that moves: they go with their text.
fn clips_of_moving_text(
    doc: &Document,
    page: usize,
    moving: &[usize],
    (streams, pieces, ops): (&[crate::text::ContentStream], &pdfcraft_content::Pieces, &[Op]),
) -> Result<BTreeSet<usize>, EditError> {
    let selected = crate::text::paragraph_ops(doc, page, moving, true)?;
    let hidden = crate::text::first_op_after_damage(streams, pieces, ops);
    let scopes = crate::text::own_clip_scopes(ops, &selected, hidden);
    Ok(scopes.into_iter().filter_map(|(q, end, _)| (q..end).find(|i| ops.get(*i).is_some_and(|o| o.is("re")))).collect())
}

/// What replaces the operators of the paths that move or get longer. `None` where one can't.
fn move_shapes(opening: &Opening, ops: &[Op], shapes: &[Shape], matrices: &[Matrix], skip: &BTreeSet<usize>) -> Option<HashMap<usize, Vec<Op>>> {
    let mut patches = HashMap::new();
    for shape in shapes.iter().filter(|s| opening.holds(s.rect).0) {
        let mut points = shape.steps.iter().flat_map(|s| &s.points).map(|p| opening.moves(p[1]));
        let first = points.next();
        let mixed = points.any(|m| Some(m) != first);
        if first == Some(false) && !mixed {
            continue;
        }
        if !opening.holds(shape.rect).1 || mixed && shape.slants {
            return None;
        }
        for step in shape.steps.iter().filter(|s| !skip.contains(&s.op) && s.points.iter().any(|p| opening.moves(p[1]))) {
            let back = matrices.get(step.op)?.invert()?;
            let to: Vec<Object> = step
                .points
                .iter()
                .map(|p| back.apply(p[0], if opening.moves(p[1]) { p[1] - opening.shift } else { p[1] }))
                .flat_map(|(x, y)| [num(x), num(y)])
                .collect();
            let op = ops.get(step.op)?;
            let new = if op.is("re") {
                // Its corners in order, as the operator stands for (ISO 32000-1 §8.5.2.1).
                let corners = ["m", "l", "l", "l"].into_iter().zip(to.as_chunks::<2>().0).map(|(name, at)| Op::new(name, at.to_vec()));
                rectangle(&to).map_or_else(|| corners.chain([Op::new("h", vec![])]).collect(), |op| vec![op])
            } else {
                vec![Op { operands: to, ..op.clone() }]
            };
            patches.insert(step.op, new);
        }
    }
    Some(patches)
}

/// The `re` with these four corners, when they are one's.
fn rectangle(corners: &[Object]) -> Option<Op> {
    let v: Vec<f64> = corners.iter().filter_map(Object::as_f64).collect();
    let [x0, y0, x1, y1, x2, y2, x3, y3] = v.as_slice() else { return None };
    let near = |a: &f64, b: &f64| (a - b).abs() < 1e-4 * (1.0 + a.abs());
    (near(y0, y1) && near(x1, x2) && near(y2, y3) && near(x3, x0)).then(|| Op::new("re", vec![num(*x0), num(*y0), num(x2 - x0), num(y2 - y0)]))
}

/// Moves the pictures below the cut. `false` where one can't move.
fn move_pictures(
    opening: &Opening,
    ops: &[Op],
    (drawn, pictures): (&[usize], &[[f64; 4]]),
    matrices: &[Matrix],
    paragraph: [f64; 4],
    patches: &mut HashMap<usize, Vec<Op>>,
) -> bool {
    for (at, r) in drawn.iter().zip(pictures).filter(|(_, r)| opening.holds(**r).0 && r[1] < opening.cut && r[3] > opening.floor) {
        if r[3] >= opening.cut && backs(*r, paragraph) {
            continue;
        }
        let placed = matrices.get(*at).and_then(|m| Some(m.then(&Matrix([1.0, 0.0, 0.0, 1.0, 0.0, -opening.shift])).then(&m.invert()?)));
        let (Some(m), Some(op)) = (placed.filter(|_| r[3] < opening.cut), ops.get(*at)) else { return false };
        let cm = Op::new("cm", m.0.iter().map(|v| Object::Real(*v)).collect());
        patches.insert(*at, vec![Op::new("q", vec![]), cm, op.clone(), Op::new("Q", vec![])]);
    }
    true
}

/// The paths `ops` paint or clip to, and the matrix each operator runs in. `None` past [`MAX_SHAPES`] or for a
/// point that isn't finite.
fn shapes(ops: &[Op]) -> Option<(Vec<Shape>, Vec<Matrix>)> {
    let (mut out, mut steps, mut matrices): (Vec<Shape>, Vec<Step>, Vec<Matrix>) = (Vec::new(), Vec::new(), Vec::with_capacity(ops.len()));
    let (mut ctm, mut saved, mut clips, mut slants) = (Matrix::IDENTITY, Vec::new(), false, false);
    for (i, op) in ops.iter().enumerate() {
        matrices.push(ctm);
        match op.op.as_slice() {
            b"q" if saved.len() < MAX_SHAPES => saved.push(ctm),
            b"q" => return None,
            b"Q" => ctm = saved.pop().unwrap_or(ctm),
            b"cm" => ctm = Matrix::from_operands(&op.operands)?.then(&ctm),
            b"m" | b"l" | b"c" | b"v" | b"y" | b"re" => {
                let v: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
                let corners = match (op.is("re"), v.as_slice()) {
                    (true, [x, y, w, h]) => vec![[*x, *y], [x + w, *y], [x + w, y + h], [*x, y + h]],
                    (true, _) => return None,
                    (false, points) => points.as_chunks::<2>().0.to_vec(),
                };
                let points: Vec<[f64; 2]> = corners.into_iter().map(|[x, y]| ctm.apply(x, y)).map(|(x, y)| [x, y]).collect();
                if points.is_empty() || points.iter().flatten().any(|v| !v.is_finite()) {
                    return None;
                }
                let from = steps.last().and_then(|s: &Step| s.points.last().copied()).filter(|_| op.is("l"));
                let level = |[a, b]: [[f64; 2]; 2]| (a[0] - b[0]).abs() < 0.5 || (a[1] - b[1]).abs() < 0.5;
                let turned = op.is("re") && points.windows(2).any(|w| !level([w[0], w[1]]));
                slants |= matches!(op.op.as_slice(), b"c" | b"v" | b"y") || turned || from.zip(points.first()).is_some_and(|(a, b)| !level([a, *b]));
                steps.push(Step { op: i, points });
            }
            b"W" | b"W*" => clips = true,
            b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                let steps = std::mem::take(&mut steps);
                let rect = steps.iter().flat_map(|s| &s.points).map(|[x, y]| [*x, *y, *x, *y]).reduce(union);
                if let Some(rect) = rect.filter(|_| !op.is("n") || clips) {
                    out.push(Shape { steps, rect, slants });
                }
                (clips, slants) = (false, false);
                if out.len() > MAX_SHAPES {
                    return None;
                }
            }
            _ => {}
        }
    }
    Some((out, matrices))
}

/// The upright edges of what `ops` draw at the height `y`, each with its shape's box, from left to right.
pub(super) fn upright_edges(ops: &[Op], y: f64) -> Vec<(f64, [f64; 4])> {
    let Some((shapes, _)) = shapes(ops) else { return Vec::new() };
    let mut out: Vec<(f64, [f64; 4])> = Vec::new();
    for shape in shapes.iter().filter(|s| s.rect[1] < y && y < s.rect[3]) {
        for step in &shape.steps {
            let corners = step.points.iter().zip(step.points.iter().cycle().skip(1)).filter(|_| step.points.len() == 4);
            let sides = corners.filter(|(a, b)| (a[0] - b[0]).abs() < 0.1 && (a[1] - y) * (b[1] - y) < 0.0);
            out.extend(sides.map(|(a, _)| (a[0], shape.rect)));
        }
        for pair in shape.steps.windows(2) {
            if let ([a], [b]) = (pair[0].points.as_slice(), pair[1].points.as_slice())
                && (a[0] - b[0]).abs() < 0.1
                && (a[1] - y) * (b[1] - y) < 0.0
            {
                out.push((a[0], shape.rect));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// A comment, link or field of the page.
struct Note {
    obj: pdfcraft_cos::ObjRef,
    rect: [f64; 4],
    /// It has points of its own beside its box and quads (a line, a drawing).
    drawn: bool,
}

/// The page's annotations. `None` when one has no box or no object of its own.
fn annotations(doc: &Document, page: &Dict) -> Option<Vec<Note>> {
    let list = page.get(b"Annots").map(|a| doc.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
    let mut out = Vec::new();
    for item in &list {
        let dict = doc.dict(item)?;
        if dict.get(b"Subtype").and_then(Object::as_name) == Some(b"Popup") {
            continue;
        }
        let rect = numbers(doc, &dict, b"Rect")?;
        let [a, b, c, d] = rect.as_slice() else { return None };
        let drawn = [b"L".as_slice(), b"InkList", b"Vertices", b"CL"].iter().any(|key| dict.contains(key));
        out.push(Note { obj: item.as_ref()?, rect: [a.min(*c), b.min(*d), a.max(*c), b.max(*d)], drawn });
    }
    Some(out)
}

fn numbers(doc: &Document, dict: &Dict, key: &[u8]) -> Option<Vec<f64>> {
    let list = doc.resolve(dict.get(key)?);
    list.as_array()?.iter().map(|n| doc.resolve(n).as_f64()).collect()
}

/// Moves the links, fields and comments on what moved: whether there were any. `None` where one can't.
fn move_annotations(doc: &mut Document, opening: &Opening, notes: &[Note]) -> Result<Option<bool>, EditError> {
    let mut any = false;
    for note in notes.iter().filter(|n| opening.holds(n.rect).0 && opening.moves((n.rect[1] + n.rect[3]) / 2.0)) {
        if note.drawn || !opening.holds(note.rect).1 {
            return Ok(None);
        }
        let Some(dict) = doc.dict(&Object::Ref(note.obj)) else { return Ok(None) };
        for key in [b"Rect".as_slice(), b"QuadPoints"] {
            let Some(at) = numbers(doc, &dict, key) else { continue };
            let to = at.iter().enumerate().map(|(i, v)| num(if i % 2 == 1 { v - opening.shift } else { *v })).collect();
            doc.update_dict(note.obj, |d| d.set(key.to_vec(), Object::Array(to)))?;
        }
        any = true;
    }
    Ok(Some(any))
}
