//! Existing Arabic text is edited joined and from the right (#5727, #7243), in the document's own font
//! where the page shows the letters' forms, and a letter a font lacks doesn't take the paragraph's font.

use std::sync::Arc;

use super::*;
use crate::text::{BlockStyle, rewrite_block, text_blocks, text_lines};

/// The joined shapes `letters` are drawn with, each a code of the test font from 1 up: a letter or a
/// ligature, drawn or joined as the test says.
struct Page {
    doc: Document,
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
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /ABCDEF+Naskh /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /DW 500 >>".into(),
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

    fn text(&self) -> String {
        let blocks = text_blocks(&self.doc, 0).unwrap();
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        blocks[0].editor_text.trim().to_owned()
    }

    fn edit(&mut self, text: &str) -> Option<String> {
        let edit = rewrite_block(&mut self.doc, 0, 0, Some(text), &BlockStyle::default()).unwrap();
        self.doc = crate::paragraph_spacing_tests::reopen(&self.doc);
        edit.substituted
    }

    /// The codes of the document's own font drawn, from the left.
    fn codes(&self) -> Vec<u16> {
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
