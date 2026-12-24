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
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Annots [{annotations}] /Resources << /Font << /F1 5 0 R >> >> >>"
        ),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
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

#[test]
fn paragraphs_stay_where_something_would_be_left_behind_and_it_is_said() {
    for (name, content, annotation) in [
        ("a rule between them", "72 632 m 400 632 l S", ""),
        ("text beside them", "BT /F1 12 Tf 450 645 Td (Cell) Tj ET", ""),
        ("a link on one", "", "<< /Type /Annot /Subtype /Link /Rect [72 640 200 660] >>"),
    ] {
        let (mut s, id) = open(content, annotation);
        let before = baseline(&s, id, "second");
        let at = s.get(id).unwrap().text_blocks(0).iter().position(|b| b.text.contains("quick")).unwrap();
        let text = s.get(id).unwrap().text_blocks(0)[at].editor_text.replace("lazy", "lazy old and very tired but still quite friendly");
        s.apply(id, Edit::EditTextBlock { page: 0, block: at, text, style: Default::default() }).unwrap();
        assert_eq!(baseline(&s, id, "second"), before, "{name}");
        assert_eq!(s.get(id).unwrap().edit_notices, [EditNotice::TextRunsOver], "{name}");
    }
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
