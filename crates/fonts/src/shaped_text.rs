//! Shaped text written into a PDF: each distinct shaped cluster (a letter with its marks, and the
//! text it stands for) becomes one glyph of a Type 3 font drawn from the craft-fonts face's
//! outlines, with a `/ToUnicode` map so copy and search get each character once. No font file is
//! embedded. Add text writes Arabic, Hebrew and Thai with it; text boxes, Fill & Sign text, form
//! fields, headers, footers and watermarks write Thai with it, beside the standard font that
//! draws the rest ([`thai_pieces`]).

use std::collections::{HashMap, HashSet};

use pdfcraft_cos::{Dict, Document, Object, PdfString, Stream};

use unicode_bidi::ParagraphBidiInfo;

use crate::shaping::{script_has, shape};
use crate::{GlyphError, GlyphOutline, ShapedCluster, ShapedScript, latin_has, literal, shape_thai, shaped_glyph};

/// Most glyphs in one Type 3 font: its codes are single bytes, 1–240. Text gets one such font per
/// 240 distinct clusters it needs.
pub const GLYPHS_PER_FONT: usize = 240;

/// The Thai block (U+0E00–U+0E7F): letters, vowels, tone marks, digits and signs.
pub fn is_thai(c: char) -> bool {
    matches!(u32::from(c), 0x0E00..=0x0E7F)
}

/// Characters drawn on the one before them: Thai vowel signs, tone marks and Sara Am, which the face splits
/// over its consonant, and Devanagari vowel signs and marks. A line never breaks before one, so a mark
/// stays on its letter.
pub fn joins_previous(c: char) -> bool {
    matches!(u32::from(c), 0x0E31 | 0x0E33..=0x0E3A | 0x0E47..=0x0E4E | 0x0900..=0x0903 | 0x093A..=0x093C | 0x093E..=0x094F | 0x0951..=0x0957 | 0x0962 | 0x0963 | 0x200C | 0x200D)
}

/// Why Thai text can't be drawn, for a message an agent or user can act on.
pub fn thai_message(e: GlyphError, text: &str) -> String {
    match e {
        GlyphError::NoFont => "Thai text needs a Thai font, and this build has none; rebuild with CRAFT_FONTS_DIR pointing to a craft-fonts \
                               checkout with a Thai face"
            .into(),
        GlyphError::Missing if text.chars().any(is_thai) => format!("the Thai font can't show \"{text}\""),
        GlyphError::Missing => format!("the bundled fonts can't show \"{text}\""),
        GlyphError::TooComplex if text.chars().any(is_thai) => "the Thai glyphs are too complex; use shorter text".into(),
        GlyphError::TooComplex => "the glyphs are too complex; use shorter text".into(),
    }
}

/// Whether a generated appearance draws `c` from the bundled Inter face rather than the standard
/// font: a Latin, Greek or Cyrillic character WinAnsiEncoding lacks (`Γ`, `ř`, `ж`) that the face
/// has. Line breaks and Thai never are.
pub fn latin_fallback(c: char) -> bool {
    !matches!(c, '\n' | '\r') && !is_thai(c) && !crate::win_ansi_encodable(c) && latin_has(c)
}

/// Why the bundled Inter face can't draw `text`, for a message an agent or user can act on.
pub fn latin_message(e: GlyphError, text: &str) -> String {
    match e {
        GlyphError::NoFont | GlyphError::Missing => format!("the bundled Inter face can't show \"{text}\""),
        GlyphError::TooComplex => format!("the bundled Inter face's glyphs for \"{text}\" are too complex"),
    }
}

/// Whether a generated appearance draws `c` from one of the bundled faces rather than the standard font:
/// [`latin_fallback`], and Arabic, Hebrew, Chinese, Japanese, Korean, Devanagari and Georgian where this build has a face
/// with it. Never Thai, which is asked for apart. The marks that only steer the direction count: they
/// are not drawn at all.
pub fn bundled_fallback(c: char) -> bool {
    is_bidi_control(c) || script_of(c, Faces::REGULAR).is_some()
}

/// The face that draws `c`; `None` for the standard font.
fn script_of(c: char, faces: Faces) -> Option<ShapedScript> {
    if matches!(c, '\n' | '\r') || is_thai(c) || crate::win_ansi_encodable(c) {
        return None;
    }
    let has = |script: &ShapedScript| script_has(*script, c);
    let only = |script: ShapedScript| Some(script).filter(has);
    if is_hebrew(c) {
        return only(ShapedScript::Hebrew);
    }
    if is_arabic(c) {
        return only(ShapedScript::Arabic);
    }
    if is_hangul(c) {
        return only(ShapedScript::Korean);
    }
    if is_devanagari(c) {
        return only(ShapedScript::Devanagari);
    }
    if matches!(u32::from(c), 0x10A0..=0x10FF | 0x1C90..=0x1CBF | 0x2D00..=0x2D2F) {
        return only(ShapedScript::Georgian);
    }
    if crate::is_wide(c) || matches!(c, '\u{ff61}'..='\u{ffee}') {
        let styled = (faces.han == ShapedScript::Japanese).then_some(match (faces.bold, faces.serif) {
            (true, _) => ShapedScript::JapaneseBold,
            (false, true) => ShapedScript::JapaneseSerif,
            (false, false) => ShapedScript::Japanese,
        });
        let regular = [faces.han, ShapedScript::Japanese, ShapedScript::Chinese, ShapedScript::Korean];
        return styled.into_iter().chain(regular).find(has);
    }
    only(if faces.bold { ShapedScript::LatinBold } else { ShapedScript::Latin }).or_else(|| only(ShapedScript::Latin))
}

fn is_devanagari(c: char) -> bool {
    matches!(u32::from(c), 0x0900..=0x097F | 0xA8E0..=0xA8FF)
}

/// The face for the Han in `text`, one for all of it: the Japanese one when `text` has kana or nothing it
/// lacks, else the Chinese one.
fn han_face<'a>(text: impl IntoIterator<Item = &'a str>) -> ShapedScript {
    let mut lacks = false;
    for c in text.into_iter().flat_map(str::chars) {
        if matches!(c, '\u{3041}'..='\u{30ff}') {
            return ShapedScript::Japanese;
        }
        lacks |= crate::is_wide(c) && !is_hangul(c) && !script_has(ShapedScript::Japanese, c);
    }
    if lacks { ShapedScript::Chinese } else { ShapedScript::Japanese }
}

fn is_hebrew(c: char) -> bool {
    matches!(u32::from(c), 0x0590..=0x05FF | 0xFB1D..=0xFB4F)
}

/// Arabic letters, and the joiners that Persian and others write between them.
fn is_arabic(c: char) -> bool {
    matches!(u32::from(c), 0x0600..=0x061B | 0x061D..=0x06FF | 0x0750..=0x077F | 0x0870..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFE | 0x200C | 0x200D)
}

fn is_hangul(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7FF)
}

/// Direction marks, embeddings, overrides and isolates: they steer the order and are not drawn. Neither are a
/// word joiner and a byte order mark, which come with copied text (#7971).
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{2060}' | '\u{FEFF}' | '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// `line` split as a generated appearance draws it, in drawing order: with `thai`, its Thai runs
/// shaped with the Thai face; with `latin`, its runs of [`bundled_fallback`] characters shaped with
/// the bundled face of their script; and the text between them, left to the standard font. A line
/// with Arabic or Hebrew is laid out right to left where it runs so (the Unicode bidirectional
/// algorithm, UAX #9), its direction taken from its first letter. An error when a run can't be shaped
/// (no Thai face, a missing character).
pub fn fallback_pieces(line: &str, thai: bool, latin: bool) -> Result<Vec<Piece>, GlyphError> {
    pieces_with(line, thai, latin, Faces::of(line), None)
}

