//! Whether the hyphen at the end of a row divides a word there or is the word's own (#5934). The two look alike
//! ("deci-" "sion", "well-" "known"), so the page's other words say which: a word divided at a row's end often stands
//! whole somewhere else, and the halves of a compound stand alone.

use std::cell::OnceCell;
use std::collections::HashSet;

use super::TextLine;

/// First halves that hardly ever begin a longer word, but often a compound.
const COMPOUNDS: [&str; 2] = ["self", "well"];

/// The words of a page, read when the first row that ends in a hyphen asks.
pub(super) struct Hyphens<'a> {
    lines: &'a [TextLine],
    words: OnceCell<HashSet<String>>,
}

impl<'a> Hyphens<'a> {
    pub(super) fn of(lines: &'a [TextLine]) -> Self {
        Self { lines, words: OnceCell::new() }
    }

    /// Whether `row`, which ends in a hyphen, keeps it when `next`, the row after it, is joined to it.
    pub(super) fn own(&self, row: &str, next: &str) -> bool {
        let Some(row) = row.strip_suffix('-') else { return true };
        let half = letters_at_end(row);
        let rest: String = next.trim_start().chars().take_while(|c| c.is_alphabetic()).collect();
        let (Some(last), Some(first)) = (half.chars().next_back(), rest.chars().next()) else { return true };
        // "Anglo-" "Saxon"; a word all in capitals goes on in capitals.
        let goes_on = if first.is_uppercase() { last.is_uppercase() && half.chars().count() > 1 } else { true };
        if !goes_on {
            return true;
        }
        let compound = row.strip_suffix(half).is_some_and(|before| before.ends_with('-'));
        let (half, rest) = (half.to_lowercase(), rest.to_lowercase());
        let words = self.words.get_or_init(|| words(self.lines));
        if words.contains(&format!("{half}{rest}")) {
            return false;
        }
        // "state-of-the-" "art", but "anti-discrimi-" "nation".
        let known = words.contains(&half);
        COMPOUNDS.contains(&half.as_str()) || known && words.contains(&rest) || compound && (known || half.chars().count() <= 3)
    }
}

fn letters_at_end(text: &str) -> &str {
    let kept = text.trim_end_matches(char::is_alphabetic).len();
    text.get(kept..).unwrap_or_default()
}

/// The words of `lines`, but for the halves at their ends and starts that a hyphen parts.
fn words(lines: &[TextLine]) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut divided = false;
    for line in lines {
        let ends_divided = line.text.trim_end().ends_with('-');
        let text = line.text.trim_end().trim_end_matches('-');
        let whole = if ends_divided { text.trim_end_matches(char::is_alphabetic) } else { text };
        let mut found = whole.split(|c: char| !c.is_alphabetic()).filter(|word| !word.is_empty());
        if divided {
            found.next();
        }
        out.extend(found.map(str::to_lowercase));
        divided = ends_divided;
    }
    out
}
