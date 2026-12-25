//! How a page draws each Devanagari syllable. A font embedded as a subset has no tables to form them by, but
//! the words on the page show them: which glyphs a syllable takes, and where each stands (#7099).
//! Producers write `/ActualText` round a syllable drawn in several glyphs, or out of typing order.

use pdfcraft_content::{Matrix, Op};

use super::{HashMap, Metrics, Object, TextLine};

/// Whether `c` is a part of a Devanagari word: not a danda, which ends a sentence.
pub(super) fn in_word(c: char) -> bool {
    matches!(u32::from(c), 0x0900..=0x0963 | 0x0966..=0x096F | 0x0971..=0x097F | 0xA8E0..=0xA8FF)
}

/// Whether `text` has Devanagari letters, which form syllables.
pub fn has_devanagari(text: &str) -> bool {
    text.chars().any(in_word)
}

/// Whether `c` can start a syllable: a consonant, a vowel by itself or a digit, not a sign on one.
fn starts(c: char) -> bool {
    matches!(u32::from(c), 0x0904..=0x0939 | 0x093D | 0x0950 | 0x0958..=0x0961 | 0x0966..=0x096F | 0x0971..=0x097F)
}

const HALANT: char = '\u{094D}';
const JOINER: char = '\u{200D}';

/// `word` cut into its syllables: consonants a halant joins, with the signs on them.
fn syllables(word: &str) -> Vec<&str> {
    let mut cuts = vec![0];
    let mut before = None;
    let mut joined = false;
    for (at, c) in word.char_indices() {
        if at > 0 && starts(c) && !joined {
            cuts.push(at);
        }
        joined = c == HALANT || (c == JOINER && before == Some(HALANT));
        before = Some(c);
    }
    cuts.push(word.len());
    cuts.windows(2).filter_map(|cut| word.get(cut[0]..cut[1])).filter(|s| !s.is_empty()).collect()
}

/// A glyph of a syllable and where it stands from the syllable's start, for a size of 1.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Placed {
    pub resource: String,
    pub code: Vec<u8>,
    pub at: [f64; 2],
}

/// A syllable as the page draws it, and how far on the next one starts.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Syllable {
    pub glyphs: Vec<Placed>,
    pub advance: f64,
}

/// The syllables the page shows in its regular and in its bold faces, by their text.
#[derive(Default)]
pub(super) struct Syllables {
    regular: HashMap<String, Syllable>,
    bold: HashMap<String, Syllable>,
}

impl Syllables {
    pub(super) fn new(ops: &[Op], lines: &[TextLine], faces: &HashMap<&str, &Metrics>) -> Self {
        let mut found = Self::default();
        let known: std::collections::HashSet<&str> =
            lines.iter().flat_map(|l| l.text.split(|c| !(in_word(c) || is_joiner(c)))).filter(|w| has_devanagari(w)).collect();
        if known.is_empty() {
            return found;
        }
        let shown = units(ops, faces);
        let part = |unit: &Unit| !unit.text.is_empty() && unit.text.chars().all(|c| in_word(c) || is_joiner(c));
        let mut at = 0;
        for word in shown.chunk_by(|a, b| part(a) && part(b) && a.leads_to(b)) {
            let next = shown.get(at + word.len());
            at += word.len();
            let text: String = word.iter().map(|unit| unit.text.as_str()).collect();
            // A short i drawn before its consonant and read as drawn says nothing of the typing order.
            let read_as_drawn = |unit: &Unit| !unit.stated && unit.text.chars().any(crate::indic::is_indic_pre_base_vowel);
            if word.iter().all(part) && known.contains(text.as_str()) && !word.iter().any(read_as_drawn) {
                found.learn(&text, word, next.filter(|next| word.last().is_some_and(|last| last.leads_to(next))), faces);
            }
        }
        found
    }