/// [`fallback_pieces`] with the faces given, so that the lines of one text share them, and the direction
/// (right to left or not) of the paragraph the line is from, if known.
fn pieces_with(line: &str, thai: bool, latin: bool, faces: Faces, rtl: Option<bool>) -> Result<Vec<Piece>, GlyphError> {
    let turns = |c: char| is_bidi_control(c) || is_arabic(c) || is_hebrew(c);
    if !latin || !line.chars().any(|c| turns(c) && bundled_fallback(c)) {
        return run_pieces(line, thai, latin, faces);
    }
    let info = ParagraphBidiInfo::new(line, rtl.map(|rtl| if rtl { unicode_bidi::Level::rtl() } else { unicode_bidi::Level::ltr() }));
    let (levels, runs) = info.visual_runs(0..line.len());
    // The spaces and marks among right-to-left letters are drawn by the letters' face, which mirrors
    // the brackets.
    let neutral = if line.chars().any(|c| is_arabic(c) && script_has(ShapedScript::Arabic, c)) { ShapedScript::Arabic } else { ShapedScript::Hebrew };
    let mut pieces = Vec::new();
    for run in runs {
        let rtl = levels.get(run.start).is_some_and(unicode_bidi::Level::is_rtl);
        let text: String = line.get(run).unwrap_or_default().chars().filter(|c| !is_bidi_control(*c)).collect();
        if !rtl {
            pieces.extend(run_pieces(&text, thai, latin, faces)?);
            continue;
        }
        let mut segments: Vec<(Option<ShapedScript>, String)> = Vec::new();
        for c in text.chars() {
            let own = script_of(c, faces);
            let script = if own.is_none() && !c.is_alphanumeric() && script_has(neutral, c) { Some(neutral) } else { own };
            match segments.last_mut() {
                Some((kind, s)) if *kind == script => s.push(c),
                _ => segments.push((script, c.to_string())),
            }
        }
        for (script, s) in segments.into_iter().rev() {
            pieces.push(match script {
                Some(script @ (ShapedScript::Arabic | ShapedScript::Hebrew)) => Piece::Shaped(shape(script, &s, true)?),
                Some(script) => Piece::Shaped(shape(script, &s.chars().rev().map(mirrored).collect::<String>(), false)?),
                None => Piece::Latin(s.chars().rev().map(mirrored).collect()),
            });
        }
    }
    Ok(pieces)
}

/// Whether the paragraph `text` runs right to left: its first letter does, and a face here draws it.
pub fn is_rtl_paragraph(text: &str) -> bool {
    text.chars().any(|c| (is_arabic(c) || is_hebrew(c)) && bundled_fallback(c)) && ParagraphBidiInfo::new(text, None).paragraph_level.is_rtl()
}

fn mirrored(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        other => other,
    }
}

/// The pieces of left-to-right text, in typing order.
fn run_pieces(line: &str, thai: bool, latin: bool, faces: Faces) -> Result<Vec<Piece>, GlyphError> {
    let kind = |c: char| if thai && is_thai(c) { Some(ShapedScript::Thai) } else { latin.then(|| script_of(c, faces)).flatten() };
    let mut runs: Vec<(Option<ShapedScript>, String)> = Vec::new();
    for c in line.chars() {
        // A joiner belongs to the Devanagari it stands in; elsewhere it is Arabic's.
        let joins = matches!(c, '\u{200c}' | '\u{200d}') && runs.last().is_some_and(|(k, _)| *k == Some(ShapedScript::Devanagari));
        let k = if joins { Some(ShapedScript::Devanagari) } else { kind(c) };
        // A combining mark the standard font lacks is drawn on its letter by the bundled face:
        // the letter moves from the standard font's run into a run of the face's.
        if matches!(k, Some(ShapedScript::Latin | ShapedScript::LatinBold))
            && is_mark(c)
            && let Some((None, s)) = runs.last_mut()
            && let Some(base) = s.chars().last().filter(|b| latin_has(*b) && !matches!(b, '\n' | '\r'))
        {
            s.pop();
            if s.is_empty() {
                runs.pop();
            }
            match runs.last_mut() {
                Some((run, s)) if *run == k => s.extend([base, c]),
                _ => runs.push((k, [base, c].into_iter().collect())),
            }
            continue;
        }
        match runs.last_mut() {
            Some((run, s)) if *run == k => s.push(c),
            _ => runs.push((k, c.to_string())),
        }
    }
    runs.into_iter().map(|(run, s)| run.map_or_else(|| Ok(Piece::Latin(s.clone())), |script| shape(script, &s, false).map(Piece::Shaped))).collect()
}

/// A combining diacritical mark (U+0300–U+036F), drawn on the letter before it.
fn is_mark(c: char) -> bool {
    matches!(u32::from(c), 0x0300..=0x036F)
}

/// The width of `text` at `size` as [`fallback_pieces`] splits it, the standard font's pieces
/// measured by `standard`. Text with nothing for the fallback faces, or that they can't shape, is
/// measured by `standard` as a whole (drawing then reports why).
pub fn fallback_width(text: &str, size: f64, thai: bool, latin: bool, standard: impl Fn(&str, f64) -> f64) -> f64 {
    width_with(text, size, (thai, latin, Faces::of(text)), standard)
}

/// The bundled faces that draw a text: one for all of its Han, and what goes with the weight and family of
/// the standard font beside them. Parts of a text are measured with the faces of the whole: their widths
/// differ, and a part may not tell which they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Faces {
    han: ShapedScript,
    bold: bool,
    serif: bool,
}

impl Faces {
    const REGULAR: Self = Self { han: ShapedScript::Japanese, bold: false, serif: false };

    /// The regular, sans-serif faces for `text`.
    pub fn of(text: &str) -> Self {
        Self::of_lines([text])
    }

    /// [`Self::of`] a text in several pieces.
    pub fn of_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        Self { han: han_face(lines), ..Self::REGULAR }
    }

    /// These, beside text in the standard `font`: Latin, Greek and Cyrillic letters take its weight,
    /// Japanese its weight or its serifs. The other scripts have only a regular face here.
    #[must_use]
    pub fn beside(self, font: crate::Std14) -> Self {
        let name = font.base_font();
        self.styled(name.contains("Bold"), name.starts_with("Times"))
    }

    /// [`Self::beside`] by weight and family.
    #[must_use]
    pub fn styled(self, bold: bool, serif: bool) -> Self {
        Self { bold, serif, ..self }
    }

    /// These, in the weight and family of `other`.
    #[must_use]
    pub fn styled_as(self, other: Self) -> Self {
        self.styled(other.bold, other.serif)
    }

    /// The face that draws `c`, of the scripts written left to right without Thai's rules: Chinese,
    /// Japanese, Korean, Devanagari and Georgian. `None` for other characters, and where this build has no
    /// face with it.
    pub fn face_of(self, c: char) -> Option<ShapedScript> {
        script_of(c, self).filter(|s| !matches!(s, ShapedScript::Arabic | ShapedScript::Hebrew | ShapedScript::Latin | ShapedScript::LatinBold))
    }

    /// [`fallback_pieces`] of a line of the text, Thai and all.
    pub fn pieces(self, line: &str) -> Result<Vec<Piece>, GlyphError> {
        pieces_with(line, true, true, self, None)
    }

    /// [`Self::pieces`] of a line of a paragraph that runs right to left or not ([`is_rtl_paragraph`]).
    pub fn paragraph_pieces(self, line: &str, rtl: bool) -> Result<Vec<Piece>, GlyphError> {
        pieces_with(line, true, true, self, Some(rtl))
    }

    /// [`fallback_width`] of `part` of the text, with `latin`.
    pub fn width(self, part: &str, size: f64, thai: bool, standard: impl Fn(&str, f64) -> f64) -> f64 {
        width_with(part, size, (thai, true, self), standard)
    }
}

