//! National identity numbers and network addresses for Search & Redact. An identity number counts only when what its
//! country builds into it is right (a birth date, a check digit or letter), so an order number of the same length isn't
//! taken for one.

use std::net::{Ipv4Addr, Ipv6Addr};

/// The characters of the number starting at `i`: letters and digits, with single spaces, dots or dashes allowed between
/// groups when `grouped`. `None` when it starts or ends inside a longer run. The characters (letters large) and where it
/// ends.
fn token(s: &[char], i: usize, length: usize, grouped: bool) -> Option<(Vec<char>, usize)> {
    let plain = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    if !plain(s.get(i)) || plain(i.checked_sub(1).and_then(|p| s.get(p))) {
        return None;
    }
    let mut out = Vec::with_capacity(length);
    let mut j = i;
    while out.len() < length {
        let c = *s.get(j)?;
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
        } else if !(grouped && matches!(c, ' ' | '.' | '-' | '\u{a0}') && plain(s.get(j + 1))) {
            return None;
        }
        j += 1;
    }
    (!plain(s.get(j))).then_some((out, j))
}

fn digits(c: &[char]) -> Option<Vec<u32>> {
    c.iter().map(|c| c.to_digit(10)).collect()
}

fn number(d: &[u32]) -> u64 {
    d.iter().fold(0, |n, d| n * 10 + u64::from(*d))
}

fn day_and_month(day: u64, month: u64) -> bool {
    (1..=31).contains(&day) && (1..=12).contains(&month)
}

/// Serbia, North Macedonia, Bosnia and Herzegovina, Montenegro, and Kosovo's older documents (JMBG, EMBG): 13 digits,
/// the birth date first, a check digit last.
fn jmbg(d: &[u32]) -> bool {
    let [a, b, c, e, f, g, h, i, j, k, l, m, check] = *d else { return false };
    let sum = 7 * (a + h) + 6 * (b + i) + 5 * (c + j) + 4 * (e + k) + 3 * (f + l) + 2 * (g + m);
    let expected = match 11 - sum % 11 {
        10 | 11 => 0,
        n => n,
    };
    expected == check && day_and_month(number(&[a, b]), number(&[c, e]))
}

/// Poland (PESEL): 11 digits, the birth date first with the century in the month, a check digit last.
fn pesel(d: &[u32]) -> bool {
    let [body @ .., check] = d else { return false };
    let sum: u32 = body.iter().zip([1, 3, 7, 9, 1, 3, 7, 9, 1, 3]).map(|(d, w)| d * w).sum();
    let (month, day) = (number(d.get(2..4).unwrap_or_default()) % 20, number(d.get(4..6).unwrap_or_default()));
    d.len() == 11 && (10 - sum % 10) % 10 == *check && day_and_month(day, month)
}

/// Germany (Steuer-Identifikationsnummer): 11 digits, not starting with 0, one digit of the first ten repeated, a check
/// digit by ISO 7064 MOD 11,10.
fn german_tax_id(d: &[u32]) -> bool {
    let [body @ .., check] = d else { return false };
    let mut product = 10;
    for digit in body {
        let sum = (digit + product) % 10;
        product = (if sum == 0 { 10 } else { sum }) * 2 % 11;
    }
    let mut counts = [0u32; 10];
    for digit in body {
        if let Some(count) = usize::try_from(*digit).ok().and_then(|k| counts.get_mut(k)) {
            *count += 1;
        }
    }
    let repeated: Vec<u32> = counts.into_iter().filter(|n| *n > 1).collect();
    d.len() == 11 && body.first() != Some(&0) && matches!(repeated.as_slice(), [2 | 3]) && (11 - product) % 10 == *check
}

/// France (numéro de sécurité sociale): 13 characters and two check digits, sex, year and month of birth first.
fn french(c: &[char]) -> bool {
    // Corsica's departments, 2A and 2B, count as 19 and 18.
    let body: String = c.get(..13).unwrap_or_default().iter().collect::<String>().replacen("2A", "19", 1).replacen("2B", "18", 1);
    let (Ok(body), Some(key)) = (body.parse::<u64>(), c.get(13..15).and_then(digits)) else { return false };
    let month = body / 100_000_000 % 100;
    matches!(c.first(), Some('1' | '2')) && ((1..=12).contains(&month) || (20..=42).contains(&month)) && number(&key) == 97 - body % 97
}

/// Spain: eight digits and a check letter (DNI), or X, Y or Z, seven digits and the letter (NIE).
fn spanish(c: &[char]) -> bool {
    const LETTERS: &[u8; 23] = b"TRWAGMYFPDXBNJZSQVHLCKE";
    let [first, middle @ .., letter] = c else { return false };
    let first = match first {
        'X' => 0,
        'Y' => 1,
        'Z' => 2,
        c => match c.to_digit(10) {
            Some(d) => d,
            None => return false,
        },
    };
    let Some(rest) = digits(middle).filter(|r| r.len() == 7) else { return false };
    let n = u64::from(first) * 10_000_000 + number(&rest);
    usize::try_from(n % 23).ok().and_then(|k| LETTERS.get(k)).is_some_and(|l| char::from(*l) == *letter)
}

