//! An edited paragraph keeps the shape it had: justified rows stay justified (#2515), an indented
//! first row keeps its indent, words that no longer fit run into the next row, and rows that grow
//! past a clip are shown (#3877).

use super::*;
use crate::paragraph_spacing_tests::{page, reopen};
use crate::text::{BlockStyle, TextLine, rewrite_block, text_blocks, text_lines};

const FOX: &str =
    "The quick brown fox jumps over the lazy dog and keeps running through the field until it reaches the river at the end of the long summer day.";

fn three_rows() -> Document {
    page(
        "BT /F1 12 Tf 14.4 TL 72 700 Td (The quick brown fox jumps over the lazy dog and) Tj T* (keeps running through the field until it reaches) Tj T* (the river at the end of the long summer day.) Tj ET",
    )
}

/// Rewrites the page's first paragraph and returns the lines of the saved page.
fn edit(doc: &mut Document, text: &str, style: &BlockStyle) -> Vec<TextLine> {
    rewrite_block(doc, 0, 0, Some(text), style).unwrap();
    *doc = reopen(doc);
    text_lines(doc, 0).unwrap()
}

fn justified_to(lines: &[TextLine], right: f64) -> bool {
    lines.split_last().is_some_and(|(last, rows)| rows.iter().all(|l| (l.rect[2] - right).abs() < 0.5) && last.rect[2] <= right + 0.5)
}

#[test]
fn a_justified_paragraph_stays_justified_edit_after_edit() {
    let mut doc = three_rows();
    let style = BlockStyle { align: Some(added::Align::Justify), width: Some(200.0), ..Default::default() };
    let first = edit(&mut doc, FOX, &style);
    assert!(first.len() > 3 && justified_to(&first, 272.0), "{first:?}");
    assert!(text_blocks(&doc, 0).unwrap()[0].justified);

    // One word changes, with the text given as the tools give it and as the editor does.
    let mut typed = reopen(&doc);
    let draft = text_blocks(&typed, 0).unwrap()[0].editor_text.replace("lazy", "sleepy");
    for lines in [edit(&mut doc, &FOX.replace("lazy", "sleepy"), &BlockStyle::default()), edit(&mut typed, &draft, &BlockStyle::default())] {
        assert!(justified_to(&lines, 272.0), "{lines:?}");
        assert_eq!(lines[0].rect, first[0].rect, "the row before the edit stays");
        assert_eq!(lines.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" "), FOX.replace("lazy", "sleepy"));
    }
    // A word taken out: the row it leaves short takes words from the next, not wide gaps.
    let shorter = edit(&mut doc, &FOX.replace("lazy ", ""), &BlockStyle::default());
    assert!(justified_to(&shorter, 272.0) && shorter.len() <= first.len() + 1, "{shorter:?}");
    // Another alignment can still be chosen.
    let left = edit(&mut doc, FOX, &BlockStyle { align: Some(added::Align::Left), ..Default::default() });
    assert!(!justified_to(&left, 272.0) && !text_blocks(&doc, 0).unwrap()[0].justified, "{left:?}");
}

/// Rows of one length in a font whose gaps never change, or rows of different lengths, are not
/// justified.
#[test]
fn equal_rows_with_ordinary_gaps_are_not_justified() {
    let rows = |rows: &str| text_blocks(&page(&format!("BT /F1 12 Tf 14.4 TL 72 700 Td {rows} ET")), 0).unwrap()[0].justified;
    assert!(!rows("(one two six) Tj T* (one two six) Tj T* (one two six) Tj T* (one) Tj"));
    assert!(!text_blocks(&three_rows(), 0).unwrap()[0].justified);
    // The gaps of larger letters are wider by themselves.
    let mixed = "BT /F1 18 Tf 20 220 Td (Stable source text) Tj ET BT /F1 12 Tf 20 194 Td (The second row stays here) Tj ET";
    let mixed = text_blocks(&page(mixed), 0).unwrap().remove(0);
    assert!(mixed.rows.len() == 2 && !mixed.justified, "{mixed:?}");
    assert!(rows("4 Tw (one two six) Tj T* 4 Tw (six two one) Tj T* 0 Tw (one two) Tj"));
}

