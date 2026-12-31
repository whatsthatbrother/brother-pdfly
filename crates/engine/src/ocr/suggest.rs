//! Corrections offered for a doubtful word (Correct recognized text, and `ocr_words` for agents).
//!
//! A candidate is a word of the user's dictionary or of the recognized pages within a distance of
//! 2. The distance knows how recognition errs: letters that look alike cost half an edit, one for
//! another (`0` and `O`, `l` and `1`, `e` and `c`, `ë` and `e`) or two for one (`rn` read for `m`,
//! `cl` for `d`, `vv` for `w`), so "rnodern" is nearer "modern" than "modem" is. Punctuation
//! around the word is kept: "rnodern," suggests "modern,". A word written with a capital, or in
//! capitals, gets its suggestions written the same way. Nearest first, then the one the pages use
//! most, then alphabetically; at most [`MAX`], never the word itself.

use std::collections::HashMap;

/// The most suggestions offered for a word.
pub const MAX: usize = 5;
/// The farthest a suggestion may be, in edits.
const FARTHEST: f32 = 2.0;
/// What a look-alike costs, in edits.
const LOOK_ALIKE: f32 = 0.5;

/// Single letters recognition takes for each other, both ways round (lower case: the words are
/// compared in lower case).
const SAME_LOOKING: &[(char, char)] = &[
    ('0', 'o'),
    ('1', 'l'),
    ('1', 'i'),
    ('l', 'i'),
    ('5', 's'),
    ('8', 'b'),
    ('6', 'b'),
    ('2', 'z'),
    ('e', 'c'),
    ('a', 'o'),
    ('n', 'u'),
    ('h', 'b'),
    ('f', 't'),
    ('v', 'y'),
    ('ë', 'e'),
    ('é', 'e'),
    ('è', 'e'),
    ('ç', 'c'),
    ('ü', 'u'),
    ('ö', 'o'),
    ('ä', 'a'),
    ('ı', 'i'),
    ('ș', 's'),
    ('ş', 's'),
    ('ț', 't'),
    ('ţ', 't'),
    // Cyrillic and Latin letters drawn alike.
    ('а', 'a'),
    ('е', 'e'),
    ('о', 'o'),
    ('р', 'p'),
    ('с', 'c'),
    ('х', 'x'),
    ('у', 'y'),
];

/// Two letters read for one (the first is what the page has, the second the reading), both ways.
const SPLIT_LOOKING: &[(char, [char; 2])] =
    &[('m', ['r', 'n']), ('d', ['c', 'l']), ('w', ['v', 'v']), ('h', ['l', 'i']), ('u', ['i', 'i']), ('m', ['n', 'n'])];

fn alike(a: char, b: char) -> bool {
    SAME_LOOKING.iter().any(|&(x, y)| (x, y) == (a, b) || (y, x) == (a, b))
}

/// Up to [`MAX`] corrections for `text` from `dictionary` and the recognized `page_words`.
pub fn suggestions<'a>(text: &str, dictionary: impl IntoIterator<Item = &'a str>, page_words: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let (before, core, after) = split_punctuation(text);
    let lower = core.to_lowercase();
    if lower.is_empty() {
        return Vec::new();
    }
    // Each candidate once (in lower case), with how often the pages use it and how it is written.
    let mut seen: HashMap<String, (f32, usize, String)> = HashMap::new();
    let mut consider = |word: &str, on_page: bool| {
        let (_, word, _) = split_punctuation(word);
        let c = word.to_lowercase();
        if c.is_empty() || c == lower {
            return;
        }
        if let Some(entry) = seen.get_mut(&c) {
            entry.1 += usize::from(on_page);
            return;
        }
        if let Some(d) = distance(&lower, &c) {
            seen.insert(c, (d, usize::from(on_page), word.to_owned()));
        }
    };
    for w in dictionary {
        consider(w, false);
    }
    for w in page_words {
        consider(w, true);
    }
    let mut out: Vec<(f32, usize, String)> = seen.into_values().collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)).then_with(|| a.2.cmp(&b.2)));
    out.truncate(MAX);
    out.into_iter().map(|(_, _, w)| format!("{before}{}{after}", cased_like(&w, core))).collect()
}

