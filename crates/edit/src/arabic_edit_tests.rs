//! Existing Arabic text is edited joined and from the right (#5727, #7243), in the document's own font
//! where the page shows the letters' forms, and a letter a font lacks doesn't take the paragraph's font.

use std::sync::Arc;

use super::*;
use crate::text::{BlockStyle, RangeStyle, rewrite_block, text_blocks, text_lines};

/// The joined shapes `letters` are drawn with, each a code of the test font from 1 up: a letter or a
/// ligature, drawn or joined as the test says.
pub(crate) struct Page {
    pub(crate) doc: Document,
}

impl Page {
    /// A page of right-to-left `rows` in a Type 0 font, each as the clusters of its text in typing order. A
    /// cluster's code stands for its text in one form: the same text in another form has another code.
    fn new(rows: &[&[(&str, u8)]]) -> Self {
        let mut unicode = std::collections::BTreeMap::new();
        let mut content = String::from("BT /F1 12 Tf 14.4 TL 1 0 0 1 200 700 Tm ");
        for row in rows {
            let codes: String = row
                .iter()
                .rev()
                .map(|(text, code)| {
                    unicode.insert(*code, (*text).to_owned());
                    format!("{code:04X}")
                })
                .collect();
            // Every glyph is 6 points wide, and the rows end at 300.
            content.push_str(&format!("1 0 0 1 {} {} Tm <{codes}> Tj ", 300 - 6 * row.len(), 700));
        }
        content.push_str("ET");
        Self::drawing(&content, &unicode)
    }

    /// A page of `content`, whose font /F1 has the glyphs of `unicode` with their texts, half an em wide
    /// each but 15, a sign with no width.
    pub(crate) fn drawing(content: &str, unicode: &std::collections::BTreeMap<u8, String>) -> Self {
        let map: String = unicode
            .iter()
            .map(|(code, text)| format!("<{code:04X}> <{}>\n", text.encode_utf16().map(|u| format!("{u:04X}")).collect::<String>()))
            .collect();
        let cmap = format!("1 begincodespacerange <0000> <FFFF> endcodespacerange\n{} beginbfchar\n{map}endbfchar", unicode.len());
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 800] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>".into(),
            format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type0 /BaseFont /ABCDEF+Naskh /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 7 0 R >>".into(),
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+Naskh /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 500 /W [15 [0]] >>".into(),
            format!("<< /Length {} >>\nstream\n{cmap}\nendstream", cmap.len()),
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
        Page { doc: Document::open(Arc::new(out)).unwrap() }
    }

    pub(crate) fn text(&self) -> String {
        let blocks = text_blocks(&self.doc, 0).unwrap();
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        blocks[0].editor_text.trim().to_owned()
    }

    pub(crate) fn edit(&mut self, text: &str) -> Option<String> {
        let edit = rewrite_block(&mut self.doc, 0, 0, Some(text), &BlockStyle::default()).unwrap();
        self.doc = crate::paragraph_spacing_tests::reopen(&self.doc);
        edit.substituted
    }

    /// The codes of the document's own font drawn, from the left.
    pub(crate) fn codes(&self) -> Vec<u16> {
        let mut font = Vec::new();
        let mut out = Vec::new();
        for op in pdfcraft_content::parse(&crate::tests::page_content_bytes(&self.doc, 0)).ops {
            if op.is("Tf") {
                font = op.name(0).unwrap().to_vec();
            }
            for o in op.operands.iter().filter(|_| font == b"F1" && (op.is("Tj") || op.is("TJ"))) {
                let strings = o.as_array().map_or_else(|| vec![o.clone()], |items| items.clone());
                out.extend(
                    strings
                        .iter()
                        .filter_map(|s| s.as_string())
                        .flat_map(|s| s.bytes.chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
                );
            }
        }
        out
    }
}

/// `سلام` and `باب`: seen, meem and beh each in the form their place asks for, lam and alef as one glyph.
const SALAM: [(&str, u8); 3] = [("س", 1), ("لا", 2), ("م", 3)];
const BAB: [(&str, u8); 3] = [("ب", 4), ("ا", 5), ("ب", 6)];
const SPACE: (&str, u8) = (" ", 7);

