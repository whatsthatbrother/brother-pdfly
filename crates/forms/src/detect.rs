//! Prepare a form ▸ automatic field detection: find where a printed form expects answers —
//! underscore runs, rules (horizontal lines), the cells of tables, empty boxes, rows of comb cells, small squares and
//! circles —
//! and name each new field from the label next to it (Acrobat's auto-naming).
//!
//! [`detect`] is a pure function over the page's words and drawn shapes; [`page_shapes`] reads
//! the shapes from a page's content, [`raster::shapes`] from a picture of the page (a scan).

use pdfcraft_content::{Matrix, Pieces};
use pdfcraft_cos::{DecodeBudget, Dict, Document, Object};

mod cells;
pub mod raster;

/// A piece of text on the page, in user space.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub text: String,
    /// [x0, y0, x1, y1], y up.
    pub rect: [f64; 4],
}

/// Shapes drawn on the page, in user space: axis-aligned rectangle paths and horizontal segments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shapes {
    pub boxes: Vec<[f64; 4]>,
    pub rules: Vec<[f64; 4]>,
    /// Vertical segments: with the rules they make the cells of a table.
    pub verticals: Vec<[f64; 4]>,
    /// The areas filled, as they are painted over each other.
    pub fills: Vec<([f64; 4], Tone)>,
    /// Small circles, as the rectangles around them: the buttons of a printed choice.
    pub circles: Vec<[f64; 4]>,
    /// The middles of slanted lines: an area crossed by them is struck out, or a drawing.
    pub slants: Vec<[f64; 2]>,
}

impl Shapes {
    /// Whether slanted lines cross `rect`.
    fn crossed(&self, rect: [f64; 4]) -> bool {
        let inside = |p: &&[f64; 2]| p[0] > rect[0] && p[0] < rect[2] && p[1] > rect[1] && p[1] < rect[3];
        self.slants.iter().take(MAX_DETECTION_BOXES).filter(inside).nth(1).is_some()
    }

    /// Whether `rect` is on a dark colour, or is filled with grey itself: a grey sheet far larger than it is only the
    /// form's paper.
    fn shaded(&self, rect: [f64; 4]) -> bool {
        let [x, y] = [(rect[0] + rect[2]) / 2.0, mid(rect)];
        let over = |r: &[f64; 4]| x > r[0] && x < r[2] && y > r[1] && y < r[3];
        self.fills.iter().rev().take(MAX_DETECTION_BOXES).find(|(r, _)| over(r)).is_some_and(|(r, tone)| match tone {
            Tone::Light => false,
            Tone::Grey => r[3] - r[1] <= (rect[3] - rect[1]) * 3.0,
            Tone::Dark => true,
        })
    }
}

/// What detection proposes.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Text,
    CheckBox,
    /// A signature: a line or box whose label asks for one.
    Signature,
    /// One of several circles to choose from; those of one `group` share their field and its name.
    Radio {
        group: usize,
        choice: String,
    },
    /// A row of touching cells, one character each: a text field with the comb flag and
    /// `cells` as its character limit.
    Comb {
        cells: usize,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub kind: Kind,
    pub rect: [f64; 4],
    /// From the nearby label, made a valid field name.
    pub name: String,
}

/// The most points a subpath may have and still be read as a rectangle: its four corners plus
/// points along its sides (#2942: a cell drawn with a midpoint on each vertical side).
const MAX_RECT_POINTS: usize = 16;

/// Maximum rectangle inputs examined for combs and boxes, and maximum combined drawn/existing
/// rectangle inputs examined for check-box labels. Count inputs before filtering or deduplication:
/// repeated or irrelevant rectangles must not defeat the bound on pairwise comparisons.
pub const MAX_DETECTION_BOXES: usize = 2000;

/// The tallest word that can be a label, in points.
const MAX_LABEL_HEIGHT: f64 = 40.0;

/// Graphics states saved (`q`) and kept at once while detecting; deeper saves are counted, not kept.
const MAX_SAVES: usize = 256;

/// The graphics states a page saves (`q`) as detection follows its matrix: at most [`MAX_SAVES`]
/// kept, deeper ones counted so each `Q` still closes its own. Of those not kept: the matrix when
/// the first was made, which closing the last restores; the shallowest a `cm` changed the matrix
/// in; and whether a `Q` has closed that one, so the matrix isn't known until the last closes.
struct Saves {
    kept: Vec<Matrix>,
    lost: usize,
    lost_base: Matrix,
    moved_at: usize,
    unknown: bool,
}

impl Default for Saves {
    fn default() -> Self {
        Saves { kept: Vec::new(), lost: 0, lost_base: Matrix::IDENTITY, moved_at: usize::MAX, unknown: false }
    }
}

impl Saves {
    fn save(&mut self, ctm: Matrix) {
        if self.kept.len() < MAX_SAVES && self.lost == 0 {
            self.kept.push(ctm);
        } else {
            if self.lost == 0 {
                self.lost_base = ctm;
            }
            self.lost = self.lost.saturating_add(1);
        }
    }

    fn restore(&mut self, ctm: &mut Matrix) {
        if self.lost == 0 {
            *ctm = self.kept.pop().unwrap_or(*ctm);
            return;
        }
        self.lost -= 1;
        if self.lost == 0 {
            (*ctm, self.moved_at, self.unknown) = (self.lost_base, usize::MAX, false);
        } else if self.lost < self.moved_at {
            self.unknown = true;
        }
    }

    /// A `cm` changed the matrix at the current depth.
    fn moved(&mut self) {
        if self.lost > 0 {
            self.moved_at = self.moved_at.min(self.lost);
        }
    }
}

/// The rectangles and horizontal segments a page draws (stroked or filled), in user space.
#[derive(Default)]
struct DetectionPath {
    points: Vec<[f64; 2]>,
    rules: Vec<[f64; 4]>,
    verticals: Vec<[f64; 4]>,
    /// Where each curve starts and ends.
    curves: Vec<[[f64; 2]; 2]>,
    /// It has a straight line that is neither level nor upright.
    slanted: bool,
    slants: Vec<[f64; 2]>,
    complex: bool,
    closed: bool,
}

impl DetectionPath {
    fn finish(&mut self, paths: &mut Vec<Self>) {
        let path = std::mem::take(self);
        if !path.rules.is_empty()
            || !path.verticals.is_empty()
            || !path.curves.is_empty()
            || path.slanted
            || (!path.complex && path.points.len() >= 4)
        {
            paths.push(path);
        }
    }

