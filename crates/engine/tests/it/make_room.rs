//! A paragraph that takes more rows moves the ones below it down, where nothing would be left behind.

use std::sync::Arc;

use pdfcraft_engine::{Edit, EditNotice, Session};

const PARAGRAPHS: &str = "BT /F1 12 Tf 14.4 TL 72 700 Td (The quick brown fox jumps over the lazy dog and) Tj T* (keeps running through the field until it reaches) Tj T* (the river at the end of the long summer day.) Tj ET \
    BT /F1 12 Tf 14.4 TL 72 645 Td (A second paragraph follows it in the column here.) Tj T* (It has two rows of its own and then it ends.) Tj ET \
    BT /F1 12 Tf 72 300 Td (Far below there is another one.) Tj ET";

/// The page with `content` before its paragraphs, and `annotations`.
fn open(content: &str, annotations: &str) -> (Session, pdfcraft_engine::DocId) {
    let content = format!("{content} {PARAGRAPHS}");
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Annots [{}] /Resources << /Font << /F1 5 0 R >> >> >>",
            if annotations.is_empty() { "" } else { "6 0 R" }
        ),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        if annotations.is_empty() { "null" } else { annotations }.into(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let table = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes());
    for offset in offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1).as_bytes());
    let mut s = Session::new();
    let id = s.open("page.pdf", None, Arc::new(out), None).unwrap();
    (s, id)
}

/// The baselines of the page's lines that contain `words`.
fn baseline(s: &Session, id: pdfcraft_engine::DocId, words: &str) -> f64 {
    s.get(id).unwrap().text_lines(0).iter().find(|l| l.text.contains(words)).unwrap().baseline()[1]
}

/// Adds words to the first paragraph, enough for one or more rows.
fn grow(s: &mut Session, id: pdfcraft_engine::DocId) {
    let text = s.get(id).unwrap().text_blocks(0)[0].editor_text.replace("lazy", "lazy old and very tired but still quite friendly");
    s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text, style: Default::default() }).unwrap();
}

#[test]
fn a_paragraph_that_grows_moves_the_ones_below_it_down() {
    // A page background and a clip that hold all of it are in no one's way.
    let (mut s, id) = open("0.9 g 0 0 600 800 re f 0 g", "");
    let before = ["quick", "second", "two rows", "Far below"].map(|w| baseline(&s, id, w));
    grow(&mut s, id);
    let after = ["quick", "second", "two rows", "Far below"].map(|w| baseline(&s, id, w));
    let moved: Vec<f64> = before.iter().zip(after).map(|(b, a)| b - a).collect();
    assert!(moved[0].abs() < 0.01, "the edited paragraph starts where it did: {moved:?}");
    assert!(moved[1] > 12.0 && (moved[1] - moved[2]).abs() < 0.01, "both rows of the next move by one step: {moved:?}");
    assert!(moved[3].abs() < 0.01, "the free space takes up the push: {moved:?}");
    assert!((before[0] - before[1]) < (after[0] - after[1]), "{after:?}");
    let last = baseline(&s, id, "summer day");
    assert!(((last - after[1]) - (671.2 - before[1])).abs() < 0.5, "the space between the two stays: {last} and {after:?}");
    assert!(s.get(id).unwrap().edit_notices.is_empty());
    // It is one step to undo.
    s.undo(id).unwrap();
    assert_eq!(["quick", "second", "two rows", "Far below"].map(|w| baseline(&s, id, w)), before);
}

/// Adds words to the paragraph that starts with `start`.
fn grow_text(s: &mut Session, id: pdfcraft_engine::DocId, start: &str, more: &str) {
    let blocks = s.get(id).unwrap().text_blocks(0);
    let block = blocks.iter().position(|b| b.text.starts_with(start)).unwrap();
    let text = format!("{} {more}", blocks[block].editor_text);
    s.apply(id, Edit::EditTextBlock { page: 0, block, text, style: Default::default() }).unwrap();
}

const LONGER: &str = "with more words that make it longer than the row it has, so that it takes some more";

#[test]
fn paragraphs_stay_where_there_is_no_room_and_it_is_said() {
    let low = "BT /F1 12 Tf 72 40 Td (The last row of the page.) Tj ET 72 60 200 200 re S";
    for (name, content) in [
        ("a line that slants past them", "72 670 m 400 600 l S"),
        ("a picture in the stream", "q 10 0 0 10 500 500 cm BI /W 1 /H 1 /BPC 8 /CS /G ID a EI Q 72 632 m 400 632 l S"),
        ("the page's end", low),
    ] {
        let (mut s, id) = open(content, "");
        let start = if name == "the page's end" { "Far below" } else { "The quick" };
        let before = [baseline(&s, id, "second"), if content == low { baseline(&s, id, "last row") } else { 0.0 }];
        grow_text(&mut s, id, start, &LONGER.repeat(if content == low { 18 } else { 1 }));
        let after = [baseline(&s, id, "second"), if content == low { baseline(&s, id, "last row") } else { 0.0 }];
        assert_eq!(after, before, "{name}");
        assert_eq!(s.get(id).unwrap().edit_notices, [EditNotice::TextRunsOver], "{name}");
    }
}

/// What stands between the paragraphs and beside them goes down with them, a link too; undo brings all back.
#[test]
fn what_is_with_the_paragraphs_goes_down_with_them() {
    let link = "<< /Type /Annot /Subtype /Link /Rect [72 640 200 660] /A << /S /URI /URI (https://example.com) >> >>";
    let (mut s, id) = open("BT /F1 12 Tf 480 645 Td (Cell) Tj ET 72 632 100 0.5 re f", link);
    let at = |s: &Session| [baseline(s, id, "second"), baseline(s, id, "Cell"), s.get(id).unwrap().links()[0].rect[1]];
    let before = at(&s);
    grow_text(&mut s, id, "The quick", LONGER);
    let down: Vec<f64> = before.iter().zip(at(&s)).map(|(b, a)| b - a).collect();
    assert!(down[0] > 12.0 && down.iter().all(|d| (d - down[0]).abs() < 0.01), "{down:?}");
    assert!(s.get(id).unwrap().edit_notices.is_empty());
    s.undo(id).unwrap();
    assert_eq!(at(&s), before);
}

/// The text of another column stays where it is.
#[test]
fn another_column_stays() {
    let column = "BT /F1 12 Tf 14.4 TL 380 690 Td (Another column has text) Tj T* (of its own that goes on) Tj T* (and on for some rows, not) Tj T* (level with the first one.) Tj ET";
    let (mut s, id) = open(column, "");
    let before = [baseline(&s, id, "Another"), baseline(&s, id, "second")];
    grow_text(&mut s, id, "The quick", LONGER);
    let after = [baseline(&s, id, "Another"), baseline(&s, id, "second")];
    assert_eq!(after[0], before[0]);
    assert!(before[1] - after[1] > 12.0, "{before:?} {after:?}");
    assert!(s.get(id).unwrap().edit_notices.is_empty());
}

/// Words the paragraph's font can't show are drawn in another, and it is said which letters did that.
#[test]
fn the_letters_a_font_lacks_are_named() {
    let (mut s, id) = open("", "");
    let text = s.get(id).unwrap().text_blocks(0)[0].editor_text.replace("lazy", "Žižka Ω");
    s.apply(id, Edit::EditTextBlock { page: 0, block: 0, text, style: Default::default() }).unwrap();
    let notices = &s.get(id).unwrap().edit_notices;
    assert!(matches!(&notices[..], [EditNotice::AnotherFont { letters, .. }] if letters == "Ω"), "{notices:?}");
}