#[test]
fn a_ligature_reads_back_in_typing_order() {
    assert_eq!(Page::new(&[&[SALAM.as_slice(), &[SPACE], &BAB].concat()]).text(), "سلام باب");
}

#[test]
fn words_whose_letters_the_page_shows_keep_its_font() {
    let mut page = Page::new(&[&[SALAM.as_slice(), &[SPACE], &BAB].concat()]);
    let right = text_lines(&page.doc, 0).unwrap()[0].rect[2];
    assert_eq!(page.edit("باب سلام"), None);
    assert_eq!(page.text(), "باب سلام");
    // Drawn from the left: the second word, then the first, each from its last letter.
    let letters: Vec<u16> = page.codes().into_iter().filter(|c| *c != 7).collect();
    assert_eq!(letters, [3, 2, 1, 6, 5, 4]);
    assert!((text_lines(&page.doc, 0).unwrap()[0].rect[2] - right).abs() < 0.5, "it still ends at the right edge");
}

/// A word with a form the page shows nowhere is drawn joined in the bundled face; the other words, in this edit
/// and in the next, keep the document's font.
#[test]
fn a_word_with_an_unseen_form_is_joined_in_the_bundled_face() {
    if pdfcraft_fonts::document_arabic_font().is_none() {
        return;
    }
    let mut page = Page::new(&[&[SALAM.as_slice(), &[SPACE], &BAB].concat()]);
    for text in ["سلام كتاب", "سلام كتابي 12"] {
        assert!(page.edit(text).is_some(), "it says that another font was used");
        assert_eq!(page.text(), text);
        assert_eq!(page.codes().into_iter().filter(|c| *c != 7).collect::<Vec<_>>(), [3, 2, 1], "{text}");
    }
}

/// The fill colour and render mode each code of the document's font is drawn in, from the left.
fn looks(page: &Page) -> Vec<(u16, Vec<f64>, i64)> {
    let mut state = (Vec::new(), 0);
    let mut out = Vec::new();
    for op in pdfcraft_content::parse(&crate::tests::page_content_bytes(&page.doc, 0)).ops {
        match op.op.as_slice() {
            b"rg" => state.0 = op.nums::<3>().unwrap().to_vec(),
            b"g" => state.0 = vec![op.num(0).unwrap(); 3],
            b"Tr" => state.1 = op.num(0).unwrap() as i64,
            b"TJ" => {
                for s in op.operands[0].as_array().unwrap().iter().filter_map(|o| o.as_string()) {
                    out.extend(s.bytes.chunks(2).map(|c| (u16::from_be_bytes([c[0], c[1]]), state.0.clone(), state.1)));
                }
            }
            _ => {}
        }
    }
    out.retain(|(code, ..)| *code != 7);
    out
}

fn style_part(page: &mut Page, part: &str, change: impl Fn(&mut RangeStyle)) {
    let text = page.text();
    let start = text.find(part).unwrap();
    let mut range = RangeStyle {
        range: start..start + part.len(),
        family: None,
        bold: None,
        italic: None,
        resource: None,
        size: None,
        color: None,
        underline: None,
        char_spacing: None,
        scale: None,
        rise: None,
    };
    change(&mut range);
    rewrite_block(&mut page.doc, 0, 0, Some(&text), &BlockStyle { ranges: vec![range], ..Default::default() }).unwrap();
    page.doc = crate::paragraph_spacing_tests::reopen(&page.doc);
}