    /// A straight line from `a` to `b`.
    fn line(&mut self, a: [f64; 2], b: [f64; 2]) {
        // Continuing after closepath is not a single four-edge rectangle.
        if self.closed {
            self.complex = true;
        }
        if !self.complex {
            if self.points.len() > MAX_RECT_POINTS {
                self.complex = true;
            } else {
                if self.points.is_empty() {
                    self.points.push(a);
                }
                self.points.push(b);
            }
        }
        let (across, up) = ((a[0] - b[0]).abs(), (a[1] - b[1]).abs());
        if up < 0.5 && across > 1.0 {
            self.rules.push([a[0].min(b[0]), a[1], a[0].max(b[0]), a[1]]);
        } else if across < 0.5 && up > 1.0 {
            self.verticals.push([a[0], a[1].min(b[1]), a[0], a[1].max(b[1])]);
        } else if up > 1.0 && across > 1.0 {
            self.slanted = true;
            self.slants.push([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
        }
    }

    /// The rectangle around the curves' ends, and the longest side a curve has.
    fn curved_bounds(&self) -> ([f64; 4], f64) {
        let mut r = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        let mut longest = 0.0f64;
        for [a, b] in &self.curves {
            for p in [a, b] {
                r = [r[0].min(p[0]), r[1].min(p[1]), r[2].max(p[0]), r[3].max(p[1])];
            }
            longest = longest.max((a[0] - b[0]).abs()).max((a[1] - b[1]).abs());
        }
        (r, longest)
    }

    /// The rectangle, when this is one with rounded corners.
    fn rounded(&self) -> Option<[f64; 4]> {
        let sides = self.rules.len() + self.verticals.len();
        if self.slanted || !(4..=8).contains(&self.curves.len()) || !(2..=8).contains(&sides) || self.rules.is_empty() {
            return None;
        }
        let (r, corner) = self.curved_bounds();
        let on_side = |l: &[f64; 4]| {
            let near = |a: f64, b: f64| (a - b).abs() < 0.75;
            (l[1] == l[3] && (near(l[1], r[1]) || near(l[1], r[3]))) || (l[0] == l[2] && (near(l[0], r[0]) || near(l[0], r[2])))
        };
        let small = corner <= 12.0 && corner <= (r[2] - r[0]).min(r[3] - r[1]) * 0.5 + 0.1;
        (small && self.rules.iter().chain(&self.verticals).all(on_side)).then_some(r)
    }

    /// The rectangle around a small circle or a lying oval.
    fn circle(&self) -> Option<[f64; 4]> {
        if self.slanted || !self.rules.is_empty() || !self.verticals.is_empty() || !(2..=8).contains(&self.curves.len()) {
            return None;
        }
        let (first, last) = (self.curves.first()?, self.curves.last()?);
        let closed = (first[0][0] - last[1][0]).abs() < 0.5 && (first[0][1] - last[1][1]).abs() < 0.5;
        let r = self.curved_bounds().0;
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        // Two half circles have their ends on one line: too little to tell a circle by. Some forms print ovals.
        let round = (5.0..=16.0).contains(&h) && w > h - 1.0 && w <= h * 2.6;
        let evenly = self.curves.iter().all(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]) > h * 0.35);
        (closed && round && evenly).then_some(r)
    }

    fn rectangle(&self, implicitly_closed: bool) -> Option<[f64; 4]> {
        if self.complex {
            return None;
        }
        if self.points.iter().flatten().any(|v| !v.is_finite()) {
            return None;
        }
        let near = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6;
        let mut points = self.points.clone();
        let repeated_end = points.len() > 1 && near(points[0], *points.last()?);
        if repeated_end {
            points.pop();
        }
        if !(self.closed || implicitly_closed || repeated_end) {
            return None;
        }
        // A point on a straight side, between its neighbours, doesn't change the shape: drop it,
        // so a cell drawn with a midpoint on a side is the rectangle it looks like (#2942). A
        // point that turns back along the side is not between its neighbours and stays, so a
        // path that doubles back is still not a rectangle.
        let between = |a: f64, m: f64, b: f64| a.min(b) - 1e-6 <= m && m <= a.max(b) + 1e-6;
        let mut i = 0;
        while points.len() > 4 && i < points.len() {
            let n = points.len();
            let (Some(&a), Some(&m), Some(&b)) = (points.get((i + n - 1) % n), points.get(i), points.get((i + 1) % n)) else { break };
            let on_row = (a[1] - m[1]).abs() < 1e-6 && (m[1] - b[1]).abs() < 1e-6 && between(a[0], m[0], b[0]);
            let on_column = (a[0] - m[0]).abs() < 1e-6 && (m[0] - b[0]).abs() < 1e-6 && between(a[1], m[1], b[1]);
            if on_row || on_column {
                points.remove(i);
                i = 0;
            } else {
                i += 1;
            }
        }
        if points.len() != 4 {
            return None;
        }
        let mut horizontal = [false; 4];
        for i in 0..4 {
            let (a, b) = (points[i], points[(i + 1) % 4]);
            let h = (a[1] - b[1]).abs() < 1e-6;
            let v = (a[0] - b[0]).abs() < 1e-6;
            if h == v {
                return None; // Diagonal or zero-length edge.
            }
            horizontal[i] = h;
        }
        if (0..4).any(|i| horizontal[i] == horizontal[(i + 1) % 4]) {
            return None;
        }
        Some([
            points.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min),
            points.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max),
            points.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max),
        ])
    }
}

/// The shapes page `page`'s content draws, its streams decoded within one page's allowance
/// ([`DecodeBudget::page`]), however often `/Contents` lists the same stream.
pub fn page_shapes(doc: &Document, page: usize) -> Shapes {
    shapes_within(doc, page, &mut DecodeBudget::page())
}

/// [`page_shapes`], decoding against `budget`: a stream `/Contents` lists again is charged again,
/// and one past what is left reads as empty.
pub(crate) fn shapes_within(doc: &Document, page: usize, budget: &mut DecodeBudget) -> Shapes {
    let Some(p) = pdfcraft_model::pages(doc).into_iter().nth(page) else { return Shapes::default() };
    let list: Vec<Object> = match p.dict.get(b"Contents").map(|c| doc.resolve(c)) {
        Some(c) => match &*c {
            Object::Array(a) => a.clone(),
            Object::Stream(_) => vec![p.dict.get(b"Contents").cloned().unwrap_or(Object::Null)],
            _ => Vec::new(),
        },
        None => Vec::new(),
    };
    let mut pieces = Vec::new();
    for o in list {
        if let Object::Stream(s) = &*doc.resolve(&o) {
            pieces.push(budget.decode(s).unwrap_or_default());
        }
    }
    let joined = Pieces::join(&pieces);
    drop(pieces);
    let mut reader = ShapeReader { doc, budget, forms: 0, out: Shapes::default() };
    let resources = p.dict.get(b"Resources").map(|r| doc.resolve(r)).and_then(|r| r.as_dict().cloned()).unwrap_or_default();
    let paint = Paint { fill: Fill::BLACK, stroke: Fill::BLACK, opaque: true };
    reader.read(joined.data(), &resources, Matrix::IDENTITY, paint, 0);
    reader.out
}

/// The most form XObjects one page is followed into, and how deep in each other.
const MAX_FORMS: usize = 2000;
const MAX_FORM_DEPTH: usize = 6;

/// How an area is filled. Forms print what is not to be filled in on grey, and headings on a dark colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Light,
    Grey,
    Dark,
}

/// What a page fills with, as far as detection asks: whether nothing is written on it, and whether its space counts ink,
/// so that more of it is darker.
#[derive(Clone, Copy)]
struct Fill {
    tone: Tone,
    white: bool,
    ink: bool,
}

impl Fill {
    const BLACK: Fill = Fill { tone: Tone::Dark, white: false, ink: false };

    /// The colour `parts` of the current space. Grey is where a form asks for nothing; a light tint of another colour can
    /// be where it does.
    fn set(&mut self, parts: &[f64]) {
        let [r, g, b] = match parts {
            [v] if self.ink => [1.0 - v; 3],
            [v] => [*v; 3],
            [r, g, b] => [*r, *g, *b],
            [c, m, y, k] => [c, m, y].map(|v| (1.0 - v) * (1.0 - k)),
            _ => [1.0; 3],
        };
        let (low, high) = (r.min(g).min(b), r.max(g).max(b));
        let light = 0.3 * r + 0.59 * g + 0.11 * b;
        self.tone = match light {
            ..0.45 => Tone::Dark,
            ..0.975 if high - low < 0.06 => Tone::Grey,
            _ => Tone::Light,
        };
        self.white = low > 0.98;
    }
}

