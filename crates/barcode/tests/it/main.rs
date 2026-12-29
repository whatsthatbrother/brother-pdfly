//! What is written reads back, with a reader that shares no code with it.

use pdfcraft_barcode::{Symbol, Symbology, encode};
use rxing::{BarcodeFormat, DecodeHints};

/// `symbol` as a picture, read.
fn read(symbol: &Symbol, symbology: Symbology) -> Option<String> {
    const MODULE: usize = 4;
    let (width, height) = symbol.size();
    let dark = |x: usize, y: usize| {
        let (x, y) = (x / MODULE, y / MODULE);
        let row = y.checked_sub(symbol.quiet).and_then(|y| symbol.rows.get(y / symbol.row_height));
        row.and_then(|row| row.get(x.checked_sub(symbol.quiet)?)).copied().unwrap_or(false)
    };
    let (width, height) = (width * MODULE, height * MODULE);
    let luma = (0..width * height).map(|at| if dark(at % width, at / width) { 0 } else { 255 }).collect();
    let format = match symbology {
        Symbology::QrCode => BarcodeFormat::QR_CODE,
        Symbology::Pdf417 => BarcodeFormat::PDF_417,
        Symbology::DataMatrix => BarcodeFormat::DATA_MATRIX,
    };
    let mut hints = DecodeHints::default();
    rxing::helpers::detect_in_luma_with_hints(luma, u32::try_from(width).unwrap(), u32::try_from(height).unwrap(), Some(format), &mut hints)
        .ok()
        .map(|found| found.getText().to_owned())
}

#[test]
fn every_kind_reads_back_what_it_was_given() {
    let long = "Name\tCity\tNote\n".to_owned() + &"Ada Lovelace\tLondon\t12 St. James's Sq.; (2nd)\n".repeat(8);
    let samples = [
        "1",
        "HELLO world",
        "https://example.org/pay?id=4711&x=A_b~c",
        "Name\tCity\nAda LOVELACE\tLondon",
        "0123456789012345678901234567890",
        "Diar Fazliu, Prishtinë; çmimi 12,50 €",
        "Привет, мир",
        "abcdef",
        "ë",
        "a\u{1}b",
        &long,
    ];
    for symbology in Symbology::ALL {
        for (aspect, text) in [0.3, 1.0, 4.0].into_iter().flat_map(|aspect| samples.iter().map(move |text| (aspect, *text))) {
            let symbol = encode(symbology, text, None, aspect).unwrap_or_else(|| panic!("{symbology:?}: {text:?} fits no symbol"));
            assert_eq!(read(&symbol, symbology).as_deref(), Some(text), "{symbology:?} at {aspect}");
        }
    }
}

#[test]
fn error_correction_can_be_chosen_and_too_much_text_is_refused() {
    for (symbology, levels) in [(Symbology::QrCode, 3), (Symbology::Pdf417, 8)] {
        for level in 0..=levels {
            let symbol = encode(symbology, "Ada Lovelace", Some(level), 2.0).unwrap();
            assert_eq!(read(&symbol, symbology).as_deref(), Some("Ada Lovelace"), "{symbology:?} level {level}");
        }
    }
    for symbology in Symbology::ALL {
        assert_eq!(encode(symbology, &"x".repeat(10_000), None, 1.0), None);
        assert_eq!(encode(symbology, "", None, 1.0), None);
    }
}
