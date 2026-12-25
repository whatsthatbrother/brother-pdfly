//! How an edited paragraph keeps the shape it had: which of its line breaks are only wraps, where
//! its rows start, and whether its rows are justified. A PDF says none of this, so it is read off
//! the rows themselves.

use super::grouping::{break_gap, row_rect};
use super::styled::Origins;
use super::{BlockStyle, Metrics, TextBlock, TextLine, row_break};

/// Where the words of a row start and end, and its smallest and largest gap between two words.
struct RowInk {
    left: f64,
    right: f64,
    gaps: Option<[f64; 2]>,
}

fn row_ink(row: &[usize], lines: &[TextLine]) -> Option<RowInk> {
    let mut words: Vec<[f64; 4]> = row.iter().filter_map(|i| lines.get(*i)).flat_map(|line| line.ink.iter().copied()).collect();
    words.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let left = words.first()?[0];
    let right = words.iter().map(|w| w[2]).fold(f64::NEG_INFINITY, f64::max);
    // Boxes that touch are pieces of one word, as joined letters and the full stop after them.
    let height = words.first().map_or(0.0, |w| w[3] - w[1]);
    let gaps = words.windows(2).map(|pair| pair[1][0] - pair[0][2]).filter(|gap| *gap > height * 0.12).fold(None, |range: Option<[f64; 2]>, gap| {
        let [low, high] = range.unwrap_or([gap, gap]);
        Some([low.min(gap), high.max(gap)])
    });
    Some(RowInk { left, right, gaps })
}

/// The rows of the paragraph as they run: mirrored when they run from the right, so that every row starts at
/// its `left`.
fn rows_ink(block: &TextBlock, lines: &[TextLine]) -> Vec<Option<RowInk>> {
    let mirrored = crate::bidi::rtl_base(&block.editor_text);
    let along = |r: RowInk| if mirrored { RowInk { left: -r.right, right: -r.left, gaps: r.gaps } } else { r };
    // The gaps of a row in larger letters are wider by themselves: all count as at the paragraph's size.
    let scaled = |row: &[usize], ink: RowInk| {
        let size = row.iter().filter_map(|i| lines.get(*i)).map(|l| l.size).fold(0.0, f64::max);
        let by = if size > 0.0 { block.size / size } else { 1.0 };
        RowInk { gaps: ink.gaps.map(|gaps| gaps.map(|gap| gap * by)), ..ink }
    };
    block.rows.iter().map(|row| row_ink(row, lines).map(|ink| along(scaled(row, ink)))).collect()
}

/// Whether the paragraph's rows are justified (#2515): every row a wrap ended reaches the same
/// right edge, and the gaps between its words are what makes it. Rows that only happen to be
/// equally long (a fixed-pitch font's) all have the same gap, so they are not. A justified
/// paragraph's last row, and one before a typed line break, are short; the first may be indented.
pub(super) fn is_justified(block: &TextBlock, lines: &[TextLine]) -> bool {
    let size = block.size;
    if block.rows.len() < 2 || block.invisible || block.clips || block.rotation.abs() > 0.01 || !size.is_finite() || size <= 0.0 {
        return false;
    }
    let Some(rows) = rows_ink(block, lines).into_iter().collect::<Option<Vec<RowInk>>>() else { return false };
    let right = rows.iter().map(|r| r.right).fold(f64::NEG_INFINITY, f64::max);
    let near = |a: f64, b: f64| (a - b).abs() <= size * 0.1;
    let (Some((last, wrapped)), Some(second)) = (rows.split_last(), rows.get(1)) else { return false };
    let (full, short): (Vec<&RowInk>, Vec<&RowInk>) = wrapped.iter().partition(|r| near(r.right, right));
    let same_left = rows.iter().skip(1).all(|r| near(r.left, second.left));
    if !same_left || full.len() <= short.len() {
        return false;
    }
    let stretched: Vec<[f64; 2]> = full.iter().filter_map(|r| r.gaps).collect();
    let (low, high) = stretched.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), [gap, _]| (low.min(*gap), high.max(*gap)));
    if full.len() > 1 && high - low > size * 0.02 {
        return true;
    }
    // Rows all stretched by the same amount, or only one: the last row shows the gap they had.
    let [gap, widest] = match (last.gaps, stretched.first()) {
        (Some([natural, _]), Some([_, widest])) if low - natural > size * 0.05 => [low, *widest],
        _ => return false,
    };
    full.len() > 1 || widest - gap < size * 0.05
}