    /// Takes the syllables of the word `text`, drawn as `units`, with `next` after it.
    fn learn(&mut self, text: &str, units: &[Unit], next: Option<&Unit>, faces: &HashMap<&str, &Metrics>) {
        let mut rest = units;
        for syllable in syllables(text) {
            let mut length = 0;
            let mut count = 0;
            while length < syllable.len() {
                let Some(unit) = rest.get(count) else { return };
                length += unit.text.len();
                count += 1;
            }
            // A unit that runs into the next syllable leaves the two apart nowhere.
            if length != syllable.len() {
                return;
            }
            let (own, after) = rest.split_at(count);
            rest = after;
            let Some(first) = own.first() else { return };
            let end = own.iter().map(Unit::right).fold(first.start(), f64::max);
            let start = first.start();
            let advance = rest.first().or(next).map_or(end, Unit::start) - start;
            let glyphs: Vec<Placed> = own
                .iter()
                .flat_map(|unit| &unit.glyphs)
                .map(|g| Placed { at: [g.at[0] - start, g.at[1]], resource: g.resource.clone(), code: g.code.clone() })
                .collect();
            if (0.0..8.0).contains(&advance) && glyphs.iter().flat_map(|g| g.at).all(|at| at.abs() < 8.0) {
                let bold = own.iter().flat_map(|unit| &unit.glyphs).any(|g| faces.get(g.resource.as_str()).is_some_and(|m| m.bold));
                let known = if bold { &mut self.bold } else { &mut self.regular };
                known.entry(syllable.to_owned()).or_insert(Syllable { glyphs, advance });
            }
        }
    }

    /// The syllables of `word` as the page draws them, bold or not. `None` when it shows some of them nowhere.
    pub(super) fn of<'a>(&'a self, word: &'a str, bold: bool) -> Option<Vec<(&'a str, &'a Syllable)>> {
        let known = if bold { &self.bold } else { &self.regular };
        syllables(word).into_iter().map(|s| known.get(s).map(|own| (s, own))).collect()
    }
}

pub(super) fn is_joiner(c: char) -> bool {
    matches!(c, '\u{200C}' | '\u{200D}')
}

struct UnitGlyph {
    resource: String,
    code: Vec<u8>,
    /// Along and above the baseline of its text matrix, for a size of 1.
    at: [f64; 2],
    width: f64,
}

/// Glyphs that stand for one text together.
struct Unit {
    text: String,
    /// The text comes from `/ActualText`, in typing order.
    stated: bool,
    glyphs: Vec<UnitGlyph>,
    /// Units of one number stand in one text object at one size.
    line: usize,
}

impl Unit {
    fn start(&self) -> f64 {
        self.glyphs.iter().map(|g| g.at[0]).fold(f64::INFINITY, f64::min)
    }

    fn right(&self) -> f64 {
        self.glyphs.iter().map(|g| g.at[0] + g.width).fold(f64::NEG_INFINITY, f64::max)
    }

    /// Whether `next` stands right after it on the line, with no space between them.
    fn leads_to(&self, next: &Unit) -> bool {
        self.line == next.line && next.start() - self.right() < 0.15 && next.start() > self.start() - 0.05
    }
}

/// The text state glyphs are placed by (ISO 32000-1 §9.3, §9.4).
#[derive(Clone)]
struct Pen {
    font: Option<String>,
    size: f64,
    char_spacing: f64,
    word_spacing: f64,
    scale: f64,
    leading: f64,
    rise: f64,
}

