//! The coloured areas and lines a page draws: what stands behind a table's cells and around them, for exports that
//! keep a table's look. What a form draws is left out, as [`crate::page_rules`] leaves out its lines.

use pdfcraft_content::{Matrix, Op};
use pdfcraft_cos::Document;

use crate::{EditError, Rgb};

const MAX_SAVES: usize = 64;
/// At most this many areas and as many lines are kept.
const MAX_SHADES: usize = 4096;
/// Up to this thick (points) an area is a line.
const THIN: f64 = 2.0;

/// An upright box with its colour, in default user space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shade {
    pub rect: [f64; 4],
    pub color: Rgb,
}

/// The areas and lines of a page, in the order they are painted.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shades {
    pub areas: Vec<Shade>,
    pub lines: Vec<Shade>,
}

#[derive(Clone)]
struct State {
    ctm: Matrix,
    fill: Option<Rgb>,
    stroke: Option<Rgb>,
    /// Whether a fill hides what is under it.
    opaque: bool,
    clip: [f64; 4],
}

type Point = (f64, f64);

/// The upright boxes `page` fills with one colour, and its level and upright lines with theirs.
pub fn page_shades(doc: &Document, page: usize) -> Result<Shades, EditError> {
    let pages = pdfcraft_model::pages(doc);
    let p = pages.get(page).ok_or(EditError::NoSuchPage(page))?;
    let resources = p.dict.get(b"Resources").map(|r| doc.resolve(r)).and_then(|r| r.as_dict().cloned()).unwrap_or_default();
    let gstates = resources.get(b"ExtGState").map(|g| doc.resolve(g)).and_then(|g| g.as_dict().cloned()).unwrap_or_default();
    let streams = crate::text::content_streams(doc, &p.dict)?;
    let joined = crate::text::joined(&streams);
    let mut out = Shades::default();
    let mut st = State {
        ctm: Matrix::IDENTITY,
        fill: Some([0.0; 3]),
        stroke: Some([0.0; 3]),
        opaque: true,
        clip: [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY],
    };
    let mut saved: Vec<State> = Vec::new();
    let mut lost_saves = 0usize;
    let mut path = Path::default();
    for op in &joined.parse().ops {
        if out.areas.len() >= MAX_SHADES || out.lines.len() >= MAX_SHADES {
            break;
        }
        match op.op.as_slice() {
            b"q" if saved.len() < MAX_SAVES => saved.push(st.clone()),
            b"q" => lost_saves = lost_saves.saturating_add(1),
            b"Q" if lost_saves > 0 => lost_saves -= 1,
            b"Q" => st = saved.pop().unwrap_or(st),
            b"cm" => st.ctm = Matrix::from_operands(&op.operands).map_or(st.ctm, |m| m.then(&st.ctm)),
            b"g" | b"rg" | b"k" | b"sc" | b"scn" => st.fill = colour(op),
            b"G" | b"RG" | b"K" | b"SC" | b"SCN" => st.stroke = colour(op),
            b"cs" => st.fill = Some([0.0; 3]),
            b"CS" => st.stroke = Some([0.0; 3]),
            b"gs" => {
                if let Some(alpha) =
                    op.name(0).and_then(|n| gstates.get(n)).map(|g| doc.resolve(g)).and_then(|g| doc.resolve(g.as_dict()?.get(b"ca")?).as_f64())
                {
                    st.opaque = alpha >= 0.999;
                }
            }
            b"W" | b"W*" => path.clips = true,
            _ => path.step(op, &mut st, &mut out),
        }
    }
    Ok(out)
}

/// The path being built, in page space.
#[derive(Default)]
struct Path {
    parts: Vec<Vec<Point>>,
    /// It has something other than straight lines.
    curved: bool,
    clips: bool,
}

impl Path {
    fn step(&mut self, op: &Op, st: &mut State, out: &mut Shades) {
        let point = |p: [f64; 2]| st.ctm.apply(p[0], p[1]);
        match op.op.as_slice() {
            b"m" => self.parts.extend(op.nums::<2>().map(|p| vec![point(p)])),
            b"l" => {
                if let (Some(part), Some(p)) = (self.parts.last_mut().filter(|part| part.len() < 8), op.nums::<2>()) {
                    part.push(point(p));
                } else {
                    self.curved = true;
                }
            }
            b"h" => {
                if let Some(part) = self.parts.last_mut()
                    && let Some(first) = part.first().copied()
                    && part.last() != Some(&first)
                {
                    part.push(first);
                }
            }
            b"re" => {
                if let Some([x, y, w, h]) = op.nums::<4>() {
                    self.parts.push([[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]].map(point).to_vec());
                }
            }
            b"c" | b"v" | b"y" => self.curved = true,
            b"f" | b"F" | b"f*" => self.paint(true, false, st, out),
            b"S" | b"s" => self.paint(false, true, st, out),
            b"B" | b"B*" | b"b" | b"b*" => self.paint(true, true, st, out),
            b"n" => self.paint(false, false, st, out),
            _ => {}
        }
    }

