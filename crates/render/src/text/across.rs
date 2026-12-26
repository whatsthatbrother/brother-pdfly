//! Numbers set across a column of vertical Chinese or Japanese (縱中橫, tate-chu-yoko): read down the
//! column with the characters around them, not as a row of their own (#3711).

use std::collections::HashMap;

use super::device::Drawn;

/// The most characters set side by side in one place of a column.
const MOST: usize = 4;

/// Gives such numbers the writing direction of their column, and says where each of their characters counts
/// as standing in it: one below the other, sharing one character's height. Their real boxes stay as drawn.
pub(super) fn into_columns(glyphs: &mut [Drawn]) -> HashMap<usize, [f32; 4]> {
    let mut places = HashMap::new();
    let mut start = 0;
    while start < glyphs.len() {
        let end = start + run(glyphs.get(start..).unwrap_or_default());
        if end == start {
            start += 1;
            continue;
        }
        let beside = [start.checked_sub(1), Some(end)].into_iter().flatten();
        let bounds = glyphs
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .map(|g| g.2.rect)
            .reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        let column = bounds.and_then(|b| beside.filter_map(|i| glyphs.get(i)).find(|g| holds(g, b)).map(|g| (b, g.0, g.1, g.2.rect)));
        if let Some((b, quarter, direction, at)) = column {
            // The whole place, as a character of the column fills it: the number is smaller than that, and the gap
            // it leaves is no space.
            let (em, middle) = (at[2] - at[0], (b[1] + b[3]) / 2.0);
            let (top, step) = (middle - em / 2.0, em / (end - start) as f32);
            for (k, g) in glyphs.get_mut(start..end).unwrap_or_default().iter_mut().enumerate() {
                (g.0, g.1) = (quarter, direction);
                places.insert(start + k, [at[0], top + step * k as f32, at[2], top + step * (k + 1) as f32]);
            }
        }
        start = end;
    }
    places
}

/// How many of the first glyphs are one short number or word: letters and digits side by side on one line, none
/// of them turned. None when it is longer than a column's place holds.
fn run(glyphs: &[Drawn]) -> usize {
    let upright = |g: &&Drawn| g.0 == 0 && !g.2.text.is_empty() && g.2.text.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '０'..='９'));
    let mut count = 0;
    let mut last: Option<[f32; 4]> = None;
    for g in glyphs.iter().take_while(upright) {
        let (r, h) = (g.2.rect, g.2.rect[3] - g.2.rect[1]);
        if last.is_some_and(|l| (l[3] - r[3]).abs() > h * 0.3 || r[0] < l[0] || r[0] - l[2] > h * 0.4) {
            break;
        }
        last = Some(r);
        count += 1;
    }
    if count > MOST { 0 } else { count }
}

/// Whether the vertical character `g` has `b` next above or below it in its column, no wider than one and a half
/// characters.
fn holds(g: &Drawn, b: [f32; 4]) -> bool {
    let r = g.2.rect;
    let em = r[2] - r[0];
    let ideograph =
        g.2.text.chars().next().is_some_and(|c| matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{3FFFF}'));
    let middle = |r: [f32; 4]| ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0);
    let ((x, y), (cx, cy)) = (middle(b), middle(r));
    g.0 == 1
        && ideograph
        && em > 0.0
        && (x - cx).abs() < em * 0.3
        && (em * 0.5..em * 1.8).contains(&(y - cy).abs())
        && b[2] - b[0] <= em * 1.6
        && b[3] - b[1] <= em * 1.3
}
