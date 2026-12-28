//! Recognized words sit in boxes as tall as their own letters, so "sum" comes out smaller than "Pay" beside it. For
//! an export the words of a line get one size and one baseline again, and lines of nearly one size the same size.

use pdfcraft_ocr::{FACE_EXTENT, PlacedWord, helvetica_width, ink_extent};

/// How far apart two sizes may be, as a share, to be one size measured twice.
const SAME: f64 = 0.12;

/// A gap this wide, in font sizes, is more than the space between two words.
const WORDS_APART: f64 = 0.6;

/// What engines read the dot or square before a list item as.
const READ_AS_BULLET: [&str; 14] = ["e", "¢", "e¢", "o", "*", "°", "«", "»", "©", "®", "·", ".", "¢e", "■"];

/// Gives the words of each line one size and one baseline. The words come in reading order.
pub(crate) fn even_out(words: &mut [PlacedWord]) {
    let mut lines: Vec<(std::ops::Range<usize>, f64)> = Vec::new();
    let mut from = 0;
    for i in 1..=words.len() {
        let goes_on = matches!((words.get(i - 1), words.get(i)), (Some(a), Some(b)) if follows(a, b));
        if !goes_on {
            if let Some(size) = words.get(from..i).and_then(line_size) {
                lines.push((from..i, size));
            }
            from = i;
        }
    }
    let sizes: Vec<(f64, usize)> = lines.iter().map(|(line, size)| (*size, line.len())).collect();
    let mut bullets: Vec<(usize, f64, f64)> = Vec::new();
    for (range, size) in lines {
        let Some(line) = words.get_mut(range.clone()) else { continue };
        let size = common(size, &sizes);
        set(line, size);
        space(line, size);
        if let Some(at) = bullet(line, size) {
            bullets.push((range.start, at, size));
        }
    }
    // One sign alone may be a word; under each other they are the bullets of a list.
    for (word, at, size) in &bullets {
        let beside = bullets.iter().any(|(other, x, _)| other != word && (x - at).abs() < 0.4 * size);
        if let Some(word) = words.get_mut(*word).filter(|_| beside) {
            word.text = "\u{2022}".into();
        }
    }
}

/// How far along the line a point is.
fn along(up: [f64; 2], point: [f64; 2]) -> f64 {
    up[1] * point[0] - up[0] * point[1]
}

/// Writes the spaces between the words of a line, which only the places of the words tell. A wider gap than a space
/// between words is left as it is.
fn space(line: &mut [PlacedWord], size: f64) {
    let Some(up) = line.first().and_then(upward).map(|(up, _)| up) else { return };
    let starts: Vec<f64> = line.iter().skip(1).map(|w| along(up, w.origin)).collect();
    for (word, next) in line.iter_mut().zip(starts) {
        let from = along(up, word.origin);
        let width = word.across[0].hypot(word.across[1]);
        let gap = next - from - width;
        if width > 0.0 && gap.abs() < WORDS_APART * size && next > from {
            let grow = (next - from) / width;
            word.text.push(' ');
            word.across = word.across.map(|v| v * grow);
        }
    }
}

/// Where the line starts, when it does with what engines read a bullet as, well before its text.
fn bullet(line: &[PlacedWord], size: f64) -> Option<f64> {
    let [first, second, ..] = line else { return None };
    let (up, _) = upward(first)?;
    let at = along(up, first.origin);
    let gap = along(up, second.origin) - at - first.across[0].hypot(first.across[1]);
    (READ_AS_BULLET.contains(&first.text.trim()) && gap > WORDS_APART * size).then_some(at)
}

/// The direction letters stand in, and the height of the word's box.
fn upward(word: &PlacedWord) -> Option<([f64; 2], f64)> {
    let height = word.up[0].hypot(word.up[1]);
    (height.is_finite() && height > 0.0).then(|| ([word.up[0] / height, word.up[1] / height], height))
}

/// How high a point is, the way the letters stand.
fn level(up: [f64; 2], point: [f64; 2]) -> f64 {
    up[0] * point[0] + up[1] * point[1]
}

/// Whether `b` stands on the line of `a`, after it.
fn follows(a: &PlacedWord, b: &PlacedWord) -> bool {
    let (Some((up, high_a)), Some((other, high_b))) = (upward(a), upward(b)) else { return false };
    if level(up, other) < 0.99 {
        return false;
    }
    let (low_a, low_b) = (level(up, a.origin), level(up, b.origin));
    let shared = (low_a + high_a).min(low_b + high_b) - low_a.max(low_b);
    shared > 0.5 * high_a.min(high_b) && along(up, b.origin) > along(up, a.origin)
}