/// What a page paints with: its two colours, and whether its fills hide what is under them.
#[derive(Clone, Copy)]
struct Paint {
    fill: Fill,
    stroke: Fill,
    opaque: bool,
}

/// Reads the shapes of a page's content, and of the forms it draws.
struct ShapeReader<'a> {
    doc: &'a Document,
    budget: &'a mut DecodeBudget,
    forms: usize,
    out: Shapes,
}

/// The path being built.
#[derive(Default)]
struct Building {
    boxes: Vec<[f64; 4]>,
    subpaths: Vec<DetectionPath>,
    path: DetectionPath,
    cur: Option<[f64; 2]>,
}

impl ShapeReader<'_> {
    fn read(&mut self, content: &[u8], resources: &Dict, start: Matrix, paint: Paint, depth: usize) {
        let mut ctm = start;
        let mut saves = Saves::default();
        let mut paint = paint;
        let mut paints: Vec<Paint> = Vec::new();
        let mut building = Building::default();
        // An operator at a time: dense content (`n n n …`) parsed whole holds about 80 bytes for each
        // byte it decoded.
        for op in pdfcraft_content::ops(content) {
            match op.op.as_slice() {
                b"q" => {
                    if saves.lost == 0 && paints.len() < MAX_SAVES {
                        paints.push(paint);
                    }
                    saves.save(ctm);
                }
                b"Q" => {
                    if saves.lost == 0 {
                        paint = paints.pop().unwrap_or(paint);
                    }
                    saves.restore(&mut ctm);
                }
                b"cm" => {
                    if let Some(m) = op.nums::<6>() {
                        ctm = Matrix(m).then(&ctm);
                        saves.moved();
                    }
                }
                b"Do" if !saves.unknown => {
                    if let Some(name) = op.name(0) {
                        self.form(resources, name, ctm, paint, depth);
                    }
                }
                // Painted where the matrix isn't known: dropped, as `n` drops a path.
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" if saves.unknown => building = Building::default(),
                b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => building.paint(&op, paint, &mut self.out),
                b"n" => building = Building::default(),
                _ => {
                    self.colour(&op, resources, &mut paint);
                    building.step(&op, &ctm);
                }
            }
        }
    }

    /// An operator that sets what is painted with.
    fn colour(&self, op: &pdfcraft_content::Op, resources: &Dict, paint: &mut Paint) {
        let name = op.op.as_slice();
        let side = if name.first().is_some_and(u8::is_ascii_uppercase) { &mut paint.stroke } else { &mut paint.fill };
        match name {
            b"g" | b"rg" | b"k" | b"sc" | b"scn" | b"G" | b"RG" | b"K" | b"SC" | b"SCN" => {
                side.ink &= matches!(name, b"sc" | b"scn" | b"SC" | b"SCN");
                let parts: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).take(5).collect();
                side.set(&parts);
            }
            b"cs" | b"CS" => *side = Fill { ink: op.name(0).is_some_and(|name| self.counts_ink(resources, name)), ..Fill::BLACK },
            b"gs" => {
                let states = resources.get(b"ExtGState").map(|g| self.doc.resolve(g));
                let state = states.as_ref().and_then(|g| g.as_dict()?.get(op.name(0)?)).map(|g| self.doc.resolve(g));
                if let Some(alpha) = state.as_ref().and_then(|g| self.doc.resolve(g.as_dict()?.get(b"ca")?).as_f64()) {
                    paint.opaque = alpha > 0.95;
                }
            }
            _ => {}
        }
    }

    /// Whether colour space `name` counts ink (a spot colour), so that 1 is its full colour and not white.
    fn counts_ink(&self, resources: &Dict, name: &[u8]) -> bool {
        let spaces = resources.get(b"ColorSpace").map(|c| self.doc.resolve(c));
        let space = spaces.as_ref().and_then(|c| c.as_dict()?.get(name)).map(|c| self.doc.resolve(c));
        let kind = space.as_ref().and_then(|c| c.as_array()?.first()).map(|k| self.doc.resolve(k));
        kind.is_some_and(|k| matches!(k.as_name(), Some(b"Separation" | b"DeviceN")))
    }

    /// The shapes of form XObject `name`, drawn with `ctm`.
    fn form(&mut self, resources: &Dict, name: &[u8], ctm: Matrix, paint: Paint, depth: usize) {
        if depth >= MAX_FORM_DEPTH || self.forms >= MAX_FORMS {
            return;
        }
        let objects = resources.get(b"XObject").map(|x| self.doc.resolve(x));
        let Some(object) = objects.as_ref().and_then(|x| x.as_dict()?.get(name)).map(|x| self.doc.resolve(x)) else { return };
        let Object::Stream(stream) = &*object else { return };
        if stream.dict.name(b"Subtype") != Some(b"Form") {
            return;
        }
        self.forms += 1;
        let numbers = stream.dict.get(b"Matrix").map(|m| self.doc.resolve(m));
        let numbers: Vec<f64> =
            numbers.as_ref().and_then(|m| m.as_array()).map(|m| m.iter().filter_map(|v| self.doc.resolve(v).as_f64()).collect()).unwrap_or_default();
        let matrix = <[f64; 6]>::try_from(numbers).map_or(ctm, |m| Matrix(m).then(&ctm));
        let own = stream.dict.get(b"Resources").map(|r| self.doc.resolve(r)).and_then(|r| r.as_dict().cloned());
        let Ok(content) = self.budget.decode(stream) else { return };
        self.read(&content, own.as_ref().unwrap_or(resources), matrix, paint, depth + 1);
    }
}

impl Building {
    /// A path construction operator.
    fn step(&mut self, op: &pdfcraft_content::Op, ctm: &Matrix) {
        match op.op.as_slice() {
            b"re" => {
                self.path.finish(&mut self.subpaths);
                if let Some([x, y, w, h]) = op.nums::<4>() {
                    self.boxes.push(ctm.bbox([x.min(x + w), y.min(y + h), x.max(x + w), y.max(y + h)]));
                    let (x, y) = ctm.apply(x, y);
                    self.cur = Some([x, y]);
                    self.path.complex = true;
                    self.path.points.push([x, y]);
                }
            }
            b"m" => {
                self.path.finish(&mut self.subpaths);
                self.cur = op.nums::<2>().map(|[x, y]| {
                    let (a, b) = ctm.apply(x, y);
                    [a, b]
                });
                if let Some(p) = self.cur {
                    self.path.points.push(p);
                }
            }
            b"l" => {
                if let (Some(a), Some([x, y])) = (self.cur, op.nums::<2>()) {
                    let (bx, by) = ctm.apply(x, y);
                    self.path.line(a, [bx, by]);
                    self.cur = Some([bx, by]);
                }
            }
            b"c" | b"v" | b"y" => {
                let end = if op.op.as_slice() == b"c" { op.nums::<6>().map(|v| [v[4], v[5]]) } else { op.nums::<4>().map(|v| [v[2], v[3]]) };
                if let Some([x, y]) = end {
                    let (x, y) = ctm.apply(x, y);
                    if let Some(from) = self.cur {
                        self.path.curves.push([from, [x, y]]);
                    }
                    self.cur = Some([x, y]);
                }
                self.path.complex = true;
            }
            b"h" => {
                self.path.closed = true;
                self.cur = self.path.points.first().copied().or(self.cur);
            }
            _ => {}
        }
    }

