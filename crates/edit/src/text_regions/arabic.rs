//! Existing Arabic text (and Persian, Urdu and the like), rewritten a row at a time: laid out from the right
//! by the bidirectional algorithm, its letters joined (#5727, #7243). A word keeps the document's own
//! font when the page already shows every form of its letters; a font embedded as a subset has no tables to
//! join letters by, but the words on the page show which glyph is which letter's initial, medial, final or
//! isolated form. Other words are drawn with the bundled Arabic face.

use pdfcraft_content::Op;
use pdfcraft_fonts::ShapedScript;
use pdfcraft_fonts::shaped_text::{Piece, fallback_pieces};
use pdfcraft_fonts::source_shaping::{ShapedGlyph, ShapedRun};
use unicode_bidi::{Level, ParagraphBidiInfo};

use super::{EditError, HashMap, Metrics, Object, TextLine};

/// Whether `c` belongs to an Arabic-script word: a letter, a vowel mark, the stretch between letters or a joiner.
pub(super) fn in_word(c: char) -> bool {
    joining(c) != Joining::None || matches!(c, '\u{0621}' | '\u{0674}' | '\u{200C}')
}

/// Whether `text` has letters of the Arabic script, which join and run from the right.
pub fn has_arabic(text: &str) -> bool {
    text.chars().any(|c| in_word(c) && !matches!(c, '\u{200C}' | '\u{200D}'))
}

/// Whether the rows of an Arabic paragraph's `draft` end at the paragraph's right edge: it runs from the
/// right, and the page doesn't set it from the left.
pub fn arabic_from_right(block: &super::TextBlock, lines: &[TextLine], draft: &str) -> bool {
    has_arabic(draft) && crate::bidi::rtl_base(draft) && !super::styled::left_edge_shared(block, lines)
}

/// How a letter joins the ones beside it (Unicode's ArabicShaping: `Joining_Type`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Joining {
    /// To neither.
    None,
    /// Only to the letter before it (`ا`, `د`, `و`).
    Right,
    /// To both.
    Dual,
    /// A mark, which letters join across.
    Transparent,
}

fn joining(c: char) -> Joining {
    match u32::from(c) {
        0x0621 | 0x0674 => Joining::None,
        0x0610..=0x061A | 0x064B..=0x065F | 0x0670 | 0x06D6..=0x06DC | 0x06DF..=0x06E4 | 0x06E7 | 0x06E8 | 0x06EA..=0x06ED => Joining::Transparent,
        0x0622..=0x0625 | 0x0627 | 0x0629 | 0x062F..=0x0632 | 0x0648 | 0x0671..=0x0673 | 0x0675..=0x0677 | 0x0688..=0x0699 | 0x06C0 => Joining::Right,
        0x06C3..=0x06CB | 0x06CD | 0x06CF | 0x06D2 | 0x06D3 | 0x06D5 | 0x06EE | 0x06EF => Joining::Right,
        0x0620..=0x064A | 0x066E | 0x066F | 0x0678..=0x06D3 | 0x06FA..=0x06FC | 0x06FF | 0x0750..=0x077F | 0x200D => Joining::Dual,
        _ => Joining::None,
    }
}

/// Whether the letter `a` joins the letter `b` that follows it.
fn joins(a: Option<&char>, b: Option<&char>) -> bool {
    a.is_some_and(|a| joining(*a) == Joining::Dual) && b.is_some_and(|b| matches!(joining(*b), Joining::Dual | Joining::Right))
}

fn is_alef(c: char) -> bool {
    matches!(c, '\u{0622}' | '\u{0623}' | '\u{0625}' | '\u{0627}' | '\u{0671}')
}

/// Letters drawn as one glyph, and whether they join the letter before and the one after them.
type Form = (String, bool, bool);

#[derive(Clone)]
struct Glyph {
    resource: String,
    code: Vec<u8>,
    width: f64,
}

/// How a glyph of a shaped row is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Drawn {
    /// By a code of a font the page has.
    Code(String, Vec<u8>),
    /// By the outline of a glyph of a bundled face.
    Outline(ShapedScript, u32),
}

/// What the rows of one paragraph are laid out with.
pub(super) struct ArabicRows {
    forms: HashMap<Form, Glyph>,
    /// The page shows a lam and the alef after it as two glyphs, so its font has no ligature for them.
    loose_lam: bool,
    /// The paragraph's fonts, its Arabic one first, for its digits, Latin words and punctuation.
    fonts: Vec<(String, Metrics)>,
    space: f64,
    rtl: bool,
    bold: bool,
}