/// Which characters a face other than the standard one draws: Thai, the rest, and in which faces.
type Drawn = (bool, bool, Faces);

fn width_with(text: &str, size: f64, (thai, latin, faces): Drawn, standard: impl Fn(&str, f64) -> f64) -> f64 {
    if !text.chars().any(|c| (thai && is_thai(c)) || (latin && bundled_fallback(c))) {
        return standard(text, size);
    }
    match measured_pieces(text, (thai, latin, faces)).as_deref() {
        Some(pieces) => pieces_width(pieces, size, 0.0, standard),
        None => standard(text, size),
    }
}

/// [`fallback_pieces`] of `text`, short runs remembered: layout measures the same characters again and
/// again, and Chinese and Japanese lines are measured one character at a time.
fn measured_pieces(text: &str, drawn: Drawn) -> Option<std::rc::Rc<[Piece]>> {
    let (thai, latin, faces) = drawn;
    let pieces = || pieces_with(text, thai, latin, faces, None).ok().map(std::rc::Rc::from);
    if text.len() > MAX_REMEMBERED_RUN {
        return pieces();
    }
    PIECES.with(|cache| {
        let key = (text.to_owned(), drawn);
        if let Some(known) = cache.borrow().get(&key) {
            return known.clone();
        }
        let made = pieces();
        let mut cache = cache.borrow_mut();
        if cache.len() >= MAX_REMEMBERED_RUNS {
            cache.clear();
        }
        cache.insert(key, made.clone());
        made
    })
}

type RememberedPieces = HashMap<(String, Drawn), Option<std::rc::Rc<[Piece]>>>;

thread_local! {
    /// What [`measured_pieces`] made on this thread, `None` for text the faces can't shape.
    static PIECES: std::cell::RefCell<RememberedPieces> = std::cell::RefCell::new(HashMap::new());
}

/// A piece of a line of shaped text, in drawing order.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// Shown in the text's own standard font.
    Latin(String),
    Shaped(Vec<ShapedCluster>),
}

/// `line` split into its Thai runs, shaped with the Thai face, and the text between them, left to
/// the standard font. Thai runs left to right, so the pieces are in typing order.
/// [`GlyphError::NoFont`] when there's Thai and this build has no Thai face.
pub fn thai_pieces(line: &str) -> Result<Vec<Piece>, GlyphError> {
    let mut runs: Vec<(bool, String)> = Vec::new();
    for c in line.chars() {
        match runs.last_mut() {
            Some((thai, s)) if *thai == is_thai(c) => s.push(c),
            _ => runs.push((is_thai(c), c.to_string())),
        }
    }
    runs.into_iter().map(|(thai, s)| if thai { shape_thai(&s).map(Piece::Shaped) } else { Ok(Piece::Latin(s)) }).collect()
}

/// The width of `text` at `size`: its Thai shaped, the rest measured by `latin`. Text the Thai
/// face can't shape is measured by `latin` as a whole (drawing then reports why).
pub fn thai_width(text: &str, size: f64, latin: impl Fn(&str, f64) -> f64) -> f64 {
    if !text.chars().any(is_thai) {
        return latin(text, size);
    }
    // As `pieces_width` sums `thai_pieces`: each run in order, a Thai run cluster by cluster. Its clusters' advances
    // come from `thai_advances`, so a run measured before isn't shaped again.
    let mut runs: Vec<(bool, &str)> = Vec::new();
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if at > start && is_thai(c) != runs_thai(text, start) {
            runs.push((runs_thai(text, start), &text[start..at]));
            start = at;
        }
    }
    runs.push((runs_thai(text, start), &text[start..]));
    let mut width = 0.0;
    for (thai, run) in runs {
        width += if thai {
            let Some(advances) = thai_advances(run) else { return latin(text, size) };
            advances.iter().map(|a| a * size + 0.0).sum::<f64>()
        } else {
            latin(run, size)
        };
    }
    width
}

/// Whether the character at byte `at` of `text` is Thai.
fn runs_thai(text: &str, at: usize) -> bool {
    text[at..].chars().next().is_some_and(is_thai)
}

/// Thai runs up to this many bytes have their advances remembered; a longer one is shaped each time it is measured.
const MAX_REMEMBERED_RUN: usize = 64;
/// At most this many runs are remembered per thread; past it the list starts again.
const MAX_REMEMBERED_RUNS: usize = 4096;

thread_local! {
    /// The per-em advance of each shaped cluster of the Thai runs measured on this thread, `None` for a run the Thai
    /// face can't shape. Layout measures the same letters again and again (each letter of a word to find its widest
    /// glyph or where a long word breaks), and shaping one costs far more than a Latin letter's width (#10396).
    static THAI_ADVANCES: std::cell::RefCell<HashMap<String, Option<std::rc::Rc<[f64]>>>> = std::cell::RefCell::new(HashMap::new());
}

/// The per-em advances of the shaped clusters of Thai run `run`, in order; `None` when the Thai face can't shape it.
fn thai_advances(run: &str) -> Option<std::rc::Rc<[f64]>> {
    let shape = |run: &str| -> Option<std::rc::Rc<[f64]>> {
        #[cfg(test)]
        SHAPED_FOR_WIDTH.with(|n| n.set(n.get() + 1));
        shape_thai(run).ok().map(|clusters| clusters.iter().map(|c| c.advance).collect())
    };
    if run.len() > MAX_REMEMBERED_RUN {
        return shape(run);
    }
    THAI_ADVANCES.with(|cache| {
        if let Some(known) = cache.borrow().get(run) {
            return known.clone();
        }
        let advances = shape(run);
        let mut cache = cache.borrow_mut();
        if cache.len() >= MAX_REMEMBERED_RUNS {
            cache.clear();
        }
        cache.insert(run.to_string(), advances.clone());
        advances
    })
}

// Thai runs shaped by `thai_width` on this thread, for the test that it remembers them.
#[cfg(test)]
thread_local! {
    static SHAPED_FOR_WIDTH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The width of `pieces` at `size`, with `spacing` after each shaped cluster (as `Tc` moves the
/// pen; the caller measures it into `latin`'s widths).
pub fn pieces_width(pieces: &[Piece], size: f64, spacing: f64, latin: impl Fn(&str, f64) -> f64) -> f64 {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Latin(s) => latin(s, size),
            // Each cluster is shown on its own, so the spacing follows each once.
            Piece::Shaped(clusters) => clusters.iter().map(|c| c.advance * size + spacing).sum::<f64>(),
        })
        .sum()
}

/// The shaped clusters of `lines`' pieces, for [`ShapedFonts::new`].
pub fn clusters<'a>(lines: impl IntoIterator<Item = &'a [Piece]>) -> impl Iterator<Item = &'a ShapedCluster> {
    lines.into_iter().flatten().flat_map(|p| match p {
        Piece::Shaped(clusters) => clusters.as_slice(),
        Piece::Latin(_) => &[],
    })
}

