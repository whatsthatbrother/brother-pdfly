//! Values given by reference (ISO 32000-2 §7.3.10) are redacted as the ones written where they are used (#7791).

use std::sync::Arc;

use pdfcraft_cos::{Document, Object, SaveOptions, write_full};
use pdfcraft_redact::sanitize::{Hidden, scan_only};
use pdfcraft_redact::verify::{ProofOptions, Snapshot};

fn stream(entries: &str, data: &str) -> String {
    format!("<< {entries} /Length {} >>\nstream\n{data}\nendstream", data.len())
}

/// A page whose marked area holds a form with text, a Type 3 glyph procedure and a tag with replacement text.
/// `by_reference` gives each name and number that says so by reference to an object of its own.
fn file(by_reference: bool) -> Vec<u8> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 7 0 R >>".to_owned(),
        "<< /Type @/Pages@ /Kids [3 0 R] /Count @1@ >>".to_owned(),
        "<< /Type @/Page@ /Parent 2 0 R /MediaBox [0 0 @300@ 200] /Contents 4 0 R /Annots [6 0 R 9 0 R] /StructParents 0 \
         /Resources << /XObject << /X 5 0 R >> /Font << /F 10 0 R >> >> >>"
            .to_owned(),
        stream("", "/X Do /Span << /MCID 0 >> BDC BT /F 12 Tf 20 100 Td (SECRETTAG) Tj ET EMC"),
        stream(
            "/Type /XObject /Subtype @/Form@ /BBox [0 0 300 200] /Resources << /Font << /F 10 0 R >> >>",
            "BT /F 12 Tf 20 120 Td (SECRETFORM) Tj ET",
        ),
        "<< /Type /Annot /Subtype @/Redact@ /Rect [@10@ 90 200 140] >>".to_owned(),
        "<< /Type /StructTreeRoot /K 8 0 R /ParentTree << /Nums [0 [8 0 R]] >> >>".to_owned(),
        "<< /Type /StructElem /S @/Span@ /P 7 0 R /Pg 3 0 R /K << /Type @/MCR@ /Pg 3 0 R /MCID @0@ >> /ActualText (SECRETALT) >>".to_owned(),
        "<< /Type /Annot /Subtype @/Text@ /Rect [220 150 240 170] /Contents (a comment) >>".to_owned(),
        "<< /Type /Font /Subtype @/Type1@ /BaseFont @/Helvetica@ /Encoding @/WinAnsiEncoding@ >>".to_owned(),
    ];
    let mut values = Vec::new();
    let first = objects.len() + 1;
    for object in &mut objects {
        let mut out = String::new();
        for (i, part) in object.split('@').enumerate() {
            if i % 2 == 1 && by_reference {
                values.push(part.to_owned());
                out += &format!("{} 0 R", first + values.len() - 1);
            } else {
                out += part;
            }
        }
        *object = out;
    }
    objects.extend(values);
    let mut file = b"%PDF-1.7\n".to_vec();
    let mut table = String::new();
    for (n, object) in (1..).zip(&objects) {
        table += &format!("{:010} 00000 n \n", file.len());
        file.extend(format!("{n} 0 obj\n{object}\nendobj\n").bytes());
    }
    let (size, xref) = (objects.len() + 1, file.len());
    file.extend(format!("xref\n0 {size}\n0000000000 65535 f \n{table}trailer << /Size {size} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes());
    file
}

#[test]
fn what_is_under_a_mark_goes_however_its_values_are_given() {
    for by_reference in [false, true] {
        let mut doc = Document::open(Arc::new(file(by_reference))).unwrap();
        assert_eq!(scan_only(&doc, &[Hidden::Comments]), [(Hidden::Comments, 1)], "by reference: {by_reference}");
        let snapshot = Snapshot::capture(&doc, None).unwrap();
        let before = write_full(&doc, &SaveOptions::default()).unwrap();
        pdfcraft_redact::apply(&mut doc, None).unwrap();
        let after = write_full(&doc, &SaveOptions::default()).unwrap();
        for secret in ["SECRETFORM", "SECRETTAG", "SECRETALT"] {
            let holds = |bytes: &[u8]| {
                let doc = Document::open(Arc::new(bytes.to_vec())).unwrap();
                doc.scan_objects().any(|(_, object)| {
                    let shown = format!("{object:?}");
                    let decoded = match &*object {
                        Object::Stream(s) => s.decoded().map(|d| d.to_vec()).unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    shown.contains(secret) || String::from_utf8_lossy(&decoded).contains(secret)
                })
            };
            assert!(holds(&before) && !holds(&after), "{secret}, by reference: {by_reference}");
        }
        assert!(snapshot.prove_saved(&after, None, &ProofOptions::default()).passed(), "by reference: {by_reference}");
        assert!(!snapshot.prove_saved(&before, None, &ProofOptions::default()).passed(), "by reference: {by_reference}");
    }
}
