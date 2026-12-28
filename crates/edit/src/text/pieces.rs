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
    /// It is not drawn: the text recognized on a scan stands unseen over its picture.
    pub hidden: bool,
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
        for (text, ink, _) in line.runs() {
            any = true;
            of_run(line, text, ink, &mut out);
        }
        // Text put into another order is only known whole.
        if !any {
            of_run(line, &line.text, &line.ink, &mut out);
        }
    }
    Ok((out, truncated))
}

fn of_run(line: &TextLine, text: &str, ink: &[[f64; 4]], out: &mut Vec<TextPiece>) {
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
        hidden: line.hides,
    };
    let around = [text.starts_with(char::is_whitespace), text.ends_with(char::is_whitespace)];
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A page whose font draws `A` to `C` as they are and shows a 9 with the code of the space.
    fn page(content: &str) -> Document {
        let cmap = "1 begincodespacerange <00> <FF> endcodespacerange 4 beginbfchar <20> <0039> <41> <0041> <42> <0042> <43> <0043> endbfchar";
        let widths = (32..=67).map(|_| "500").collect::<Vec<_>>().join(" ");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_owned(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".to_owned(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            format!("<< /Type /Font /Subtype /TrueType /BaseFont /ABCDEF+Some /FirstChar 32 /LastChar 67 /Widths [{widths}] /ToUnicode 6 0 R >>"),
            format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()),
        ];
        let mut out = String::from("%PDF-1.7\n");
        let mut table = String::from("xref\n0 7\n0000000000 65535 f \n");
        for (at, object) in objects.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", out.len()));
            out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", at + 1));
        }
        let end = out.len();
        Document::open(std::sync::Arc::new(format!("{out}{table}trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{end}\n%%EOF").into_bytes())).unwrap()
    }

    #[test]
    fn runs_of_one_row_stay_apart_each_with_its_own_box() {
        // Three texts 10 pt apart, and one text with a wide gap of its own.
        let doc = page("BT /F1 10 Tf 100 700 Td ( ) Tj ET BT /F1 10 Tf 115 700 Td (AB) Tj ET BT /F1 10 Tf 100 650 Td [(A) -3000 (B) 50 (C)] TJ ET");
        let (pieces, truncated) = shown_pieces(&doc, 0).unwrap();
        assert!(!truncated);
        let found: Vec<(&str, f64, f64)> = pieces.iter().map(|p| (p.text.as_str(), p.rect[0].round(), p.rect[2].round())).collect();
        assert_eq!(found, [("9", 100.0, 105.0), ("AB", 115.0, 125.0), ("A", 100.0, 105.0), ("BC", 135.0, 145.0)]);
    }
}
