//! What the text of a table's cell is worth to a spreadsheet: a number or a day, with the format that shows it as the
//! page does. Where a text could mean two things (`1.234`, `03/04/2026`) the rest of the document's tables decide, and
//! where they don't it stays text: a wrong value is worse than none.

use chrono::{Datelike as _, NaiveDate};

/// A value, and Excel's code of the format that shows it as the text did.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Value {
    pub(crate) number: f64,
    pub(crate) format: String,
}

/// How a document writes its numbers and days, from the texts that can be read one way only. `None` where they say
/// nothing, or not the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Habits {
    /// Whether a point stands before the decimals (or a comma does).
    point: Option<bool>,
    /// Whether the day comes before the month in `03/04/2026`.
    day_first: Option<bool>,
}

impl Habits {
    pub(crate) fn of<'a>(texts: impl Iterator<Item = &'a str>) -> Self {
        let (mut point, mut comma, mut day, mut month) = (0usize, 0usize, 0usize, 0usize);
        for text in texts.map(str::trim).filter(|t| t.len() <= MAX_LEN) {
            if let Some([a, b, _]) = parts_of_day(text, &['/', '-']) {
                day += usize::from(a > 12 && b <= 12);
                month += usize::from(b > 12 && a <= 12);
            } else if let Some(amount) = Amount::of(text) {
                match Digits::of(amount.digits) {
                    Some(Digits::Decimal('.') | Digits::Grouped(',') | Digits::Both(_, '.')) => point += 1,
                    Some(Digits::Decimal(',') | Digits::Grouped('.') | Digits::Both(_, ',')) => comma += 1,
                    _ => {}
                }
            }
        }
        let one = |yes: usize, no: usize| (yes == 0 || no == 0).then_some(yes > 0).filter(|_| yes + no > 0);
        Self { point: one(point, comma), day_first: one(day, month) }
    }

    /// The value `text` is, if it is one and no more.
    pub(crate) fn value(self, text: &str) -> Option<Value> {
        let text = text.trim();
        if text.is_empty() || text.len() > MAX_LEN {
            return None;
        }
        self.day(text).or_else(|| self.number(text))
    }

    fn number(self, text: &str) -> Option<Value> {
        let amount = Amount::of(text)?;
        let shape = Digits::of(amount.digits)?;
        let decimal = match shape {
            // Excel keeps 15 digits, and one that starts with a zero is a code.
            Digits::Plain if amount.digits.len() > 15 || (amount.digits.len() > 1 && amount.digits.starts_with('0')) => return None,
            Digits::Plain | Digits::Grouped(_) => None,
            Digits::Decimal(sign) | Digits::Both(_, sign) => Some(sign),
            Digits::Either(sign) => (self.point? == (sign == '.')).then_some(sign),
        };
        let grouped = matches!(shape, Digits::Grouped(_) | Digits::Both(..)) || (matches!(shape, Digits::Either(_)) && decimal.is_none());
        let (whole, part) = decimal.and_then(|sign| amount.digits.rsplit_once(sign)).unwrap_or((amount.digits, ""));
        let whole: String = whole.chars().filter(char::is_ascii_digit).collect();
        if whole.len() + part.len() > 15 {
            return None;
        }
        let mut number: f64 = format!("{whole}.{part}0").parse().ok()?;
        let mut format = String::from(if grouped { "#,##0" } else { "0" });
        if !part.is_empty() {
            format.push('.');
            format.extend(std::iter::repeat_n('0', part.len()));
        }
        if amount.percent {
            number /= 100.0;
            format.push('%');
        }
        if let Some((sign, before, space)) = amount.currency {
            let (sign, space) = (format!("\"{sign}\""), if space { " " } else { "" });
            format = if before { format!("{sign}{space}{format}") } else { format!("{format}{space}{sign}") };
        }
        if amount.brackets {
            format = format!("{format};({format})");
        }
        if format == "0" && whole.len() <= 11 {
            format = "General".into();
        }
        Some(Value { number: if amount.negative { -number } else { number }, format })
    }

    fn day(self, text: &str) -> Option<Value> {
        let (date, format) = if let Some([y, m, d]) = parts_of_day(text, &['-']).filter(|p| p[0] >= 1000) {
            (NaiveDate::from_ymd_opt(y as i32, m, d)?, "yyyy\\-mm\\-dd".to_owned())
        } else if let Some([d, m, y]) = parts_of_day(text, &['.']).filter(|p| p[2] >= 1000) {
            (NaiveDate::from_ymd_opt(y as i32, m, d)?, as_written(text, ["d", "m", "yyyy"], '.'))
        } else if let Some([a, b, y]) = parts_of_day(text, &['/', '-']).filter(|p| p[2] >= 1000) {
            let day_first = if a > 12 {
                true
            } else if b > 12 {
                false
            } else if a == b {
                true
            } else {
                self.day_first?
            };
            let (d, m) = if day_first { (a, b) } else { (b, a) };
            let sign = if text.contains('/') { '/' } else { '-' };
            (NaiveDate::from_ymd_opt(y as i32, m, d)?, as_written(text, if day_first { ["d", "m", "yyyy"] } else { ["m", "d", "yyyy"] }, sign))
        } else {
            named_day(text)?
        };
        // Excel counts from 1900, with a day in it that never was.
        let first = NaiveDate::from_ymd_opt(1899, 12, 30)?;
        (date >= NaiveDate::from_ymd_opt(1900, 3, 1)? && date.year() <= 9999)
            .then(|| Value { number: date.signed_duration_since(first).num_days() as f64, format })
    }
}

