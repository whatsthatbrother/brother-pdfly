//! Existing text whose letters join: Hindi and the like in Devanagari (#7099, [`super::syllables`]), and
//! Arabic, Persian and Urdu, rewritten a row at a time: laid out from the right
//! by the bidirectional algorithm, its letters joined (#5727, #7243). A word keeps the document's own
//! font when the page already shows every form of its letters; a font embedded as a subset has no tables to
//! join letters by, but the words on the page show which glyph is which letter's initial, medial, final or
//! isolated form. Other words are drawn with the bundled Arabic face.

use pdfcraft_content::Op;
use pdfcraft_fonts::shaped_text::{Piece, fallback_pieces};
use pdfcraft_fonts::source_shaping::{ShapedGlyph, ShapedRun};
use pdfcraft_fonts::{GlyphError, ShapedScript};
use unicode_bidi::{Level, ParagraphBidiInfo};

use super::syllables::{self, Syllables};
use super::{EditError, HashMap, Metrics, Object, TextLine};

/// Whether `c` belongs to an Arabic-script word: a letter, a vowel mark, the stretch between letters or a joiner.
pub(super) fn in_word(c: char) -> bool {
    joining(c) != Joining::None || matches!(c, '\u{0621}' | '\u{0674}' | '\u{200C}')
}

/// Whether `text` has letters of the Arabic script, which join and run from the right.
pub fn has_arabic(text: &str) -> bool {
    text.chars().any(|c| in_word(c) && !matches!(c, '\u{200C}' | '\u{200D}'))
}

/// Whether `text` is in a script whose letters join or form syllables, which a row lays out as one.
pub fn joins_letters(text: &str) -> bool {
    has_arabic(text) || syllables::has_devanagari(text)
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

/// Letters drawn as one glyph, whether they join the letter before and the one after them, and whether
/// in a bold face.
type Form = (String, bool, bool, bool);

/// A character, the line whose look it takes (an index of the paragraph's styled lines), and its place in the
/// row's text.
pub(super) type Letter = (char, usize, usize);

/// What a glyph takes beside its shape: the line whose colour it is drawn in, whether it is thickened
/// because no bold face shows it, which character of the row's text it starts with, and how many word
/// spaces the row has left of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Look {
    pub line: usize,
    pub thick: bool,
    pub at: usize,
    pub spaces: usize,
}

/// The text each stretch of glyphs in one look stands for, by the glyph it starts at, for a row that runs from
/// the right: one `/ActualText` for all of it would lose where its colours change. Each has the text up to
/// the next one's. `None` when a stretch's glyphs aren't together in the text.
pub(super) fn looks_apart(looks: &[Look], text: &str) -> Option<Vec<(usize, String)>> {
    let mut stretches: Vec<(usize, usize, usize)> = Vec::new();
    let mut start = 0;
    for stretch in looks.chunk_by(|a, b| (a.line, a.thick) == (b.line, b.thick)) {
        let at = stretch.iter().map(|look| look.at);
        stretches.push((at.clone().min()?, at.max()?, start));
        start += stretch.len();
    }
    stretches.sort_unstable();
    if stretches.windows(2).any(|pair| pair[1].0 <= pair[0].1) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::with_capacity(stretches.len());
    for (i, (from, _, glyph)) in stretches.iter().enumerate() {
        let from = if i == 0 { 0 } else { *from };
        let to = stretches.get(i + 1).map_or(chars.len(), |next| next.0);
        out.push((*glyph, chars.get(from..to)?.iter().collect()));
    }
    out.sort_unstable_by_key(|(glyph, _)| *glyph);
    Some(out)
}

/// One row, laid out from the left.
pub(super) struct JoinedRow {
    pub run: ShapedRun,
    pub drawn: Vec<Drawn>,
    pub looks: Vec<Look>,
}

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
pub(super) struct JoinedRows {
    forms: HashMap<Form, Glyph>,
    /// The page shows a lam and the alef after it as two glyphs, so its font has no ligature for them.
    loose_lam: bool,
    syllables: Syllables,
    /// The paragraph's fonts, the one of its joined text first, for its digits, Latin words and punctuation.
    fonts: Vec<(String, Metrics)>,
    space: f64,
    rtl: bool,
    /// The lines whose letters are to be bold.
    pub(super) bold: std::collections::HashSet<usize>,
}

