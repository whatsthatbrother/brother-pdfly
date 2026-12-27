//! Where a glyph's ink is: the box round its outline, read from the embedded font program. The
//! metrics give a box from the font's ascent and descent, which a font with wrong numbers, or a
//! glyph drawn far from its line, can put beside what the page shows.

use std::cell::RefCell;
use std::collections::HashMap;

use pdfcraft_cos::{Dict, Document, Object};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::ps::{cff::CffFontRef, string::Sid, type1::Type1Font};
use skrifa::raw::{TableProvider as _, tables::cff::Cff};
use skrifa::{FontRef, GlyphId, MetadataProvider as _};

use super::{DecodeBudget, MAX_CID_TO_GID, MAX_SFNT, Metrics, Reads, descriptor_flags, dict, has_mac_roman, named_codes, named_glyphs, simple_glyph};

/// An embedded font program and how the font's codes reach its glyphs.
pub struct GlyphInk {
    program: Program,
    glyphs: Glyphs,
    seen: RefCell<HashMap<u32, Option<[f64; 4]>>>,
}

enum Program {
    Sfnt(Vec<u8>),
    Type1(Box<Type1Font>),
    Cff(Vec<u8>),
}

enum Glyphs {
    /// A simple font: the glyph of each code.
    Codes(Vec<Option<GlyphId>>),
    /// A Type 0 font: the glyph is the CID.
    Cid,
    /// A Type 0 font with a `/CIDToGIDMap`: two bytes for each CID.
    Map(Vec<u8>),
    /// A Type 0 font over a CID-keyed CFF program: its charset names each glyph's CID.
    Charset,
}

/// The box round everything a pen is told, control points included.
struct Bounds(Option<[f32; 4]>);

impl Bounds {
    fn add(&mut self, x: f32, y: f32) {
        self.0 = Some(self.0.map_or([x, y, x, y], |b| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]));
    }
}

impl OutlinePen for Bounds {
    // A point moved to draws nothing until a line leaves it, and a glyph's outline always closes.
    fn move_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x, y);
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.add(cx, cy);
        self.add(x, y);
    }
    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.add(cx0, cy0);
        self.add(cx1, cy1);
        self.add(x, y);
    }
    fn close(&mut self) {}
}

impl GlyphInk {
    /// The ink of `font`, whose metrics are `metrics`; `None` when it embeds no program that can be
    /// read, or its codes can't be followed to glyphs.
    pub fn from_dict(doc: &Document, font: &Dict, metrics: &Metrics) -> Option<Self> {
        let mut budget = DecodeBudget::new(usize::MAX, 0);
        let mut reads = Reads::new(doc, &mut budget);
        let descendant = dict(doc, font.get(b"DescendantFonts").and_then(|o| doc.resolve(o).as_array().and_then(|a| a.first()).cloned()).as_ref());
        let descriptor = dict(doc, descendant.as_ref().unwrap_or(font).get(b"FontDescriptor"))?;
        let object = [b"FontFile2".as_slice(), b"FontFile3".as_slice(), b"FontFile".as_slice()].into_iter().find_map(|key| descriptor.get(key))?;
        let object = doc.resolve(object);
        let Object::Stream(stream) = object.as_ref() else { return None };
        let bytes = reads.decode(stream, MAX_SFNT)?;
        let glyphs = if metrics.composite {
            let map = descendant.as_ref().and_then(|d| d.get(b"CIDToGIDMap")).map(|o| doc.resolve(o));
            match map.as_deref() {
                Some(Object::Stream(map)) => Glyphs::Map(reads.decode(map, MAX_CID_TO_GID)?),
                _ if cid_keyed(&bytes) => Glyphs::Charset,
                _ => Glyphs::Cid,
            }
        } else if let Ok(face) = FontRef::from_index(&bytes, 0) {
            let (charmap, cmap) = (face.charmap(), face.cmap().ok());
            let remap_mac = descriptor_flags(doc, &descriptor) & 32 != 0 && cmap.as_ref().is_some_and(has_mac_roman);
            Glyphs::Codes((0..=255).map(|code| simple_glyph(&charmap, cmap.as_ref(), &metrics.unicode, code, remap_mac)).collect())
        } else {
            Glyphs::Codes(named_codes(doc, font, &metrics.unicode.encoding, &named_glyphs(&bytes)?))
        };
        let program = if FontRef::from_index(&bytes, 0).is_ok() {
            Program::Sfnt(bytes)
        } else if let Ok(type1) = Type1Font::new(&bytes) {
            Program::Type1(Box::new(type1))
        } else {
            CffFontRef::new_cff(&bytes, 0, None).ok()?;
            Program::Cff(bytes)
        };
        Some(Self { program, glyphs, seen: RefCell::default() })
    }

