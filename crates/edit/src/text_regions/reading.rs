//! Paragraphs in more than one style, for the exporters. A reading block has one style, so a paragraph with
//! bold words in it is several, and those that go on over a row's end cover the rows of the others: read by
//! where they stand they came out of order, or as paragraphs of their own.

use super::grouping::{group_layout, ink_distance, invisible, row_rect, same_style};
use super::hyphens::Hyphens;
use super::{TextBlock, TextLine, paragraph_separator, union};

/// A page's reading blocks, and for each the paragraph it is a run of, if it is one of several. The runs of a
/// paragraph stand together, in reading order.
pub(crate) struct Reading {
    pub blocks: Vec<TextBlock>,
    pub paragraphs: Vec<Option<usize>>,
}

/// Puts the runs of the paragraphs that go on over a row's end in a changed style together.
pub(crate) fn in_paragraphs(blocks: Vec<TextBlock>, lines: &[TextLine]) -> Reading {
    let hyphens = Hyphens::of(lines);
    let paragraphs: Vec<Vec<Vec<usize>>> = group_layout(lines, true)
        .iter()
        .flat_map(|paragraph| paragraph.rows.chunk_by(|a, b| goes_on(a, b, paragraph.rect, lines)))
        .filter(|rows| rows.len() > 1 && !uniform(rows, lines) && prose(rows, lines))
        .map(<[Vec<usize>]>::to_vec)
        .collect();
    let mut owner: Vec<Option<usize>> = vec![None; lines.len()];
    for (i, rows) in paragraphs.iter().enumerate() {
        for line in rows.iter().flatten() {
            if let Some(slot) = owner.get_mut(*line) {
                *slot = Some(i);
            }
        }
    }
    let owner_of = |row: &Vec<usize>| row.first().and_then(|line| owner.get(*line)).copied().flatten();
    let mut out = Reading { blocks: Vec::with_capacity(blocks.len()), paragraphs: Vec::with_capacity(blocks.len()) };
    let mut written = vec![false; paragraphs.len()];
    for block in blocks {
        if block.rows.iter().all(|row| owner_of(row).is_none()) {
            out.blocks.push(block);
            out.paragraphs.push(None);
            continue;
        }
        // The end of one paragraph and the next may be one block, when both are in one style.
        for rows in block.rows.chunk_by(|a, b| owner_of(a) == owner_of(b)) {
            let paragraph = rows.first().and_then(owner_of);
            let runs = match paragraph {
                None => runs(rows, lines, &block, &hyphens),
                Some(i) if !std::mem::replace(written.get_mut(i).unwrap_or(&mut true), true) => {
                    runs(paragraphs.get(i).map(Vec::as_slice).unwrap_or_default(), lines, &block, &hyphens)
                }
                Some(_) => continue,
            };
            out.paragraphs.extend(std::iter::repeat_n(paragraph, runs.len()));
            out.blocks.extend(runs);
        }
    }
    out
}

/// Whether the text of these rows is in one style.
fn uniform(rows: &[Vec<usize>], lines: &[TextLine]) -> bool {
    let all: Vec<&TextLine> = rows.iter().flatten().filter_map(|i| lines.get(*i)).collect();
    all.windows(2).all(|pair| same_style(pair[0], pair[1]))
}

/// Whether these rows are running text: upright, shown, and with no gap as wide as between a label and its value.
fn prose(rows: &[Vec<usize>], lines: &[TextLine]) -> bool {
    rows.iter().all(|row| {
        let run: Vec<&TextLine> = row.iter().filter_map(|i| lines.get(*i)).collect();
        run.iter().all(|line| line.upright() && !invisible(line)) && run.windows(2).all(|pair| gap(pair[0], pair[1]) < pair[0].size.max(pair[1].size))
    })
}

fn gap(a: &TextLine, b: &TextLine) -> f64 {
    ink_distance(a, b).unwrap_or(b.rect[0] - a.rect[2])
}

