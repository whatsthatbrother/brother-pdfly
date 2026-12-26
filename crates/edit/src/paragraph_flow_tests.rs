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

/// A paragraph with bold words in it is read as its runs in order, whichever rows they cover, and labels over
/// labels stay apart.
#[test]
fn a_paragraph_in_two_styles_is_read_in_order() {
    let mixed = "BT 14.4 TL 72 700 Td /F1 12 Tf (The quick brown fox ) Tj /F2 12 Tf (jumps over) Tj /F1 12 Tf ( the lazy dog and it) Tj T* \
        (keeps running through the ) Tj /F2 12 Tf (field until) Tj /F1 12 Tf ( it is at the) Tj T* (river.) Tj ET \
        BT 14.4 TL 72 600 Td /F2 12 Tf (Name:) Tj /F1 12 Tf ( Ann Smith) Tj T* /F2 12 Tf (Phone:) Tj /F1 12 Tf ( 123) Tj ET";
    let reading = crate::text::reading_blocks_checked(&page_with_bold(mixed), 0).unwrap();
    let runs: Vec<(&str, Option<usize>)> = reading.blocks.iter().map(|b| b.editor_text.as_str()).zip(reading.paragraphs).collect();
    let one = Some(0);
    let expected = [
        ("The quick brown fox ", one),
        ("jumps over", one),
        (" the lazy dog and it keeps running through the ", one),
        ("field until", one),
        (" it is at the river.", one),
        ("Name:", None),
        (" Ann Smith", None),
        ("Phone:", None),
        (" 123", None),
    ];
    assert_eq!(runs, expected);
}

/// [`page`] with Helvetica-Bold as `/F2`.
fn page_with_bold(content: &str) -> Document {
    let mut doc = page(content);
    let p = pdfcraft_model::pages(&doc).remove(0);
    let mut resources = doc.resolve(p.dict.get(b"Resources").unwrap()).as_dict().unwrap().clone();
    let mut fonts = doc.resolve(resources.get(b"Font").unwrap()).as_dict().unwrap().clone();
    let mut bold = doc.dict(fonts.get(b"F1").unwrap()).unwrap();
    bold.set(b"BaseFont".to_vec(), Object::name("Helvetica-Bold"));
    fonts.set(b"F2".to_vec(), Object::Dict(bold));
    resources.set(b"Font".to_vec(), Object::Dict(fonts));
    doc.update_dict(p.obj, |d| d.set(b"Resources".to_vec(), Object::Dict(resources))).unwrap();
    doc
}

/// Text on both sides of an upright rule is read as two cells, however near it stands.
#[test]
fn an_upright_rule_parts_the_text_beside_it() {
    let texts = |rule: &str| -> Vec<String> {
        let content = format!("{rule} BT /F1 12 Tf 72 700 Td (Total) Tj ET BT /F1 12 Tf 106 700 Td (All of it) Tj ET");
        crate::text::reading_blocks(&page(&content), 0).unwrap().into_iter().map(|b| b.text).collect()
    };
    assert_eq!(texts(""), ["Total All of it"]);
    assert_eq!(texts("102 690 0.5 24 re f"), ["Total", "All of it"]);
}

/// The entries of a contents page fill their rows with dots, and items can: a longer one must not run its
/// words into the next.
#[test]
fn a_longer_entry_of_a_list_does_not_run_into_the_next() {
    let entry = |title: &str, number: &str| format!("({title}{} {number}) Tj T*", ".".repeat(60 - title.len()));
    let contents = format!("{} {} {}", entry("Abstract", "3"), entry("Foreword", "5"), entry("Notation", "7"));
    let items =
        "(\\(A\\) Uninformed search over all rows) Tj T* (\\(B\\) Heuristic search over the rows) Tj T* (\\(C\\) Exhaustive search over a row) Tj T*";
    for (rows, word, longer, next) in
        [(contents.as_str(), "Foreword", "Foreword and thanks", "Notation"), (items, "Heuristic", "Heuristic or exhaustive", "(C) Exhaustive")]
    {
        let mut doc = page(&format!("BT /F1 12 Tf 14.4 TL 72 700 Td {rows} ET"));
        let (index, draft) = text_blocks(&doc, 0)
            .unwrap()
            .into_iter()
            .enumerate()
            .find(|(_, b)| b.editor_text.contains(word))
            .map(|(i, b)| (i, b.editor_text.replace(word, longer)))
            .unwrap();
        rewrite_block(&mut doc, 0, index, Some(&draft), &BlockStyle::default()).unwrap();
        let lines = text_lines(&reopen(&doc), 0).unwrap();
        assert!(lines.iter().any(|l| l.text.starts_with(next)), "{lines:?}");
    }
}