/// One glyph the page shows, or a break between words.
enum Shown {
    Glyph { resource: String, code: Vec<u8>, width: f64, text: String },
    Break,
}

impl ArabicRows {
    pub(super) fn new(ops: &[Op], lines: &[TextLine], fonts: Vec<(String, Metrics)>, space: f64, rtl: bool, bold: bool) -> Self {
        let mut rows = Self { forms: HashMap::new(), loose_lam: false, fonts, space, rtl, bold };
        // A non-joiner parts a word in two here: the letters beside it are drawn as at a word's ends.
        let letter = |c: char| in_word(c) && c != '\u{200C}';
        let known: std::collections::HashSet<&str> =
            lines.iter().filter(|l| has_arabic(&l.text)).flat_map(|l| l.text.split(|c| !letter(c))).filter(|w| !w.is_empty()).collect();
        let faces: HashMap<&str, &Metrics> = rows.fonts.iter().map(|(name, m)| (name.as_str(), m)).collect();
        let shown = shown_glyphs(ops, &faces);
        let mut learned = Vec::new();
        for word in shown.split(|g| !matches!(g, Shown::Glyph { text, .. } if !text.is_empty() && text.chars().all(letter))) {
            // Drawn from the left, so its last letter comes first.
            let clusters: Vec<(&str, &String, &Vec<u8>, f64)> = word
                .iter()
                .rev()
                .filter_map(|g| match g {
                    Shown::Glyph { resource, code, width, text } => Some((text.as_str(), resource, code, *width)),
                    Shown::Break => None,
                })
                .collect();
            let text: String = clusters.iter().map(|c| c.0).collect();
            if clusters.is_empty() || !known.contains(text.as_str()) || text.chars().any(|c| joining(c) == Joining::Transparent) {
                continue;
            }
            for (i, (text, resource, code, width)) in clusters.iter().enumerate() {
                let before = i.checked_sub(1).and_then(|i| clusters.get(i)).and_then(|c| c.0.chars().last());
                let after = clusters.get(i + 1).and_then(|c| c.0.chars().next());
                let (first, last) = (text.chars().next(), text.chars().last());
                rows.loose_lam |= last == Some('\u{0644}') && after.is_some_and(is_alef);
                let form = ((*text).to_owned(), joins(before.as_ref(), first.as_ref()), joins(last.as_ref(), after.as_ref()));
                learned.push((form, Glyph { resource: (*resource).clone(), code: (*code).clone(), width: *width }));
            }
        }
        for (form, glyph) in learned {
            rows.forms.entry(form).or_insert(glyph);
        }
        rows
    }

    /// The glyphs of the page's font that show `word`, in typing order. `None` when it shows some of
    /// its letters' forms nowhere on the page.
    fn own_glyphs(&self, word: &str) -> Option<Vec<(String, &Glyph)>> {
        let letters: Vec<char> = word.chars().collect();
        let mut out = Vec::new();
        let mut at = 0;
        while at < letters.len() {
            // It draws nothing: the letters beside it don't join, which their forms say.
            if letters.get(at) == Some(&'\u{200C}') {
                at += 1;
                continue;
            }
            let before = at.checked_sub(1).and_then(|i| letters.get(i));
            let (text, glyph) = (1..=4.min(letters.len() - at)).rev().find_map(|length| {
                let part = letters.get(at..at + length)?;
                let after = letters.get(at + length);
                // A lam and an alef are one shape in nearly every font: apart, they'd be misspelt.
                if part.last() == Some(&'\u{0644}') && after.copied().is_some_and(is_alef) && !self.loose_lam {
                    return None;
                }
                let form = (part.iter().collect::<String>(), joins(before, part.first()), joins(part.last(), after));
                self.forms.get(&form).map(|glyph| (form.0, glyph))
            })?;
            at += text.chars().count();
            out.push((text, glyph));
        }
        Some(out)
    }

    /// Whether some word of `text` is drawn with the bundled face.
    pub(super) fn needs_face(&self, text: &str) -> bool {
        text.split(|c| !in_word(c)).any(|word| !word.is_empty() && self.own_glyphs(word).is_none())
    }