    /// The path is painted by `op`.
    fn paint(&mut self, op: &pdfcraft_content::Op, paint: Paint, out: &mut Shapes) {
        let Self { mut boxes, mut subpaths, mut path, .. } = std::mem::take(self);
        if matches!(op.op.as_slice(), b"s" | b"b" | b"b*") {
            path.closed = true;
        }
        path.finish(&mut subpaths);
        let filled = !matches!(op.op.as_slice(), b"S" | b"s");
        let stroked = !matches!(op.op.as_slice(), b"f" | b"F" | b"f*");
        // White on paper, or a veil over what is there, draws no line and no box.
        let drawn = (stroked && !paint.stroke.white) || (filled && paint.opaque && !paint.fill.white);
        let (mut rules, mut verticals) = (Vec::new(), Vec::new());
        for mut subpath in subpaths {
            if drawn {
                out.slants.append(&mut subpath.slants);
            }
            if let Some(rect) = subpath.rectangle(filled).or_else(|| subpath.rounded()) {
                boxes.push(rect);
            } else if let Some(rect) = subpath.circle() {
                if drawn {
                    out.circles.push(rect);
                }
            } else if drawn {
                rules.extend(subpath.rules);
                verticals.extend(subpath.verticals);
            }
        }
        for r in boxes {
            let (w, h) = (r[2] - r[0], r[3] - r[1]);
            // A very flat filled rectangle is a rule, a very narrow one a vertical line.
            if (h < 1.5 && w > 1.0 || w < 1.5 && h > 1.0) && !drawn {
                continue;
            }
            if h < 1.5 && w > 1.0 {
                out.rules.push([r[0], (r[1] + r[3]) / 2.0, r[2], (r[1] + r[3]) / 2.0]);
            } else if w < 1.5 && h > 1.0 {
                out.verticals.push([(r[0] + r[2]) / 2.0, r[1], (r[0] + r[2]) / 2.0, r[3]]);
            } else {
                out.boxes.push(r);
                if filled && paint.opaque {
                    out.fills.push((r, paint.fill.tone));
                }
            }
        }
        out.rules.append(&mut rules);
        out.verticals.append(&mut verticals);
    }
}

fn mid(r: [f64; 4]) -> f64 {
    (r[1] + r[3]) / 2.0
}

/// A label's words made into a field name: letters, digits and spaces, no trailing colon.
fn clean(label: &str) -> String {
    let s: String = label.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '/' { c } else { ' ' }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.chars().take(40).collect::<String>().trim().to_string()
}

/// Whether `text` starts, past digits and signs, with a letter of a right-to-left script: Hebrew, Arabic and
/// their presentation forms, Syriac, Thaana, NKo.
fn right_to_left(text: &str) -> bool {
    text.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'))
}

/// The words right of `rect` on its line, back to a wide gap, when the nearest is right-to-left: there a
/// label comes before its blank on the right (#4714).
fn right_label(words: &[Word], rect: [f64; 4], same_line: impl Fn(&Word) -> bool) -> Option<String> {
    let mut right: Vec<&Word> = words.iter().filter(|w| same_line(w) && w.rect[0] >= rect[2] - 1.0 && w.rect[0] - rect[2] < 250.0).collect();
    right.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    // A colon or dash of its own may stand between.
    if !right.iter().find(|w| w.text.chars().any(char::is_alphanumeric)).is_some_and(|w| right_to_left(&w.text)) {
        return None;
    }
    let mut picked: Vec<&str> = Vec::new();
    let mut x = rect[2];
    for w in right {
        if (w.rect[0] - x > 24.0 && !picked.is_empty()) || w.text.chars().all(|c| c == '_') {
            break;
        }
        picked.push(w.text.as_str());
        x = w.rect[2];
    }
    // The line reads from its right end.
    picked.reverse();
    Some(clean(&picked.join(" "))).filter(|l| !l.is_empty())
}

/// The label for a text field at `rect`: the words to its left on the same line (to its right in a
/// right-to-left script), else the words just above it.
fn label_for(words: &[Word], rect: [f64; 4]) -> String {
    let h = (rect[3] - rect[1]).max(8.0);
    let same_line = |w: &Word| (mid(w.rect) - mid(rect)).abs() < h.max(10.0) * 0.7;
    if let Some(label) = right_label(words, rect, same_line) {
        return label;
    }
    let mut left: Vec<&Word> = words.iter().filter(|w| same_line(w) && w.rect[2] <= rect[0] + 1.0 && rect[0] - w.rect[2] < 250.0).collect();
    left.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    // The words that end nearest the field, back to a wide gap.
    let mut picked: Vec<&str> = Vec::new();
    let mut x = rect[0];
    for w in left.iter().rev() {
        if x - w.rect[2] > 24.0 && !picked.is_empty() {
            break;
        }
        if w.text.chars().all(|c| c == '_') {
            break;
        }
        picked.insert(0, w.text.as_str());
        x = w.rect[0];
    }
    let l = clean(&picked.join(" "));
    if !l.is_empty() {
        return l;
    }
    // Above: the nearest line of words over the field's left part.
    let above: Vec<&Word> = words
        .iter()
        .filter(|w| w.rect[1] >= rect[3] - 1.0 && w.rect[1] - rect[3] < 24.0 && w.rect[0] < rect[2] && w.rect[2] > rect[0] - 4.0)
        .collect();
    let Some(line) = above.iter().map(|w| mid(w.rect)).min_by(f64::total_cmp) else { return String::new() };
    let mut on: Vec<&&Word> = above.iter().filter(|w| (mid(w.rect) - line).abs() < 3.0).collect();
    on.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    clean(&on.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" "))
}

/// Sort items into reading order: top to bottom (rows within 8 pt of the row's first), left to right.
fn sort_reading_order<T>(mut items: Vec<T>, rect_of: impl Fn(&T) -> [f64; 4]) -> Vec<T> {
    items.sort_by(|a, b| mid(rect_of(b)).total_cmp(&mid(rect_of(a))));
    let mut rows = Vec::with_capacity(items.len());
    let (mut row, mut start) = (0usize, f64::INFINITY);
    for item in &items {
        if start - mid(rect_of(item)) > 8.0 {
            row += 1;
            start = mid(rect_of(item));
        }
        rows.push(row);
    }
    let mut keyed: Vec<(usize, T)> = rows.into_iter().zip(items).collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(rect_of(&a.1)[0].total_cmp(&rect_of(&b.1)[0])));
    keyed.into_iter().map(|(_, item)| item).collect()
}

