//! Boxes drawn as letters of a Type 3 font (ISO 32000-2 §9.6.4), whose glyphs are little drawings: a black
//! square shown over a name hides it as a filled rectangle does (#3117).
//!
//! What each glyph covers is worked out once, in its own space, and placed wherever it is shown. Not read:
//! a font written directly in the resources or set by `gs`, and a glyph shown on the same line after
//! letters of another kind of font, whose widths the audit doesn't know.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use pdfcraft_content::{Matrix, Op, ops};
use pdfcraft_cos::{Dict, Document, ObjRef, Object};

use super::{AuditError, Gs, MAX_PAGE_RECTS, Place, Walker, join_touching};

/// Boxes smaller than this either way, in points, are punctuation, not covers.
const MIN_SIDE: f64 = 3.0;
/// Most glyphs drawn inside one another.
const MAX_GLYPH_DEPTH: usize = 8;
/// The colour a glyph starts with, that of the text it is shown in. No real colour is negative.
const TEXT_COLOUR: [f64; 3] = [-1.0; 3];

/// The text part of the graphics state.
#[derive(Clone)]
pub(super) struct Text {
    font: Option<Rc<Type3>>,
    size: f64,
    /// `Tc`, `Tw`, `Tz` (as a fraction), `TL` and `Ts`.
    letter: f64,
    word: f64,
    stretch: f64,
    leading: f64,
    rise: f64,
}

impl Default for Text {
    fn default() -> Self {
        Self { font: None, size: 0.0, letter: 0.0, word: 0.0, stretch: 1.0, leading: 0.0, rise: 0.0 }
    }
}

/// Where a text object is: its line's matrix, and the next letter's, unless letters of unknown width
/// have been shown on the line.
pub(super) struct Spot {
    line: Matrix,
    next: Option<Matrix>,
}

impl Default for Spot {
    fn default() -> Self {
        Self { line: Matrix::IDENTITY, next: Some(Matrix::IDENTITY) }
    }
}

impl Spot {
    fn start_line(&mut self, line: Matrix) {
        self.line = line;
        self.next = Some(line);
    }

    fn move_by(&mut self, x: f64, y: f64) {
        self.start_line(Matrix([1.0, 0.0, 0.0, 1.0, x, y]).then(&self.line));
    }
}

/// A box a glyph paints, in the space of its font's glyphs, with its own colour or that of the text.
type GlyphBox = ([f64; 4], Option<[f64; 3]>);

pub(super) struct Type3 {
    matrix: Matrix,
    widths: HashMap<u8, f64>,
    glyphs: HashMap<u8, Object>,
    resources: Option<Dict>,
    /// What each code covers, once it has been worked out.
    boxes: RefCell<HashMap<u8, Rc<[GlyphBox]>>>,
}

impl Type3 {
    fn read(doc: &Document, font: ObjRef) -> Option<Self> {
        let font = doc.get(font);
        let font = font.as_dict().filter(|d| d.name(b"Subtype") == Some(b"Type3"))?;
        let get = |key: &[u8]| font.get(key).map(|o| doc.resolve(o));
        let numbers = |o: &Object| o.as_array().map(|a| a.iter().map(|v| doc.resolve(v).as_f64().unwrap_or(0.0)).collect::<Vec<_>>());
        let matrix = get(b"FontMatrix").and_then(|m| <[f64; 6]>::try_from(numbers(&m)?).ok()).filter(|m| m.iter().all(|v| v.is_finite()))?;
        let first = get(b"FirstChar").and_then(|v| v.as_int()).unwrap_or(0);
        let widths = get(b"Widths").and_then(|w| numbers(&w)).unwrap_or_default();
        let widths = (first..).zip(widths).filter_map(|(code, w)| Some((u8::try_from(code).ok()?, w))).collect();
        let procs = get(b"CharProcs")?;
        let encoding = get(b"Encoding")?;
        let differences = doc.resolve(encoding.as_dict()?.get(b"Differences")?);
        let mut glyphs = HashMap::new();
        let mut code = 0i64;
        for entry in differences.as_array()? {
            match &*doc.resolve(entry) {
                Object::Int(n) => code = *n,
                Object::Name(name) => {
                    if let (Ok(code), Some(glyph)) = (u8::try_from(code), procs.as_dict().and_then(|p| p.get(name))) {
                        glyphs.insert(code, glyph.clone());
                    }
                    code = code.saturating_add(1);
                }
                _ => {}
            }
        }
        let resources = get(b"Resources").and_then(|r| r.as_dict().cloned());
        Some(Self { matrix: Matrix(matrix), widths, glyphs, resources, boxes: RefCell::default() })
    }
}

