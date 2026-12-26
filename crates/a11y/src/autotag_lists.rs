//! Typed lists among a page's text objects (#7068): runs of objects that start with a bullet or a
//! number, each at the same indent and, for numbers, each one more than the last. A lone marker
//! (`1. Introduction`), markers that disagree and turned text stay paragraphs.

use crate::autotag_roles::Evidence;

/// How far apart, in points, the left edges of one list's markers may be.
const INDENT_SLACK: f64 = 2.0;
/// Bullets as drawn, with the private-use codes Word's Symbol and Wingdings bullets map to.
const DISCS: &str = "•●·∙–—-*➢►✓✔❖\u{f0b7}\u{f0d8}\u{f0fc}\u{f076}";
const CIRCLES: &str = "○◦";
const SQUARES: &str = "■□▪▫\u{f0a7}";

/// One list: how its items are marked (`/ListNumbering`), and the items.
#[derive(Debug, PartialEq)]
pub(crate) struct List {
    pub numbering: &'static str,
    pub items: Vec<Item>,
}

/// One item, by the indices of its text objects: the marker drawn on its own, if it is, and the text.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Item {
    pub label: Option<usize>,
    pub body: Vec<usize>,
}

/// What a text may be marked with: a bullet, or a number in one of the ways of writing it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Marker {
    numbering: &'static str,
    /// The bullet, or what stands around the number (`.`, `)` or `(`).
    sign: char,
    /// The number; 0 for a bullet.
    value: u32,
}

impl Marker {
    fn follows(self, before: Marker) -> bool {
        let next = if before.value == 0 { 0 } else { before.value + 1 };
        (self.numbering, self.sign, self.value) == (before.numbering, before.sign, next)
    }
}

/// The value of the roman numeral `s`, in lower case, up to 39: a list goes no further in them.
fn roman(s: &str) -> Option<u32> {
    const ONES: [&str; 10] = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix"];
    let rest = s.trim_start_matches('x');
    let tens = s.len().checked_sub(rest.len()).filter(|n| *n <= 3)?;
    let ones = ONES.iter().position(|o| *o == rest)?;
    u32::try_from(tens * 10 + ones).ok().filter(|v| *v > 0)
}

/// The ways `text`'s start reads as a marker (`i)` is a letter and a roman numeral), and whether the
/// marker is all there is.
fn markers(text: &str) -> (Vec<Marker>, bool) {
    let text = text.trim();
    let mut chars = text.chars();
    let Some(first) = chars.next() else { return (Vec::new(), false) };
    let rest = chars.as_str();
    let bullet = |numbering| (vec![Marker { numbering, sign: first, value: 0 }], rest.is_empty());
    // A dash or an asterisk without a space after it starts a word or a number.
    let stands_apart = rest.is_empty() || rest.starts_with(char::is_whitespace) || !matches!(first, '-' | '*' | '–' | '—' | '·');
    for (signs, numbering) in [(DISCS, "Disc"), (CIRCLES, "Circle"), (SQUARES, "Square")] {
        if signs.contains(first) && stands_apart {
            return bullet(numbering);
        }
    }
    if text == "o" {
        // Word's second-level bullet, in Courier New.
        return bullet("Circle");
    }
    let (open, body) = if first == '(' { (true, rest) } else { (false, text) };
    let Some(end) = body.find(|c: char| !c.is_ascii_alphanumeric()) else { return (Vec::new(), false) };
    let (word, tail) = body.split_at(end);
    let mut tail = tail.chars();
    let sign = match tail.next() {
        Some(')') if open => '(',
        Some(c @ ('.' | ')')) if !open => c,
        _ => return (Vec::new(), false),
    };
    let after = tail.as_str();
    if word.is_empty() || !(after.is_empty() || after.starts_with(char::is_whitespace)) {
        return (Vec::new(), false);
    }
    let mut found = Vec::new();
    let mut read = |numbering, value: Option<u32>| found.extend(value.map(|value| Marker { numbering, sign, value }));
    let lower = word.to_ascii_lowercase();
    let one_case = word == lower || word == word.to_ascii_uppercase();
    if word.len() <= 3 && word.bytes().all(|b| b.is_ascii_digit()) {
        read("Decimal", word.parse().ok().filter(|v| *v > 0));
    } else if one_case && word.bytes().all(|b| b.is_ascii_alphabetic()) {
        let upper = word != lower;
        if let [letter] = lower.as_bytes() {
            read(if upper { "UpperAlpha" } else { "LowerAlpha" }, Some(u32::from(letter - b'a') + 1));
        }
        read(if upper { "UpperRoman" } else { "LowerRoman" }, roman(&lower));
    }
    (found, after.is_empty())
}

/// Whether text at `next` carries an item on after `last`, both `[x0, y0, x1, y1]`, in a list whose
/// markers start at `indent`: beside it, or on the line below and further in than the markers.
fn carries_on(indent: f64, last: [f64; 4], next: [f64; 4]) -> bool {
    let height = (last[3] - last[1]).max(next[3] - next[1]);
    let same_line = (next[1] - last[1]).abs() < height * 0.3 && next[0] >= last[0];
    let below = last[1] - next[3];
    let next_line = next[1] < last[1] && below < height * 0.9;
    (same_line || next_line) && next[0] > indent + INDENT_SLACK
}