/// The label for a check box at `rect`: the nearer unclaimed phrase on the same line (to its
/// right or to its left), without crossing or stealing a phrase that sits closer to an adjacent
/// check box on the line.
fn checkbox_label(words: &[Word], rect: [f64; 4], boxes: &[[f64; 4]], used: &mut std::collections::HashSet<usize>) -> String {
    let h = (rect[3] - rect[1]).max(8.0);
    let same_line_word = |r: [f64; 4]| (mid(r) - mid(rect)).abs() < h.max(10.0) * 0.7;
    let same_line_box = |b: [f64; 4]| {
        #[cfg(test)]
        work_bound_tests::record_comparison();
        (mid(b) - mid(rect)).abs() < h.max(b[3] - b[1]).max(10.0) * 0.7
    };
    let has_content = |w: &Word| !clean(&w.text).is_empty();
    let prev_box_x2 =
        boxes.iter().copied().filter(|b| *b != rect && same_line_box(*b) && b[2] <= rect[0] + 1.0).map(|b| b[2]).fold(f64::NEG_INFINITY, f64::max);
    let next_box_x0 =
        boxes.iter().copied().filter(|b| *b != rect && same_line_box(*b) && b[0] >= rect[2] - 1.0).map(|b| b[0]).fold(f64::INFINITY, f64::min);

    let mut left_words: Vec<(usize, &Word)> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !used.contains(i) && same_line_word(w.rect) && w.rect[2] <= rect[0] + 1.0 && rect[0] - w.rect[2] < 200.0 && w.rect[0] >= prev_box_x2 - 1.0
        })
        .collect();
    left_words.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    let mut left_picked: Vec<(usize, &Word)> = Vec::new();
    let mut x = rect[0];
    let mut has_word = false;
    for (i, w) in left_words.into_iter().rev() {
        if x - w.rect[2] > 24.0 || w.text.chars().all(|c| c == '_') || (has_word && w.text.trim_end().ends_with(':')) {
            break;
        }
        has_word |= has_content(w);
        left_picked.push((i, w));
        x = w.rect[0];
    }
    left_picked.reverse();
    let left_candidate = match (left_picked.iter().find(|(_, w)| has_content(w)), left_picked.iter().rev().find(|(_, w)| has_content(w))) {
        (Some((_, first)), Some((_, last))) => {
            let text = clean(&left_picked.iter().map(|(_, w)| w.text.as_str()).collect::<Vec<_>>().join(" "));
            let gap = (rect[0] - last.rect[2]).max(0.0);
            let prev_gap = (first.rect[0] - prev_box_x2).max(0.0);
            let colon = left_picked.last().is_some_and(|(_, w)| w.text.trim_end().ends_with(':')) || last.text.trim_end().ends_with(':');
            (!text.is_empty() && gap <= prev_gap).then_some((text, gap, colon, left_picked))
        }
        _ => None,
    };

    let mut right_words: Vec<(usize, &Word)> = words
        .iter()
        .enumerate()
        .filter(|(i, w)| {
            !used.contains(i) && same_line_word(w.rect) && w.rect[0] >= rect[2] - 1.0 && w.rect[0] - rect[2] < 200.0 && w.rect[2] <= next_box_x0 + 1.0
        })
        .collect();
    right_words.sort_by(|a, b| a.1.rect[0].total_cmp(&b.1.rect[0]));
    let mut right_picked: Vec<(usize, &Word)> = Vec::new();
    let mut x = rect[2];
    let mut has_word = false;
    for (i, w) in right_words {
        if w.rect[0] - x > 24.0 || w.text.chars().all(|c| c == '_') || (has_word && (next_box_x0 - w.rect[2]).max(0.0) < w.rect[0] - x) {
            break;
        }
        has_word |= has_content(w);
        right_picked.push((i, w));
        x = w.rect[2];
    }
    let right_candidate = match (right_picked.iter().find(|(_, w)| has_content(w)), right_picked.iter().rev().find(|(_, w)| has_content(w))) {
        (Some((_, first)), Some((_, last))) => {
            let text = clean(&right_picked.iter().map(|(_, w)| w.text.as_str()).collect::<Vec<_>>().join(" "));
            let gap = (first.rect[0] - rect[2]).max(0.0);
            let next_gap = (next_box_x0 - last.rect[2]).max(0.0);
            (!text.is_empty() && gap <= next_gap).then_some((text, gap, next_gap, right_picked))
        }
        _ => None,
    };

    let chosen = match (left_candidate, right_candidate) {
        (Some((lt, l_gap, colon, l_words)), Some((rt, r_gap, next_gap, r_words))) => {
            let pick_left = !colon && (l_gap < r_gap || (next_gap <= 24.0 && l_gap <= r_gap));
            if pick_left { Some((lt, l_words)) } else { Some((rt, r_words)) }
        }
        (Some((lt, _, _, l_words)), None) => Some((lt, l_words)),
        (None, Some((rt, _, _, r_words))) => Some((rt, r_words)),
        (None, None) => None,
    };
    if let Some((text, picked)) = chosen {
        for (i, _) in picked {
            used.insert(i);
        }
        text
    } else {
        String::new()
    }
}

/// Whether `text` is a printed box to tick, `Some(true)` for a circle.
pub fn printed_box(text: &str) -> Option<bool> {
    let mut chars = text.trim().chars();
    match (chars.next(), chars.next()) {
        (Some('\u{2610}' | '\u{25A1}' | '\u{274F}' | '\u{2750}' | '\u{2751}' | '\u{2752}' | '\u{25FB}' | '\u{2B1C}'), None) => Some(false),
        (Some('\u{25CB}' | '\u{25EF}' | '\u{2B58}' | '\u{274D}'), None) => Some(true),
        _ => None,
    }
}

/// The square in the middle of a printed box's glyph.
fn glyph_square(r: [f64; 4]) -> [f64; 4] {
    let (x, y, half) = ((r[0] + r[2]) / 2.0, mid(r), ((r[2] - r[0]).min(r[3] - r[1]) / 2.0).max(3.0));
    [x - half, y - half, x + half, y + half]
}