/// One glyph the page shows, or a break between words.
enum Shown {
    Glyph { resource: String, code: Vec<u8>, width: f64, text: String },
    Break,
}

impl JoinedRows {
    pub(super) fn new(ops: &[Op], lines: &[TextLine], fonts: Vec<(String, Metrics)>, space: f64, rtl: bool) -> Self {
        let mut rows = Self { forms: HashMap::new(), loose_lam: false, syllables: Syllables::default(), fonts, space, rtl, bold: Default::default() };
        // A non-joiner parts a word in two here: the letters beside it are drawn as at a word's ends.
        let letter = |c: char| in_word(c) && c != '\u{200C}';
        let known: std::collections::HashSet<&str> =
            lines.iter().filter(|l| has_arabic(&l.text)).flat_map(|l| l.text.split(|c| !letter(c))).filter(|w| !w.is_empty()).collect();
        let faces: HashMap<&str, &Metrics> = rows.fonts.iter().map(|(name, m)| (name.as_str(), m)).collect();
        let learnt = Syllables::new(ops, lines, &faces);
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
                let form = (
                    (*text).to_owned(),
                    joins(before.as_ref(), first.as_ref()),
                    joins(last.as_ref(), after.as_ref()),
                    faces.get(resource.as_str()).is_some_and(|m| m.bold),
                );
                learned.push((form, Glyph { resource: (*resource).clone(), code: (*code).clone(), width: *width }));
            }
        }
        for (form, glyph) in learned {
            rows.forms.entry(form).or_insert(glyph);
        }
        rows.syllables = learnt;
        rows
    }

    /// The glyphs of the page's fonts, bold or not, that show `word`, in typing order, each with where its
    /// letters start in the word. `None` when they show some of its letters' forms nowhere on the page.
    fn own_glyphs(&self, word: &[Letter], bold: bool) -> Option<Vec<(usize, String, &Glyph)>> {
        let letters: Vec<char> = word.iter().map(|letter| letter.0).collect();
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
                let form = (part.iter().collect::<String>(), joins(before, part.first()), joins(part.last(), after), bold);
                self.forms.get(&form).map(|glyph| (form.0, glyph))
            })?;
            let start = at;
            at += text.chars().count();
            out.push((start, text, glyph));
        }
        Some(out)
    }

    fn is_bold(&self, letter: &Letter) -> bool {
        self.bold.contains(&letter.1)
    }

    /// `find` in the page's bold faces for a word that is all bold, else in its regular ones, which are
    /// thickened where the word is bold. The second value says whether they are the regular ones.
    fn in_weight<T>(&self, word: &[Letter], find: impl Fn(bool) -> Option<T>) -> Option<(T, bool)> {
        let bold = word.iter().all(|letter| self.is_bold(letter)).then(|| find(true)).flatten();
        bold.map(|found| (found, false)).or_else(|| find(false).map(|found| (found, true)))
    }

    /// Whether some word of `text` is drawn with the bundled face.
    pub(super) fn needs_face(&self, text: &[Letter]) -> bool {
        let arabic = text
            .split(|letter| !in_word(letter.0))
            .any(|word| word.iter().any(|l| l.0 != '\u{200C}') && self.in_weight(word, |bold| self.own_glyphs(word, bold)).is_none());
        let devanagari = |c| syllables::in_word(c) || syllables::is_joiner(c);
        arabic
            || text.split(|letter| !devanagari(letter.0)).any(|word| {
                let own = string(word);
                syllables::has_devanagari(&own) && self.in_weight(word, |bold| self.syllables.of(&own, bold)).is_none()
            })
    }

    /// One row of text in the order it is drawn, each glyph placed for a font size of 1.
    pub(super) fn shape(&self, letters: &[Letter]) -> Result<JoinedRow, EditError> {
        let text = string(letters);
        if text.len() > 262_144 {
            return Err(EditError::Invalid("shape one bounded text row at a time".into()));
        }
        let mut row = Row { glyphs: Vec::new(), drawn: Vec::new(), looks: Vec::new(), at: 0.0, spaces: 0 };
        if !text.is_empty() {
            let base = if self.rtl { Level::rtl() } else { Level::ltr() };
            let info = ParagraphBidiInfo::new(&text, Some(base));
            let (levels, runs) = info.visual_runs(0..text.len());
            for run in runs {
                let rtl = levels.get(run.start).is_some_and(Level::is_rtl);
                let before = text.get(..run.start).unwrap_or_default().chars().count();
                let count = text.get(run).unwrap_or_default().chars().count();
                let mut parts: Vec<(usize, Vec<Letter>)> = Vec::new();
                for &(c, line, at) in letters.iter().skip(before).take(count).filter(|letter| !is_control(letter.0)) {
                    // A joiner belongs to the script it stands in.
                    let kind = match (c, parts.last()) {
                        (' ', _) => 0,
                        (c, Some((3, _))) if syllables::is_joiner(c) => 3,
                        (c, _) if syllables::in_word(c) => 3,
                        (c, _) => 1 + usize::from(in_word(c)),
                    };
                    match parts.last_mut() {
                        Some((k, part)) if *k == kind => part.push((c, line, at)),
                        _ => parts.push((kind, vec![(c, line, at)])),
                    }
                }
                if rtl {
                    parts.reverse();
                }
                for (kind, part) in parts {
                    match kind {
                        0 => {
                            row.at += self.space * part.len() as f64;
                            row.spaces += part.len();
                        }
                        2 => self.word(&mut row, &part, rtl)?,
                        3 => self.syllables(&mut row, &part)?,
                        _ => self.other(&mut row, part, rtl)?,
                    }
                }
            }
        }
        if !row.at.is_finite() || row.glyphs.len() > 65_534 {
            return Err(EditError::Invalid("shaped row exceeds its geometry budget".into()));
        }
        Ok(JoinedRow { run: ShapedRun { glyphs: row.glyphs, advance: row.at }, drawn: row.drawn, looks: row.looks })
    }

    /// How the glyph of `letter` looks, from a `regular` face or a bold one.
    fn look(&self, letter: Option<&Letter>, regular: bool) -> Look {
        let (line, at) = letter.map_or((0, 0), |letter| (letter.1, letter.2));
        Look { line, thick: regular && letter.is_some_and(|letter| self.is_bold(letter)), at, spaces: 0 }
    }

    fn word(&self, row: &mut Row, word: &[Letter], rtl: bool) -> Result<(), EditError> {
        if let Some((glyphs, regular)) = self.in_weight(word, |bold| self.own_glyphs(word, bold)).filter(|_| rtl) {
            for (at, text, glyph) in glyphs.into_iter().rev() {
                row.push(text, Drawn::Code(glyph.resource.clone(), glyph.code.clone()), [0.0, 0.0], self.look(word.get(at), regular));
                row.at += glyph.width;
            }
            return Ok(());
        }
        let text = string(word);
        let shaped = pdfcraft_fonts::shape_arabic(&text, rtl).map_err(|e| crate::added::arabic_error(e, &text))?;
        // Drawn from the left, so from the word's last letters when it runs from the right.
        let mut at = if rtl { word.len() } else { 0 };
        for cluster in shaped {
            let count = cluster.text.chars().count();
            let start = if rtl { at.saturating_sub(count) } else { at };
            at = if rtl { start } else { at + count };
            row.cluster(cluster, self.look(word.get(start), true));
        }
        Ok(())
    }

    /// The clusters of `letters`, drawn from the left as they are typed, in a regular or a bold face.
    fn clusters(&self, row: &mut Row, clusters: Vec<pdfcraft_fonts::ShapedCluster>, letters: &[Letter], at: &mut usize, regular: bool) {
        for cluster in clusters {
            let look = self.look(letters.get(*at), regular);
            *at += cluster.text.chars().count();
            row.cluster(cluster, look);
        }
    }

    /// A Devanagari word: from the page's own glyphs when it shows each of its syllables.
    fn syllables(&self, row: &mut Row, word: &[Letter]) -> Result<(), EditError> {
        let text = string(word);
        let mut at = 0;
        let Some((own, regular)) = self.in_weight(word, |bold| self.syllables.of(&text, bold)) else {
            let refused = |e| match e {
                GlyphError::NoFont => EditError::Invalid(
                    "Hindi text needs Brother Pdfly's Devanagari font, which this build doesn't include (to build it in, set CRAFT_FONTS_DIR to a \
                     craft-fonts checkout that has one)"
                        .into(),
                ),
                e => EditError::Invalid(pdfcraft_fonts::shaped_text::thai_message(e, &text)),
            };
            let shaped = pdfcraft_fonts::shape(ShapedScript::Devanagari, &text, false).map_err(refused)?;
            self.clusters(row, shaped, word, &mut at, true);
            return Ok(());
        };
        for (text, syllable) in own {
            let look = self.look(word.get(at), regular);
            at += text.chars().count();
            for (i, glyph) in syllable.glyphs.iter().enumerate() {
                let text = if i == 0 { text.to_owned() } else { String::new() };
                row.push(text, Drawn::Code(glyph.resource.clone(), glyph.code.clone()), glyph.at, look);
            }
            row.at += syllable.advance;
        }
        Ok(())
    }

    /// Digits, Latin words and punctuation: in the paragraph's fonts, else in the bundled faces.
    fn other(&self, row: &mut Row, mut part: Vec<Letter>, rtl: bool) -> Result<(), EditError> {
        if rtl {
            part.reverse();
            for letter in &mut part {
                letter.0 = crate::bidi::mirrored(letter.0);
            }
        }
        for piece in part.chunk_by(|a, b| self.is_bold(a) == self.is_bold(b)) {
            self.plain(row, piece)?;
        }
        Ok(())
    }

    /// `part`, all bold or all not, drawn from the left.
    fn plain(&self, row: &mut Row, part: &[Letter]) -> Result<(), EditError> {
        let drawn = string(part);
        let bold = part.iter().any(|letter| self.is_bold(letter));
        let in_face =
            |wanted: bool| self.fonts.iter().filter(move |(_, m)| m.bold == wanted).find_map(|(name, m)| Some((name, m, m.encode(&drawn)?)));
        let mut letter = 0;
        if let Some((name, metrics, bytes)) = in_face(bold).or_else(|| in_face(false)) {
            let mut at = 0;
            for (code, length) in metrics.codes(&bytes) {
                let text = metrics.text_of(code).map(std::borrow::Cow::into_owned).unwrap_or_default();
                let look = self.look(part.get(letter), !metrics.bold);
                letter += text.chars().count().max(1);
                row.push(text, Drawn::Code(name.clone(), bytes.get(at..at + length).unwrap_or_default().to_vec()), [0.0, 0.0], look);
                row.at += metrics.width(code);
                at += length;
            }
            return Ok(());
        }
        let refused = |e| EditError::Invalid(pdfcraft_fonts::shaped_text::latin_message(e, &drawn));
        for piece in fallback_pieces(&drawn, true, true).map_err(refused)? {
            match piece {
                Piece::Shaped(clusters) => self.clusters(row, clusters, part, &mut letter, true),
                Piece::Latin(text) => {
                    let latin = if bold { ShapedScript::LatinBold } else { ShapedScript::Latin };
                    let shaped = pdfcraft_fonts::shape(latin, &text, false).map_err(refused)?;
                    self.clusters(row, shaped, part, &mut letter, false);
                }
            }
        }
        Ok(())
    }
}