/// The size of a line: the middle of what the heights of its words tell, and no larger than the letters are wide, so
/// that the line stays one. Words of signs alone tell nothing where others do.
fn line_size(line: &[PlacedWord]) -> Option<f64> {
    let of = |word: &PlacedWord| {
        let (top, bottom) = ink_extent(&word.text);
        let (_, height) = upward(word)?;
        Some((height / (top - bottom), word.across[0].hypot(word.across[1]) / helvetica_width(&word.text, 1.0)))
    };
    let mut told: Vec<(f64, f64)> = line.iter().filter(|w| w.text.chars().any(char::is_alphanumeric)).filter_map(of).collect();
    if told.is_empty() {
        told = line.iter().filter_map(of).collect();
    }
    let (heights, widths): (Vec<f64>, Vec<f64>) = told.into_iter().unzip();
    let high = middle(heights)?;
    Some(middle(widths).filter(|w| w.is_finite()).map_or(high, |wide| wide.clamp(0.6 * high, high)))
}

fn middle(mut all: Vec<f64>) -> Option<f64> {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied()
}

/// The size most words near `size` have.
fn common(size: f64, sizes: &[(f64, usize)]) -> f64 {
    let near = |a: f64, b: f64| (a - b).abs() <= SAME * a.max(b);
    let weight = |of: f64| sizes.iter().filter(|(s, _)| near(*s, of)).map(|(_, words)| words).sum::<usize>();
    let best = sizes.iter().filter(|(s, _)| near(*s, size)).max_by_key(|(s, _)| weight(*s)).map_or(size, |(s, _)| *s);
    let group = sizes.iter().filter(|(s, _)| near(*s, best)).flat_map(|(s, words)| std::iter::repeat_n(*s, *words)).collect();
    middle(group).unwrap_or(size)
}

fn set(line: &mut [PlacedWord], size: f64) {
    let Some(up) = line.first().and_then(upward).map(|(up, _)| up) else { return };
    // A line can lean a little, so the baseline is a word's own unless it stands out.
    let baselines: Vec<f64> = line
        .iter()
        .map(|w| {
            let (top, bottom) = ink_extent(&w.text);
            level(up, w.origin) - upward(w).map_or(0.0, |(_, height)| height * bottom / (top - bottom))
        })
        .collect();
    let Some(usual) = middle(baselines.clone()) else { return };
    for (word, own) in line.iter_mut().zip(baselines) {
        let baseline = if (own - usual).abs() <= 0.08 * size { usual } else { own.clamp(usual - 0.15 * size, usual + 0.15 * size) };
        // The box the text layer makes this size of.
        let (top, bottom) = if pdfcraft_fonts::fits_win_ansi(&word.text) { ink_extent(&word.text) } else { FACE_EXTENT };
        let by = baseline + bottom * size - level(up, word.origin);
        word.origin = [word.origin[0] + up[0] * by, word.origin[1] + up[1] * by];
        word.up = [up[0] * size * (top - bottom), up[1] * size * (top - bottom)];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, x: f64, bottom: f64, height: f64) -> PlacedWord {
        let width = if height > 12.0 { 80.0 } else { 30.0 };
        PlacedWord {
            text: text.into(),
            origin: [x, bottom],
            across: [if text.len() == 1 { 4.0 } else { width }, 0.0],
            up: [0.0, height],
            confidence: None,
            source: String::new(),
        }
    }

    /// Boxes as tight as an engine gives them for text of 10 points: a line gets one size and baseline, its words keep
    /// their places, and the heading stays larger.
    #[test]
    fn the_words_of_a_line_get_one_size() {
        let mut words = vec![
            word("Heading", 10.0, 118.0, 18.4),
            word("sum", 10.0, 100.0, 5.0),
            word("Pay", 50.0, 98.0, 9.2),
            word("the", 90.0, 100.0, 7.3),
            word("more", 10.0, 85.0, 5.1),
            word("Again", 50.0, 83.0, 9.4),
        ];
        even_out(&mut words);
        let size = |w: &PlacedWord| w.up[1] / (ink_extent(&w.text).0 - ink_extent(&w.text).1);
        let sizes: Vec<f64> = words.iter().map(size).collect();
        assert!(sizes[1..].iter().all(|s| (s - sizes[1]).abs() < 1e-6) && sizes[0] > 1.5 * sizes[1], "{sizes:?}");
        assert!((words[1].origin[1] - words[3].origin[1]).abs() < 1e-6 && words[4].origin[1] < words[1].origin[1] - 10.0);
        assert_eq!(words.iter().map(|w| w.origin[0]).collect::<Vec<_>>(), [10.0, 10.0, 50.0, 90.0, 10.0, 50.0]);
    }

    /// Spaces are written between words, not between columns, and bullets read as letters are bullets again.
    #[test]
    fn spaces_and_bullets_are_put_back() {
        let mut words = vec![
            word("e", 10.0, 100.0, 5.0),
            word("Lamps", 50.0, 98.0, 9.2),
            word("in", 83.0, 100.0, 7.3),
            word("e", 10.0, 85.0, 5.0),
            word("Meters", 50.0, 85.0, 7.3),
            word("420", 150.0, 85.0, 7.3),
        ];
        even_out(&mut words);
        assert_eq!(words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["\u{2022}", "Lamps ", "in", "\u{2022}", "Meters", "420"]);
        assert!((words[1].across[0] - 33.0).abs() < 1e-6);
    }
}