#[test]
fn words_that_no_longer_fit_run_into_the_next_row() {
    let mut doc = three_rows();
    let source = text_lines(&doc, 0).unwrap();
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("lazy dog", "lazy old dog");
    let lines = edit(&mut doc, &draft, &BlockStyle::default());
    let width = |l: &TextLine| l.rect[2] - l.rect[0];
    let (_, rows) = lines.split_last().unwrap();
    assert!(rows.iter().all(|l| width(l) > width(&source[2]) * 0.8), "no short row in the middle: {lines:?}");
    assert_eq!(lines.iter().map(|l| l.text.trim()).collect::<Vec<_>>().join(" "), FOX.replace("lazy dog", "lazy old dog"));
    // A line break that was typed is not run over.
    let mut doc = page("BT /F1 12 Tf 14.4 TL 72 700 Td (First address row) Tj T* (Second) Tj T* (Third) Tj ET");
    let lines = edit(&mut doc, "First address row and more\nSecond\nThird", &BlockStyle::default());
    assert!(lines.iter().any(|l| l.text == "Second") && lines.iter().any(|l| l.text == "Third"), "{lines:?}");
}

#[test]
fn an_indented_first_row_keeps_its_indent_when_the_text_has_no_line_breaks() {
    let mut doc = page(
        "BT /F1 12 Tf 14.4 TL 90 700 Td (Quick brown fox jumps over the lazy dog and) Tj -18 -14.4 Td (keeps running through the field until it reaches) Tj T* (the river at the end of the long summer day.) Tj ET",
    );
    let before: Vec<f64> = text_lines(&doc, 0).unwrap().iter().map(|l| l.rect[0]).collect();
    let draft = text_blocks(&doc, 0).unwrap()[0].text.replace("dog", "cat");
    let after: Vec<f64> = edit(&mut doc, &draft, &BlockStyle::default()).iter().map(|l| l.rect[0]).collect();
    assert_eq!(after, before);
}

/// A first row indented by more than a letter's size belongs to the row under it, however short that
/// is. Apart, the first grew to the left and its last words were drawn over the second.
#[test]
fn a_deeply_indented_first_row_is_in_its_paragraph() {
    let mut doc = page(
        "BT /F1 12 Tf 14.4 TL 104 700 Td (The quick brown fox jumps over the lazy dog and goes) Tj -32 -14.4 Td (on through the field until it reaches) Tj ET \
         BT /F1 12 Tf 72 640 Td (Another paragraph of the page starts at the left edge with a longer row) Tj ET",
    );
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks[0].rows.len(), 2, "{blocks:?}");
    let lines = edit(&mut doc, &blocks[0].editor_text.replace("lazy", "lazy old"), &BlockStyle::default());
    assert!((lines[0].rect[0] - 104.0).abs() < 0.5 && lines[1..].iter().all(|l| (l.rect[0] - 72.0).abs() < 0.5), "{lines:?}");
    let mut baselines: Vec<f64> = lines.iter().map(|l| l.baseline()[1]).collect();
    baselines.dedup_by(|a, b| (*a - *b).abs() < 5.0);
    assert_eq!(baselines.len(), lines.len(), "no row is drawn over another: {lines:?}");
}

/// Rows whose word gaps are moves, each of its own width: words from two of them on one row, and
/// rows fitted to different widths, still read back as one paragraph.
#[test]
fn an_edited_paragraph_with_uneven_gaps_stays_one() {
    let row = |words: &str, gap: i32| format!("[({})] TJ", words.replace(' ', &format!(") -{gap} (")));
    let mut doc = page(&format!(
        "BT /F1 12 Tf 14.4 TL 72 700 Td {} T* {} T* {} ET",
        row("The quick brown fox jumps over the lazy dog and", 300),
        row("keeps running through the field until it reaches", 330),
        row("the river at the end of the long summer day.", 280),
    ));
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("lazy", "lazy old");
    edit(&mut doc, &draft, &BlockStyle::default());
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.len(), 1, "{blocks:?}");
    assert_eq!(blocks[0].text, FOX.replace("lazy", "lazy old"));
}

