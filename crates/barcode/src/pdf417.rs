//! PDF417 (ISO/IEC 15438): text and byte compaction, error correction over the 929-element field, and the layout.

use crate::patterns::PATTERNS;

const MODULUS: u32 = 929;
/// The most codewords in a symbol, those for error correction included.
const MAX_CODEWORDS: usize = 928;
const START: u32 = 0b1_1111_1110_1010_1000;
const STOP: u32 = 0b11_1111_1010_0010_1001;
/// The modules of a row beside its data: start, left and right indicators, stop.
const SIDE_MODULES: usize = 17 + 17 + 17 + 18;
/// How many times higher than wide a module is drawn (the standard asks for 3 or more).
pub(crate) const ROW_HEIGHT: usize = 3;

const MIXED: &[u8; 25] = b"0123456789&\r\t,:#-.$/+%*=^";
const PUNCTUATION: &[u8; 29] = b";<>@[\\]_`~!\r\t,:\n-.$/\"|*()?{}'";

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Upper,
    Lower,
    Mixed,
}

fn place(table: &[u8], b: u8) -> Option<u8> {
    table.iter().position(|t| *t == b).and_then(|at| u8::try_from(at).ok())
}

/// `text` as the values of text compaction, two to a codeword; `None` when it holds more than that has.
fn text_values(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut mode = Mode::Upper;
    for (at, &b) in text.iter().enumerate() {
        match b {
            b' ' => out.push(26),
            b'A'..=b'Z' => {
                match mode {
                    Mode::Upper => {}
                    // One capital in lower-case text is a shift; more are a latch, by way of the mixed set.
                    Mode::Lower if text.get(at + 1).is_none_or(|n| !n.is_ascii_uppercase()) => out.push(27),
                    Mode::Lower => {
                        out.extend([28, 28]);
                        mode = Mode::Upper;
                    }
                    Mode::Mixed => {
                        out.push(28);
                        mode = Mode::Upper;
                    }
                }
                out.push(b - b'A');
            }
            b'a'..=b'z' => {
                if mode != Mode::Lower {
                    out.push(27);
                    mode = Mode::Lower;
                }
                out.push(b - b'a');
            }
            _ => match place(MIXED, b) {
                Some(value) if mode == Mode::Mixed || b.is_ascii_digit() || place(PUNCTUATION, b).is_none() => {
                    if mode != Mode::Mixed {
                        out.push(28);
                        mode = Mode::Mixed;
                    }
                    out.push(value);
                }
                _ => out.extend([29, place(PUNCTUATION, b)?]),
            },
        }
    }
    if out.len() % 2 == 1 {
        out.push(29);
    }
    Some(out)
}

/// `text` as codewords, without the length and the error correction: letters as text where it can be, UTF-8 bytes marked
/// as such elsewhere.
fn data_codewords(text: &str) -> Vec<u16> {
    if let Some(values) = text_values(text.as_bytes()) {
        return values.chunks(2).map(|pair| pair.iter().fold(0, |n, v| n * 30 + u16::from(*v))).collect();
    }
    let bytes = text.as_bytes();
    let mut out = if text.is_ascii() { Vec::new() } else { vec![927, 26] };
    out.push(if bytes.len().is_multiple_of(6) { 924 } else { 901 });
    let (groups, rest) = bytes.as_chunks::<6>();
    for group in groups {
        let mut value = group.iter().fold(0u64, |n, b| n * 256 + u64::from(*b));
        let mut five = [0u16; 5];
        for digit in five.iter_mut().rev() {
            *digit = u16::try_from(value % 900).unwrap_or_default();
            value /= 900;
        }
        out.extend(five);
    }
    out.extend(rest.iter().map(|b| u16::from(*b)));
    out
}