/// The width of the paragraph's spaces, for its size 1, measured on the gaps between its words: the
/// narrowest of its rows' usual gaps, since a justified row's are wider. `None` when no row has two
/// words, or the gaps are no width a space has.
fn measured_space(block: &TextBlock, lines: &[TextLine]) -> Option<f64> {
    let usual = |row: &Vec<usize>| {
        let mut words: Vec<[f64; 4]> = row.iter().filter_map(|i| lines.get(*i)).flat_map(|line| line.ink.iter().copied()).collect();
        words.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut gaps: Vec<f64> = words.windows(2).map(|pair| pair[1][0] - pair[0][2]).collect();
        gaps.sort_by(f64::total_cmp);
        gaps.get(gaps.len() / 2).copied()
    };
    let first = block.lines.first().and_then(|i| lines.get(*i))?;
    let size = block.size * first.origin.state.scale;
    let gap = block.rows.iter().filter_map(usual).fold(f64::INFINITY, f64::min) / size - first.origin.state.char_spacing * first.origin.k / size;
    (block.rotation.abs() < 0.01 && !block.invisible && (0.15..=0.6).contains(&gap)).then_some(gap)
}

/// Whether the paragraph's rows end at one right edge and start at different places: set to the right. A
/// first row that only is indented says nothing of that.
pub(super) fn is_right_aligned(block: &TextBlock, lines: &[TextLine]) -> bool {
    let Some(rows) = block.rows.iter().map(|row| row_ink(row, lines)).collect::<Option<Vec<RowInk>>>() else { return false };
    let span = |of: &dyn Fn(&RowInk) -> f64, rows: &[RowInk]| {
        rows.iter().map(of).fold(f64::NEG_INFINITY, f64::max) - rows.iter().map(of).fold(f64::INFINITY, f64::min)
    };
    let size = block.size;
    let (Some((_, after_first)), true) = (rows.split_first(), block.rotation.abs() < 0.01 && size > 0.0) else { return false };
    let lefts = |r: &RowInk| r.left;
    let ragged = if after_first.len() > 1 { span(&lefts, after_first) > size } else { span(&lefts, &rows) > size * 4.0 };
    rows.len() > 1 && span(&|r| r.right, &rows) <= size * 0.1 && ragged
}

/// The rows of a justified paragraph that are stretched to its far edge, by index.
fn stretched_rows(block: &TextBlock, lines: &[TextLine]) -> Vec<bool> {
    let rows = rows_ink(block, lines);
    let right = rows.iter().flatten().map(|r| r.right).fold(f64::NEG_INFINITY, f64::max);
    let last = rows.len().saturating_sub(1);
    rows.iter().enumerate().map(|(i, row)| i < last && row.as_ref().is_some_and(|r| right - r.right <= block.size * 0.1)).collect()
}