/// Whether the text of row `a` goes on in row `b` of the same paragraph, whose box is `paragraph`. Rows in one
/// style were told apart already; where the style changes, a row that had room for the next word ended its text
/// ("Name: Ann" over "Phone: 12").
fn goes_on(a: &[usize], b: &[usize], paragraph: [f64; 4], lines: &[TextLine]) -> bool {
    /// The narrowest row, in text sizes, that says something by being full: labels and values are shorter.
    const PROSE: f64 = 14.0;
    /// The same where one style goes on over the row's end, as in the cell of a table.
    const CELL: f64 = 5.0;
    let of = |row: &[usize]| row.iter().filter_map(|i| lines.get(*i)).cloned().collect::<Vec<TextLine>>();
    let (above, below) = (of(a), of(b));
    let (Some(last), Some(first)) = (above.last(), below.first()) else { return false };
    if above.iter().chain(&below).all(|line| same_style(line, last)) {
        return true;
    }
    let (Some(row), Some(next)) = (row_rect(a, lines), row_rect(b, lines)) else { return false };
    let rtl = crate::bidi::rtl_base(&above.iter().map(|line| line.text.as_str()).collect::<String>());
    // The first word of the next row, from the side it is read from.
    let words = first.ink.iter().map(|word| (if rtl { next[2] - word[2] } else { word[0] - next[0] }, word[2] - word[0]));
    let word = words.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(0.0, |(_, width)| width);
    let room = if rtl { row[0] - paragraph[0] } else { paragraph[2] - row[2] };
    row[2] - row[0] >= last.size * if same_style(last, first) { CELL } else { PROSE } && room < word + last.size * 0.35
}

/// The paragraph's text as one block for each stretch in one style. `like`: a block of it.
fn runs(rows: &[Vec<usize>], lines: &[TextLine], like: &TextBlock, hyphens: &Hyphens<'_>) -> Vec<TextBlock> {
    let mut out: Vec<TextBlock> = Vec::new();
    let mut before: Option<&TextLine> = None;
    for row in rows {
        for (at, (index, line)) in row.iter().filter_map(|i| Some((*i, lines.get(*i)?))).enumerate() {
            let same = before.is_some_and(|before| same_style(before, line));
            if let (Some(prev), Some(run)) = (before, out.last_mut()) {
                let open = run.editor_text.chars().next_back();
                let spaced = open.is_some_and(char::is_whitespace) || line.text.starts_with(char::is_whitespace);
                if at == 0 && open == Some('-') {
                    // As a paragraph in one style is read.
                    if !hyphens.own(&run.editor_text, &line.text) {
                        run.editor_text.pop();
                    }
                } else if !spaced && (at > 0 && gap(prev, line) > line.size * 0.12 || at == 0 && !unspaced(open, line.text.chars().next())) {
                    run.editor_text.push(' ');
                }
            }
            if !same || out.is_empty() {
                out.push(TextBlock {
                    editor_text: String::new(),
                    rect: line.rect,
                    base_font: line.base_font.clone(),
                    size: line.size,
                    bold: line.bold,
                    italic: line.italic,
                    color: line.color,
                    spans: Vec::new(),
                    lines: Vec::new(),
                    rows: Vec::new(),
                    justified: false,
                    ..like.clone()
                });
            }
            let Some(run) = out.last_mut() else { continue };
            let start = run.editor_text.len();
            run.editor_text.push_str(&line.text);
            run.spans.push((start..run.editor_text.len(), index));
            run.rect = union(run.rect, line.rect);
            run.lines.push(index);
            match run.rows.last_mut() {
                Some(own) if at > 0 && same => own.push(index),
                _ => run.rows.push(vec![index]),
            }
            before = Some(line);
        }
    }
    for run in &mut out {
        run.text = run.editor_text.trim_matches(paragraph_separator).to_owned();
        run.reflow_text.clone_from(&run.text);
    }
    out.retain(|run| !run.text.is_empty());
    out
}

/// Whether no space stands between two characters a row's end parts: Chinese and Japanese put none.
fn unspaced(a: Option<char>, b: Option<char>) -> bool {
    let wide = |c: char| matches!(u32::from(c), 0x3000..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF01..=0xFF9F | 0x20000..=0x3FFFF);
    a.is_some_and(wide) && b.is_some_and(wide)
}
