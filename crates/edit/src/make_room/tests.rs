//! A cell that grows makes its row taller, and the rest of its table and of the page goes down.

use super::*;
use crate::text::{BlockStyle, rewrite_block};

/// A table of two rows and two columns, drawn as rules or as boxes, with a picture under it.
fn table(rules: &str) -> Document {
    let text = "BT /F1 12 Tf 80 700 Td (First cell) Tj 200 0 Td (Beside it) Tj -200 -24 Td (Second row) Tj 200 0 Td (Its end) Tj ET";
    let content = format!("{rules} {text} q 100 0 0 30 72 630 cm /Im0 Do Q");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> /XObject << /Im0 6 0 R >> >> >>"
            .into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /XObject /Subtype /Image /Width 1 /Height 1 /BitsPerComponent 8 /ColorSpace /DeviceGray /Length 1 >>\nstream\na\nendstream".into(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).as_bytes());
    Document::open(std::sync::Arc::new(out)).unwrap()
}

/// Writes `text` in the cell that holds `cell`, and makes room for it.
fn write(doc: &mut Document, cell: &str, text: &str) -> Room {
    let lines = text_lines(doc, 0).unwrap();
    let blocks = text_blocks(doc, 0).unwrap();
    let block = blocks.iter().position(|b| b.text.contains(cell)).unwrap();
    rewrite_block(doc, 0, block, Some(text), &BlockStyle::default()).unwrap();
    make_room(doc, 0, &lines, &blocks[block]).unwrap()
}

fn baseline(doc: &Document, words: &str) -> f64 {
    text_lines(doc, 0).unwrap().iter().find(|l| l.text.contains(words)).unwrap().baseline()[1]
}

fn drawn(doc: &Document, name: &str) -> Vec<Vec<f64>> {
    let ops = pdfcraft_content::parse(&crate::tests::page_content_bytes(doc, 0)).ops;
    ops.iter().filter(|o| o.is(name)).map(|o| o.operands.iter().filter_map(Object::as_f64).collect()).collect()
}

const LONG: &str = "First cell with words that take more than the one row it had";

#[test]
fn a_cell_that_grows_wraps_in_it_and_moves_the_rest_of_the_table_down() {
    // The outer frame in one rectangle, the rule between the rows and the one between the columns.
    let mut doc = table("72 666 400 50 re S 72 691 m 472 691 l S 272 666 m 272 716 l S");
    let before = ["Second", "Its end", "Beside"].map(|w| baseline(&doc, w));
    let picture = crate::page_images(&doc, 0).unwrap()[0].rect[1];
    let made = write(&mut doc, "First", LONG);
    assert!(matches!(made, Room::Made { paragraphs: 2, .. }), "{made:?}");
    let after = ["Second", "Its end", "Beside"].map(|w| baseline(&doc, w));
    let down = before[0] - after[0];
    assert!(down > 10.0 && (before[1] - after[1] - down).abs() < 0.01, "{before:?} {after:?}");
    assert_eq!(before[2], after[2], "the cell beside it stays");
    let lines = text_lines(&doc, 0).unwrap();
    assert!(lines.iter().filter(|l| l.rect[0] < 272.0).all(|l| l.rect[2] <= 272.0), "the text wraps in its cell");
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let frame = &drawn(&doc, "re")[0];
    assert!(near(frame[1] + frame[3], 716.0) && near(frame[1], 666.0 - down), "the frame keeps its top and gets longer: {frame:?}");
    let ends = drawn(&doc, "l");
    assert!(near(ends[0][1], 691.0 - down) && near(ends[1][1], 716.0), "the rule under the row goes down: {ends:?}");
    assert!(near(drawn(&doc, "m")[1][1], 666.0 - down), "the rule between the columns gets longer");
    assert!(near(picture - crate::page_images(&doc, 0).unwrap()[0].rect[1], down), "the picture goes down too");
}

/// The last row has no text under it to push, only its rule.
#[test]
fn the_last_row_takes_its_rule_down() {
    let mut doc = table("72 666 400 0.5 re f 272 666 0.5 50 re f");
    let made = write(&mut doc, "Second", "Second row with words that take more than the one row it had");
    assert!(matches!(made, Room::Made { paragraphs: 0, .. }), "{made:?}");
    let lowest = text_lines(&doc, 0).unwrap().iter().map(|l| l.baseline()[1]).fold(f64::INFINITY, f64::min);
    let boxes = drawn(&doc, "re");
    assert!(boxes[0][1] < lowest && (boxes[0][3] - 0.5).abs() < 0.01, "the rule is under the text, as thick as it was: {boxes:?}");
    assert!((boxes[1][1] - boxes[0][1]).abs() < 0.01, "the upright one still meets it: {boxes:?}");
}

/// A row that a taller cell beside it made high enough has room for the text.
#[test]
fn a_cell_beside_a_taller_one_moves_nothing() {
    let mut doc = table("BT /F1 12 Tf 14 TL 420 700 Td (A cell) Tj T* (of two) Tj ET");
    // The second row starts further down, under the taller cell.
    let down = text_blocks(&doc, 0).unwrap();
    let below: Vec<usize> = down.iter().enumerate().filter(|(_, b)| b.text.contains("Second") || b.text.contains("Its")).map(|(i, _)| i).collect();
    translate_blocks(&mut doc, 0, &below, [0.0, -14.0]).unwrap();
    let before = baseline(&doc, "Second");
    assert_eq!(write(&mut doc, "First", LONG), Room::Enough);
    assert_eq!(baseline(&doc, "Second"), before);
}

/// Rows tagged each on its own (LibreOffice) stay one paragraph when an edit leaves the first of them alone.
#[test]
fn a_paragraph_of_rows_tagged_apart_stays_one() {
    let row = |mcid: u8, y: u16, text: &str| format!("/T << /MCID {mcid} >> BDC BT /F1 12 Tf 80 {y} Td ({text}) Tj ET EMC ");
    let rows = [row(0, 500, "The first row of this paragraph is the longest one it has got "), row(1, 486, "and the second one goes on to its end")];
    let mut doc = table(&rows.concat());
    let count = text_blocks(&doc, 0).unwrap().len();
    let text =
        "The first row of this paragraph is the longest one it has got \nand the second one goes on to its end, and further than that, to one more";
    write(&mut doc, "The first row", text);
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.len(), count);
    assert_eq!(blocks.iter().find(|b| b.text.starts_with("The first row")).unwrap().rows.len(), 3, "{blocks:?}");
}