    /// One row of text in the order it is drawn, each glyph placed for a font size of 1.
    pub(super) fn shape(&self, text: &str) -> Result<(ShapedRun, Vec<Drawn>), EditError> {
        if text.len() > 262_144 {
            return Err(EditError::Invalid("shape one bounded text row at a time".into()));
        }
        let mut row = Row { glyphs: Vec::new(), drawn: Vec::new(), at: 0.0 };
        if !text.is_empty() {
            let base = if self.rtl { Level::rtl() } else { Level::ltr() };
            let info = ParagraphBidiInfo::new(text, Some(base));
            let (levels, runs) = info.visual_runs(0..text.len());
            for run in runs {
                let rtl = levels.get(run.start).is_some_and(Level::is_rtl);
                let kind = |c: char| if c == ' ' { 0 } else { 1 + usize::from(in_word(c)) };
                let mut parts: Vec<(usize, String)> = Vec::new();
                for c in text.get(run).unwrap_or_default().chars().filter(|c| !is_control(*c)) {
                    match parts.last_mut() {
                        Some((k, part)) if *k == kind(c) => part.push(c),
                        _ => parts.push((kind(c), c.to_string())),
                    }
                }
                if rtl {
                    parts.reverse();
                }
                for (kind, part) in parts {
                    match kind {
                        0 => row.at += self.space * part.len() as f64,
                        2 => self.word(&mut row, &part, rtl)?,
                        _ => self.other(&mut row, &part, rtl)?,
                    }
                }
            }
        }
        if !row.at.is_finite() || row.glyphs.len() > 65_534 {
            return Err(EditError::Invalid("shaped row exceeds its geometry budget".into()));
        }
        Ok((ShapedRun { glyphs: row.glyphs, advance: row.at }, row.drawn))
    }

    fn word(&self, row: &mut Row, word: &str, rtl: bool) -> Result<(), EditError> {
        if let Some(glyphs) = self.own_glyphs(word).filter(|_| rtl) {
            for (text, glyph) in glyphs.into_iter().rev() {
                row.push(text, Drawn::Code(glyph.resource.clone(), glyph.code.clone()), [0.0, 0.0]);
                row.at += glyph.width;
            }
            return Ok(());
        }
        let shaped = pdfcraft_fonts::shape_arabic(word, rtl).map_err(|e| crate::added::arabic_error(e, word))?;
        row.clusters(shaped);
        Ok(())
    }

    /// Digits, Latin words and punctuation: in the paragraph's fonts, else in the bundled faces.
    fn other(&self, row: &mut Row, part: &str, rtl: bool) -> Result<(), EditError> {
        let drawn: String = if rtl { part.chars().rev().map(crate::bidi::mirrored).collect() } else { part.to_owned() };
        if let Some((name, metrics, bytes)) = self.fonts.iter().find_map(|(name, m)| Some((name, m, m.encode(&drawn)?))) {
            let mut at = 0;
            for (code, length) in metrics.codes(&bytes) {
                let text = metrics.text_of(code).map(std::borrow::Cow::into_owned).unwrap_or_default();
                row.push(text, Drawn::Code(name.clone(), bytes.get(at..at + length).unwrap_or_default().to_vec()), [0.0, 0.0]);
                row.at += metrics.width(code);
                at += length;
            }
            return Ok(());
        }
        let refused = |e| EditError::Invalid(pdfcraft_fonts::shaped_text::latin_message(e, &drawn));
        for piece in fallback_pieces(&drawn, true, true).map_err(refused)? {
            match piece {
                Piece::Shaped(clusters) => row.clusters(clusters),
                Piece::Latin(text) => {
                    let latin = if self.bold { ShapedScript::LatinBold } else { ShapedScript::Latin };
                    row.clusters(pdfcraft_fonts::shape(latin, &text, false).map_err(refused)?);
                }
            }
        }
        Ok(())
    }
}

/// A row as it is built, from the left.
struct Row {
    glyphs: Vec<ShapedGlyph>,
    drawn: Vec<Drawn>,
    at: f64,
}

impl Row {
    fn push(&mut self, text: String, drawn: Drawn, offset: [f64; 2]) {
        let id = if let Drawn::Outline(_, id) = &drawn { *id } else { 0 };
        self.glyphs.push(ShapedGlyph { id: id.into(), position: [self.at + offset[0], offset[1]], text });
        self.drawn.push(drawn);
    }

    fn clusters(&mut self, clusters: Vec<pdfcraft_fonts::ShapedCluster>) {
        for cluster in clusters {
            for (i, (id, offset)) in cluster.glyphs.into_iter().enumerate() {
                self.push(if i == 0 { cluster.text.clone() } else { String::new() }, Drawn::Outline(cluster.script, id), offset);
            }
            self.at += cluster.advance;
        }
    }
}