/// The `count` codewords that let a reader mend `data`.
fn error_correction(data: &[u16], count: usize) -> Vec<u16> {
    // The generator polynomial's coefficients but the first, which is 1; the highest power first.
    let mut generator = vec![0u32; count];
    let mut root = 1u32;
    for degree in 0..count {
        root = root * 3 % MODULUS;
        // Times (x - root): each coefficient less `root` times the one before it.
        for i in (0..=degree).rev() {
            let before = if i == 0 { 1 } else { generator.get(i - 1).copied().unwrap_or_default() };
            if let Some(g) = generator.get_mut(i) {
                *g = (*g + MODULUS - before * root % MODULUS) % MODULUS;
            }
        }
    }
    let mut rest = vec![0u32; count];
    for &codeword in data {
        let factor = (u32::from(codeword) + rest.first().copied().unwrap_or_default()) % MODULUS;
        rest.rotate_left(1);
        if let Some(last) = rest.last_mut() {
            *last = 0;
        }
        for (r, g) in rest.iter_mut().zip(&generator) {
            *r = (*r + MODULUS - factor * g % MODULUS) % MODULUS;
        }
    }
    rest.into_iter().map(|r| u16::try_from((MODULUS - r) % MODULUS).unwrap_or_default()).collect()
}

/// The level the standard recommends for `data` codewords.
fn recommended(data: usize) -> u8 {
    match data {
        0..=40 => 2,
        41..=160 => 3,
        161..=320 => 4,
        _ => 5,
    }
}

/// The symbol for `text` that fills a box `aspect` times as wide as high best: its rows of modules, a bar as true.
pub(crate) fn encode(text: &str, level: Option<u8>, aspect: f64) -> Option<Vec<Vec<bool>>> {
    let data = data_codewords(text);
    let level = level.unwrap_or_else(|| recommended(data.len())).min(8);
    let correction = 2usize << level;
    let needed = data.len() + 1 + correction;
    if needed > MAX_CODEWORDS {
        return None;
    }
    let width = |columns: usize| columns * 17 + SIDE_MODULES;
    let (columns, rows) = (1..=30usize)
        .map(|columns| (columns, needed.div_ceil(columns).max(3)))
        .filter(|(columns, rows)| *rows <= 90 && columns * rows <= MAX_CODEWORDS)
        .max_by(|a, b| {
            let module = |(columns, rows): (usize, usize)| (aspect / width(columns) as f64).min(1.0 / (rows * ROW_HEIGHT) as f64);
            module(*a).total_cmp(&module(*b))
        })?;
    let mut codewords = vec![u16::try_from(columns * rows - correction).ok()?];
    codewords.extend(data);
    codewords.resize(columns * rows - correction, 900);
    codewords.extend(error_correction(&codewords, correction));

    let pattern = |cluster: usize, codeword: usize| Some(1 << 16 | u32::from(*PATTERNS.get(cluster)?.get(codeword)?));
    let mut out = Vec::with_capacity(rows);
    for (row, line) in codewords.chunks(columns).enumerate() {
        let cluster = row % 3;
        // Each row tells the symbol's rows, columns and level, in turn, so a reader needs no whole row.
        let facts = [(rows - 1) / 3, usize::from(level) * 3 + (rows - 1) % 3, columns - 1];
        let side = |at: usize| facts.get(at % 3).map(|fact| row / 3 * 30 + fact);
        let mut modules = Vec::with_capacity(width(columns));
        let mut push = |bits: u32, count: u32| modules.extend((0..count).rev().map(|at| bits >> at & 1 == 1));
        push(START, 17);
        push(pattern(cluster, side(cluster)?)?, 17);
        for codeword in line {
            push(pattern(cluster, usize::from(*codeword))?, 17);
        }
        push(pattern(cluster, side(cluster + 2)?)?, 17);
        push(STOP, 18);
        out.push(modules);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every pattern is four bars and four spaces of one to six modules, and of the cluster it stands in (the standard's
    /// rule), and no two are the same: a slip in the table would give symbols that read wrong now and then.
    #[test]
    fn the_patterns_follow_their_clusters_rule() {
        let mut seen = std::collections::HashSet::new();
        for (cluster, patterns) in PATTERNS.iter().enumerate() {
            for pattern in patterns {
                let bits = 1 << 16 | u32::from(*pattern);
                let mut runs = vec![0i32];
                for at in (0..17).rev() {
                    if at < 16 && (bits >> at & 1) != (bits >> (at + 1) & 1) {
                        runs.push(0);
                    }
                    *runs.last_mut().unwrap() += 1;
                }
                assert!(runs.len() == 8 && runs.iter().all(|r| (1..=6).contains(r)), "{pattern:#06x}: {runs:?}");
                assert_eq!((runs[0] - runs[2] + runs[4] - runs[6]).rem_euclid(9), cluster as i32 * 3, "{pattern:#06x}");
                assert!(seen.insert(*pattern), "{pattern:#06x} stands twice");
            }
        }
    }
}