/// The lists among `objects`, in order. `plain` says which of them would be paragraphs; the rest (headings,
/// running headers) end a list.
pub(crate) fn find(objects: &[Evidence], plain: &[bool]) -> Vec<List> {
    let mut lists = Vec::new();
    let mut at = 0;
    while at < objects.len() {
        match list_at(objects, plain, at) {
            Some((list, end)) => {
                lists.push(list);
                at = end;
            }
            None => at += 1,
        }
    }
    lists
}

/// The list that starts at object `start`, and the object after it.
fn list_at(objects: &[Evidence], plain: &[bool], start: usize) -> Option<(List, usize)> {
    let object = |i: usize| objects.get(i).filter(|_| plain.get(i) == Some(&true)).and_then(|e| Some((e, e.extent?)));
    let (first, extent) = object(start)?;
    let indent = extent[0];
    let (mut readings, _) = markers(&first.text);
    let mut items: Vec<Item> = Vec::new();
    let mut at = start;
    let mut last = extent;
    while let Some((e, extent)) = object(at) {
        let (found, alone) = markers(&e.text);
        // The readings still open: every one at the first item, those that count on at the others.
        let open: Vec<Marker> = if items.is_empty() {
            found
        } else if (extent[0] - indent).abs() <= INDENT_SLACK && extent[1] < last[1] {
            found.into_iter().filter(|m| readings.iter().any(|before| m.follows(*before))).collect()
        } else {
            Vec::new()
        };
        if !open.is_empty() {
            readings = open;
            items.push(if alone { Item { label: Some(at), body: Vec::new() } } else { Item { label: None, body: vec![at] } });
        } else if !items.is_empty() && carries_on(indent, last, extent) {
            items.last_mut()?.body.push(at);
        } else {
            break;
        }
        last = extent;
        at += 1;
    }
    // A marker with nothing beside it is no item, and one item is no list.
    let whole = items.len() > 1 && items.iter().all(|i| !i.body.is_empty());
    whole.then(|| (List { numbering: readings.first().map_or("Disc", |m| m.numbering), items }, at))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of text 12 points tall, each at `(x, line)`, 14 points apart.
    fn lines(of: &[(f64, u32, &str)]) -> Vec<Evidence> {
        of.iter()
            .map(|(x, line, text)| {
                let y = 700.0 - 14.0 * f64::from(*line);
                Evidence { text: (*text).into(), extent: Some([*x, y, *x + 5.0 * text.chars().count() as f64, y + 12.0]), ..Default::default() }
            })
            .collect()
    }

    fn found(of: &[(f64, u32, &str)]) -> Vec<(&'static str, usize)> {
        find(&lines(of), &vec![true; of.len()]).iter().map(|l| (l.numbering, l.items.len())).collect()
    }

    #[test]
    fn markers_of_one_kind_at_one_indent_make_a_list() {
        assert_eq!(found(&[(72.0, 0, "Bring:"), (72.0, 1, "• bread"), (72.0, 2, "• salt")]), [("Disc", 2)]);
        assert_eq!(found(&[(72.0, 0, "1. One"), (72.0, 1, "2. Two"), (72.0, 2, "3. Three")]), [("Decimal", 3)]);
        assert_eq!(found(&[(72.0, 0, "(i) One"), (72.0, 1, "(ii) Two")]), [("LowerRoman", 2)]);
        assert_eq!(found(&[(72.0, 0, "h) One"), (72.0, 1, "i) Two"), (72.0, 2, "j) Three")]), [("LowerAlpha", 3)]);
        // A paragraph at the list's own indent parts it in two.
        let parted = [(72.0, 0, "• a"), (72.0, 1, "• b"), (72.0, 2, "And"), (72.0, 3, "• c"), (72.0, 4, "• d")];
        assert_eq!(found(&parted), [("Disc", 2), ("Disc", 2)]);
    }

    #[test]
    fn what_only_looks_like_a_marker_stays_text() {
        for text in [
            &[(72.0, 0, "1. Introduction"), (72.0, 1, "This paper is short.")][..],
            &[(72.0, 0, "1. One"), (72.0, 1, "3. Three")],
            &[(72.0, 0, "1. One"), (72.0, 1, "2) Two")],
            &[(72.0, 0, "• One"), (90.0, 5, "• Two")],
            &[(72.0, 0, "-5 degrees"), (72.0, 1, "-6 degrees")],
            &[(72.0, 0, "a.m. trains"), (72.0, 1, "b.m. trains")],
            &[(72.0, 0, "2024. The year"), (72.0, 1, "2025. The next")],
        ] {
            assert_eq!(found(text), [], "{text:?}");
        }
    }

    #[test]
    fn a_marker_drawn_apart_and_a_wrapped_line_belong_to_their_item() {
        let list = find(&lines(&[(72.0, 0, "•"), (90.0, 0, "one"), (90.0, 1, "more"), (72.0, 2, "•"), (90.0, 2, "two")]), &[true; 5]);
        let [list] = list.as_slice() else { panic!("{list:?}") };
        assert_eq!(list.items, [Item { label: Some(0), body: vec![1, 2] }, Item { label: Some(3), body: vec![4] }]);
    }
}