    /// The box `[x0, y0, x1, y1]` round what `code` draws, from its origin, in text space per unit
    /// of font size; `None` when it draws nothing or its outline can't be read.
    pub fn bounds(&self, metrics: &Metrics, code: u32) -> Option<[f64; 4]> {
        if let Some(known) = self.seen.borrow().get(&code) {
            return *known;
        }
        let bounds = self.measured(metrics, code).filter(|b| b.iter().all(|v| v.is_finite()));
        self.seen.borrow_mut().insert(code, bounds);
        bounds
    }

    fn measured(&self, metrics: &Metrics, code: u32) -> Option<[f64; 4]> {
        /// The size outlines are drawn at, so that rounding to a pixel's 64th part says nothing.
        const EM: f32 = 1000.0;
        let mut bounds = Bounds(None);
        let em = match &self.program {
            Program::Sfnt(bytes) => {
                let face = FontRef::from_index(bytes, 0).ok()?;
                let glyph = self.glyph(metrics, code, face.cff().ok().as_ref().and_then(cff_of).as_ref())?;
                let outline = face.outline_glyphs().get(glyph)?;
                outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut bounds).ok()?;
                f32::from(face.head().ok()?.units_per_em())
            }
            Program::Type1(font) => {
                font.draw(self.glyph(metrics, code, None)?, Some(EM), &mut bounds).ok()?;
                EM
            }
            Program::Cff(bytes) => {
                let font = CffFontRef::new_cff(bytes, 0, None).ok()?;
                let glyph = self.glyph(metrics, code, Some(&font))?;
                let subfont = font.subfont(font.subfont_index(glyph).unwrap_or(0), &[]).ok()?;
                font.draw(&subfont, glyph, &[], Some(EM), &mut bounds).ok()?;
                EM
            }
        };
        (em > 0.0).then_some(())?;
        bounds.0.map(|b| b.map(|v| f64::from(v / em)))
    }

    fn glyph(&self, metrics: &Metrics, code: u32, cff: Option<&CffFontRef<'_>>) -> Option<GlyphId> {
        let glyph = match &self.glyphs {
            Glyphs::Codes(codes) => *codes.get(code as usize)?,
            Glyphs::Cid => Some(GlyphId::new(metrics.cid(code))),
            Glyphs::Map(map) => {
                let at = (metrics.cid(code) as usize).checked_mul(2)?;
                let gid = map.get(at..at.checked_add(2)?)?.try_into().ok()?;
                Some(GlyphId::new(u32::from(u16::from_be_bytes(gid))))
            }
            Glyphs::Charset => cff?.charset()?.glyph_id(Sid::new(u16::try_from(metrics.cid(code)).ok()?)).ok(),
        };
        glyph.filter(|g| *g != GlyphId::NOTDEF)
    }
}

fn cff_of<'a>(table: &Cff<'a>) -> Option<CffFontRef<'a>> {
    CffFontRef::new_cff(table.offset_data().as_bytes(), 0, None).ok()
}

/// Whether the program, bare or in an OpenType file, is a CFF one whose glyphs have CIDs.
fn cid_keyed(bytes: &[u8]) -> bool {
    match FontRef::from_index(bytes, 0) {
        Ok(face) => face.cff().ok().as_ref().and_then(cff_of).is_some_and(|f| f.is_cid()),
        Err(_) => CffFontRef::new_cff(bytes, 0, None).is_ok_and(|f| f.is_cid()),
    }
}