    fn paint(&mut self, fill: bool, stroke: bool, st: &mut State, out: &mut Shades) {
        let path = std::mem::take(self);
        let within = |r: [f64; 4]| [r[0].max(st.clip[0]), r[1].max(st.clip[1]), r[2].min(st.clip[2]), r[3].min(st.clip[3])];
        let shown = |r: [f64; 4]| r.iter().all(|v| v.is_finite()) && r[2] >= r[0] && r[3] >= r[1];
        if let Some(color) = st.fill.filter(|_| fill && !path.curved && st.opaque) {
            for rect in path.parts.iter().filter_map(|p| upright(p)).map(within).filter(|r| shown(*r)) {
                let thin = (rect[2] - rect[0]).min(rect[3] - rect[1]) <= THIN;
                if thin { &mut out.lines } else { &mut out.areas }.push(Shade { rect, color });
            }
        }
        if let Some(color) = st.stroke.filter(|_| stroke) {
            for pair in path.parts.iter().flat_map(|part| part.windows(2)) {
                let &[a, b] = pair else { continue };
                let rect = within([a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]);
                let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
                if shown(rect) && w.min(h) <= THIN && w.max(h) > THIN {
                    out.lines.push(Shade { rect, color });
                }
            }
        }
        if path.clips {
            // One that isn't a box is taken for the box around it.
            let all = path.parts.iter().flatten().copied();
            let around = all.fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |r, p| {
                [r[0].min(p.0), r[1].min(p.1), r[2].max(p.0), r[3].max(p.1)]
            });
            if !path.curved && !path.parts.is_empty() {
                st.clip = within(around);
            }
        }
    }
}

/// The box a closed path of four upright sides draws.
fn upright(part: &[Point]) -> Option<[f64; 4]> {
    let corners = if part.len() == 5 && part.first() == part.last() { part.get(..4)? } else { part };
    let &[a, b, c, d] = corners else { return None };
    let level = |p: Point, q: Point| (p.1 - q.1).abs() <= 0.01;
    let plumb = |p: Point, q: Point| (p.0 - q.0).abs() <= 0.01;
    let sides = (level(a, b) && plumb(b, c) && level(c, d) && plumb(d, a)) || (plumb(a, b) && level(b, c) && plumb(c, d) && level(d, a));
    sides.then(|| [a.0.min(c.0), a.1.min(c.1), a.0.max(c.0), a.1.max(c.1)])
}

/// The colour an operator sets, by how many numbers it takes: a named space of three is near enough to RGB. One number
/// after `scn` may be a spot colour's, and says nothing.
fn colour(op: &Op) -> Option<Rgb> {
    let color = match (op.op.as_slice(), op.operands.len()) {
        (b"g" | b"G", 1) => op.nums::<1>().map(|[g]| [g; 3])?,
        (_, 3) => op.nums::<3>()?,
        (_, 4) => op.nums::<4>().map(|[c, m, y, k]| [c, m, y].map(|v| (1.0 - v) * (1.0 - k)))?,
        _ => return None,
    };
    Some(color.map(|v| v.clamp(0.0, 1.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shades(content: &str) -> Shades {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        ];
        let mut out = String::from("%PDF-1.7\n");
        let mut table = String::from("xref\n0 5\n0000000000 65535 f \n");
        for (at, object) in objects.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", out.len()));
            out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", at + 1));
        }
        let end = out.len();
        let file = format!("{out}{table}trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{end}\n%%EOF");
        page_shades(&Document::open(std::sync::Arc::new(file.into_bytes())).unwrap(), 0).unwrap()
    }

    #[test]
    fn boxes_and_lines_have_the_colour_they_are_painted_in() {
        let found = shades(
            "q 2 0 0 2 0 0 cm 1 0 0 rg 10 10 50 20 re f Q 0 0 1 RG 10 300 m 200 300 l S 0.5 g 10 400 100 1 re f 1 0 0 rg 0 0 m 9 0 l 9 9 l 0 9 l 0 0 l h f",
        );
        let areas = [[20.0, 20.0, 120.0, 60.0], [0.0, 0.0, 9.0, 9.0]];
        assert_eq!(found.areas, areas.map(|rect| Shade { rect, color: [1.0, 0.0, 0.0] }));
        let lines = [([10.0, 300.0, 200.0, 300.0], [0.0, 0.0, 1.0]), ([10.0, 400.0, 110.0, 401.0], [0.5; 3])];
        assert_eq!(found.lines, lines.map(|(rect, color)| Shade { rect, color }));
    }

    /// What a clip hides is not there, and a slanted or round shape is no box.
    #[test]
    fn only_what_shows_and_is_a_box_counts() {
        let clipped = shades("q 0 0 100 100 re W n 50 50 200 200 re f Q 300 300 50 50 re f");
        assert_eq!(clipped.areas.iter().map(|a| a.rect).collect::<Vec<_>>(), [[50.0, 50.0, 100.0, 100.0], [300.0, 300.0, 350.0, 350.0]]);
        assert_eq!(shades("10 10 m 50 20 l 60 80 l 10 60 l h f 10 10 m 20 20 30 30 50 10 c h f"), Shades::default());
    }
}
