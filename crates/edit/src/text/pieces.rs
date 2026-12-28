//! What a page's rows are made of, before they are put into paragraphs: for a spreadsheet, whose columns only the
//! places of the words tell.

use super::{EditError, TextLine, cells::Walls, leans_right, lines::reading_lines};
use pdfcraft_cos::Document;

/// Words one text run draws next to each other, on one row.
#[derive(Clone, Debug, PartialEq)]
pub struct TextPiece {
    pub text: String,
    /// Its box in user space, without the spaces around it.
    pub rect: [f64; 4],
    pub size: f64,
    pub base_font: String,
    pub italic: bool,
    pub color: [f64; 3],
    /// Counterclockwise baseline angle in user space (degrees).
    pub rotation: f64,
    /// Whether the run has a space written before the piece, and after it.
    pub space_around: [bool; 2],
    /// The heading level (1 to 6) its tag gives it.
    pub heading: Option<u8>,
}

/// A gap in a run wider than this, in font sizes, sets what follows apart: no space between two words is as wide.
const APART: f64 = 1.0;

/// The pieces of `page`, without the text of layers that are off, and whether the limits that bound reading left
/// text out.
pub fn shown_pieces(doc: &Document, page: usize) -> Result<(Vec<TextPiece>, bool), EditError> {
    let (lines, truncated) = reading_lines(doc, page, &crate::layers::Hidden::of(doc), &Walls::of(doc, page))?;
    let mut out = Vec::new();
    for line in &lines {
        let mut any = false;
        for (text, ink, spaced) in line.runs() {
            any = true;
            of_run(line, text, ink, spaced, &mut out);
        }
        // Text put into another order is only known whole.
        if !any {
            of_run(line, &line.text, &line.ink, false, &mut out);
        }
    }
    Ok((out, truncated))
}

fn of_run(line: &TextLine, text: &str, ink: &[[f64; 4]], spaced: bool, out: &mut Vec<TextPiece>) {
    if text.trim().is_empty() {
        return;
    }
    let new = |text: String, rect: [f64; 4], space_around: [bool; 2]| TextPiece {
        text,
        rect,
        size: line.size,
        base_font: line.base_font.clone(),
        italic: line.slanted || leans_right(line.origin.tm, line.origin.ctm),
        color: line.color,
        rotation: line.rotation(),
        space_around,
        heading: line.heading,
    };
    let around = [spaced || text.starts_with(char::is_whitespace), text.ends_with(char::is_whitespace)];
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() != ink.len() {
        let rect = ink.iter().copied().reduce(super::union).unwrap_or(line.rect);
        out.push(new(text.trim().to_owned(), rect, around));
        return;
    }
    let from = out.len();
    for (word, rect) in words.into_iter().zip(ink) {
        let near = out.get(from..).and_then(<[TextPiece]>::last).is_some_and(|last| gap(last.rect, *rect) <= line.size * APART);
        match out.last_mut().filter(|_| near) {
            Some(last) => {
                last.text.push(' ');
                last.text.push_str(word);
                last.rect = super::union(last.rect, *rect);
            }
            None => out.push(new(word.to_owned(), *rect, [false; 2])),
        }
    }
    if let Some(first) = out.get_mut(from) {
        first.space_around[0] = around[0];
    }
    if let Some(last) = out.last_mut() {
        last.space_around[1] = around[1];
    }
}

/// How far apart two boxes are, whichever way the row runs.
fn gap(a: [f64; 4], b: [f64; 4]) -> f64 {
    (b[0] - a[2]).max(a[0] - b[2]).max(b[1] - a[3]).max(a[1] - b[3])
}