/// The units `ops` show in one of `faces`, in drawing order.
fn units(ops: &[Op], faces: &HashMap<&str, &Metrics>) -> Vec<Unit> {
    let mut out: Vec<Unit> = Vec::new();
    let mut pen = Pen { font: None, size: 0.0, char_spacing: 0.0, word_spacing: 0.0, scale: 1.0, leading: 0.0, rise: 0.0 };
    let mut saved: Vec<Pen> = Vec::new();
    let (mut tm, mut line_tm, mut base) = (Matrix::IDENTITY, Matrix::IDENTITY, Matrix::IDENTITY);
    let (mut line, mut fresh) = (0_usize, true);
    let mut texts: Vec<Option<(usize, String)>> = Vec::new();
    for op in ops {
        let v: Vec<f64> = op.operands.iter().filter_map(Object::as_f64).collect();
        let first = v.first().copied();
        let below = |x: f64, y: f64, line_tm: &Matrix| Matrix([1.0, 0.0, 0.0, 1.0, x, y]).then(line_tm);
        let mut moved = None;
        match op.op.as_slice() {
            b"q" if saved.len() < 1024 => saved.push(pen.clone()),
            b"Q" => {
                pen = saved.pop().unwrap_or(pen);
                line += 1;
            }
            b"Tf" => {
                pen.font = op.name(0).map(|n| String::from_utf8_lossy(n).into_owned());
                let size = op.num(1).unwrap_or(0.0);
                if size != pen.size {
                    line += 1;
                }
                pen.size = size;
            }
            b"Tc" => pen.char_spacing = first.unwrap_or(0.0),
            b"Tw" => pen.word_spacing = first.unwrap_or(0.0),
            b"Tz" => pen.scale = first.unwrap_or(100.0) / 100.0,
            b"TL" => pen.leading = first.unwrap_or(0.0),
            b"Ts" => pen.rise = first.unwrap_or(0.0),
            b"BT" => {
                (tm, line_tm, fresh) = (Matrix::IDENTITY, Matrix::IDENTITY, true);
            }
            b"Tm" => moved = Matrix::from_operands(&op.operands),
            b"Td" | b"TD" => {
                if let [x, y] = v[..] {
                    moved = Some(below(x, y, &line_tm));
                    if op.is("TD") {
                        pen.leading = -y;
                    }
                }
            }
            b"T*" | b"'" | b"\"" => moved = Some(below(0.0, -pen.leading, &line_tm)),
            b"BMC" => texts.push(None),
            b"BDC" => {
                let text = op.operands.get(1).and_then(Object::as_dict).and_then(|d| d.get(b"ActualText")).and_then(Object::as_string);
                texts.push(text.map(|t| (out.len(), t.to_text())));
            }
            b"EMC" => {
                if let Some((start, text)) = texts.pop().flatten()
                    && start < out.len()
                {
                    // Brother Pdfly's own rows give a word the space after it.
                    let word = text.trim_end();
                    let ends = word.len() < text.len();
                    let mut one = Unit { text: word.to_owned(), stated: true, glyphs: Vec::new(), line };
                    for unit in out.drain(start..) {
                        one.line = unit.line;
                        one.glyphs.extend(unit.glyphs);
                    }
                    out.push(one);
                    line += usize::from(ends);
                }
            }
            _ => {}
        }
        if let Some(m) = moved {
            (tm, line_tm) = (m, m);
            // Moves along the line, and the small ones off it that set a sign, keep it: LibreOffice sets a
            // matrix for each syllable.
            let same = base.invert().is_some_and(|back| {
                let turned = (0..4).any(|i| (m.0[i] - base.0[i]).abs() > 1e-6);
                !turned && back.apply(m.0[4], m.0[5]).1.abs() < pen.size.abs() * 0.7
            });
            if fresh || !same {
                (base, fresh) = (m, false);
                line += 1;
            }
        }
        if ![b"Tj".as_slice(), b"TJ", b"'", b"\""].contains(&op.op.as_slice()) {
            continue;
        }
        let known = pen.font.as_deref().and_then(|name| faces.get_key_value(name));
        let Some(back) = base.invert().filter(|_| pen.size != 0.0) else { continue };
        let Some((name, metrics)) = known else {
            // How far the text moves on isn't known.
            line += 1;
            continue;
        };
        let items = match op.operands.last() {
            Some(Object::Array(items)) => items.clone(),
            Some(other) => vec![other.clone()],
            None => Vec::new(),
        };
        let on = |tm: &mut Matrix, x: f64| *tm = Matrix([1.0, 0.0, 0.0, 1.0, x, 0.0]).then(tm);
        for item in &items {
            if let Some(gap) = item.as_f64() {
                on(&mut tm, -gap / 1000.0 * pen.size * pen.scale);
            }
            let Some(string) = item.as_string() else { continue };
            let mut at = 0;
            for (code, length) in metrics.codes(&string.bytes) {
                let (x, y) = tm.apply(0.0, pen.rise);
                let (x, y) = back.apply(x, y);
                let width = metrics.width(code);
                let em = pen.size * pen.scale;
                out.push(Unit {
                    text: metrics.text_of(code).map(std::borrow::Cow::into_owned).unwrap_or_default(),
                    stated: false,
                    glyphs: vec![UnitGlyph {
                        resource: (*name).to_owned(),
                        code: string.bytes.get(at..at + length).unwrap_or_default().to_vec(),
                        at: [x / em, y / pen.size],
                        width,
                    }],
                    line,
                });
                at += length;
                let spacing = pen.char_spacing + if metrics.is_space(code, length) { pen.word_spacing } else { 0.0 };
                on(&mut tm, (width * pen.size + spacing) * pen.scale);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::syllables;

    #[test]
    fn words_are_cut_into_syllables() {
        assert_eq!(syllables("संयुक्ताक्षर"), ["सं", "यु", "क्ता", "क्ष", "र"]);
        assert_eq!(syllables("हिन्दी"), ["हि", "न्दी"]);
        assert_eq!(syllables("क्\u{200D}ष"), ["क्\u{200D}ष"], "a joiner keeps the halant's join");
        assert_eq!(syllables("क्\u{200C}ष"), ["क्\u{200C}", "ष"], "a non-joiner ends it");
        assert_eq!(syllables("ज़रूरत"), ["ज़", "रू", "र", "त"]);
    }
}
