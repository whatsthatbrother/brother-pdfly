//! Vertical Chinese and Japanese drawn without a vertical font: upright characters placed one below the
//! other, as OCR layers of vertical books and some converters write it (upstream #3712). Read as they are
//! drawn they make rows across the columns, so they are turned to run downwards, as a vertical font's do.

use std::ops::Range;

use super::device::Drawn;

/// A column on its own has at least this many characters; beside another one, [`BESIDE`].
const ALONE: usize = 8;
const BESIDE: usize = 4;
/// From one character's middle to the next, in character heights.
const STEP: std::ops::RangeInclusive<f32> = 0.8..=1.4;
/// From one column's middle to the next, in character heights.
const PITCH: std::ops::RangeInclusive<f32> = 0.9..=4.0;

/// Turns the characters of such columns to run downwards.
pub(super) fn turn_columns(glyphs: &mut [Drawn]) {
    for run in columns(glyphs) {
        for (quarter, direction, g) in glyphs.get_mut(run).unwrap_or_default() {
            let [a, b, c, d] = g.quad;
            // From the side it starts at, now the top one.
            g.quad = [d, a, b, c];
            g.direction = [0.0, 1.0];
            (*quarter, *direction) = (1, [0.0, 1.0]);
        }
    }
}

/// The runs of consecutive glyphs that are columns.
fn columns(glyphs: &[Drawn]) -> Vec<Range<usize>> {
    let mut runs: Vec<Range<usize>> = Vec::new();
    for (i, g) in glyphs.iter().enumerate().filter(|(_, g)| is_upright_cjk(g)) {
        match runs.last_mut() {
            Some(run) if run.end == i && glyphs.get(i.wrapping_sub(1)).is_some_and(|p| follows(p, g)) => run.end = i + 1,
            _ => runs.push(i..i + 1),
        }
    }
    let beside = |a: &Range<usize>, b: &Range<usize>| {
        let (Some((_, _, p)), Some((_, _, q))) = (glyphs.get(a.start), glyphs.get(b.start)) else { return false };
        let h = height(&p.rect);
        PITCH.contains(&((middle(&p.rect).0 - middle(&q.rect).0).abs() / h)) && (height(&q.rect) / h - 1.0).abs() < 0.15
    };
    let long = |r: &Range<usize>| r.len() >= BESIDE;
    let mut is_column: Vec<bool> = (0..runs.len())
        .map(|i| {
            let Some(run) = runs.get(i) else { return false };
            let next_to = |j: Option<usize>| j.and_then(|j| runs.get(j)).is_some_and(|other| long(other) && beside(run, other));
            run.len() >= ALONE || long(run) && (next_to(i.checked_sub(1)) || next_to(i.checked_add(1)))
        })
        .collect();
    // The short last column of a paragraph starts level with the one before it.
    for i in 1..runs.len() {
        let (Some(before), Some(run)) = (runs.get(i - 1), runs.get(i)) else { break };
        let level = || match (glyphs.get(before.start), glyphs.get(run.start)) {
            (Some((_, _, p)), Some((_, _, q))) => (p.rect[1] - q.rect[1]).abs() < height(&p.rect) * 2.5,
            _ => false,
        };
        if is_column.get(i - 1) == Some(&true)
            && beside(before, run)
            && level()
            && let Some(slot) = is_column.get_mut(i)
        {
            *slot = true;
        }
    }
    runs.into_iter().zip(is_column).filter_map(|(run, is)| is.then_some(run)).collect()
}

/// One Han character, kana or full-width mark, drawn upright and running to the right.
fn is_upright_cjk((quarter, direction, g): &Drawn) -> bool {
    let mut chars = g.text.chars();
    let one = matches!(
        (chars.next(), chars.next()),
        (
            Some(
                '\u{2E80}'..='\u{30FF}'
                | '\u{3400}'..='\u{9FFF}'
                | '\u{F900}'..='\u{FAFF}'
                | '\u{FE30}'..='\u{FE4F}'
                | '\u{FF00}'..='\u{FF65}'
                | '\u{20000}'..='\u{3FFFF}',
            ),
            None,
        )
    );
    one && *quarter == 0 && direction[1].abs() < 0.01
}

/// Whether `g` is the next character down the column of `p`.
fn follows((_, _, p): &Drawn, (_, _, g): &Drawn) -> bool {
    let h = height(&p.rect);
    let ((px, py), (gx, gy)) = (middle(&p.rect), middle(&g.rect));
    (px - gx).abs() < h * 0.15 && STEP.contains(&((gy - py) / h)) && (height(&g.rect) / h - 1.0).abs() < 0.15
}

fn height(r: &[f32; 4]) -> f32 {
    (r[3] - r[1]).max(0.1)
}

fn middle(r: &[f32; 4]) -> (f32, f32) {
    ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0)
}