/// What makes two clusters the same Type 3 glyph: text, glyphs, offsets and advance (bit for bit;
/// equal clusters come from the same font units).
type ClusterKey = (ShapedScript, String, Vec<(u32, u64, u64)>, u64);

fn cluster_key(c: &ShapedCluster) -> ClusterKey {
    (c.script, c.text.clone(), c.glyphs.iter().map(|(id, [x, y])| (*id, x.to_bits(), y.to_bits())).collect(), c.advance.to_bits())
}

/// The distinct clusters of a long text, in the order they first come: all [`ShapedFonts::new`] needs of it.
#[derive(Default)]
pub struct Distinct {
    seen: HashSet<ClusterKey>,
    clusters: Vec<ShapedCluster>,
}

impl Distinct {
    /// Keep the clusters of a line that aren't kept yet.
    pub fn add(&mut self, line: Vec<Piece>) {
        for p in line {
            let Piece::Shaped(clusters) = p else { continue };
            self.clusters.extend(clusters.into_iter().filter(|c| self.seen.insert(cluster_key(c))));
        }
    }

    pub fn clusters(&self) -> &[ShapedCluster] {
        &self.clusters
    }
}

/// The Type 3 fonts that draw a set of shaped clusters, one glyph per distinct cluster. The
/// default has none (for text with nothing shaped).
#[derive(Default)]
pub struct ShapedFonts {
    index: HashMap<ClusterKey, usize>,
    /// Each font's resource name.
    names: Vec<String>,
}

impl ShapedFonts {
    /// Build the fonts for `clusters` into `fonts`, under names starting `prefix` that neither
    /// `taken` (the page's fonts) nor `fonts` already has. `outline` gives a glyph's outline in its
    /// script's face (the craft-fonts faces, or a stand-in in tests). `store` keeps each new
    /// object and returns what refers to it: `doc.add` as a reference, or the object itself for
    /// an appearance that isn't in a document yet, whose streams [`store_streams`] then moves in.
    ///
    /// Every outline is read before anything is stored, so a failure (and the cluster it came
    /// from) leaves the document as it was.
    pub fn new<'a>(
        clusters: impl IntoIterator<Item = &'a ShapedCluster>,
        outline: impl Fn(ShapedScript, u32) -> Result<GlyphOutline, GlyphError>,
        taken: &Dict,
        fonts: &mut Dict,
        prefix: &str,
        store: &mut dyn FnMut(Object) -> Object,
    ) -> Result<Self, (GlyphError, &'a ShapedCluster)> {
        let mut keys: Vec<&ShapedCluster> = Vec::new();
        let mut index: HashMap<ClusterKey, usize> = HashMap::new();
        for c in clusters {
            index.entry(cluster_key(c)).or_insert_with(|| {
                keys.push(c);
                keys.len() - 1
            });
        }
        let mut outlines = HashMap::new();
        for c in &keys {
            for (id, _) in &c.glyphs {
                if let std::collections::hash_map::Entry::Vacant(entry) = outlines.entry((c.script, *id)) {
                    entry.insert(outline(c.script, *id).map_err(|e| (e, *c))?);
                }
            }
        }
        // A name no font on the page has, so items never replace each other's fonts (object
        // numbers alone don't do: a full save renumbers objects but keeps resource names).
        let mut taken_names: HashSet<Vec<u8>> = taken.iter().chain(fonts.iter()).map(|(name, _)| name.clone()).collect();
        let mut names = Vec::new();
        for (i, chunk) in keys.chunks(GLYPHS_PER_FONT).enumerate() {
            let font = type3_font(chunk, &outlines, store);
            let font = store(Object::Dict(font));
            let number = font.as_ref().map_or(i + 1, |r| r.num as usize);
            let mut name = format!("{prefix}{number}");
            let mut suffix = 0usize;
            while taken_names.contains(name.as_bytes()) {
                suffix = suffix.saturating_add(1);
                name = format!("{prefix}{number}_{suffix}");
            }
            taken_names.insert(name.clone().into_bytes());
            fonts.set(name.clone().into_bytes(), font);
            names.push(name);
        }
        Ok(ShapedFonts { index, names })
    }

    /// The font resource name and code that show `c`, if it was one of the clusters.
    pub fn code(&self, c: &ShapedCluster) -> Option<(&str, u8)> {
        let &k = self.index.get(&cluster_key(c))?;
        let name = self.names.get(k / GLYPHS_PER_FONT)?;
        // Codes start at 1; k % 240 + 1 is at most 240.
        Some((name.as_str(), u8::try_from(k % GLYPHS_PER_FONT + 1).ok()?))
    }

    /// Show `clusters` inside `BT … ET` from `pen` on baseline `y` at `size`, each placed with its
    /// own `Tm`, `spacing` after each and `word_spacing` more after a space. `current` is the
    /// shaped font the text state has selected (`None` after another font); returns the pen
    /// after the clusters.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &self,
        out: &mut Vec<u8>,
        clusters: &[ShapedCluster],
        mut pen: f64,
        y: f64,
        size: f64,
        spacing: f64,
        word_spacing: f64,
        current: &mut Option<usize>,
    ) -> f64 {
        for c in clusters {
            let Some(&k) = self.index.get(&cluster_key(c)) else { continue };
            let Some(name) = self.names.get(k / GLYPHS_PER_FONT) else { continue };
            let code = u8::try_from(k % GLYPHS_PER_FONT + 1).unwrap_or(1);
            if *current != Some(k / GLYPHS_PER_FONT) {
                out.extend(format!("/{name} {} Tf ", n(size)).bytes());
                *current = Some(k / GLYPHS_PER_FONT);
            }
            out.extend(format!("1 0 0 1 {} {} Tm ", n(pen), n(y)).bytes());
            out.extend(literal(&[code]));
            out.extend_from_slice(b" Tj\n");
            pen += c.advance * size + spacing + if c.text == " " { word_spacing } else { 0.0 };
        }
        pen
    }

    /// Show a line's `pieces` inside `BT … ET` from `x` on baseline `y` at `size`: shaped clusters
    /// in their Type 3 fonts, the rest in the font `latin` (which the text state has selected when
    /// `current` is `None`), written by `encode` and `measure`d. `current` is as for [`Self::show`].
    #[allow(clippy::too_many_arguments)]
    pub fn show_line(
        &self,
        out: &mut Vec<u8>,
        pieces: &[Piece],
        x: f64,
        y: f64,
        size: f64,
        latin: &str,
        encode: impl Fn(&str) -> Vec<u8>,
        measure: impl Fn(&str) -> f64,
        current: &mut Option<usize>,
    ) {
        let mut pen = x;
        for p in pieces {
            match p {
                Piece::Latin(s) => {
                    if current.take().is_some() {
                        out.extend(format!("/{latin} {} Tf ", n(size)).bytes());
                    }
                    out.extend(format!("1 0 0 1 {} {} Tm ", n(pen), n(y)).bytes());
                    out.extend(literal(&encode(s)));
                    out.extend_from_slice(b" Tj\n");
                    pen += measure(s);
                }
                Piece::Shaped(clusters) => pen = self.show(out, clusters, pen, y, size, 0.0, 0.0, current),
            }
        }
    }
}

/// `lines` as a generated appearance not yet in a document draws them: each line's pieces, its
/// Thai shaped, and the Type 3 fonts for that Thai built into `fonts` (the form's font resources)
/// as direct objects, whose streams [`store_streams`] moves into the document with the
/// appearance. Thai the face can't draw, and every line when a glyph can't be read, is left to the
/// standard font, whose encoder writes `?` for it; [`first_undrawable`] reports that.
pub fn appearance_lines(lines: &[String], fonts: &mut Dict) -> (Vec<Vec<Piece>>, ShapedFonts) {
    fallback_appearance_lines(lines, true, false, fonts)
}