/// Longer text is no value.
const MAX_LEN: usize = 40;

/// The currencies read beside a number.
const SIGNS: [&str; 31] = [
    "€", "$", "£", "¥", "₹", "₺", "₽", "₩", "₪", "zł", "Kč", "Ft", "kr", "EUR", "USD", "GBP", "CHF", "ALL", "MKD", "RSD", "BGN", "RON", "HUF", "CZK",
    "PLN", "SEK", "NOK", "DKK", "TRY", "JPY", "CNY",
];

/// A number's digits and what stands around them.
struct Amount<'a> {
    digits: &'a str,
    negative: bool,
    brackets: bool,
    percent: bool,
    /// The sign, whether it is before the number, and whether a space parts them.
    currency: Option<(&'static str, bool, bool)>,
}

impl<'a> Amount<'a> {
    fn of(text: &'a str) -> Option<Self> {
        let mut rest = text;
        let brackets = rest.starts_with('(') && rest.ends_with(')');
        if brackets {
            rest = rest.get(1..rest.len() - 1)?.trim();
        }
        let minus = |text: &'a str| text.strip_prefix(['-', '\u{2212}']).map(str::trim_start);
        let mut negative = brackets;
        if let Some(after) = minus(rest).filter(|_| !brackets) {
            (rest, negative) = (after, true);
        }
        let mut currency = None;
        for sign in SIGNS {
            let (found, before) = match (rest.strip_prefix(sign), rest.strip_suffix(sign)) {
                (Some(after), _) => (after, true),
                (_, Some(until)) => (until, false),
                _ => continue,
            };
            let bare = found.trim();
            currency = Some((sign, before, bare.len() != found.len()));
            rest = bare;
            break;
        }
        if let Some(after) = minus(rest).filter(|_| !negative) {
            (rest, negative) = (after, true);
        }
        let percent = rest.ends_with('%') && currency.is_none();
        if percent {
            rest = rest.strip_suffix('%')?.trim_end();
        }
        let ends = rest.starts_with(|c: char| c.is_ascii_digit()) && rest.ends_with(|c: char| c.is_ascii_digit());
        ends.then_some(Self { digits: rest, negative, brackets, percent, currency })
    }
}

/// How the digits of a number are parted.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Digits {
    Plain,
    Decimal(char),
    /// In thousands.
    Grouped(char),
    /// In thousands and with decimals.
    Both(char, char),
    /// One sign before three digits: thousands or decimals.
    Either(char),
}

impl Digits {
    fn of(text: &str) -> Option<Self> {
        let mut signs: Vec<char> = Vec::new();
        for c in text.chars().filter(|c| !c.is_ascii_digit()) {
            match c {
                '.' | ',' | ' ' | '\u{A0}' | '\u{202F}' | '\u{2009}' | '\'' | '\u{2019}' => signs.push(c),
                _ => return None,
            }
        }
        let thousands = |text: &str, sign: char| {
            let mut groups = text.split(sign);
            groups.next().is_some_and(|g| (1..=3).contains(&g.len()) && !g.starts_with('0')) && groups.all(|g| g.len() == 3)
        };
        let Some((&last, before)) = signs.split_last() else { return Some(Self::Plain) };
        let decimal = matches!(last, '.' | ',');
        match before.first() {
            None if !decimal => thousands(text, last).then_some(Self::Grouped(last)),
            None if thousands(text, last) => Some(Self::Either(last)),
            None => Some(Self::Decimal(last)),
            Some(&group) if group == last => (before.iter().all(|c| *c == group) && thousands(text, group)).then_some(Self::Grouped(group)),
            Some(&group) => {
                let (whole, part) = text.rsplit_once(last)?;
                let sound = decimal && before.iter().all(|c| *c == group) && !part.is_empty() && thousands(whole, group);
                sound.then_some(Self::Both(group, last))
            }
        }
    }
}

/// The three numbers of a day written with one of `signs` between them.
fn parts_of_day(text: &str, signs: &[char]) -> Option<[u32; 3]> {
    let sign = signs.iter().find(|s| text.contains(**s))?;
    let mut parts = text.split(*sign).map(|p| Some(p).filter(|p| (1..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))?.parse().ok());
    let found = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(found)
}