/// Whether a number or a word is printed in square `r`, which then marks a line of the form and is not to be ticked.
fn numbered(labels: &[Word], r: [f64; 4]) -> bool {
    labels.iter().any(|w| {
        let m = [(w.rect[0] + w.rect[2]) / 2.0, mid(w.rect)];
        let within = m[0] > r[0] && m[0] < r[2] && m[1] > r[1] && m[1] < r[3];
        within && (w.text.chars().any(|c| c.is_ascii_digit()) || w.text.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
    })
}

/// A blank or a line whose label asks for a signature is a signature field.
fn line_kind(label: &str) -> Kind {
    let label = label.to_lowercase();
    let asks = ["signature", "sign here", "unterschrift", "nënshkrimi", "handtekening", "assinatura"];
    if label.chars().count() <= 60 && asks.iter().any(|a| label.contains(a)) { Kind::Signature } else { Kind::Text }
}

/// The label of a field on the line at `y`: like [`label_for`], but one printed right under the line, where signatures
/// and addresses have theirs, comes before one above it.
fn line_label(words: &[Word], rect: [f64; 4], y: f64) -> String {
    let same_line = |w: &Word| (mid(w.rect) - mid(rect)).abs() < 11.0 && w.rect[2] <= rect[0] + 1.0 && rect[0] - w.rect[2] < 24.0;
    if words.iter().any(|w| same_line(w) && !clean(&w.text).is_empty()) {
        return label_for(words, rect);
    }
    let under = |w: &&Word| w.rect[3] <= y + 2.0 && y - w.rect[3] <= 6.0 && w.rect[0] >= rect[0] - 4.0 && w.rect[0] < rect[2];
    let mut below: Vec<&Word> = words.iter().filter(under).collect();
    below.sort_by(|a, b| a.rect[0].total_cmp(&b.rect[0]));
    let mut picked: Vec<&str> = Vec::new();
    let mut x = f64::INFINITY;
    for w in below {
        if w.rect[0] - x > 24.0 {
            break;
        }
        picked.push(w.text.as_str());
        x = w.rect[2];
    }
    let label = clean(&picked.join(" "));
    if label.is_empty() { label_for(words, rect) } else { label }
}

/// The printed circles as fields: those that stand together, in a row or under each other, are the buttons of one
/// choice, and one alone is ticked like a square.
fn choices(
    labels: &[Word],
    printed: impl Iterator<Item = [f64; 4]>,
    squares: &[[f64; 4]],
    used: &mut std::collections::HashSet<usize>,
) -> Vec<(Kind, [f64; 4], String)> {
    let mut circles: Vec<[f64; 4]> = Vec::new();
    for r in printed.take(MAX_CIRCLES) {
        if !circles.iter().any(|c| rectangles_overlap(*c, r)) && !numbered(labels, r) {
            circles.push(r);
        }
    }
    let circles = sort_reading_order(circles, |r| *r);
    let all: Vec<[f64; 4]> = circles.iter().chain(squares).copied().collect();
    let names: Vec<String> = circles.iter().map(|r| checkbox_label(labels, *r, &all, used)).collect();
    let groups = together(&circles);
    let mut out = Vec::new();
    for (i, (r, name)) in circles.iter().zip(names).enumerate() {
        let group = groups.get(i).copied().unwrap_or(i);
        let members = groups.iter().filter(|g| **g == group).count();
        // A circle no words stand by is a drawing.
        if members < 2 && !name.is_empty() {
            out.push((Kind::CheckBox, *r, name));
        } else if members >= 2 {
            let first = circles.get(group).copied().unwrap_or(*r);
            let place = groups.iter().take(i).filter(|g| **g == group).count() + 1;
            let twin = out.iter().any(|(k, _, _)| matches!(k, Kind::Radio { group: g, choice } if *g == group && *choice == name));
            let choice = if name.is_empty() || twin { format!("{name} {place}").trim().to_string() } else { name };
            out.push((Kind::Radio { group, choice }, *r, question(labels, first)));
        }
    }
    out
}

/// The most circles looked at on a page.
const MAX_CIRCLES: usize = 500;

/// For each circle, in reading order, the first one of its choice.
fn together(circles: &[[f64; 4]]) -> Vec<usize> {
    let mut group: Vec<usize> = (0..circles.len()).collect();
    let row = |a: &[f64; 4], b: &[f64; 4]| (mid(*a) - mid(*b)).abs() < 3.0;
    // Along a row: a gap much wider than the one before starts another question.
    let (mut start, mut narrow) = (0usize, f64::INFINITY);
    for (i, pair) in circles.windows(2).enumerate() {
        let [a, b] = pair else { continue };
        let gap = b[0] - a[2];
        let next_gap = circles.get(i + 2).filter(|c| row(b, c)).map_or(f64::INFINITY, |c| c[0] - b[2]);
        if row(a, b) && gap < 180.0 && gap < narrow * 2.5 && (narrow.is_finite() || gap < next_gap * 2.5) {
            narrow = narrow.min(gap);
            if let Some(g) = group.get_mut(i + 1) {
                *g = start;
            }
        } else {
            (start, narrow) = (i + 1, f64::INFINITY);
        }
    }
    // Down a column: circles alone on their rows, one line under another.
    for i in 1..circles.len() {
        let alone = |n: usize| circles.get(n).is_some_and(|r| circles.iter().enumerate().all(|(m, o)| m == n || !row(r, o)));
        if let (Some(a), Some(b)) = (circles.get(i - 1), circles.get(i))
            && alone(i - 1)
            && alone(i)
            && (a[0] - b[0]).abs() < 2.0
            && a[1] - b[3] < 14.0
            && let Some(first) = group.get(i - 1).copied()
            && let Some(g) = group.get_mut(i)
        {
            *g = first;
        }
    }
    group
}

/// What the choice that starts with circle `r` asks: the words before it on its line, or over it.
fn question(labels: &[Word], r: [f64; 4]) -> String {
    let before: Vec<Word> = labels.iter().filter(|w| w.rect[2] <= r[0] + 1.0 || w.rect[1] >= r[3] - 1.0).cloned().collect();
    // The number of a line says nothing.
    Some(label_for(&before, r)).filter(|l| l.chars().filter(|c| c.is_alphabetic()).count() >= 2).unwrap_or_default()
}

/// Rows of two or more touching cells of one size, as (the row's rect, cell count). Two is
/// enough: dates split into day and month groups of two cells. Cells are square or taller
/// than wide; an empty table of wider cells is not a comb.
fn combs(boxes: &[[f64; 4]]) -> Vec<([f64; 4], usize)> {
    // A repeated box adds nothing to a row, but every repeat would be searched against every cell.
    let mut seen = std::collections::HashSet::new();
    let cells: Vec<[f64; 4]> = boxes
        .iter()
        .copied()
        .filter(|r| {
            let (w, h) = (r[2] - r[0], r[3] - r[1]);
            (5.0..=30.0).contains(&w) && (8.0..=40.0).contains(&h) && w <= h * 1.2
        })
        .filter(|r| seen.insert(r.map(f64::to_bits)))
        .collect();
    // `b` comes right after `a` in a row: same size, its left edge on a's right edge.
    let follows = |a: &[f64; 4], b: &[f64; 4]| {
        #[cfg(test)]
        work_bound_tests::record_comparison();
        (b[0] - a[2]).abs() <= 1.0 && (b[1] - a[1]).abs() <= 0.5 && (b[3] - a[3]).abs() <= 0.5 && ((b[2] - b[0]) - (a[2] - a[0])).abs() <= 0.5
    };
    let mut out = Vec::new();
    for first in &cells {
        if cells.iter().any(|a| follows(a, first)) {
            continue;
        }
        let (mut last, mut n) = (first, 1usize);
        // Each step moves at least 4 pt right, so this ends; the bound is for safety.
        while let Some(b) = cells.iter().find(|b| follows(last, b))
            && n < cells.len()
        {
            last = b;
            n += 1;
        }
        if n >= 2 {
            out.push(([first[0], first[1], last[2], first[3]], n));
        }
    }
    out
}

/// A balanced bounding-volume tree indexes *all* existing widgets, independently of the
/// proposal/label budget. Far-away widgets can be excluded together instead of rescanning
/// the entire page for each proposal. Construction is O(n log n), with logarithmic depth.
struct WidgetIndex {
    bounds: [f64; 4],
    contents: WidgetContents,
}

enum WidgetContents {
    Leaf(Box<[[f64; 4]]>),
    Branch(Box<WidgetIndex>, Box<WidgetIndex>),
}

fn rectangles_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    #[cfg(test)]
    work_bound_tests::record_comparison();
    a[0] < b[2] - 1.0 && b[0] < a[2] - 1.0 && a[1] < b[3] - 1.0 && b[1] < a[3] - 1.0
}

impl WidgetIndex {
    fn new(rects: &[[f64; 4]]) -> Option<Self> {
        // A NaN makes the exact overlap predicate false. Infinities and inverted boxes are
        // retained: pruning uses normalized bounds, but leaves preserve original geometry.
        let mut rects: Vec<_> = rects.iter().copied().filter(|r| !r.iter().any(|x| x.is_nan())).collect();
        Self::build(&mut rects, 0)
    }

    fn build(rects: &mut [[f64; 4]], depth: usize) -> Option<Self> {
        let first = rects.first()?;
        let mut bounds = [first[0].min(first[2]), first[1].min(first[3]), first[0].max(first[2]), first[1].max(first[3])];
        for r in rects.iter().skip(1) {
            bounds = [bounds[0].min(r[0]).min(r[2]), bounds[1].min(r[1]).min(r[3]), bounds[2].max(r[0]).max(r[2]), bounds[3].max(r[1]).max(r[3])];
        }
        let contents = if rects.len() <= 8 {
            WidgetContents::Leaf(rects.to_vec().into_boxed_slice())
        } else {
            let axis = depth % 2;
            let mid = rects.len() / 2;
            rects.select_nth_unstable_by(mid, |a, b| a[axis].total_cmp(&b[axis]));
            let (left, right) = rects.split_at_mut(mid);
            WidgetContents::Branch(Box::new(Self::build(left, depth + 1)?), Box::new(Self::build(right, depth + 1)?))
        };
        Some(Self { bounds, contents })
    }