fn string(letters: &[Letter]) -> String {
    letters.iter().map(|letter| letter.0).collect()
}

/// A row as it is built, from the left.
struct Row {
    glyphs: Vec<ShapedGlyph>,
    drawn: Vec<Drawn>,
    looks: Vec<Look>,
    at: f64,
    spaces: usize,
}

impl Row {
    fn push(&mut self, text: String, drawn: Drawn, offset: [f64; 2], look: Look) {
        let id = if let Drawn::Outline(_, id) = &drawn { *id } else { 0 };
        self.glyphs.push(ShapedGlyph { id: id.into(), position: [self.at + offset[0], offset[1]], text });
        self.drawn.push(drawn);
        self.looks.push(Look { spaces: self.spaces, ..look });
    }

    fn cluster(&mut self, cluster: pdfcraft_fonts::ShapedCluster, look: Look) {
        for (i, (id, offset)) in cluster.glyphs.into_iter().enumerate() {
            self.push(if i == 0 { cluster.text.clone() } else { String::new() }, Drawn::Outline(cluster.script, id), offset, look);
        }
        self.at += cluster.advance;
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
                    let mut own = out.iter_mut().skip(start).filter_map(|g| if let Shown::Glyph { text, .. } = g { Some(text) } else { None });
                    if let (Some(text), None) = (own.next(), own.next()) {
                        *text = actual;
                    } else {
                        name_letters(out.get_mut(start..).unwrap_or_default(), &actual);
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
                            text: metrics.text_of(code).map(|text| plain_letters(&text)).unwrap_or_default(),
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

/// `text` with the shapes of Arabic letters (Unicode's presentation forms), which some fonts name their
/// glyphs by, as the letters themselves.
fn plain_letters(text: &str) -> String {
    let shape = |c: char| matches!(u32::from(c), 0xFB50..=0xFDFF | 0xFE70..=0xFEFC);
    if text.chars().any(shape) { unicode_normalization::UnicodeNormalization::nfkc(text).collect() } else { text.to_owned() }
}

/// Gives the glyphs `shown`, drawn from the left for one `/ActualText` of whole words, the letters they stand for
/// where their font doesn't say, as a row of an earlier edit in a font of Chrome's. Only words that count out
/// are named: one glyph to a letter, or to each lam with the alef after it.
fn name_letters(shown: &mut [Shown], actual: &str) {
    if actual.chars().any(|c| c.is_alphanumeric() && joining(c) == Joining::None && c != '\u{0621}') {
        return;
    }
    let words: Vec<&str> = actual.split(' ').filter(|word| !word.is_empty()).collect();
    let mut drawn: Vec<&mut [Shown]> = shown.split_mut(|g| matches!(g, Shown::Break)).filter(|word| !word.is_empty()).collect();
    if words.len() != drawn.len() {
        return;
    }
    for (word, glyphs) in words.into_iter().rev().zip(&mut drawn) {
        let letters: Vec<char> = word.chars().collect();
        if letters.iter().any(|c| *c == '\u{200C}' || joining(*c) == Joining::Transparent) {
            continue;
        }
        let mut clusters: Vec<String> = Vec::new();
        for c in &letters {
            match clusters.last_mut() {
                Some(last) if letters.len() > glyphs.len() && last == "\u{0644}" && is_alef(*c) => last.push(*c),
                _ => clusters.push(c.to_string()),
            }
        }
        let agree = |glyph: &Shown, letters: &String| matches!(glyph, Shown::Glyph { text, .. } if text.is_empty() || text == letters);
        if clusters.len() != glyphs.len() || !glyphs.iter().rev().zip(&clusters).all(|(glyph, letters)| agree(glyph, letters)) {
            continue;
        }
        for (glyph, letters) in glyphs.iter_mut().rev().zip(clusters) {
            if let Shown::Glyph { text, .. } = glyph {
                *text = letters;
            }
        }
    }
}

/// The fonts the operators `own` show text in, in order, each with whether it shows letters that join there.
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
                let arabic = strings.filter_map(Object::as_string).any(|s| joins_letters(&m.decode(&s.bytes)));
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
