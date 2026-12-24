//! The fonts a text document is set in: standard Helvetica, or, for text Helvetica can't draw, the
//! bundled Inter face (`pdfcraft_fonts::document_latin_fonts`), which every build has and which
//! carries the Latin, Greek and Cyrillic letters WinAnsiEncoding lacks; or Helvetica with the bundled
//! face of each script beside it (Chinese, Arabic, Hindi and the others `shaped_text` draws). Text
//! Helvetica draws is set in Helvetica exactly as before.

use pdfcraft_cos::{Dict, Document, ObjRef, Object};
use pdfcraft_fonts::pdf::Metrics;
use pdfcraft_fonts::shaped_text::{self, Distinct, Faces, Piece, ShapedFonts};
use pdfcraft_fonts::{helvetica_width, literal, win_ansi};

use crate::{CreateError, TextLine};

/// The bundled face, Regular.
fn face() -> Option<&'static pdfcraft_fonts::EmbeddedFace> {
    pdfcraft_fonts::document_latin_fonts(false).into_iter().next()
}

/// Line breaks, tabs and form feeds lay the text out; they are not drawn.
fn layout(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\t' | '\u{c}')
}

/// The character the bundled face draws for `c`: a soft hyphen as a hyphen, as Helvetica draws it
/// (Inter has no glyph for it).
fn drawn_in_inter(c: char) -> char {
    if c == '\u{ad}' { '-' } else { c }
}

/// Which faces set a document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextFaces {
    Helvetica,
    Inter,
    /// Helvetica, and the bundled face of each script it lacks.
    Scripts(Faces),
}

/// The faces that draw all of `text`, or the line (1-based, lines split at `\n`) and the first
/// character that none does.
pub(crate) fn faces_for(text: &str) -> Result<TextFaces, (usize, char)> {
    let drawn = |line: &str| line.chars().filter(|c| !layout(*c)).collect::<String>();
    if text.split('\n').all(|l| pdfcraft_fonts::first_undrawable(&drawn(l)).is_none()) {
        return Ok(TextFaces::Helvetica);
    }
    let inter = |line: String| {
        let line: String = line.chars().map(drawn_in_inter).collect();
        !line.chars().any(char::is_control) && face().is_some_and(|f| pdfcraft_fonts::embedding::covers(f.bytes, &line))
    };
    if text.split('\n').all(|l| inter(drawn(l))) {
        return Ok(TextFaces::Inter);
    }
    let missing = text.split('\n').enumerate().find_map(|(i, l)| shaped_text::first_undrawable_with_latin_in_line(&drawn(l)).map(|c| (i + 1, c)));
    missing.map_or_else(|| Ok(TextFaces::Scripts(Faces::of(text))), Err)
}

/// Whether some face here draws `c`, or it only lays the text out.
pub(crate) fn draws(c: char) -> bool {
    layout(c) || shaped_text::first_undrawable_with_latin_in_line(c.encode_utf8(&mut [0; 4])).is_none()
}

/// The refusal for text with `c` on `line`, which no face here can draw.
pub(crate) fn undrawable_message(line: usize, c: char) -> String {
    format!("neither Helvetica nor the bundled fonts can draw \"{}\" (U+{:04X}) in the text (line {line})", c.escape_debug(), u32::from(c))
}

/// The fonts a text document is set in.
pub(crate) struct TextFont {
    font: ObjRef,
    faces: TextFaces,
    /// Inter's metrics, for [`TextFaces::Inter`].
    inter: Option<Metrics>,
    /// For [`TextFaces::Scripts`]: the fonts of what Helvetica lacks, and their resource names.
    shaped: ShapedFonts,
    added: Dict,
}

impl TextFont {
    /// The fonts for `faces`, added to `doc` once for every page: Helvetica in WinAnsiEncoding, or Inter
    /// embedded.
    pub(crate) fn new(doc: &mut Document, faces: TextFaces) -> Result<Self, CreateError> {
        let (font, inter) = if faces == TextFaces::Inter {
            let face = face().ok_or_else(|| CreateError::Invalid("this build has no bundled Latin, Greek and Cyrillic face".into()))?;
            let mut fonts = Dict::new();
            let name = pdfcraft_fonts::embedding::embed(doc, &mut fonts, face.bytes, face.family).map_err(CreateError::Invalid)?;
            let font = fonts.reference(name.as_bytes()).ok_or_else(|| CreateError::Invalid("the bundled face could not be added".into()))?;
            let dict = doc.dict(&Object::Ref(font)).ok_or_else(|| CreateError::Invalid("the bundled face could not be read".into()))?;
            (font, Some(Metrics::from_dict(doc, &dict)))
        } else {
            let mut font = Dict::new();
            font.set(b"Type".to_vec(), Object::name("Font"));
            font.set(b"Subtype".to_vec(), Object::name("Type1"));
            font.set(b"BaseFont".to_vec(), Object::name("Helvetica"));
            font.set(b"Encoding".to_vec(), Object::name("WinAnsiEncoding"));
            (doc.add(font), None)
        };
        Ok(Self { font, faces, inter, shaped: ShapedFonts::default(), added: Dict::new() })
    }