/// [`appearance_lines`] with the pieces [`fallback_pieces`] splits each line into: its Thai with
/// `thai`, and with `latin` the [`bundled_fallback`] characters the standard fonts lack, Han in one
/// face for all of them. Their Type 3 fonts are named `PCTh…` when Thai is drawn, else
/// `PCLa…`. A line whose runs can't be shaped, and every line when a glyph can't be read, is left
/// to the standard font, which writes `?` for what it lacks; the caller reports that.
pub fn fallback_appearance_lines(lines: &[String], thai: bool, latin: bool, fonts: &mut Dict) -> (Vec<Vec<Piece>>, ShapedFonts) {
    lines_with(lines, thai, latin, Faces::of_lines(lines.iter().map(String::as_str)), fonts)
}

/// [`fallback_appearance_lines`] with the `faces` of the text the lines are from.
pub fn lines_with(lines: &[String], thai: bool, latin: bool, faces: Faces, fonts: &mut Dict) -> (Vec<Vec<Piece>>, ShapedFonts) {
    let plain = |l: &String| vec![Piece::Latin(l.clone())];
    let needs = |c: char| (thai && is_thai(c)) || (latin && bundled_fallback(c));
    let pieces: Vec<Vec<Piece>> = lines
        .iter()
        .map(|l| if l.chars().any(needs) { pieces_with(l, thai, latin, faces, None).unwrap_or_else(|_| plain(l)) } else { plain(l) })
        .collect();
    let prefix = if thai { "PCTh" } else { "PCLa" };
    match ShapedFonts::new(clusters(pieces.iter().map(Vec::as_slice)), shaped_glyph, &Dict::new(), fonts, prefix, &mut |o| o).map_err(|(e, _)| e) {
        Ok(shaped) => (pieces, shaped),
        Err(_) => (lines.iter().map(plain).collect(), ShapedFonts::default()),
    }
}

/// `line` drawn on a page of its own accord: its pieces, and the fonts that draw what the standard one
/// lacks, built into `fonts` as direct objects ([`store_streams`]) under names starting `prefix` that
/// neither `taken` nor `fonts` has. An error, with nothing built, when a face can't draw it.
pub fn line_fonts(line: &str, faces: Faces, taken: &Dict, fonts: &mut Dict, prefix: &str) -> Result<(Vec<Piece>, ShapedFonts), GlyphError> {
    let pieces = faces.pieces(line)?;
    let shaped = ShapedFonts::new(clusters([pieces.as_slice()]), shaped_glyph, taken, fonts, prefix, &mut |o| o).map_err(|(e, _)| e)?;
    Ok((pieces, shaped))
}

/// How far the Thai glyphs of `line` reach below and above its baseline, in em units; `None`
/// without Thai, or with Thai the face can't draw.
pub fn thai_reach(line: &str) -> Option<[f64; 2]> {
    if !line.chars().any(is_thai) {
        return None;
    }
    let pieces = thai_pieces(line).ok()?;
    let mut reach: Option<[f64; 2]> = None;
    for c in clusters([pieces.as_slice()]) {
        for (id, [_, dy]) in &c.glyphs {
            let g = shaped_glyph(c.script, *id).ok()?;
            if !g.contours.is_empty() {
                let b = [g.bbox[1] + dy, g.bbox[3] + dy];
                reach = Some(reach.map_or(b, |r| [r[0].min(b[0]), r[1].max(b[1])]));
            }
        }
    }
    reach
}

/// The first character of `s` a generated appearance would draw as `?`: one the standard fonts
/// (WinAnsiEncoding) can't draw and that isn't Thai, or Thai on a line the Thai face can't draw
/// (this build has none, or it lacks a character). Line breaks don't count.
pub fn first_undrawable(s: &str) -> Option<char> {
    s.split(['\n', '\r']).find_map(first_undrawable_in_line)
}

/// [`first_undrawable`] for one line drawn as it is: a line break in it counts.
pub fn first_undrawable_in_line(line: &str) -> Option<char> {
    let thai_fails = line.chars().any(is_thai) && thai_pieces(line).is_err();
    line.chars().find(|c| if is_thai(*c) { thai_fails } else { !crate::win_ansi_encodable(*c) })
}

/// [`first_undrawable`] for text drawn with the bundled faces too
/// ([`fallback_appearance_lines`] with `thai` and `latin`): `č`, `Ж`, `北` and `س` are drawn, where this
/// build has their faces.
pub fn first_undrawable_with_latin(s: &str) -> Option<char> {
    s.split(['\n', '\r']).find_map(first_undrawable_with_latin_in_line)
}

/// [`first_undrawable_with_latin`] for one line drawn as it is: a line break in it counts.
pub fn first_undrawable_with_latin_in_line(line: &str) -> Option<char> {
    let fails = line.chars().any(needs_fallback) && fallback_pieces(line, true, true).is_err();
    line.chars().find(|c| !crate::win_ansi_encodable(*c) && (fails || !needs_fallback(*c)))
}

/// Whether a bundled face draws `c` where the standard fonts can't: Thai, or [`bundled_fallback`].
pub fn needs_fallback(c: char) -> bool {
    is_thai(c) || bundled_fallback(c)
}

/// Why the Thai in `text` can't be drawn ([`thai_message`]): this build has no Thai face, or the
/// face lacks a character. For tools that refuse such text rather than write `?`; `None` when all
/// of its Thai draws, or it has none.
pub fn thai_refusal(text: &str) -> Option<String> {
    text.split(['\n', '\r']).filter(|l| l.chars().any(is_thai)).find_map(|l| thai_pieces(l).err().map(|e| thai_message(e, l)))
}

/// [`type3_font`] written into `doc`, with its glyphs, descriptor and ToUnicode as objects of their
/// own: for content that draws `clusters` (at most [`GLYPHS_PER_FONT`]) as codes 1… directly.
pub fn add_type3_font(
    doc: &mut Document,
    clusters: &[&ShapedCluster],
    outlines: &HashMap<(ShapedScript, u32), GlyphOutline>,
) -> pdfcraft_cos::ObjRef {
    let font = type3_font(clusters, outlines, &mut |o| Object::Ref(doc.add(o)));
    doc.add(Object::Dict(font))
}

