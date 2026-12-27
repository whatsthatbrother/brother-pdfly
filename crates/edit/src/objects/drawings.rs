//! The lines, boxes and filled shapes a page draws itself (#5167, #7119): found, moved and deleted as objects of
//! their own, such as the rules of a table or a watermark whose letters were turned into outlines.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use kurbo::{BezPath, ParamCurveNearest as _, Point, Shape as _};
use pdfcraft_content::{Matrix, Op};
use pdfcraft_cos::{Document, ObjRef, Object};

use crate::EditError;
use crate::images::ImageState;

/// A page with more drawings than this, a map or a plan, has none of them listed: they would crowd out its text.
const MAX_DRAWINGS: usize = 5_000;
/// A line's box is at least this thick, in points, so that it can be shown and selected.
const THINNEST: f64 = 0.5;

/// The outline of a drawing in user space, for telling whether a point is on it.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingShape {
    path: BezPath,
    /// Its inside is painted, so a point there is on it too. `Some(true)` by the even-odd rule.
    filled: Option<bool>,
    half_line: f64,
}

impl DrawingShape {
    /// Whether `at` is on the drawing, or within `reach` of its line.
    pub fn hit(&self, at: [f64; 2], reach: f64) -> bool {
        let p = Point::new(at[0], at[1]);
        let near = (reach.max(0.0) + self.half_line).powi(2);
        let inside = self.filled.is_some_and(|even_odd| {
            let winding = self.path.winding(p);
            if even_odd { winding % 2 != 0 } else { winding != 0 }
        });
        inside || self.path.segments().any(|s| s.nearest(p, 0.1).distance_sq <= near)
    }

    /// Its corners in order, curves in short pieces, when it is one line or outline of not too many.
    pub fn line(&self) -> Option<Vec<[f64; 2]>> {
        let mut points = Vec::new();
        let mut parts = 0_usize;
        kurbo::flatten(self.path.iter(), 0.5, |e| match e {
            kurbo::PathEl::MoveTo(p) => {
                parts += 1;
                points.push([p.x, p.y]);
            }
            kurbo::PathEl::LineTo(p) => points.push([p.x, p.y]),
            kurbo::PathEl::ClosePath => points.extend(points.first().copied()),
            _ => {}
        });
        (parts == 1 && points.len() <= 500).then_some(points)
    }