/// The clip of a cell that holds two paragraphs makes room for the one that grew, which wraps at the
/// cell's edge; a clip that hides some of its text on purpose stays.
#[test]
fn rows_grown_past_a_shared_clip_are_shown() {
    let cell = |clip: &str| {
        page(&format!(
            "q {clip} re W n BT /F1 14 Tf 65 695 Td (Heading) Tj ET BT /F1 9 Tf 65 681 Td (A short line of text) Tj ET Q BT /F1 11 Tf 50 600 Td (Below) Tj ET"
        ))
    };
    let grown = "A short line of text, now with many more words, so many of them that it has to wrap onto another row and then onto one more row";
    for (clip, bottom, widened) in [("50 674 200 39", 674.0, true), ("50 674 200 25", 674.0, false)] {
        let mut doc = cell(clip);
        let at = text_blocks(&doc, 0).unwrap().iter().position(|b| b.text.starts_with("A short")).unwrap();
        rewrite_block(&mut doc, 0, at, Some(grown), &BlockStyle::default()).unwrap();
        let lines = text_lines(&doc, 0).unwrap();
        let rows: Vec<&TextLine> = lines.iter().filter(|l| l.size < 10.0).collect();
        assert!(rows.len() > 1 && rows.iter().all(|l| l.rect[2] <= 250.0), "{clip}: {rows:?}");
        let lowest = rows.iter().map(|l| l.baseline()[1]).fold(f64::INFINITY, f64::min);
        assert!(lowest < bottom, "{clip}: it grew past the clip");
        let ops = pdfcraft_content::parse(&crate::tests::page_content_bytes(&doc, 0)).ops;
        let clip_bottom = ops.iter().find(|o| o.is("re")).and_then(|o| o.nums::<4>()).unwrap()[1];
        assert_eq!(clip_bottom < lowest, widened, "{clip}: {clip_bottom} against {lowest}");
    }
}

/// A word of an edited line is found and copied by itself, not only with the whole line (#4919): as a
/// reader takes the text of one `/ActualText` whole.
#[test]
fn each_word_of_an_edited_line_has_its_own_replacement_text() {
    let spans = |doc: &Document| -> Vec<String> {
        let ops = pdfcraft_content::parse(&crate::tests::page_content_bytes(doc, 0)).ops;
        let texts =
            ops.iter().filter(|o| o.is("BDC")).filter_map(|o| o.operands.get(1)?.as_dict()?.get(b"ActualText")?.as_string().map(|s| s.to_text()));
        texts.collect()
    };
    let edited = |typed: &str, resource: &dyn Fn(&mut Document) -> String| {
        let mut doc = page("BT /F1 16 Tf 72 700 Td (Line) Tj ET");
        let resource = resource(&mut doc);
        rewrite_block(&mut doc, 0, 0, Some(typed), &BlockStyle { resource: Some(resource), width: Some(400.0), ..Default::default() }).unwrap();
        assert_eq!(text_blocks(&reopen(&doc), 0).unwrap()[0].editor_text, typed);
        assert_eq!(spans(&doc).concat(), typed);
        spans(&doc)
    };
    let inter: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
    let words = edited("q\u{301}x\u{323} first middle last", &|doc| text::register_text_font(doc, 0, inter).unwrap());
    assert!(words.iter().any(|w| w.trim() == "middle"), "{words:?}");
    // The Thai face is only in builds with craft-fonts.
    if pdfcraft_fonts::document_thai_font().is_some() {
        let thai = |doc: &mut Document| text::text_editor_fonts(doc, 0).unwrap().into_iter().find(|f| f.choice_only).unwrap().resource;
        let words = edited("ที่ดิน น้ำ กิ่ ผู้ใช้", &thai);
        assert!(words.iter().any(|w| w.trim() == "น้ำ"), "{words:?}");
    }
}