/// `draft` with the line breaks of the paragraph's own rows put back where the words around them
/// are still the source's, for a draft written without any (the paragraph's plain text). `None`
/// when it has line breaks of its own, or the paragraph has a single row.
pub(crate) fn with_source_rows(block: &TextBlock, draft: &str) -> Option<String> {
    if block.rows.len() < 2 || draft.contains(row_break) {
        return None;
    }
    // Each source word, and whether a row starts with it.
    let source: Vec<(&str, bool)> = block
        .editor_text
        .split('\n')
        .enumerate()
        .flat_map(|(row, text)| text.split_whitespace().enumerate().map(move |(i, word)| (word, row > 0 && i == 0)))
        .collect();
    let mut words: Vec<(usize, &str)> = Vec::new();
    for word in draft.split_whitespace() {
        let from = words.last().map_or(0, |(at, word)| at + word.len());
        words.push((from + draft.get(from..)?.find(word)?, word));
    }
    let same = |a: &(&str, bool), b: &(usize, &str)| a.0 == b.1;
    let start = source.iter().zip(&words).take_while(|(a, b)| same(a, b)).count();
    let most = source.len().min(words.len()) - start;
    let end = source.iter().rev().zip(words.iter().rev()).take(most).take_while(|(a, b)| same(a, b)).count();
    let mut out = String::with_capacity(draft.len());
    let mut copied = 0;
    for (i, (_, starts_row)) in source.iter().enumerate() {
        let to = if i <= start {
            i
        } else if i >= source.len() - end {
            i + words.len() - source.len()
        } else {
            continue;
        };
        // The break takes the place of the space before the row's first word.
        let Some((at, _)) = words.get(to).filter(|(at, _)| *starts_row && to > 0 && *at > copied) else { continue };
        let before = draft.get(copied..*at)?;
        out.push_str(before.strip_suffix(' ').unwrap_or(before));
        out.push('\n');
        copied = *at;
    }
    out.push_str(draft.get(copied..)?);
    Some(out)
}

/// The line breaks of `draft` (byte positions) that are only wraps of the paragraph's own rows, which a
/// row that no longer fits runs over when the edit is applied: what an editor needs to show the draft
/// as it will be. A row that ends in a hyphen keeps its break.
pub fn draft_wraps(block: &TextBlock, lines: &[TextLine], draft: &str) -> Vec<usize> {
    let flow = Flow::new(block, lines, draft, &BlockStyle::default(), false, false);
    let mut before = None;
    let mut out = Vec::new();
    for (i, (at, c)) in draft.char_indices().enumerate() {
        if c == '\n' && flow.wraps_at(i) && before != Some('-') {
            out.push(at);
        }
        before = Some(c);
    }
    out
}

/// How a draft of a paragraph falls into rows.
pub(super) struct Flow {
    /// Per character of the draft: a line break that is only a wrap of the source, which a row
    /// that no longer fits may run over.
    wraps: Vec<bool>,
    /// Per character: whether it starts a source row the edit left alone, up to its break.
    fixed: Vec<bool>,
    /// Whether its rows are justified, whatever alignment the edit asks for.
    pub justified: bool,
    /// The source lines on its stretched rows. Their word spacing and measured width are the
    /// stretch, not the text's own.
    stretched: std::collections::HashSet<usize>,
    /// The right edge of its justified rows.
    pub right: f64,
    /// Where the first row and the others start, from the paragraph's left edge.
    insets: [f64; 2],
    /// [`measured_space`].
    space: Option<f64>,
}

