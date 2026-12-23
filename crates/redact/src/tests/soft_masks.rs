//! Text shown through a transparency mask is under a mark like any other (#7884).

use super::surviving_references::full_save_holds;
use super::*;

const GROUP: &str = "/Type /XObject /Subtype /Form /BBox [0 0 300 300] /Group << /S /Transparency /CS /DeviceGray >>";
const STATE: &str = "/ExtGState << /GS0 << /SMask << /S /Luminosity /G 7 0 R >> >> >>";

fn masked(group: &[u8]) -> Document {
    let extra = vec![stream(&format!("{GROUP} /Resources << /Font << /F1 5 0 R >> >>"), group)];
    one_page(b"q /GS0 gs 0 0 0.6 rg 0 0 300 300 re f Q", STATE, extra)
}

#[test]
fn text_in_a_soft_mask_under_a_mark_leaves_the_file() {
    let mut doc = masked(b"1 g BT /F1 10 Tf 10 100 Td (MASKSECRET) Tj 0 100 Td (Public) Tj ET");
    mark(&mut doc, 0, &[[0.0, 90.0, 150.0, 115.0]], "");
    assert!(apply(&mut doc, None).unwrap().glyphs > 0);
    assert!(!full_save_holds(&doc, b"MASKSECRET"));
    assert!(full_save_holds(&doc, b"Public"), "the rest of the mask still shapes the page");
    assert_eq!(under(&mut doc, 0, &[[0.0, 90.0, 150.0, 115.0]]), 0);
}

/// The group is placed by the matrix in force at `gs`, not by the one at the paint.
#[test]
fn a_soft_mask_moved_away_from_the_mark_is_left_alone() {
    let extra = vec![stream(&format!("{GROUP} /Resources << /Font << /F1 5 0 R >> >>"), b"BT /F1 10 Tf 10 10 Td (MASKSECRET) Tj ET")];
    let mut doc = one_page(b"q 1 0 0 1 0 200 cm /GS0 gs 0 0 300 50 re f Q BT /F1 10 Tf 10 10 Td (Page) Tj ET", STATE, extra);
    mark(&mut doc, 0, &[[0.0, 0.0, 150.0, 25.0]], "");
    apply(&mut doc, None).unwrap();
    assert!(full_save_holds(&doc, b"MASKSECRET"));
}

/// The page's own copy is cleaned; the state its `/Pages` node lists goes too, as nothing sets it.
#[test]
fn a_soft_mask_listed_by_the_page_tree_does_not_keep_the_text() {
    let mut doc = pdf(vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!("<< /Type /Pages /Kids [3 0 R] /Count 1 /Resources << /Font << /F1 5 0 R >> {STATE} >> >>").into_bytes(),
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>".to_vec(),
        stream("", b"q /GS0 gs 0 0 300 300 re f Q"),
        FONT.replace("95 0 R", "6 0 R").into_bytes(),
        widths(),
        // Without resources of its own: it draws with the page's.
        stream(GROUP, b"BT /F1 10 Tf 10 100 Td (MASKSECRET) Tj ET"),
    ]);
    mark(&mut doc, 0, &[[0.0, 90.0, 150.0, 115.0]], "");
    apply(&mut doc, None).unwrap();
    assert!(!full_save_holds(&doc, b"MASKSECRET"));
}