/// Rows set to the right keep their right edge.
#[test]
fn a_paragraph_set_to_the_right_stays_there() {
    let mut doc = page("BT /F1 12 Tf 72 700 Td (The quick brown fox) Tj ET");
    let text = "The quick brown fox jumps over\nthe lazy dog\nand runs";
    edit(&mut doc, text, &BlockStyle { align: Some(added::Align::Right), width: Some(200.0), ..Default::default() });
    // As another program saves it: the rows alone, with nothing that names their alignment.
    let rows: String = text_lines(&doc, 0)
        .unwrap()
        .iter()
        .map(|l| format!("BT /F1 12 Tf {} {} Td ({}) Tj ET ", l.rect[0], l.baseline()[1], l.text.trim()))
        .collect();
    let mut doc = page(&rows);
    let right = text_lines(&doc, 0).unwrap()[0].rect[2];
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("lazy", "old lazy");
    let lines = edit(&mut doc, &draft, &BlockStyle::default());
    assert!(lines.iter().all(|l| (l.rect[2] - right).abs() < 0.5), "{lines:?}");
}

/// The row a break kept after a hyphen leaves short is not stretched to the full width: its two words
/// would stand a column apart.
#[test]
fn a_short_row_before_a_kept_hyphen_is_not_stretched() {
    let rows = [
        "Compilers for languages without types trace the",
        "loops of a program as it runs, and choose the ac-",
        "tions to record from what they saw in the loop, and",
        "stop.",
    ];
    let row = |i: usize, text: &str, gap: f64| format!("BT /F1 12 Tf {gap} Tw 72 {} Td ({text}) Tj ET ", 700.0 - 14.4 * i as f64);
    let full = 300.0;
    let content: String = rows
        .iter()
        .enumerate()
        .map(|(i, text)| {
            let natural = text_lines(&page(&row(i, text, 0.0)), 0).unwrap()[0].rect;
            let gap = (full - (natural[2] - natural[0])) / text.matches(' ').count() as f64;
            row(i, text, if i + 1 < rows.len() { gap } else { 0.0 })
        })
        .collect();
    let mut doc = page(&content);
    assert!(text_blocks(&doc, 0).unwrap()[0].justified);
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("choose", "carefully choose");
    let lines = edit(&mut doc, &draft, &BlockStyle::default());
    let short: Vec<&TextLine> = lines.iter().filter(|l| l.text.trim_end().ends_with("ac-")).collect();
    assert!(short.len() == 1 && short[0].rect[2] < 72.0 + full * 0.6, "{lines:?}");
    assert_eq!(text_blocks(&doc, 0).unwrap().len(), 1, "{lines:?}");
}

/// A line whose letters stand closer only by the numbers between them (PowerPoint's condensed text) keeps the
/// shape of its letters, and its paragraph stays one in a tagged page, where each row has its own tag.
#[test]
fn condensed_letters_keep_their_shape() {
    let row = |i: usize, text: &str| {
        let letters: String = text.chars().map(|c| format!("({c}) 35 ")).collect();
        format!("/Span << /MCID {i} >> BDC BT /F1 12 Tf 72 {} Td [{letters}] TJ ET EMC ", 700.0 - 14.4 * i as f64)
    };
    let rows = [
        "The quick brown fox jumps over the lazy dog and",
        "keeps running through the field until it reaches",
        "the river at the end of the long summer day.",
    ];
    let mut doc = page(&rows.iter().enumerate().map(|(i, text)| row(i, text)).collect::<String>());
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("field", "wide field");
    let lines = edit(&mut doc, &draft, &BlockStyle::default());
    assert!(lines.iter().any(|l| l.text.contains("wide")), "{lines:?}");
    let ops = pdfcraft_content::parse(&crate::tests::page_content_bytes(&doc, 0)).ops;
    let set = |name: &str| -> Vec<f64> { ops.iter().filter(|o| o.is(name)).filter_map(|o| o.operands.first()?.as_f64()).collect() };
    let (scales, spacings) = (set("Tz"), set("Tc"));
    assert!(scales.iter().all(|scale| (scale - 100.0).abs() < 3.0), "{scales:?}");
    assert!(spacings.iter().any(|spacing| *spacing < -0.3), "{spacings:?}");
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.len(), 1, "{blocks:?}");
}

/// An indented row opens a paragraph of its own, however full the row above it is.
#[test]
fn a_longer_paragraph_does_not_run_into_an_indented_row() {
    let mut doc = page(
        "BT /F1 12 Tf 14.4 TL 72 700 Td (The quick brown fox jumps over the lazy dog and) Tj T* (keeps on running until it reaches the river there.) Tj \
         12 -14.4 Td (Another paragraph starts here with its first row) Tj -12 -14.4 Td (indented, and goes on for one more row of text.) Tj ET",
    );
    let blocks = text_blocks(&doc, 0).unwrap();
    let draft = blocks[0].editor_text.replace("lazy", "very lazy");
    let lines = edit(&mut doc, &draft, &BlockStyle::default());
    assert!(lines.iter().any(|l| l.text.starts_with("Another")), "{lines:?}");
}