/// A word can be coloured or made bold by itself, and the next edit of the text keeps it so.
#[test]
fn a_word_keeps_its_own_colour_and_weight() {
    let red = vec![1.0, 0.0, 0.0];
    let mut page = Page::new(&[&[SALAM.as_slice(), &[SPACE], &BAB].concat()]);
    style_part(&mut page, "باب", |range| range.color = Some([1.0, 0.0, 0.0]));
    assert_eq!(page.text(), "سلام باب");
    let coloured = |page: &Page| looks(page).into_iter().filter(|look| look.1 == red).map(|look| look.0).collect::<Vec<_>>();
    assert_eq!(coloured(&page), [6, 5, 4]);
    assert_eq!(page.edit("سلام سلام باب"), None);
    assert_eq!(page.text(), "سلام سلام باب");
    assert_eq!(coloured(&page), [6, 5, 4]);

    let mut page = Page::new(&[&[SALAM.as_slice(), &[SPACE], &BAB].concat()]);
    style_part(&mut page, "باب", |range| range.family = Some((crate::added::Family::Helvetica, true, false)));
    let bold = |page: &Page| looks(page).into_iter().filter(|look| look.2 == 2).map(|look| look.0).collect::<Vec<_>>();
    assert_eq!(bold(&page), [6, 5, 4], "the page has no bold face, so its glyphs are thickened");
    assert_eq!(page.edit("سلام سلام باب"), None);
    assert_eq!(page.text(), "سلام سلام باب");
    assert_eq!(bold(&page), [6, 5, 4]);
}

#[test]
fn a_change_a_part_of_a_joined_row_cannot_take_is_refused() {
    let mut page = Page::new(&[&[SALAM.as_slice(), &[SPACE], &BAB].concat()]);
    let range = RangeStyle {
        range: 0..4,
        family: None,
        bold: None,
        italic: None,
        resource: None,
        size: Some(20.0),
        color: None,
        underline: None,
        char_spacing: None,
        scale: None,
        rise: None,
    };
    assert!(rewrite_block(&mut page.doc, 0, 0, Some("سلام باب"), &BlockStyle { ranges: vec![range], ..Default::default() }).is_err());
}

/// A justified paragraph that runs from the right stays justified: its rows reach both edges, and its last
/// one starts at the right.
#[test]
fn justified_rows_still_reach_both_edges() {
    // Rows of 5, 4 and 2 words between 100 and 220: words of three glyphs are 18 wide.
    let word = |x: f64, y: f64| format!("1 0 0 1 {x} {y} Tm <000600050004> Tj ");
    let mut content = String::from("BT /F1 12 Tf ");
    for (y, xs) in [(700.0, vec![202.0, 176.5, 151.0, 125.5, 100.0]), (685.0, vec![202.0, 168.0, 134.0, 100.0]), (670.0, vec![202.0, 178.0])] {
        for x in xs {
            content.push_str(&word(x, y));
        }
    }
    content.push_str("ET");
    let mut page = Page::drawing(&content, &BAB.iter().map(|(text, code)| (*code, (*text).to_owned())).collect());
    assert_eq!(text_blocks(&page.doc, 0).unwrap()[0].rows.len(), 3);
    let text = page.text();
    page.edit(&text.replacen("باب باب", "باب", 1));
    let lines = text_lines(&page.doc, 0).unwrap();
    let mut rows: std::collections::BTreeMap<i64, [f64; 2]> = std::collections::BTreeMap::new();
    for line in &lines {
        let row = rows.entry(-line.rect[1].round() as i64).or_insert([f64::MAX, f64::MIN]);
        for word in &line.ink {
            *row = [row[0].min(word[0]), row[1].max(word[2])];
        }
    }
    let rows: Vec<[f64; 2]> = rows.into_values().collect();
    for (i, [left, right]) in rows.iter().enumerate() {
        assert!((right - 220.0).abs() < 1.0, "row {i} starts at the right edge: {rows:?}");
        assert_eq!((left - 100.0).abs() < 1.0, i + 1 < rows.len(), "{rows:?}");
    }
}

/// #2378: one letter the font lacks sets its word in the substitute, and the rest of the paragraph stays.
#[test]
fn a_letter_the_font_lacks_changes_its_word_only() {
    let mut page = Page::new(&[&[("o", 1), (" ", 7), ("n", 2), ("o", 1)]]);
    let before = page.text();
    let draft = format!("{before} Vo {before}");
    assert!(page.edit(&draft).is_some());
    assert_eq!(page.text(), draft);
    let runs: Vec<(String, bool)> =
        text_lines(&page.doc, 0).unwrap().iter().map(|l| (l.text.trim().to_owned(), l.base_font.contains("Naskh"))).collect();
    assert_eq!(runs, [(before.clone(), true), ("Vo".into(), false), (before, true)]);
}