    fn overlaps(&self, rect: [f64; 4], remaining: &mut usize) -> bool {
        // Spatial indexes can degenerate on adversarial geometry. Exhaustion suppresses
        // the unverified proposal, rather than overlooking any existing widget exclusion.
        if *remaining == 0 {
            return true;
        }
        *remaining -= 1;
        #[cfg(test)]
        work_bound_tests::record_index_visit();
        if !rectangles_overlap(self.bounds, rect) {
            return false;
        }
        match &self.contents {
            WidgetContents::Leaf(rects) => rects.iter().any(|r| {
                if *remaining == 0 {
                    return true;
                }
                *remaining -= 1;
                rectangles_overlap(*r, rect)
            }),
            WidgetContents::Branch(left, right) => left.overlaps(rect, remaining) || right.overlaps(rect, remaining),
        }
    }
}

/// Propose fields for a page. `existing` are the page's widget rectangles (no candidate
/// overlaps them); names are unique against `taken`.
///
/// Box detection considers only the first [`MAX_DETECTION_BOXES`] drawn rectangles in input
/// order, and check-box labelling considers at most that many drawn/existing rectangles combined.
/// Limits apply before pairwise comb/overlap/label work, not just to accepted candidates. This
/// heuristic can return a partial set on unusually complex pages, like raster shape detection;
/// the retained candidates are still returned in reading order. Every existing widget remains
/// an overlap exclusion, even when it falls outside the label-detection budget.
pub fn detect(words: &[Word], shapes: &Shapes, existing: &[[f64; 4]], taken: &[String]) -> Vec<Candidate> {
    // Bound the comb pass too: small squares qualify as comb cells, so limiting only the new
    // check-box loop would still leave quadratic work on all of a hostile page's rectangles.
    let boxes = shapes.boxes.get(..shapes.boxes.len().min(MAX_DETECTION_BOXES)).unwrap_or_default();
    let mut out: Vec<Candidate> = Vec::new();
    let overlaps = rectangles_overlap;
    let existing_index = WidgetIndex::new(existing);
    let mut existing_work = 64 * MAX_DETECTION_BOXES;
    let mut push = |kind: Kind, rect: [f64; 4], label: String, out: &mut Vec<Candidate>| {
        if existing_index.as_ref().is_some_and(|index| index.overlaps(rect, &mut existing_work)) || out.iter().any(|c| overlaps(c.rect, rect)) {
            return;
        }
        out.push(Candidate { kind, rect, name: label });
    };
    // Text that isn't underscores (labels), and underscore runs (blanks).
    let (blanks, labels): (Vec<&Word>, Vec<&Word>) = words.iter().partition(|w| w.text.len() >= 3 && w.text.chars().all(|c| c == '_'));
    let (printed, labels): (Vec<&Word>, Vec<&Word>) = labels.into_iter().partition(|w| printed_box(&w.text).is_some());
    let printed_as = |circle: bool| printed.iter().filter(move |w| printed_box(&w.text) == Some(circle)).map(|w| glyph_square(w.rect));
    // Words taller than any label (a watermark across the page) cover what is under them, and say nothing about it.
    let labels: Vec<Word> = labels.into_iter().filter(|w| w.rect[3] - w.rect[1] <= MAX_LABEL_HEIGHT).cloned().collect();
    for b in blanks {
        let h = (b.rect[3] - b.rect[1]).max(10.0);
        let rect = [b.rect[0], b.rect[1], b.rect[2], b.rect[1] + (h * 1.4).clamp(12.0, 22.0)];
        let l = line_label(&labels, rect, b.rect[1]);
        push(line_kind(&l), rect, l, &mut out);
    }
    // Comb boxes (postcodes, dates, IBANs): one text field per row of cells, found before
    // check boxes so the cells don't each become one.
    for (rect, cells) in combs(boxes) {
        if labels.iter().any(|x| overlaps(x.rect, rect)) {
            continue;
        }
        let l = label_for(&labels, rect);
        push(Kind::Comb { cells }, rect, l, &mut out);
    }
    // Small squares: check boxes, labelled by the nearer text to their right or left.
    // `existing` contains geometry only: a small square widget of any type reserves its label.
    // Cap examined inputs, not accepted boxes, so duplicates cannot keep this pass running.
    let mut checkboxes: Vec<[f64; 4]> = Vec::new();
    for r in boxes.iter().copied().chain(printed_as(false)).chain(existing.iter().copied()).take(MAX_DETECTION_BOXES) {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        if (5.0..=20.0).contains(&w)
            && (5.0..=20.0).contains(&h)
            && (w / h - 1.0).abs() < 0.25
            && !shapes.shaded(r)
            && !shapes.crossed(r)
            && !numbered(&labels, r)
            && !out.iter().map(|c| &c.rect).chain(checkboxes.iter()).any(|e| overlaps(*e, r))
        {
            checkboxes.push(r);
        }
    }
    let checkboxes = sort_reading_order(checkboxes, |r| *r);
    let mut used_words = std::collections::HashSet::new();
    for r in &checkboxes {
        let l = checkbox_label(&labels, *r, &checkboxes, &mut used_words);
        push(Kind::CheckBox, *r, l, &mut out);
    }
    for (kind, rect, l) in choices(&labels, shapes.circles.iter().copied().chain(printed_as(true)), &checkboxes, &mut used_words) {
        push(kind, rect, l, &mut out);
    }
    // The cells of tables and ruled forms, each with the part of it that is free.
    let cells = cells::all(shapes);
    for room in cells::rooms(&cells, shapes, &labels) {
        let l = room.label.unwrap_or_else(|| label_for(&labels, room.rect));
        push(line_kind(&l), room.rect, l, &mut out);
    }
    // Empty boxes big enough to write in: text fields inside them.
    for r in boxes.iter().filter(|r| !shapes.shaded(**r)) {
        let (w, h) = (r[2] - r[0], r[3] - r[1]);
        let has_text = labels.iter().any(|x| overlaps(x.rect, *r));
        if w >= 40.0 && (12.0..=60.0).contains(&h) && !has_text {
            let inner = [r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0];
            let l = label_for(&labels, *r);
            push(line_kind(&l), inner, l, &mut out);
        }
    }
    // Rules: a text field sitting on the line.
    for r in &shapes.rules {
        let w = r[2] - r[0];
        // The edge of a table's cells is no line to write on: their rooms are found already.
        if w < 40.0 || cells::on_edge(&cells, *r) {
            continue;
        }
        // A line that underlines text (or a table border with text on it) isn't a blank.
        let rect = [r[0], r[1] + 1.0, r[2], r[1] + 17.0];
        if labels.iter().any(|x| overlaps(x.rect, rect)) {
            continue;
        }
        let l = line_label(&labels, rect, r[1]);
        push(line_kind(&l), rect, l, &mut out);
    }
    let mut out = sort_reading_order(out, |c| c.rect);
    // Unique names (Acrobat numbers repeats); unlabelled fields get Text1, Check Box1, …
    // A linear membership scan inside each suffix retry makes a page of unnamed squares
    // cubic even after bounding the geometric passes.
    let mut used: std::collections::HashSet<String> = taken.iter().cloned().collect();
    let mut groups: std::collections::HashMap<usize, String> = std::collections::HashMap::new();
    for c in &mut out {
        if let Kind::Radio { group, .. } = &c.kind
            && let Some(name) = groups.get(group)
        {
            c.name.clone_from(name);
            continue;
        }
        let base = if c.name.is_empty() {
            match c.kind {
                Kind::Text | Kind::Comb { .. } => "Text".to_string(),
                Kind::CheckBox => "Check Box".to_string(),
                Kind::Signature => "Signature".to_string(),
                Kind::Radio { .. } => "Group".to_string(),
            }
        } else {
            c.name.clone()
        };
        let mut name = if c.name.is_empty() { format!("{base}1") } else { base.clone() };
        let mut n = 1;
        while used.contains(&name) {
            n += 1;
            name = format!("{base}{n}");
        }
        used.insert(name.clone());
        if let Kind::Radio { group, .. } = c.kind {
            groups.insert(group, name.clone());
        }
        c.name = name;
    }
    out
}

