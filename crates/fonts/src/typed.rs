//! Typed and pasted text as a page can draw it: letters written with separate accents (macOS file names, some
//! input methods, `E` + `^` + hook) in one piece, and without the characters that show nothing but that other
//! programs put into what is copied (zero-width spaces, byte order marks, soft hyphens). The accents were drawn
//! beside their letters (#5220), and the invisible characters had the text refused (#7971).

use std::ops::Range;

use unicode_normalization::UnicodeNormalization;

/// The text [`typed`] made, and where the parts of the old one are in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    pub text: String,
    /// Offsets in the old text and in the new one, at each letter with its accents, in order.
    places: Vec<(usize, usize)>,
}

impl Typed {
    /// `range` of the old text in the new one.
    pub fn range(&self, range: &Range<usize>) -> Range<usize> {
        self.place(range.start)..self.place(range.end)
    }

    fn place(&self, at: usize) -> usize {
        let next = self.places.partition_point(|(old, _)| *old < at);
        self.places.get(next).map_or(self.text.len(), |(_, new)| *new)
    }
}

/// An accent drawn on the letter before it, or a Korean vowel or final consonant written apart.
fn joins(c: char) -> bool {
    matches!(u32::from(c), 0x0300..=0x036F | 0x1161..=0x11FF)
}

/// Draws nothing and changes nothing. Direction marks are left to the layout.
fn shows_nothing(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{200B}' | '\u{2060}' | '\u{FEFF}')
}

/// A letter of a script whose letters take their shape from joiners (Arabic, the scripts of India and South-East
/// Asia), or an emoji that one holds together.
fn takes_joiners(c: char) -> bool {
    matches!(u32::from(c), 0x0600..=0x1CFF | 0xFB50..=0xFEFC | 0x1F000..=0x1FFFF)
}

/// `text` as it is drawn, or `None` when that is how it is written. What `source`, the text being edited,
/// already has is the file's own, and stays.
pub fn typed(text: &str, source: &str) -> Option<Typed> {
    written(text, source, true)
}

/// `text` as it is drawn: [`typed`] for text with no older one.
pub fn drawn(text: &str) -> std::borrow::Cow<'_, str> {
    typed(text, "").map_or(text.into(), |typed| typed.text.into())
}

/// [`typed`] without joining accents to their letters, for a font that may place them itself.
pub fn without_invisible(text: &str, source: &str) -> Option<Typed> {
    written(text, source, false)
}

fn written(text: &str, source: &str, compose: bool) -> Option<Typed> {
    let compose = compose && text.chars().any(joins) && !source.chars().any(joins);
    let joiners = text.chars().any(takes_joiners);
    let drops = |c: char| (shows_nothing(c) || !joiners && matches!(c, '\u{200C}' | '\u{200D}')) && !source.contains(c);
    if !compose && !text.chars().any(drops) {
        return None;
    }
    let mut out = Typed { text: String::with_capacity(text.len()), places: Vec::new() };
    let mut letters = text.char_indices().filter(|(_, c)| !drops(*c)).peekable();
    while let Some((at, letter)) = letters.next() {
        out.places.push((at, out.text.len()));
        let mut whole = String::from(letter);
        while let Some((_, accent)) = letters.next_if(|(_, c)| compose && joins(*c)) {
            whole.push(accent);
        }
        // One character alone keeps its code: composing can swap it for another that looks the same.
        if whole.len() == letter.len_utf8() {
            out.text.push(letter);
        } else {
            out.text.extend(whole.nfc());
        }
    }
    (out.text != text).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_join_their_letters_and_invisible_characters_go() {
        let text = |s: &str| typed(s, "").map(|t| t.text);
        assert_eq!(text("HO\u{323}C \u{110}E\u{302}\u{309} U\u{31b}\u{301}NG").as_deref(), Some("HỌC ĐỂ ỨNG"));
        assert_eq!(text("a\u{200b}b\u{2060}c\u{feff}d\u{ad}e").as_deref(), Some("abcde"));
        assert_eq!(text("a\u{200d}b\u{200c}").as_deref(), Some("ab"));
        assert_eq!(text("\u{1112}\u{1161}\u{11ab}").as_deref(), Some("한"));
        // Left as they are: composed text, joiners and direction marks, an ohm sign, a compatibility ideograph,
        // and an accent no letter is composed with.
        for same in ["Ể é", "می\u{200c}روم\u{200e}", "\u{2126} \u{f900}", "q\u{301}"] {
            assert_eq!(text(same), None, "{same}");
        }
        // The file's own characters stay.
        assert_eq!(typed("co\u{ad}op e\u{301}", "co\u{ad}-op a\u{301}"), None);
    }

    #[test]
    fn places_in_the_text_follow_it() {
        let old = "\u{feff}ab e\u{301}x";
        let new = typed(old, "").unwrap();
        assert_eq!(new.text, "ab éx");
        let at = |part: &str| old.find(part).map(|i| i..i + part.len()).unwrap();
        assert_eq!(&new.text[new.range(&at("ab"))], "ab");
        assert_eq!(&new.text[new.range(&at("e\u{301}"))], "é");
        assert_eq!(new.range(&(0..old.len())), 0..new.text.len());
    }
}