/// The format of a day in the order of `names`, with zeros where `text` has them.
fn as_written(text: &str, names: [&str; 3], sign: char) -> String {
    let parts: Vec<String> = text.split(sign).zip(names).map(|(part, name)| if part.len() == 2 { name.repeat(2) } else { name.to_owned() }).collect();
    parts.join(&format!("\\{sign}"))
}

const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// `12 Jan 2026`, `January 12, 2026`: a day with its month's English name.
fn named_day(text: &str) -> Option<(NaiveDate, String)> {
    let words: Vec<&str> = text.split([' ', '-', '\u{A0}']).filter(|w| !w.is_empty()).collect();
    let [a, b, year] = <[&str; 3]>::try_from(words).ok()?;
    let number = |w: &str| w.bytes().all(|b| b.is_ascii_digit()).then(|| w.parse::<u32>().ok()).flatten();
    let month = |w: &str| {
        let w = w.trim_end_matches('.').to_ascii_lowercase();
        let at = MONTHS.iter().position(|m| w == *m || w.len() == 3 && m.starts_with(&w))?;
        Some((at as u32 + 1, if w.len() == 3 { "mmm" } else { "mmmm" }))
    };
    let year = number(year).filter(|y| (1000..=9999).contains(y))?;
    let sign = if text.contains('-') { "\\-" } else { " " };
    if let (Some(day), Some((month, name))) = (number(a), month(b)) {
        let day_name = if a.len() == 2 { "dd" } else { "d" };
        return Some((NaiveDate::from_ymd_opt(year as i32, month, day)?, [day_name, name, "yyyy"].join(sign)));
    }
    let ((month, name), day) = (month(a)?, number(b.trim_end_matches(','))?);
    let comma = if b.ends_with(',') { "," } else { "" };
    Some((NaiveDate::from_ymd_opt(year as i32, month, day)?, format!("{name} d{comma} yyyy")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(all: &[&str], text: &str) -> Option<(f64, String)> {
        Habits::of(all.iter().copied()).value(text).map(|v| (v.number, v.format))
    }

    #[test]
    fn numbers_keep_their_worth_and_their_look() {
        let cases = [
            ("37414.00", 37414.0, "0.00"),
            ("1,234,567", 1_234_567.0, "#,##0"),
            ("1.234,50", 1234.5, "#,##0.00"),
            ("1 234,5", 1234.5, "#,##0.0"),
            ("-12.5%", -0.125, "0.0%"),
            ("(2,983.10)", -2983.1, "#,##0.00;(#,##0.00)"),
            ("€ 35.00", 35.0, "\"€\" 0.00"),
            ("35,00 EUR", 35.0, "0.00 \"EUR\""),
            ("-$5", -5.0, "\"$\"0"),
            ("2026", 2026.0, "General"),
        ];
        for (text, number, format) in cases {
            assert_eq!(read(&[], text), Some((number, format.into())), "{text}");
        }
    }

    #[test]
    fn what_is_not_only_a_number_stays_text() {
        for text in
            ["0442", "12345678901234567", "+383 44 123 456", "1,00,000", "1.2.3", "3 pcs", "-", "A1", "12-", "10:30", "1/2", "5 5", "0,123,456"]
        {
            assert_eq!(read(&[], text), None, "{text}");
        }
    }

    /// The other texts of the document say which of the two a point or a day's order means; when they disagree, or
    /// say nothing, it stays text.
    #[test]
    fn a_text_that_could_be_two_values_is_read_as_the_others_are() {
        assert_eq!(read(&[], "1.234"), None);
        assert_eq!(read(&["2.50"], "1.234").map(|v| v.0), Some(1.234));
        assert_eq!(read(&["2,50"], "1.234").map(|v| v.0), Some(1234.0));
        assert_eq!(read(&["2,50", "2.50"], "1.234"), None);
        assert_eq!(read(&[], "03/04/2026"), None);
        let day = |others: &[&str]| read(others, "03/04/2026").map(|v| v.1);
        assert_eq!(day(&["25/04/2026"]).as_deref(), Some("dd\\/mm\\/yyyy"));
        assert_eq!(day(&["04/25/2026"]).as_deref(), Some("mm\\/dd\\/yyyy"));
    }

    #[test]
    fn days_are_counted_as_excel_counts_them() {
        for text in ["2026-01-12", "12.01.2026", "12 Jan 2026", "12-January-2026", "January 12, 2026"] {
            assert_eq!(read(&[], text).map(|v| v.0), Some(46034.0), "{text}");
        }
        assert_eq!(read(&[], "31.02.2026"), None);
        assert_eq!(read(&[], "12.1.2026").map(|v| v.1).as_deref(), Some("dd\\.m\\.yyyy"));
        assert_eq!(read(&[], "1899-01-01"), None);
    }
}
