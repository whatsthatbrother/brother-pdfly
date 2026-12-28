//! The items of a list, whose bullet or number Word writes itself.

use std::collections::HashMap;
use std::sync::Arc;

use craft_wordmodel::numbering::{Level, ListKind, levels_for};
use craft_wordmodel::section::NumFormat;
use craft_wordmodel::{CharProps, Document};

use crate::flow::{BULLETS, DASHES};

/// What an item starts with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Marker {
    Bullet(char),
    /// Punctuation unless another item has one too.
    Dash(char),
    Number {
        value: u32,
        format: NumFormat,
        /// The full stop or bracket after it.
        sign: char,
    },
}

impl Marker {
    /// Items of one list share it.
    pub(super) fn kind(&self) -> String {
        match self {
            Self::Bullet(c) | Self::Dash(c) => c.to_string(),
            Self::Number { format, sign, .. } => format!("{format:?}{sign}"),
        }
    }

    pub(super) fn value(&self) -> u32 {
        if let Self::Number { value, .. } = self { *value } else { 0 }
    }
}

/// The mark `text` starts with and how many characters it takes with the space after it, when there is more after that.
pub(crate) fn marker_of(text: &str) -> Option<(Marker, usize)> {
    let start = text.chars().take_while(|c| c.is_whitespace()).count();
    let chars: Vec<char> = text.chars().skip(start).take(8).collect();
    let first = *chars.first()?;
    let digits = chars.iter().take_while(|c| c.is_ascii_digit()).count();
    let sign = |at: usize| chars.get(at).copied().filter(|c| matches!(c, '.' | ')'));
    let (marker, long) = if BULLETS.contains(&first) {
        (Marker::Bullet(first), 1)
    } else if DASHES.contains(&first) {
        (Marker::Dash(first), 1)
    } else if (1..=3).contains(&digits) {
        let value = chars.iter().take(digits).collect::<String>().parse().ok()?;
        (Marker::Number { value, format: NumFormat::Decimal, sign: sign(digits)? }, digits + 1)
    } else if first.is_ascii_alphabetic() {
        let format = if first.is_ascii_uppercase() { NumFormat::UpperLetter } else { NumFormat::LowerLetter };
        (Marker::Number { value: u32::from(first.to_ascii_lowercase()) - u32::from('a') + 1, format, sign: sign(1)? }, 2)
    } else {
        return None;
    };
    let spaces = text.chars().skip(start + long).take_while(|c| c.is_whitespace()).count();
    let cut = start + long + spaces;
    let more = text.chars().nth(cut).is_some();
    (more && (spaces > 0 || matches!(marker, Marker::Bullet(_)))).then_some((marker, cut))
}

/// The lists a document has so far.
#[derive(Default)]
pub(super) struct Lists {
    /// By their kind and where their mark stands: the list, and the number its last item has.
    open: HashMap<(String, i64), (u32, u32)>,
}

impl Lists {
    /// The list an item with `marker` at `x` is in: the one it goes on with, or a new one that starts at its number.
    /// `left` and `hang` are the indent of its text and how far before it the mark stands.
    pub(super) fn number(&mut self, doc: &mut Document, marker: &Marker, x: f64, [left, hang]: [f64; 2]) -> Option<u32> {
        let key = (marker.kind(), (x / 6.0).round() as i64);
        let value = marker.value();
        if let Some((num, last)) = self.open.get_mut(&key).filter(|(_, last)| !matches!(marker, Marker::Number { .. }) || value == *last + 1) {
            *last = value;
            return Some(*num);
        }
        let (format, text) = match marker {
            // Bullets in a symbol font's own codes.
            Marker::Bullet('\u{F0B7}' | '\u{F0A7}') => (NumFormat::Bullet, "•".to_owned()),
            Marker::Bullet(c) | Marker::Dash(c) => (NumFormat::Bullet, c.to_string()),
            Marker::Number { format, sign, .. } => (*format, format!("%1{sign}")),
        };
        let mut levels = levels_for(ListKind::Bullet);
        let level =
            Level { start: value.max(1), format, text, indent: left as f32, hanging: hang as f32, chr: CharProps::default(), ..Level::default() };
        *levels.first_mut()? = level;
        let num = Arc::make_mut(&mut doc.numbering).try_add_levels(None, levels).ok()?;
        self.open.insert(key, (num, value));
        Some(num)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_starts_with_a_mark_a_space_and_more() {
        let number = |value, format, sign| Marker::Number { value, format, sign };
        let cases = [
            ("• One", Some((Marker::Bullet('•'), 2))),
            ("\u{F0B7}One", Some((Marker::Bullet('\u{F0B7}'), 1))),
            ("12.  One", Some((number(12, NumFormat::Decimal, '.'), 5))),
            ("b) One", Some((number(2, NumFormat::LowerLetter, ')'), 3))),
            ("- One", Some((Marker::Dash('-'), 2))),
            ("1.5 kg", None),
            ("2026. Year", None),
            ("-5", None),
            ("1.", None),
            ("One", None),
        ];
        for (text, want) in cases {
            assert_eq!(marker_of(text), want, "{text}");
        }
    }
}