    /// The character drawn for `c`.
    pub(crate) fn drawn_as(&self, c: char) -> char {
        if self.inter.is_some() { drawn_in_inter(c) } else { c }
    }

    /// Whether `paragraph` runs right to left, and so starts at the right margin.
    pub(crate) fn is_rtl(&self, paragraph: &str) -> bool {
        matches!(self.faces, TextFaces::Scripts(_)) && shaped_text::is_rtl_paragraph(paragraph)
    }

    /// The advance of `s` at `size`; characters the face lacks count as nothing ([`Self::page`]
    /// refuses them).
    pub(crate) fn width(&self, s: &str, size: f64) -> f64 {
        match (&self.inter, self.faces) {
            (Some(m), _) => m.encode(s).map_or(0.0, |codes| m.codes(&codes).iter().map(|(code, _)| m.width(*code)).sum::<f64>() * size),
            (None, TextFaces::Scripts(faces)) => faces.width(s, size, true, helvetica_width),
            (None, _) => helvetica_width(s, size),
        }
    }

    /// Add the fonts that draw what Helvetica lacks in `lines`, all the lines of the document.
    pub(crate) fn prepare<'a>(&mut self, doc: &mut Document, lines: impl Iterator<Item = (&'a str, bool)>) -> Result<(), CreateError> {
        let TextFaces::Scripts(faces) = self.faces else { return Ok(()) };
        let mut distinct = Distinct::default();
        for (line, rtl) in lines {
            distinct.add(pieces(faces, line, rtl)?);
        }
        self.shaped =
            ShapedFonts::new(distinct.clusters(), pdfcraft_fonts::shaped_glyph, &Dict::new(), &mut self.added, "S", &mut |o| Object::Ref(doc.add(o)))
                .map_err(|(e, c)| CreateError::Invalid(shaped_text::latin_message(e, &c.text)))?;
        Ok(())
    }

    /// The `/Font` resources of a page.
    pub(crate) fn resources(&self) -> Dict {
        let mut fonts = self.added.clone();
        fonts.set(b"F1".to_vec(), Object::Ref(self.font));
        fonts
    }

    /// The content of a page of `lines`, the first starting at `at`, of `size` and `line_h` leading,
    /// `width` wide.
    pub(crate) fn page(&self, lines: &[TextLine], [x, y]: [f64; 2], (size, line_h): (f64, f64), width: f64) -> Result<Vec<u8>, CreateError> {
        let TextFaces::Scripts(faces) = self.faces else {
            let mut c = format!("BT /F1 {size} Tf {line_h:.3} TL {x} {y:.3} Td\n").into_bytes();
            for (line, _) in lines {
                c.extend(self.show(line)?);
                c.extend_from_slice(b" Tj T*\n");
            }
            c.extend_from_slice(b"ET\n");
            return Ok(c);
        };
        let mut c = format!("BT /F1 {size} Tf\n").into_bytes();
        let mut current = None;
        let mut y = y;
        for (line, rtl) in lines {
            let pieces = pieces(faces, line, *rtl)?;
            let room = if *rtl { width - shaped_text::pieces_width(&pieces, size, 0.0, helvetica_width) } else { 0.0 };
            self.shaped.show_line(&mut c, &pieces, x + room, y, size, "F1", win_ansi, |s| helvetica_width(s, size), &mut current);
            y -= line_h;
        }
        c.extend_from_slice(b"ET\n");
        Ok(c)
    }

    /// The string operand that shows `line`. Helvetica writes what WinAnsiEncoding can't hold as
    /// `?`, so its callers check first; the bundled face refuses a character it lacks.
    fn show(&self, line: &str) -> Result<Vec<u8>, CreateError> {
        let Some(m) = &self.inter else { return Ok(literal(&win_ansi(line))) };
        let codes = m.encode(line).ok_or_else(|| CreateError::Invalid(format!("the bundled Inter face can't draw \"{}\"", line.escape_debug())))?;
        let mut out = Vec::with_capacity(codes.len().saturating_mul(2).saturating_add(2));
        out.push(b'<');
        for b in codes {
            out.extend_from_slice(format!("{b:02X}").as_bytes());
        }
        out.push(b'>');
        Ok(out)
    }
}

/// The pieces of `line`, of a paragraph that runs right to left or not.
fn pieces(faces: Faces, line: &str, rtl: bool) -> Result<Vec<Piece>, CreateError> {
    faces.paragraph_pieces(line, rtl).map_err(|e| CreateError::Invalid(shaped_text::latin_message(e, line)))
}