/// `text` as leading punctuation, the word, trailing punctuation.
fn split_punctuation(text: &str) -> (&str, &str, &str) {
    let word = |c: char| c.is_alphanumeric();
    let start = text.find(word).unwrap_or(text.len());
    let end = text.rfind(word).map_or(start, |i| i + text[i..].chars().next().map_or(0, char::len_utf8));
    (&text[..start], &text[start..end], &text[end..])
}

/// `word` written with the capitals of `like`: all capitals, a first capital, or as it is.
fn cased_like(word: &str, like: &str) -> String {
    let letters: Vec<char> = like.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.len() > 1 && letters.iter().all(|c| c.is_uppercase()) {
        return word.to_uppercase();
    }
    if like.chars().next().is_some_and(char::is_uppercase) {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            return first.to_uppercase().chain(chars).collect();
        }
    }
    word.to_owned()
}

/// The edit distance from the reading `a` to `b`, look-alikes at [`LOOK_ALIKE`]; `None` past [`FARTHEST`].
fn distance(a: &str, b: &str) -> Option<f32> {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > 4 {
        return None;
    }
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![f32::INFINITY; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i as f32;
    }
    for (j, v) in d[0].iter_mut().enumerate() {
        *v = j as f32;
    }
    for i in 1..=n {
        let mut row_min = d[i][0];
        for j in 1..=m {
            let swap = if a[i - 1] == b[j - 1] {
                0.0
            } else if alike(a[i - 1], b[j - 1]) {
                LOOK_ALIKE
            } else {
                1.0
            };
            let mut best = (d[i - 1][j] + 1.0).min(d[i][j - 1] + 1.0).min(d[i - 1][j - 1] + swap);
            // Two letters of the reading for one of the word, or the other way round.
            for &(one, two) in SPLIT_LOOKING {
                if i >= 2 && [a[i - 2], a[i - 1]] == two && b[j - 1] == one {
                    best = best.min(d[i - 2][j - 1] + LOOK_ALIKE);
                }
                if j >= 2 && [b[j - 2], b[j - 1]] == two && a[i - 1] == one {
                    best = best.min(d[i - 1][j - 2] + LOOK_ALIKE);
                }
            }
            d[i][j] = best;
            row_min = row_min.min(best);
        }
        if row_min > FARTHEST + 1.0 {
            return None;
        }
    }
    let total = d[n][m];
    (total <= FARTHEST).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Recognition's own mistakes come first: "rn" read for "m", "0" for "o", "ë" lost.
    #[test]
    fn look_alike_letters_are_the_nearest_corrections() {
        let page = ["modern", "modem", "model", "modern"];
        assert_eq!(suggestions("rnodern", [], page).first().map(String::as_str), Some("modern"), "rn for m beats a real edit");
        assert_eq!(suggestions("m0dem", [], page).first().map(String::as_str), Some("modem"));
        assert_eq!(suggestions("shqiperia", ["shqipëria"], []), ["shqipëria"], "a lost diaeresis");
        assert_eq!(suggestions("cleep", ["deep", "sleep"], []).first().map(String::as_str), Some("deep"), "cl for d");
    }

    /// Punctuation and capitals are kept; the word itself is never offered; far words aren't.
    #[test]
    fn the_word_is_written_as_the_page_had_it() {
        assert_eq!(suggestions("(Rnodern,", ["modern"], []), ["(Modern,"]);
        assert_eq!(suggestions("RNODERN", ["modern"], []), ["MODERN"]);
        assert!(suggestions("modern", ["modern", "Modern"], []).is_empty(), "never the word itself, in any case");
        assert!(suggestions("xyzzyx", ["modern"], []).is_empty(), "nothing near");
        assert!(suggestions("...", ["modern"], []).is_empty(), "no word, no suggestion");
    }

    /// At equal distance, the word the pages use more often comes first; at most five.
    #[test]
    fn the_more_used_word_wins_a_tie_and_five_at_most() {
        let page = ["bat", "cat", "cat", "cat", "hat", "mat", "rat", "sat", "vat"];
        let s = suggestions("pat", [], page);
        assert_eq!(s.first().map(String::as_str), Some("cat"));
        assert_eq!(s.len(), MAX);
    }
}