#[cfg(test)]
mod work_bound_tests {
    use super::*;
    use std::cell::Cell;

    // Per-thread so the other detection tests can run concurrently. Count work rather than
    // wall time: appending more hostile rectangles must not add pairwise comparisons.
    thread_local! {
        static COMPARISONS: Cell<usize> = const { Cell::new(0) };
        static INDEX_VISITS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn record_comparison() {
        COMPARISONS.set(COMPARISONS.get() + 1);
    }

    pub(super) fn record_index_visit() {
        INDEX_VISITS.set(INDEX_VISITS.get() + 1);
    }

    #[test]
    fn rectangle_budget_bounds_comparisons_before_filtering() {
        for duplicates in [false, true] {
            for existing_only in [false, true] {
                let boxes = (0..MAX_DETECTION_BOXES)
                    .map(|i| {
                        let x = if duplicates { 0.0 } else { i as f64 * 30.0 };
                        [x, 0.0, x + 10.0, 10.0]
                    })
                    .collect();
                let mut shapes = Shapes { boxes, rules: Vec::new(), ..Default::default() };
                let run = |shapes: &Shapes| {
                    if existing_only { detect(&[], &Shapes::default(), &shapes.boxes, &[]) } else { detect(&[], shapes, &[], &[]) }
                };
                COMPARISONS.set(0);
                let expected = run(&shapes);
                let bounded = COMPARISONS.get();
                assert!(bounded > 0 && bounded <= 5 * MAX_DETECTION_BOXES * MAX_DETECTION_BOXES);
                shapes.boxes.extend_from_within(..);
                COMPARISONS.set(0);
                assert_eq!(run(&shapes), expected);
                if existing_only {
                    // Existing widgets are never discarded: doubling them may add tree levels,
                    // but must not restore the full pairwise scan.
                    assert!(COMPARISONS.get() <= bounded + 16 * MAX_DETECTION_BOXES);
                } else {
                    assert_eq!(COMPARISONS.get(), bounded, "discarded inputs add no pairwise work");
                }
            }
        }
    }

    #[test]
    fn many_existing_widgets_do_not_multiply_proposal_work() {
        let mut existing: Vec<_> = (0..100_000)
            .map(|i| {
                let x = i as f64 * 30.0;
                [x, 100.0, x + 10.0, 110.0]
            })
            .collect();
        let shapes = Shapes {
            boxes: (0..MAX_DETECTION_BOXES)
                .map(|i| {
                    let x = i as f64 * 30.0;
                    [x, 0.0, x + 10.0, 10.0]
                })
                .collect(),
            rules: Vec::new(),
            ..Default::default()
        };
        // An exclusion beyond both budgets must still suppress the last drawn candidate.
        let exclusion = [59_970.0, 0.0, 59_980.0, 10.0];
        existing.push(exclusion);
        COMPARISONS.set(0);
        let expected = detect(&[], &shapes, &[exclusion], &[]);
        let baseline_work = COMPARISONS.get();
        COMPARISONS.set(0);
        INDEX_VISITS.set(0);
        let candidates = detect(&[], &shapes, &existing, &[]);
        assert_eq!(candidates.len(), MAX_DETECTION_BOXES - 1);
        assert_eq!(candidates, expected);
        assert!(!candidates.iter().any(|c| c.rect == [59_970.0, 0.0, 59_980.0, 10.0]));
        assert!(COMPARISONS.get() <= baseline_work + 64 * MAX_DETECTION_BOXES, "existing-widget comparisons must not be candidates times widgets");
        assert!(INDEX_VISITS.get() < 100 * MAX_DETECTION_BOXES);
    }

    #[test]
    fn widget_index_matches_linear_overlap_semantics() {
        let mut rects =
            vec![[0.0, 0.0, 10.0, 10.0], [30.0, 20.0, 20.0, 10.0], [f64::NEG_INFINITY, 50.0, f64::INFINITY, 60.0], [f64::NAN, 0.0, 10.0, 10.0]];
        rects.extend((0..500).map(|i| {
            let x = (i % 25) as f64 * 3.0;
            let y = (i / 25) as f64 * 4.0;
            [x, y, x + 2.0, y + 2.0]
        }));
        let index = WidgetIndex::new(&rects).expect("nonempty index");
        for x in -5..40 {
            for y in -5..70 {
                let query = [x as f64, y as f64, x as f64 + 12.0, y as f64 + 12.0];
                let mut remaining = usize::MAX;
                assert_eq!(index.overlaps(query, &mut remaining), rects.iter().any(|r| rectangles_overlap(*r, query)));
            }
        }
    }

    #[test]
    fn adversarial_widget_geometry_exhausts_budget_without_accepting_unchecked_fields() {
        let existing = vec![[1e9, 1e9, -1e9, -1e9]; 100_000];
        let shapes = Shapes {
            boxes: (0..MAX_DETECTION_BOXES)
                .map(|i| {
                    let x = i as f64 * 30.0;
                    [x, 0.0, x + 10.0, 10.0]
                })
                .collect(),
            rules: Vec::new(),
            ..Default::default()
        };
        COMPARISONS.set(0);
        INDEX_VISITS.set(0);
        let candidates = detect(&[], &shapes, &existing, &[]);
        assert!(candidates.is_empty(), "an exhausted search cannot verify any proposal");
        assert!(INDEX_VISITS.get() <= 64 * MAX_DETECTION_BOXES);
        assert!(COMPARISONS.get() < 5 * MAX_DETECTION_BOXES * MAX_DETECTION_BOXES);
    }

    /// In a right-to-left form each blank is named by the words on its right, even where another blank's
    /// label stands closer on its left; a left-to-right line keeps its left label (#4714).
    #[test]
    fn right_to_left_labels_stand_right_of_their_blanks() {
        let word = |text: &str, x: f64, y: f64| Word { text: text.into(), rect: [x, y, x + 40.0, y + 10.0] };
        let words = [
            word("العنوان", 200.0, 130.0),
            word("الكامل:", 408.0, 100.0),
            word("الاسم", 452.0, 100.0),
            word("المدينة:", 210.0, 100.0),
            word("Name:", 100.0, 60.0),
            word("after", 310.0, 60.0),
        ];
        assert_eq!(label_for(&words, [255.0, 98.0, 400.0, 112.0]), "الاسم الكامل");
        assert_eq!(label_for(&words, [60.0, 98.0, 200.0, 112.0]), "المدينة");
        assert_eq!(label_for(&words, [145.0, 58.0, 300.0, 72.0]), "Name");
    }

    #[test]
    fn repeated_boxes_do_not_change_or_multiply_a_comb() {
        let row = [[10.0, 10.0, 20.0, 22.0], [20.0, 10.0, 30.0, 22.0], [30.0, 10.0, 40.0, 22.0]];
        let mut many = row.to_vec();
        many.extend(std::iter::repeat_n(row[1], 5000));
        assert_eq!(combs(&row), vec![([10.0, 10.0, 40.0, 22.0], 3)]);
        assert_eq!(combs(&many), combs(&row));
    }
}