/// Italy (codice fiscale): six letters, year, a month letter, day, the town and a check letter.
fn italian(c: &[char]) -> bool {
    let kind = |k: usize, letter: bool| c.get(k).is_some_and(|c| if letter { c.is_ascii_uppercase() } else { c.is_ascii_digit() });
    let shape = (0..16).all(|k| kind(k, matches!(k, 0..=5 | 8 | 11 | 15)));
    let day = c.get(9..11).and_then(digits).map_or(0, |d| number(&d)) % 40;
    shape && (1..=31).contains(&day) && c.get(8).is_some_and(|m| "ABCDEHLMPRST".contains(*m))
}

/// Albania (NID): a letter for the decade, year, month (51 to 62 for women), day, three digits and a check letter.
fn albanian(c: &[char]) -> bool {
    let [decade, middle @ .., check] = c else { return false };
    let Some(d) = digits(middle).filter(|d| d.len() == 8) else { return false };
    let month = number(d.get(1..3).unwrap_or_default());
    let month = if month > 50 { month - 50 } else { month };
    ('A'..='T').contains(decade) && check.is_ascii_uppercase() && day_and_month(number(d.get(3..5).unwrap_or_default()), month)
}

/// The United Kingdom (National Insurance number): two letters, six digits and A to D.
fn british(c: &[char]) -> bool {
    let [a, b, middle @ .., last] = c else { return false };
    let pair: String = [a, b].into_iter().collect();
    let letters = |c: &char, not: &str| c.is_ascii_uppercase() && !not.contains(*c);
    digits(middle).is_some_and(|d| d.len() == 6)
        && letters(a, "DFIQUV")
        && letters(b, "DFIOQUV")
        && !matches!(pair.as_str(), "BG" | "GB" | "KN" | "NK" | "NT" | "TN" | "ZZ")
        && ('A'..='D').contains(last)
}

/// The length of the identity number that starts at `i`.
pub(crate) fn national_id(s: &[char], i: usize) -> Option<usize> {
    let numeric = |length: usize, right: fn(&[u32]) -> bool| {
        let (c, end) = token(s, i, length, true)?;
        digits(&c).is_some_and(|d| right(&d)).then_some(end - i)
    };
    let mixed = |length: usize, right: fn(&[char]) -> bool| {
        let (c, end) = token(s, i, length, true)?;
        right(&c).then_some(end - i)
    };
    numeric(13, jmbg)
        .or_else(|| numeric(11, pesel))
        .or_else(|| numeric(11, german_tax_id))
        .or_else(|| mixed(15, french))
        .or_else(|| mixed(9, spanish))
        .or_else(|| mixed(16, italian))
        .or_else(|| mixed(10, albanian))
        .or_else(|| mixed(9, british))
}

/// The length of the IP address (either version) or MAC address that starts at `i`.
pub(crate) fn network_address(s: &[char], i: usize) -> Option<usize> {
    let part = |c: &char| c.is_ascii_hexdigit() || matches!(c, ':' | '.' | '-');
    let before = i.checked_sub(1).and_then(|p| s.get(p));
    if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, ':' | '.' | '-')) || !s.get(i).is_some_and(part) {
        return None;
    }
    let mut run: String = s.get(i..)?.iter().take(46).take_while(|c| part(c)).collect();
    // The sentence may end on it.
    while run.ends_with(['.', '-']) || (run.ends_with(':') && !run.ends_with("::")) {
        run.pop();
    }
    if s.get(i + run.len()).is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    let mac = |by: char| run.split(by).count() == 6 && run.split(by).all(|p| p.len() == 2 && p.chars().all(|c| c.is_ascii_hexdigit()));
    let address = run.parse::<Ipv4Addr>().is_ok() || (run != "::" && run.parse::<Ipv6Addr>().is_ok()) || mac(':') || mac('-');
    address.then_some(run.len())
}

#[cfg(test)]
mod tests {
    use crate::patterns::{Pattern, find};

    fn found(p: Pattern, s: &str) -> Vec<String> {
        let c: Vec<char> = s.chars().collect();
        find(p, &c).into_iter().map(|r| c[r].iter().collect()).collect()
    }

    /// Made-up numbers with right check digits, and the same with one digit changed.
    #[test]
    fn identity_numbers_are_found_by_what_is_built_into_them() {
        for (right, wrong) in [
            ("0101006500006", "0101006500007"),
            ("44051401359", "44051401358"),
            ("86095742719", "86095742718"),
            ("2 55 08 14 168 025 38", "2 55 08 14 168 025 39"),
            ("12345678Z", "12345678A"),
            ("X1234567L", "X1234567M"),
            ("RSSMRA85T10A562S", "RSSMRA85X10A562S"),
            ("J55512123L", "J59912123L"),
            ("AB 12 34 56 C", "GB 12 34 56 C"),
        ] {
            let text = format!("Holder: {right}, issued");
            assert_eq!(found(Pattern::NationalId, &text), [right], "{right}");
            assert!(found(Pattern::NationalId, &format!("Holder: {wrong}, issued")).is_empty(), "{wrong}");
        }
        assert!(found(Pattern::NationalId, "Order 440514013591 and X44051401359").is_empty(), "inside a longer number");
    }

    #[test]
    fn network_addresses_are_found_whole() {
        let text = "Router 10.0.0.1, also 192.168.88.254/24 and 2001:db8::1; card 4C:5E:0C:12:34:56. Version 7.16.2, at 10:20:30, 300.1.1.1.";
        assert_eq!(found(Pattern::Network, text), ["10.0.0.1", "192.168.88.254", "2001:db8::1", "4C:5E:0C:12:34:56"]);
    }
}