impl Flow {
    /// The flow of `draft` in `block`. `plain`: nothing about the text's look changes.
    pub(super) fn new(block: &TextBlock, lines: &[TextLine], draft: &str, style: &BlockStyle, plain: bool, centred: bool) -> Self {
        let old: Vec<char> = block.editor_text.chars().collect();
        let new: Vec<char> = draft.chars().collect();
        let mut flow = Self {
            wraps: vec![false; new.len()],
            fixed: vec![false; new.len()],
            justified: block.justified,
            stretched: std::collections::HashSet::new(),
            right: block.rect[2],
            insets: [0.0; 2],
            space: measured_space(block, lines),
        };
        let breaks: Vec<usize> = old.iter().enumerate().filter(|(_, c)| **c == '\n').map(|(i, _)| i).collect();
        // Rows aligned on their own, or a width with a text already rejoined for it, stay as given.
        let given = style.width.is_some() || style.aligns.iter().any(Option::is_some);
        if block.rows.len() < 2 || block.invisible || block.rotation.abs() > 0.01 || breaks.len() + 1 != block.rows.len() || given {
            return flow;
        }
        let origins = Origins::new(&old, &new);
        for (i, wrap) in flow.wraps.iter_mut().enumerate() {
            let row = origins.of(i).and_then(|j| breaks.binary_search(&j).ok()).map(|row| row + 1);
            *wrap = row.is_some_and(|row| break_gap(block, lines, row).is_some_and(|gap| gap > 0));
        }
        if plain {
            let mut start = 0;
            for row in new.split(|c| *c == '\n') {
                let end = start + row.len();
                let from = origins.of(start);
                let begins = from.is_some_and(|j| j == 0 || old.get(j - 1) == Some(&'\n'));
                let ends = from.is_some_and(|j| matches!(old.get(j + row.len()), None | Some('\n')));
                let same = (start..end).enumerate().all(|(k, i)| origins.of(i).is_some() && origins.of(i) == from.map(|j| j + k));
                if let Some(fixed) = flow.fixed.get_mut(start) {
                    *fixed = !row.is_empty() && begins && ends && same;
                }
                start = end + 1;
            }
        }
        if block.justified {
            let rows = stretched_rows(block, lines);
            flow.right = block
                .rows
                .iter()
                .zip(&rows)
                .filter(|(_, full)| **full)
                .filter_map(|(row, _)| row_ink(row, lines))
                .map(|r| r.right)
                .fold(f64::NEG_INFINITY, f64::max);
            flow.stretched = block.rows.iter().zip(&rows).filter(|(_, full)| **full).flat_map(|(row, _)| row.iter().copied()).collect();
        }
        let lefts: Vec<f64> = block.rows.iter().filter_map(|row| row_rect(row, lines)).map(|r| r[0] - block.rect[0]).collect();
        if let [first, second, others @ ..] = lefts.as_slice()
            && !centred
            && style.align.is_none()
            && !crate::bidi::rtl_base(draft)
            && others.iter().all(|left| (left - second).abs() < block.size * 0.1)
        {
            flow.insets = [*first, *second];
        }
        flow
    }

    /// The paragraph's lines without the word spacing its justification gave them: that is the
    /// stretch of one row, not its text's own.
    pub(super) fn unstretched<'a>(&self, lines: &'a [TextLine]) -> std::borrow::Cow<'a, [TextLine]> {
        let mut out = std::borrow::Cow::Borrowed(lines);
        for i in &self.stretched {
            if let Some(line) = out.to_mut().get_mut(*i) {
                line.origin.state.word_spacing = 0.0;
            }
        }
        out
    }

    /// Drops the calibration of the lines on stretched rows, and of the restyled copies of them in
    /// `styled`: what a stretched row measures isn't its glyphs' width.
    pub(super) fn drop_stretched(&self, calibration: &mut std::collections::HashMap<usize, f64>, source: &[TextLine], styled: &[TextLine]) {
        let ops: std::collections::HashSet<usize> =
            self.stretched.iter().filter_map(|i| source.get(*i)).filter_map(|line| line.ops.first().copied()).collect();
        calibration.retain(|index, _| styled.get(*index).and_then(|line| line.ops.first()).is_none_or(|op| !ops.contains(op)));
    }

    /// The gap the paragraph's words stand apart by, for its size 1.
    pub(super) fn space(&self) -> Option<f64> {
        self.space
    }

    /// The width of a space in a font that has none of its own: the gap its words stand apart by.
    pub(super) fn space_in(&self, m: &Metrics) -> Option<f64> {
        self.space.filter(|_| m.encode(" ").is_none())
    }

    pub(super) fn wraps_at(&self, i: usize) -> bool {
        self.wraps.get(i).copied().unwrap_or(false)
    }

    pub(super) fn is_fixed(&self, i: usize) -> bool {
        self.fixed.get(i).copied().unwrap_or(false)
    }

    pub(super) fn inset(&self, row: usize) -> f64 {
        self.insets[usize::from(row > 0)]
    }
}