impl Walker<'_> {
    /// Follow a text operator, and record the boxes it shows. `shown` is false where a layer is off.
    pub(super) fn text_op(
        &mut self,
        op: &Op,
        gs: &mut Gs,
        spot: &mut Spot,
        resources: &Dict,
        (depth, shown): (usize, bool),
        at: &Place,
    ) -> Result<(), AuditError> {
        let number = |i: usize| op.num(i).filter(|v| v.is_finite());
        let text = &mut gs.text;
        match op.op.as_slice() {
            b"BT" => *spot = Spot::default(),
            b"Tf" => {
                text.font = op.name(0).and_then(|name| self.type3_font(name, resources));
                text.size = number(1).unwrap_or(0.0);
            }
            b"Tc" => text.letter = number(0).unwrap_or(text.letter),
            b"Tw" => text.word = number(0).unwrap_or(text.word),
            b"Tz" => text.stretch = number(0).map_or(text.stretch, |v| v / 100.0),
            b"TL" => text.leading = number(0).unwrap_or(text.leading),
            b"Ts" => text.rise = number(0).unwrap_or(text.rise),
            b"Tm" => {
                if let Some(m) = op.nums::<6>().filter(|m| m.iter().all(|v| v.is_finite())) {
                    spot.start_line(Matrix(m));
                }
            }
            b"Td" | b"TD" => {
                if let Some([x, y]) = op.nums::<2>().filter(|m| m.iter().all(|v| v.is_finite())) {
                    if op.is("TD") {
                        text.leading = -y;
                    }
                    spot.move_by(x, y);
                }
            }
            b"T*" => spot.move_by(0.0, -text.leading),
            b"Tj" | b"TJ" | b"'" | b"\"" => {
                if op.is("\"") {
                    text.word = number(0).unwrap_or(text.word);
                    text.letter = number(1).unwrap_or(text.letter);
                }
                if !op.is("Tj") && !op.is("TJ") {
                    spot.move_by(0.0, -text.leading);
                }
                return self.show(op, gs, spot, resources, (depth, shown), at);
            }
            _ => {}
        }
        Ok(())
    }

    fn type3_font(&mut self, name: &[u8], resources: &Dict) -> Option<Rc<Type3>> {
        let fonts = self.doc.resolve(resources.get(b"Font")?);
        let font = fonts.as_dict()?.get(name)?.as_ref()?;
        let doc = self.doc;
        self.type3.entry(font).or_insert_with(|| Type3::read(doc, font).map(Rc::new)).clone()
    }

    fn show(&mut self, op: &Op, gs: &Gs, spot: &mut Spot, resources: &Dict, (depth, shown): (usize, bool), at: &Place) -> Result<(), AuditError> {
        let text = &gs.text;
        let (Some(font), Some(mut next)) = (text.font.clone(), spot.next.take()) else { return Ok(()) };
        let alone;
        let items = match op.operands.last() {
            Some(Object::Array(items)) => items.as_slice(),
            Some(o) => {
                alone = [o.clone()];
                alone.as_slice()
            }
            None => &[],
        };
        // The boxes of one show side by side cover together, as those of one fill do.
        let mut found: Vec<([f64; 4], [f64; 3])> = Vec::new();
        for item in items {
            let Object::String(string) = item else {
                next = moved(&next, -item.as_f64().unwrap_or(0.0) / 1000.0 * text.size * text.stretch);
                continue;
            };
            for &code in &string.bytes {
                self.bump()?;
                // Mode 3 draws nothing; the others don't matter to these fonts.
                if shown && gs.text_render_mode != 3 {
                    let place = Matrix([text.size * text.stretch, 0.0, 0.0, text.size, 0.0, text.rise]);
                    let whole = font.matrix.then(&place).then(&next).then(&gs.ctm);
                    let [a, b, c, d, ..] = whole.0;
                    // A slanted glyph's bounding box is more than it covers.
                    if (b == 0.0 && c == 0.0) || (a == 0.0 && d == 0.0) {
                        let boxes = self.glyph_boxes(&font, code, resources, depth, at)?;
                        let boxes = boxes.iter().map(|(rect, own)| (whole.bbox(*rect), own.unwrap_or(gs.fill)));
                        found.extend(boxes.filter(|(r, _)| r.iter().all(|v| v.is_finite())));
                    }
                }
                let width = font.widths.get(&code).copied().unwrap_or(0.0) * font.matrix.0[0] * text.size;
                let word = if code == b' ' { text.word } else { 0.0 };
                next = moved(&next, (width + text.letter + word) * text.stretch);
            }
            if self.out.len().saturating_add(found.len()) > MAX_PAGE_RECTS {
                return Err(AuditError::TooManyComparisons);
            }
        }
        spot.next = Some(next);
        while let Some((_, colour)) = found.first().copied() {
            let same = found.extract_if(.., |(_, c)| *c == colour).map(|(r, _)| r).collect();
            for r in join_touching(same) {
                if r[2] - r[0] >= MIN_SIDE && r[3] - r[1] >= MIN_SIDE {
                    self.push_cover(Some(r), &Gs { fill: colour, ..gs.clone() }, false, at);
                }
            }
        }
        Ok(())
    }

    /// What the glyph for `code` covers, in its own space.
    fn glyph_boxes(&mut self, font: &Type3, code: u8, resources: &Dict, depth: usize, at: &Place) -> Result<Rc<[GlyphBox]>, AuditError> {
        if let Some(boxes) = font.boxes.borrow().get(&code) {
            return Ok(boxes.clone());
        }
        // A glyph that shows itself draws nothing inside itself.
        font.boxes.borrow_mut().insert(code, Rc::from([]));
        let glyph = font.glyphs.get(&code).map(|o| self.doc.resolve(o));
        let Some(Object::Stream(program)) = glyph.as_deref() else { return Ok(Rc::from([])) };
        let Ok(data) = self.budget.decode_strict(self.doc, program) else { return Ok(Rc::from([])) };
        if depth >= MAX_GLYPH_DEPTH {
            return Ok(Rc::from([]));
        }
        let (kept, other_paint) = (std::mem::take(&mut self.out), self.other_paint);
        let mut gs = Gs { fill: TEXT_COLOUR, stroke: TEXT_COLOUR, ..Gs::default() };
        let own = program.dict.get(b"Resources").and_then(|r| self.doc.resolve(r).as_dict().cloned());
        let resources = own.as_ref().or(font.resources.as_ref()).unwrap_or(resources);
        let walked = self.walk_ops(ops(&data), &mut gs, &mut Vec::new(), resources, depth + 1, Some(at.form()));
        let painted = std::mem::replace(&mut self.out, kept);
        self.other_paint = other_paint;
        walked?;
        let boxes: Rc<[GlyphBox]> = painted.into_iter().map(|p| (p.rect, (p.rgb != TEXT_COLOUR).then_some(p.rgb))).collect();
        font.boxes.borrow_mut().insert(code, boxes.clone());
        Ok(boxes)
    }
}

fn moved(at: &Matrix, x: f64) -> Matrix {
    Matrix([1.0, 0.0, 0.0, 1.0, x, 0.0]).then(at)
}