/// A paragraph stays one after an edit when a wrapped row starts like a list item, and when the row under the
/// edited one was left as it was and is drawn a little wider.
#[test]
fn an_edited_paragraph_stays_one_whatever_its_rows_start_with() {
    let source = "BT /F1 12 Tf 14.4 TL 72 700 Td (The paper ends with conclusions in the section after this one,) Tj T* (and future work is presented in the last one, Section 10.) Tj ET";
    // A word just long enough to leave only the number for the next row.
    let wrapped = (1..20).find_map(|letters| {
        let mut doc = page(source);
        let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("future", &format!("{} future", "i".repeat(letters)));
        let lines = edit(&mut doc, &draft, &BlockStyle::default());
        lines.iter().any(|l| l.text.trim() == "10.").then_some(doc)
    });
    let blocks = text_blocks(&wrapped.unwrap(), 0).unwrap();
    assert_eq!(blocks.len(), 1, "{blocks:?}");

    // The second row is left as it was, in the text object the first one is taken out of.
    let spread = "[(The) -900 ( quick) -900 ( brown) -900 ( fox) -900 ( jumps) -900 ( over) -900 ( the) -900 ( dog)] TJ";
    let mut doc = page(&format!("BT /F1 12 Tf 72 700 Td {spread} 0 -14.4 Td (and keeps running through the field until it reaches it.) Tj ET"));
    let draft = text_blocks(&doc, 0).unwrap()[0].editor_text.replace("brown ", "");
    edit(&mut doc, &draft, &BlockStyle::default());
    let blocks = text_blocks(&doc, 0).unwrap();
    assert_eq!(blocks.len(), 1, "{blocks:?}");
}

/// A row TeX draws together has word gaps under a fifth of the size, and no space glyphs. Kerns are not words.
#[test]
fn the_narrow_gaps_of_a_tight_row_are_spaces() {
    let row = |gap: i32| {
        page(&format!("BT /F1 12 Tf 72 700 Td [(with) {gap} (nested) {gap} (loops.) {gap} (The) {gap} (narra) 1 (ti) 25 (v) 15 (e)] TJ ET"))
    };
    assert_eq!(text_lines(&row(-180), 0).unwrap()[0].text, "with nested loops. The narrative");
    assert_eq!(text_lines(&row(-90), 0).unwrap()[0].text, "withnestedloops.Thenarrative");
}

/// The page's decoded content.
fn content(doc: &Document) -> String {
    let page = pdfcraft_model::pages(doc).remove(0);
    let contents = doc.resolve(page.dict.get(b"Contents").unwrap());
    let streams = contents.as_array().cloned().unwrap_or_else(|| vec![page.dict.get(b"Contents").cloned().unwrap()]);
    let data = streams.iter().map(|s| match &*doc.resolve(s) {
        Object::Stream(s) => s.decoded_strict().unwrap(),
        other => panic!("{other:?}"),
    });
    String::from_utf8_lossy(&data.collect::<Vec<_>>().join(&b'\n')).into_owned()
}

/// An edit takes the place of the one before it: the page holds as many operators and operands after ten as after one (#3510),
/// and the text after the paragraph keeps the state it was drawn in.
#[test]
fn editing_a_paragraph_again_replaces_the_edit_before() {
    let after = "BT /F1 9 Tf 1 Tc 72 300 Td (After) Tj ET 72 280 Td";
    for (first, bold) in [("(One row) Tj", false), ("(One row that) Tj T* (is two) Tj", false), ("(One row that) Tj T* (is two) Tj", true)] {
        let mut doc = page(&format!("BT /F1 12 Tf 14.4 TL 72 700 Td {first} ET {}", after.trim_end_matches(" 72 280 Td")));
        let untouched = |doc: &Document| {
            let line = text_lines(doc, 0).unwrap().into_iter().find(|l| l.text == "After").unwrap();
            (line.size, line.rect)
        };
        let before = untouched(&doc);
        let mut sizes = Vec::new();
        for i in 0..6 {
            let style = BlockStyle { bold: bold.then_some(i % 2 == 0), ..Default::default() };
            let lines = edit(&mut doc, &format!("Edit {i} of it"), &style);
            assert!(lines.iter().any(|l| l.text.contains(&format!("Edit {i}"))), "{lines:?}");
            assert_eq!(untouched(&doc), before);
            sizes.push(content(&doc).split_whitespace().count());
        }
        assert_eq!(sizes[1..3], sizes[3..5], "{first} bold {bold}: {}", content(&doc));
    }
}
