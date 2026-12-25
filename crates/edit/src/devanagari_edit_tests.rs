//! Existing Hindi text is edited in whole syllables (#7099): in the document's own font where the page shows
//! them, else in the bundled face.

use crate::arabic_edit_tests::Page;

/// `हिन्दी कैसे` as LibreOffice draws it: each syllable in glyphs of its own with the text it stands for, the
/// short i before its letter, and the sign of `कै` set back over it.
fn page() -> Page {
    let glyphs = [(1, "ि"), (2, "ह"), (3, "न्"), (4, "द"), (5, "ी"), (7, " "), (9, "क"), (10, "स"), (11, "े"), (15, "ै")];
    let syllable = |text: &str, x: u32, shown: &str| {
        let text: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
        format!("/Span << /ActualText <FEFF{text}> >> BDC 1 0 0 1 {x} 700 Tm {shown} EMC ")
    };
    let content = [
        "BT /F1 12 Tf ".to_owned(),
        syllable("हि", 100, "<00010002> Tj"),
        syllable("न्दी", 112, "<000300040005> Tj"),
        "1 0 0 1 130 700 Tm <0007> Tj ".to_owned(),
        syllable("कै", 136, "[<0009> 258 <000F>] TJ"),
        syllable("से", 142, "<000A000B> Tj"),
        "ET".to_owned(),
    ];
    Page::drawing(&content.concat(), &glyphs.into_iter().map(|(code, text)| (code, text.to_owned())).collect())
}

fn letters(page: &Page) -> Vec<u16> {
    page.codes().into_iter().filter(|code| *code != 7).collect()
}

#[test]
fn a_sign_set_back_over_its_letter_leaves_no_space_after_it() {
    assert_eq!(page().text(), "हिन्दी कैसे");
}

#[test]
fn words_whose_syllables_the_page_shows_keep_its_font() {
    let mut page = page();
    assert_eq!(page.edit("कैसे हिन्दी"), None);
    assert_eq!(page.text(), "कैसे हिन्दी");
    assert_eq!(letters(&page), [9, 15, 10, 11, 1, 2, 3, 4, 5]);
    // What the edit drew teaches the next one the same syllables.
    assert_eq!(page.edit("हिकैसे"), None);
    assert_eq!(page.text(), "हिकैसे");
    assert_eq!(letters(&page), [1, 2, 9, 15, 10, 11]);
}

#[test]
fn a_word_with_an_unseen_syllable_is_formed_in_the_bundled_face() {
    if pdfcraft_fonts::document_devanagari_font().is_none() {
        return;
    }
    let mut page = page();
    for text in ["कैसे विद्यार्थी", "कैसे विद्यार्थियों 12"] {
        assert!(page.edit(text).is_some(), "it says that another font was used");
        assert_eq!(page.text(), text);
        assert_eq!(letters(&page), [9, 15, 10, 11], "{text}");
    }
}

/// A text made larger as a whole isn't cut off by the box the page clips it to.
#[test]
fn a_larger_text_widens_its_clip() {
    let content = "q 90 695 300 16 re W n BT /F1 12 Tf 1 0 0 1 100 700 Tm <0002000900020009> Tj ET Q";
    let mut page = Page::drawing(content, &[(2, "ह".to_owned()), (9, "क".to_owned())].into_iter().collect());
    let style = crate::text::BlockStyle { size: Some(24.0), ..Default::default() };
    crate::text::rewrite_block(&mut page.doc, 0, 0, Some("हकहक"), &style).unwrap();
    let clip = pdfcraft_content::parse(&crate::tests::page_content_bytes(&page.doc, 0))
        .ops
        .iter()
        .find_map(|op| if op.is("re") { op.nums::<4>() } else { None });
    assert!(clip.is_some_and(|[_, y, _, h]| y + h > 700.0 + 24.0), "{clip:?}");
}