/// A Type 3 font with `clusters` as codes 1…, each drawn from its script face's glyph `outlines`.
fn type3_font(clusters: &[&ShapedCluster], outlines: &HashMap<(ShapedScript, u32), GlyphOutline>, store: &mut dyn FnMut(Object) -> Object) -> Dict {
    let mut charprocs = Dict::new();
    let mut differences = vec![Object::Int(1)];
    let mut widths = Vec::with_capacity(clusters.len());
    let mut bbox = [0.0f64; 4];
    let mut to_unicode = Vec::new();
    for (i, c) in clusters.iter().enumerate() {
        let code = i + 1;
        // Glyph space is 1000 units per em.
        let mut paths = Vec::new();
        let mut ink: Option<[f64; 4]> = None;
        for (id, [dx, dy]) in &c.glyphs {
            let Some(g) = outlines.get(&(c.script, *id)) else { continue };
            for contour in &g.contours {
                // A ten-thousandth of an em is finer than any printer; more digits only make the file larger.
                let unit = |v: f64| (v * 10_000.0).round() / 10.0;
                let mut last = None;
                for p in contour {
                    let at = [unit(p[0] + dx), unit(p[1] + dy)];
                    if last != Some(at) {
                        paths.extend(format!("{} {} {}\n", n(at[0]), n(at[1]), if last.is_none() { "m" } else { "l" }).bytes());
                    }
                    last = Some(at);
                }
                paths.extend_from_slice(b"h\n");
                let b = [g.bbox[0] + dx, g.bbox[1] + dy, g.bbox[2] + dx, g.bbox[3] + dy];
                ink = Some(ink.map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]));
            }
        }
        // Rounded outwards so no ink is clipped.
        let [x0, y0, x1, y1] =
            ink.map_or([0.0; 4], |b| [(b[0] * 1000.0).floor(), (b[1] * 1000.0).floor(), (b[2] * 1000.0).ceil(), (b[3] * 1000.0).ceil()]);
        bbox = [bbox[0].min(x0), bbox[1].min(y0), bbox[2].max(x1), bbox[3].max(y1)];
        let mut proc = format!("{} 0 {} {} {} {} d1\n", n(c.advance * 1000.0), n(x0), n(y0), n(x1), n(y1)).into_bytes();
        if !paths.is_empty() {
            proc.extend(paths);
            proc.extend_from_slice(b"f\n");
        }
        let glyph = format!("g{code:02X}");
        charprocs.set(glyph.clone().into_bytes(), store(Object::Stream(Stream::flate(Dict::new(), &proc))));
        differences.push(Object::name(&glyph));
        widths.push(Object::Real((c.advance * 1000.0).round()));
        if !c.text.is_empty() {
            let hex: String = c.text.encode_utf16().map(|u| format!("{u:04X}")).collect();
            to_unicode.push(format!("<{code:02X}> <{hex}>\n"));
        }
    }
    let mut cmap = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CMapType 2 def\n1 begincodespacerange\n<01> <FF>\nendcodespacerange\n",
    );
    // A CMap block holds at most 100 entries.
    for block in to_unicode.chunks(100) {
        cmap.push_str(&format!("{} beginbfchar\n{}endbfchar\n", block.len(), block.concat()));
    }
    cmap.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    let cmap = store(Object::Stream(Stream::flate(Dict::new(), cmap.as_bytes())));
    // The face's family when every glyph comes from one script; without the face, the script's
    // name (as Arabic items were always named).
    let family = match clusters.first().map(|c| c.script).filter(|s| clusters.iter().all(|c| c.script == *s)) {
        Some(script) => script.font().map_or(
            match script {
                ShapedScript::Arabic => "Arabic",
                ShapedScript::Hebrew => "Hebrew",
                ShapedScript::Thai => "Thai",
                ShapedScript::Latin => "Inter",
                ShapedScript::LatinBold => "InterSemiBold",
                ShapedScript::JapaneseBold => "JapaneseBold",
                ShapedScript::JapaneseSerif => "JapaneseSerif",
                ShapedScript::Devanagari => "Devanagari",
                ShapedScript::Georgian => "Georgian",
                ShapedScript::Japanese => "Japanese",
                ShapedScript::Chinese => "Chinese",
                ShapedScript::Korean => "Korean",
            },
            |f| f.family,
        ),
        None => "Brother Pdfly Shaped Text",
    };
    let mut descriptor = Dict::new();
    descriptor.set(b"Type".to_vec(), Object::name("FontDescriptor"));
    descriptor.set(b"FontName".to_vec(), Object::name(&family.replace(' ', "")));
    descriptor.set(b"FontFamily".to_vec(), Object::String(PdfString::literal(family.as_bytes().to_vec())));
    descriptor.set(b"Flags".to_vec(), Object::Int(4));
    descriptor.set(b"ItalicAngle".to_vec(), Object::Int(0));
    let mut encoding = Dict::new();
    encoding.set(b"Type".to_vec(), Object::name("Encoding"));
    encoding.set(b"Differences".to_vec(), Object::Array(differences));
    let mut font = Dict::new();
    font.set(b"Type".to_vec(), Object::name("Font"));
    font.set(b"Subtype".to_vec(), Object::name("Type3"));
    font.set(b"FontDescriptor".to_vec(), store(Object::Dict(descriptor)));
    font.set(b"FontBBox".to_vec(), Object::Array(bbox.iter().map(|v| Object::Real(*v)).collect()));
    font.set(
        b"FontMatrix".to_vec(),
        Object::Array(vec![Object::Real(0.001), Object::Int(0), Object::Int(0), Object::Real(0.001), Object::Int(0), Object::Int(0)]),
    );
    font.set(b"FirstChar".to_vec(), Object::Int(1));
    font.set(b"LastChar".to_vec(), Object::Int(clusters.len() as i64));
    font.set(b"Widths".to_vec(), Object::Array(widths));
    font.set(b"Encoding".to_vec(), Object::Dict(encoding));
    font.set(b"CharProcs".to_vec(), Object::Dict(charprocs));
    font.set(b"ToUnicode".to_vec(), cmap);
    font
}

/// Most levels of dictionaries and arrays [`store_streams`] looks into: a Type 3 font in a form's
/// resources is four deep (`/Font` → font → `/CharProcs` → glyph).
const STREAM_DEPTH: usize = 8;

/// Move the streams written into `d` (the fonts [`ShapedFonts::new`] built for an appearance not
/// yet in a document) into `doc` as objects of their own, leaving references: a stream is never a
/// direct object (ISO 32000-2 §7.3.8).
pub fn store_streams(doc: &mut Document, d: &mut Dict) {
    fn walk(doc: &mut Document, o: &mut Object, depth: usize) {
        if depth > STREAM_DEPTH {
            return;
        }
        match o {
            Object::Stream(_) => {
                let Object::Stream(mut s) = std::mem::replace(o, Object::Null) else { return };
                walk_dict(doc, &mut s.dict, depth + 1);
                *o = Object::Ref(doc.add(Object::Stream(s)));
            }
            Object::Dict(d) => walk_dict(doc, d, depth + 1),
            Object::Array(a) => a.iter_mut().for_each(|o| walk(doc, o, depth + 1)),
            _ => {}
        }
    }
    fn walk_dict(doc: &mut Document, d: &mut Dict, depth: usize) {
        let keys: Vec<Vec<u8>> =
            d.iter().filter(|(_, v)| matches!(v, Object::Stream(_) | Object::Dict(_) | Object::Array(_))).map(|(k, _)| k.clone()).collect();
        for k in keys {
            if let Some(v) = d.get_mut(&k) {
                walk(doc, v, depth);
            }
        }
    }
    walk_dict(doc, d, 0);
}