fn is_control(c: char) -> bool {
    matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// The glyphs `ops` show in one of `faces`, in drawing order. A glyph takes the `/ActualText` that
/// stands for it alone (Chrome writes one round each joined letter), else its font's reading.
fn shown_glyphs(ops: &[Op], faces: &HashMap<&str, &Metrics>) -> Vec<Shown> {
    /// How far apart two glyphs of one word can be moved, in thousandths of the size.
    const WORD_GAP: f64 = 120.0;
    let mut out: Vec<Shown> = Vec::new();
    let (mut font, mut saved): (Option<String>, Vec<Option<String>>) = (None, Vec::new());
    let mut texts: Vec<Option<(usize, String)>> = Vec::new();
    for op in ops {
        match op.op.as_slice() {
            b"q" if saved.len() < 1024 => saved.push(font.clone()),
            b"Q" => font = saved.pop().unwrap_or_default(),
            b"Tf" => font = op.name(0).map(|n| String::from_utf8_lossy(n).into_owned()),
            b"BT" | b"Tm" | b"Td" | b"TD" | b"T*" => out.push(Shown::Break),
            b"BMC" => texts.push(None),
            b"BDC" => {
                let text = op.operands.get(1).and_then(Object::as_dict).and_then(|d| d.get(b"ActualText")).and_then(Object::as_string);
                texts.push(text.map(|t| (out.len(), t.to_text())));
            }
            b"EMC" => {
                if let Some((start, actual)) = texts.pop().flatten() {
                    // Round several glyphs it doesn't say which is which: they keep their font's reading.
                    let mut own = out.iter_mut().skip(start).filter_map(|g| if let Shown::Glyph { text, .. } = g { Some(text) } else { None });
                    if let (Some(text), None) = (own.next(), own.next()) {
                        *text = actual;
                    }
                }
            }
            b"Tj" | b"TJ" | b"'" | b"\"" => {
                let Some((name, metrics)) = font.as_deref().and_then(|name| faces.get_key_value(name)) else {
                    out.push(Shown::Break);
                    continue;
                };
                let one;
                let items = match op.operands.last() {
                    Some(Object::Array(items)) => items.as_slice(),
                    Some(other) => {
                        one = [other.clone()];
                        &one
                    }
                    None => &[],
                };
                for item in items {
                    if item.as_f64().is_some_and(|gap| gap.abs() > WORD_GAP) {
                        out.push(Shown::Break);
                    }
                    let Some(string) = item.as_string() else { continue };
                    let mut at = 0;
                    for (code, length) in metrics.codes(&string.bytes) {
                        out.push(Shown::Glyph {
                            resource: (*name).to_owned(),
                            code: string.bytes.get(at..at + length).unwrap_or_default().to_vec(),
                            width: metrics.width(code),
                            text: metrics.text_of(code).map(std::borrow::Cow::into_owned).unwrap_or_default(),
                        });
                        at += length;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The fonts the operators `own` show text in, in order, each with whether it shows Arabic letters there.
pub(super) fn shown_fonts(
    ops: &[Op],
    own: &std::collections::HashSet<usize>,
    metrics: &std::collections::BTreeMap<String, Metrics>,
) -> Vec<(String, bool)> {
    let mut out: Vec<(String, bool)> = Vec::new();
    let (mut font, mut saved): (Option<String>, Vec<Option<String>>) = (None, Vec::new());
    for (i, op) in ops.iter().enumerate() {
        match op.op.as_slice() {
            b"q" if saved.len() < 1024 => saved.push(font.clone()),
            b"Q" => font = saved.pop().unwrap_or_default(),
            b"Tf" => font = op.name(0).map(|n| String::from_utf8_lossy(n).into_owned()),
            b"Tj" | b"TJ" | b"'" | b"\"" if own.contains(&i) => {
                let Some((name, m)) = font.as_ref().and_then(|name| metrics.get_key_value(name)) else { continue };
                let strings = op.operands.iter().flat_map(|o| o.as_array().map_or_else(|| vec![o], |items| items.iter().collect()));
                let arabic = strings.filter_map(Object::as_string).any(|s| has_arabic(&m.decode(&s.bytes)));
                match out.iter_mut().find(|(n, _)| n == name) {
                    Some((_, known)) => *known |= arabic,
                    None => out.push((name.clone(), arabic)),
                }
            }
            _ => {}
        }
    }
    out
}