    pub fn is_filled(&self) -> bool {
        self.filled.is_some()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Drawing {
    pub rect: [f64; 4],
    pub shape: Arc<DrawingShape>,
    /// Its first path operator and the one that paints it, among the page's joined operators.
    first: usize,
    pub paint: usize,
    /// The coordinate system it is drawn in.
    matrix: Matrix,
    /// What a clipping path on the page lets show there, when there is one besides the page's edge.
    clip: Option<[f64; 4]>,
}

/// How a painting operator fills and strokes: the fill rule, and whether it draws the line.
fn paints(op: &Op) -> Option<(Option<bool>, bool)> {
    Some(match op.op.as_slice() {
        b"S" | b"s" => (None, true),
        b"f" | b"F" => (Some(false), false),
        b"f*" => (Some(true), false),
        b"B" | b"b" => (Some(false), true),
        b"B*" | b"b*" => (Some(true), true),
        _ => return None,
    })
}

fn is_path(op: &Op) -> bool {
    matches!(op.op.as_slice(), b"m" | b"l" | b"c" | b"v" | b"y" | b"re" | b"h")
}

/// The drawings of page `page`, in drawing order, without those of the streams in `excluded` (added content).
/// None on a page with too many or too complex ones. A path that also clips, one that covers the page (its
/// background) and one that shows nothing are left out; so is what a form draws, which is one object already.
pub(crate) fn drawings(doc: &Document, page: usize, excluded: &BTreeSet<ObjRef>) -> Result<Vec<Drawing>, EditError> {
    let p = crate::images::page_of(doc, page)?;
    let crop = p.crop(doc);
    let streams = super::checked_streams(doc, page)?;
    let pieces = crate::text::joined(&streams);
    let mut state = ImageState::new(Matrix::IDENTITY, crop, Vec::new());
    let mut out: Vec<Drawing> = Vec::new();
    let (mut width, mut widths) = (1.0_f64, Vec::new());
    let mut first = None;
    let mut in_text = false;
    for (i, op) in pieces.parse().ops.iter().enumerate() {
        match op.op.as_slice() {
            b"q" => widths.push(width),
            b"Q" => width = widths.pop().unwrap_or(width),
            b"w" => width = op.nums::<1>().map_or(width, |[w]| w.abs()),
            b"gs" => width = gs_width(doc, &p.dict, op).unwrap_or(width),
            b"BT" => in_text = true,
            b"ET" => in_text = false,
            _ => {}
        }
        if is_path(op) {
            first.get_or_insert(i);
        }
        if let (Some((filled, stroked)), Some(first)) = (paints(op), first)
            && !in_text
            && !state.clips_next()
        {
            let owned = streams.get(pieces.piece_of(op.span.start)).and_then(|s| s.entry.as_ref()).is_some_and(|r| excluded.contains(&r));
            let mut path = state.path().clone();
            let closes = op.is("s") || op.is("b") || op.is("b*");
            if closes && !matches!(path.elements().last(), None | Some(kurbo::PathEl::ClosePath)) {
                path.close_path();
            }
            let matrix = state.matrix();
            let half_line = if stroked { width * scale(&matrix) / 2.0 } else { 0.0 };
            if let Some(rect) = visible_box(&path, half_line, state.clip()).filter(|r| !owned && !covers(*r, crop)) {
                if out.len() >= MAX_DRAWINGS {
                    return Ok(Vec::new());
                }
                let clip = state.clipped().then(|| state.clip());
                out.push(Drawing { rect, shape: Arc::new(DrawingShape { path, filled, half_line }), first, paint: i, matrix, clip });
            }
        }
        if paints(op).is_some() || op.is("n") {
            first = None;
        }
        if state.apply(op).is_err() {
            return Ok(Vec::new());
        }
    }
    Ok(out)
}

/// The line width the graphics state dictionary `op` names sets.
fn gs_width(doc: &Document, page: &pdfcraft_cos::Dict, op: &Op) -> Option<f64> {
    let resources = doc.resolve(page.get(b"Resources")?);
    let states = doc.resolve(resources.as_dict()?.get(b"ExtGState")?);
    let state = doc.resolve(states.as_dict()?.get(op.name(0)?)?);
    doc.resolve(state.as_dict()?.get(b"LW")?).as_f64().map(f64::abs)
}

/// How much `m` enlarges lengths, on average over the directions.
fn scale(m: &Matrix) -> f64 {
    let [a, b, c, d, _, _] = m.0;
    (a * d - b * c).abs().sqrt()
}

fn visible_box(path: &BezPath, half_line: f64, clip: [f64; 4]) -> Option<[f64; 4]> {
    if path.elements().len() < 2 {
        return None;
    }
    let b = path.bounding_box().inflate(half_line, half_line);
    let r = [b.x0.max(clip[0]), b.y0.max(clip[1]), b.x1.min(clip[2]), b.y1.min(clip[3])];
    if !r.iter().all(|v| v.is_finite()) || r[2] < r[0] || r[3] < r[1] {
        return None;
    }
    let grow = |lo: f64, hi: f64| {
        let short = ((THINNEST - (hi - lo)) / 2.0).max(0.0);
        (lo - short, hi + short)
    };
    let ((x0, x1), (y0, y1)) = (grow(r[0], r[2]), grow(r[1], r[3]));
    Some([x0, y0, x1, y1])
}

/// Whether `r` reaches all four edges of the page `crop`.
fn covers(r: [f64; 4], crop: [f64; 4]) -> bool {
    r[0] <= crop[0] + 1.0 && r[1] <= crop[1] + 1.0 && r[2] >= crop[2] - 1.0 && r[3] >= crop[3] - 1.0
}

/// The operators that paint the drawings `indexes`: what Copy takes of them.
pub(crate) fn drawing_ops(doc: &Document, page: usize, excluded: &BTreeSet<ObjRef>, indexes: &[usize]) -> Result<Vec<usize>, EditError> {
    Ok(chosen(doc, page, excluded, indexes)?.into_iter().map(|d| d.paint).collect())
}

fn chosen(doc: &Document, page: usize, excluded: &BTreeSet<ObjRef>, indexes: &[usize]) -> Result<Vec<Drawing>, EditError> {
    if indexes.is_empty() {
        return Ok(Vec::new());
    }
    let all = drawings(doc, page, excluded)?;
    indexes
        .iter()
        .map(|i| all.get(*i).cloned().ok_or_else(|| EditError::Invalid("a selected drawing no longer exists; select the objects again".into())))
        .collect()
}

/// Rewrites the page with `edit` giving what goes before an operator, and whether the operator stays.
fn rewrite(doc: &mut Document, page: usize, edit: impl FnMut(usize, &[Op]) -> (Vec<Op>, bool)) -> Result<(), EditError> {
    let mut edit = edit;
    let p = crate::images::page_of(doc, page)?;
    let streams = super::checked_streams(doc, page)?;
    let pieces = crate::text::joined(&streams);
    let ops = pieces.parse().ops;
    let data = crate::text::splice(&pieces, &ops, |i| edit(i, &ops));
    let contents = crate::text::rewritten_contents(doc, &streams, data)?;
    doc.update_dict(p.obj, |d| d.set(b"Contents".to_vec(), contents))?;
    Ok(())
}

/// The `cm` of an earlier move of `d`, alone in `q cm … Q` with it, and how far that moved it: the next move
/// changes it, so that moves don't pile up.
fn moved_before(ops: &[Op], d: &Drawing) -> Option<(usize, [f64; 2])> {
    let cm = d.first.checked_sub(1)?;
    let wrapped = ops.get(cm.checked_sub(1)?)?.is("q") && ops.get(d.paint + 1)?.is("Q");
    let [a, b, c, e, x, y] = ops.get(cm).filter(|op| wrapped && op.is("cm"))?.nums::<6>()?;
    ([a, b, c, e] == [1.0, 0.0, 0.0, 1.0]).then_some((cm, [x, y]))
}

pub(crate) fn translate_drawings(
    doc: &mut Document,
    page: usize,
    excluded: &BTreeSet<ObjRef>,
    indexes: &[usize],
    offset: [f64; 2],
) -> Result<(), EditError> {
    let chosen = chosen(doc, page, excluded, indexes)?;
    if chosen.is_empty() {
        return Ok(());
    }
    let mut moves = BTreeMap::new();
    let mut ends = BTreeSet::new();
    let mut again = BTreeMap::new();
    let streams = super::checked_streams(doc, page)?;
    let ops = crate::text::joined(&streams).parse().ops;
    for d in &chosen {
        let r = d.rect;
        let to = [r[0] + offset[0], r[1] + offset[1], r[2] + offset[0], r[3] + offset[1]];
        if d.clip.is_some_and(|c| to[0] < c[0] - 1.0 || to[1] < c[1] - 1.0 || to[2] > c[2] + 1.0 || to[3] > c[3] + 1.0) {
            return Err(EditError::Invalid("a drawing can't be moved there: a clipping path on the page would cut it off".into()));
        }
        let [a, b, c, e, _, _] = d.matrix.invert().ok_or_else(|| EditError::Invalid("a selected drawing has no area".into()))?.0;
        let by = [a * offset[0] + c * offset[1], b * offset[0] + e * offset[1]];
        if !by.iter().all(|v| v.is_finite() && v.abs() <= 1e12) {
            return Err(EditError::Invalid("the drawing move is too large".into()));
        }
        if let Some((i, [x, y])) = moved_before(&ops, d) {
            again.insert(i, [x + by[0], y + by[1]]);
            continue;
        }
        moves.insert(d.first, by);
        ends.insert(d.paint);
    }
    let at = |by: [f64; 2]| Op::new("cm", [1.0, 0.0, 0.0, 1.0, by[0], by[1]].map(Object::Real).to_vec());
    rewrite(doc, page, |i, ops| {
        if let Some(to) = again.get(&i) {
            return (vec![at(*to)], false);
        }
        if let Some(by) = moves.get(&i) {
            return (vec![Op::new("q", vec![]), at(*by)], true);
        }
        if ends.contains(&i) {
            let mut out: Vec<Op> = ops.get(i).cloned().into_iter().collect();
            out.push(Op::new("Q", vec![]));
            return (out, false);
        }
        (Vec::new(), true)
    })
}

/// Takes the drawings `indexes` (from `editable_objects`) off page `page`, and nothing else.
pub fn delete_drawings(doc: &mut Document, page: usize, indexes: &[usize]) -> Result<(), EditError> {
    let excluded = super::added_streams(doc, page);
    let gone: BTreeSet<usize> = chosen(doc, page, &excluded, indexes)?.iter().flat_map(|d| d.first..=d.paint).collect();
    if gone.is_empty() {
        return Err(EditError::Invalid("select a drawing to delete".into()));
    }
    rewrite(doc, page, |i, _| (Vec::new(), !gone.contains(&i)))
}

#[cfg(test)]
#[path = "drawings_tests.rs"]
mod tests;