/// Format a number for content streams (up to three decimals).
fn n(v: f64) -> String {
    let s = format!("{:.3}", if v.abs() < 5e-4 { 0.0 } else { v });
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(width: f64) -> GlyphOutline {
        GlyphOutline { contours: vec![vec![[0.0, -0.4], [width, -0.4], [width, 1.1], [0.0, 1.1]]], width, bbox: [0.0, -0.4, width, 1.1] }
    }

    fn cluster(text: &str, id: u32) -> ShapedCluster {
        ShapedCluster { script: ShapedScript::Thai, glyphs: vec![(id, [0.0, 0.0])], advance: 0.5, text: text.into() }
    }

    #[test]
    fn appearance_fonts_keep_their_streams_until_stored_then_refer_to_them() {
        let clusters = [cluster("น้ำ", 1), cluster("ก", 2), cluster("น้ำ", 1)];
        let mut fonts = Dict::new();
        let made = ShapedFonts::new(&clusters, |_, _| Ok(boxed(0.5)), &Dict::new(), &mut fonts, "PCTh", &mut |o| o).unwrap();
        assert_eq!(made.code(&clusters[0]), Some(("PCTh1", 1)));
        assert_eq!(made.code(&clusters[1]), Some(("PCTh1", 2)), "a repeated cluster is one glyph");
        let mut line = Vec::new();
        let pieces = [Piece::Latin("a".into()), Piece::Shaped(clusters[..1].to_vec()), Piece::Latin("b".into())];
        made.show_line(&mut line, &pieces, 0.0, 0.0, 10.0, "Helv", |s| s.as_bytes().to_vec(), |_| 1.0, &mut None);
        let shown = String::from_utf8_lossy(&line).into_owned();
        assert_eq!(shown, "1 0 0 1 0 0 Tm (a) Tj\n/PCTh1 10 Tf 1 0 0 1 1 0 Tm (\u{1}) Tj\n/Helv 10 Tf 1 0 0 1 6 0 Tm (b) Tj\n");
        let mut out = Vec::new();
        let mut current = None;
        let pen = made.show(&mut out, &clusters, 10.0, 20.0, 10.0, 0.0, 0.0, &mut current);
        assert_eq!(pen, 25.0);
        assert_eq!(String::from_utf8_lossy(&out).matches(" Tf").count(), 1, "one font selection for one font");
        let mut doc = Document::new_empty();
        let mut res = Dict::new();
        res.set(b"Font".to_vec(), Object::Dict(fonts));
        store_streams(&mut doc, &mut res);
        let font = res.get(b"Font").and_then(Object::as_dict).and_then(|f| f.get(b"PCTh1")).and_then(Object::as_dict).unwrap();
        assert!(matches!(font.get(b"ToUnicode"), Some(Object::Ref(_))));
        let procs = font.get(b"CharProcs").and_then(Object::as_dict).unwrap();
        assert!(procs.iter().count() == 2 && procs.iter().all(|(_, v)| matches!(v, Object::Ref(_))));
    }

    #[test]
    fn a_missing_glyph_names_its_cluster_and_writes_nothing() {
        let clusters = [cluster("ก", 2)];
        let mut fonts = Dict::new();
        let mut stored = 0;
        let made = ShapedFonts::new(&clusters, |_, _| Err(GlyphError::Missing), &Dict::new(), &mut fonts, "PCTh", &mut |o| {
            stored += 1;
            o
        });
        assert!(matches!(made, Err((GlyphError::Missing, c)) if c.text == "ก"));
        assert_eq!((stored, fonts.iter().count()), (0, 0));
    }

    /// #6822: Greek, and the Latin and Cyrillic letters WinAnsiEncoding lacks, are shaped with the
    /// bundled Inter face, which every build has; what WinAnsi holds stays the standard font's.
    #[test]
    fn letters_the_standard_fonts_lack_are_shaped_with_the_bundled_face() {
        assert!(latin_fallback('Γ') && latin_fallback('ř') && latin_fallback('ж'));
        assert!(!latin_fallback('é') && !latin_fallback('a') && !latin_fallback('\n') && !latin_fallback('北') && !latin_fallback('ก'));
        // Text WinAnsi holds is one piece for the standard font, measured by it.
        assert_eq!(fallback_pieces("Café (±)", false, true).unwrap(), [Piece::Latin("Café (±)".into())]);
        assert_eq!(fallback_width("Café", 10.0, false, true, |s, size| s.chars().count() as f64 * size), 40.0);
        // Greek words, with the standard font's space between them.
        let pieces = fallback_pieces("Γειά σου", false, true).unwrap();
        assert!(
            matches!(&pieces[..], [Piece::Shaped(a), Piece::Latin(sp), Piece::Shaped(b)] if sp == " " && a.len() == 4 && b.len() == 3),
            "{pieces:?}"
        );
        let text: String = clusters([pieces.as_slice()]).map(|c| c.text.as_str()).collect();
        assert_eq!(text, "Γειάσου", "each character copies once");
        assert!(clusters([pieces.as_slice()]).all(|c| c.script == ShapedScript::Latin && c.advance > 0.0));
        assert!(fallback_width("Γειά", 10.0, false, true, |_, _| 0.0) > 0.0);
        // Mixed: the Latin stays the standard font's.
        let mixed = fallback_pieces("Name: Γειά ok", false, true).unwrap();
        assert!(matches!(&mixed[..], [Piece::Latin(a), Piece::Shaped(_), Piece::Latin(b)] if a == "Name: " && b == " ok"), "{mixed:?}");
        // A combining accent the standard font lacks takes its letter with it.
        let accent = fallback_pieces("Cafe\u{301}!", false, true).unwrap();
        assert!(
            matches!(&accent[..], [Piece::Latin(a), Piece::Shaped(c), Piece::Latin(b)] if a == "Caf" && b == "!" && c.iter().map(|c| c.text.as_str()).collect::<String>() == "e\u{301}"),
            "{accent:?}"
        );
        // Characters that show nothing are left out, not refused.
        assert_eq!(fallback_pieces("a\u{2060}b\u{feff}", false, true).unwrap(), [Piece::Latin("ab".into())]);
        // Without `latin`, nothing changes.
        assert_eq!(fallback_pieces("Γειά", false, false).unwrap(), [Piece::Latin("Γειά".into())]);
        // The fonts are built under PCLa names, and a character no face here has stays `?`.
        let mut fonts = Dict::new();
        let (lines, shaped) = fallback_appearance_lines(&["Γειά \u{12000}".to_string()], false, true, &mut fonts);
        assert!(fonts.iter().any(|(k, _)| k.starts_with(b"PCLa")));
        assert!(matches!(&lines[0][..], [Piece::Shaped(c), Piece::Latin(rest)] if shaped.code(&c[0]).is_some() && rest == " \u{12000}"), "{lines:?}");
        assert_eq!(first_undrawable_with_latin_in_line(" \u{12000}"), Some('\u{12000}'));
        assert_eq!(first_undrawable_in_line(" 北"), Some('北'));
    }

    /// Chinese, Japanese and Korean take the face of their script, one for all the Han of a text, and Arabic
    /// and Hebrew are laid out right to left with their letters joined (#4713).
    #[test]
    fn other_scripts_are_drawn_from_their_faces() {
        if crate::document_korean_font().is_none() || crate::document_chinese_font().is_none() || crate::document_arabic_font().is_none() {
            assert_eq!(first_undrawable_with_latin("ok 北"), Some('北'), "without the faces it is still reported");
            return;
        }
        let scripts = |line: &str| -> Vec<ShapedScript> {
            let pieces = fallback_pieces(line, true, true).unwrap();
            let mut all: Vec<ShapedScript> = clusters([pieces.as_slice()]).map(|c| c.script).collect();
            all.dedup();
            all
        };
        assert_eq!(scripts("東京タワー"), [ShapedScript::Japanese]);
        assert_eq!(scripts("欢迎北京"), [ShapedScript::Chinese], "one face for the line, though the Japanese one has some of it");
        assert_eq!(scripts("안녕"), [ShapedScript::Korean]);
        for text in ["東京タワー", "欢迎，北京。", "안녕하세요", "سارة المنصوري", "שלום (עולם) 12"] {
            assert_eq!(first_undrawable_with_latin(text), None, "{text}");
        }
        // Drawn from the last letter to the first, the number in between left to right.
        let pieces = fallback_pieces("سلام 12 (ab)", true, true).unwrap();
        let drawn: String = pieces
            .iter()
            .map(|p| match p {
                Piece::Latin(s) => s.clone(),
                Piece::Shaped(c) => c.iter().map(|c| c.text.as_str()).collect(),
            })
            .collect();
        let place = |s: &str| drawn.find(s).unwrap_or_else(|| panic!("{s} in {drawn}"));
        assert!(place("ab") < place("12") && place("12") < place("م") && place("م") < place("س"), "{drawn}");
        // The joined letters are other glyphs than the letters alone.
        let glyphs = |s: &str| -> std::collections::BTreeSet<u32> {
            clusters([fallback_pieces(s, true, true).unwrap().as_slice()]).flat_map(|c| c.glyphs.clone()).map(|g| g.0).collect()
        };
        assert!(glyphs("بب").difference(&glyphs("ب")).count() >= 2);
        // A part of a text is as wide as the text's face draws it, whatever it would take alone.
        let em = |faces: Faces| faces.width("，。", 1.0, true, |_, _| 0.0);
        assert!((em(Faces::of("，。")) - fallback_width("，。", 1.0, true, true, |_, _| 0.0)).abs() < 1e-9);
        assert!(em(Faces::of("欢迎，。")) > em(Faces::of("東京，。")) * 1.02, "the Chinese face sets the marks wider");
        // Lines of one text share the face, whatever each could do alone.
        let (lines, _) = fallback_appearance_lines(&["北京".into(), "欢迎".into()], true, true, &mut Dict::new());
        assert!(clusters(lines.iter().map(Vec::as_slice)).all(|c| c.script == ShapedScript::Chinese));
    }

    /// Hindi and Georgian have faces: a joiner stays in its word, and a line never breaks before a vowel sign.
    #[test]
    fn hindi_and_georgian_are_drawn_from_their_faces() {
        if crate::document_devanagari_font().is_none() || crate::document_georgian_font().is_none() {
            return;
        }
        for (text, script) in [("हिन्दी", ShapedScript::Devanagari), ("क्\u{200d}ष", ShapedScript::Devanagari), ("საქართველო", ShapedScript::Georgian)]
        {
            let pieces = fallback_pieces(text, true, true).unwrap();
            assert!(matches!(&pieces[..], [Piece::Shaped(c)] if c.iter().all(|c| c.script == script)), "{pieces:?}");
            assert_eq!(first_undrawable_with_latin(text), None);
        }
        // The vowel sign typed after its letter is drawn before it, in one cluster that copies as typed.
        let ki = shape(ShapedScript::Devanagari, "कि", false).unwrap();
        assert_eq!(ki.len(), 1);
        assert!(ki[0].text == "कि" && ki[0].glyphs.len() == 2, "{ki:?}");
        let lines =
            crate::wrap_with("किताबकिताबकिताब", 10.0, 20.0, |s, size| fallback_width(s, size, true, true, |_, _| 0.0));
        assert!(lines.len() > 2 && lines.iter().all(|l| l.chars().next().is_some_and(|c| !joins_previous(c))), "{lines:?}");
    }

    /// Beside bold text the letters are bold, and Japanese takes serifs beside Times, where there are such faces.
    #[test]
    fn letters_take_the_weight_and_serifs_of_the_text_beside_them() {
        let scripts = |line: &str, font: crate::Std14| -> Vec<ShapedScript> {
            let pieces = Faces::of(line).beside(font).pieces(line).unwrap();
            let mut all: Vec<ShapedScript> = clusters([pieces.as_slice()]).map(|c| c.script).collect();
            all.dedup();
            all
        };
        assert_eq!(scripts("Жълт", crate::Std14::HelveticaBold), [ShapedScript::LatinBold]);
        assert_eq!(scripts("Жълт", crate::Std14::TimesRoman), [ShapedScript::Latin]);
        if crate::document_japanese_font().is_none() || crate::document_chinese_font().is_none() {
            return;
        }
        assert_eq!(scripts("東京タワー", crate::Std14::HelveticaBold), [ShapedScript::JapaneseBold]);
        assert_eq!(scripts("東京タワー", crate::Std14::TimesRoman), [ShapedScript::JapaneseSerif]);
        assert_eq!(scripts("欢迎", crate::Std14::HelveticaBold), [ShapedScript::Chinese], "there is no bold Chinese face");
    }

    #[test]
    fn thai_runs_are_shaped_and_the_rest_left_to_the_standard_font() {
        assert_eq!(thai_pieces("Hello").unwrap(), [Piece::Latin("Hello".into())]);
        assert!(joins_previous('\u{0E49}') && joins_previous('\u{0E33}') && !joins_previous('ก') && !joins_previous('a'));
        assert_eq!((first_undrawable("Café\nпривет"), thai_refusal("Café"), thai_reach("Hg")), (Some('п'), None, None));
        if crate::document_thai_font().is_none() {
            assert_eq!(thai_pieces("น้ำ 1"), Err(GlyphError::NoFont));
            assert!(thai_message(GlyphError::NoFont, "").contains("this build has none"));
            assert_eq!(thai_width("น้ำ", 10.0, |s, size| s.chars().count() as f64 * size), 30.0, "measured by the standard font");
            assert_eq!(first_undrawable("ok\nชื่อ น้ำ"), Some('ช'));
            assert!(thai_refusal("ok\nน้ำ").is_some_and(|m| m.contains("CRAFT_FONTS_DIR")));
            return;
        }
        assert_eq!((first_undrawable("ชื่อ: น้ำ\nOK"), thai_refusal("ชื่อ: น้ำ")), (None, None));
        assert_eq!(first_undrawable("น้ำ ☃"), Some('☃'));
        // Stacked marks reach above the em box's 0.9, a descender below its 0.3.
        let [_, top] = thai_reach("น้ำ").unwrap();
        let [bottom, _] = thai_reach("ฎู").unwrap();
        assert!(top > 0.95 && bottom < -0.35, "{top} {bottom}");
        let pieces = thai_pieces("ชื่อ: บุญฤทธิ์ 12").unwrap();
        assert!(matches!(&pieces[..], [Piece::Shaped(_), Piece::Latin(a), Piece::Shaped(_), Piece::Latin(b)] if a == ": " && b == " 12"));
        let text: String = clusters([pieces.as_slice()]).map(|c| c.text.as_str()).collect();
        assert_eq!(text, "ชื่อบุญฤทธิ์");
        assert!(thai_width("น้ำ", 10.0, |_, _| 0.0) > 0.0);
    }

    /// #10396: a Thai run measured again is not shaped again, and measures the same as `thai_pieces` and `pieces_width`
    /// give, at any size.
    #[test]
    fn a_thai_run_measured_again_is_not_shaped_again() {
        let latin = |s: &str, size: f64| s.chars().count() as f64 * size * 0.5;
        let text = "ชื่อ: บุญฤทธิ์ 12";
        let shaped = || SHAPED_FOR_WIDTH.with(std::cell::Cell::get);
        let first = thai_width(text, 10.0, latin);
        let after_first = shaped();
        for size in [10.0, 7.5, 31.0] {
            let expected = match thai_pieces(text) {
                Ok(pieces) => pieces_width(&pieces, size, 0.0, latin),
                Err(_) => latin(text, size),
            };
            assert_eq!(thai_width(text, size, latin).to_bits(), expected.to_bits(), "at {size}");
        }
        assert_eq!(shaped(), after_first, "the runs were shaped once, by the first measuring");
        assert_eq!(thai_width(text, 10.0, latin).to_bits(), first.to_bits());
    }
}
