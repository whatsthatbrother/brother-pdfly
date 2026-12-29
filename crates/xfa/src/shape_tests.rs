//! Drawn shapes: arcs (#5160) and the fills that draw over their colour (#6074, #6079).

use super::*;

const YELLOW: [f64; 3] = [1.0, 1.0, 0.0];

/// What `<value>` `value` draws in a 100 × 50 point box at (10, 10) of the page's content.
fn drawn(value: &str) -> Vec<Item> {
    let xml = format!(
        r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form" layout="tb">
<pageSet><pageArea name="p"><contentArea x="0pt" y="0pt" w="600pt" h="700pt"/><medium short="612pt" long="792pt"/></pageArea></pageSet>
<subform name="s" layout="position" w="600pt" h="200pt"><draw x="10pt" y="10pt" w="100pt" h="50pt"><value>{value}</value></draw></subform>
</subform></template>"#
    );
    layout_xml(&xml).unwrap().pages.remove(0).items
}

/// The points of every line drawn, and the colours filled.
fn read(items: &[Item]) -> (Vec<(f64, f64)>, Vec<[f64; 3]>) {
    let (mut points, mut fills) = (Vec::new(), Vec::new());
    for item in items {
        match item {
            Item::Line { from, to, .. } => points.extend([*from, *to]),
            Item::Fill { color, .. } => fills.push(*color),
            _ => {}
        }
    }
    (points, fills)
}

#[test]
fn arcs_are_drawn_where_their_angles_say() {
    // The right upper quarter of a circle in the middle of the box: from its right end to its top.
    let (points, _) = read(&drawn(r#"<arc circular="1" startAngle="0" sweepAngle="90"/>"#));
    let ((x0, y0), (x1, y1)) = (points[0], points[points.len() - 1]);
    assert!((x0 - 85.0).abs() < 0.5 && (y0 - 35.0).abs() < 0.5, "{x0} {y0}");
    assert!((x1 - 60.0).abs() < 0.5 && (y1 - 10.0).abs() < 0.5, "{x1} {y1}");
    // Without `circular`, the arc fills the box, and stays in it.
    let (points, _) = read(&drawn(r#"<arc/>"#));
    let widest = points.iter().map(|p| p.0).fold(0.0, f64::max);
    assert!((109.0..=110.0).contains(&widest), "{widest}");
    assert!(points.iter().all(|(x, y)| (10.0..=110.0).contains(x) && (10.0..=60.0).contains(y)));
    // A whole circle is one curve, filled.
    let items = drawn(r#"<arc circular="1"><fill><color value="255,255,0"/></fill></arc>"#);
    let [Item::Rounded(circle)] = items.as_slice() else { panic!("{items:?}") };
    assert_eq!(circle.fill, Some(YELLOW));
    assert_eq!(drawn(r#"<arc sweepAngle="NaN" startAngle="1e400"><edge presence="hidden"/></arc>"#), []);
}

#[test]
fn patterns_shadings_and_stipples_are_drawn_over_their_colour() {
    let fill =
        |over: &str| read(&drawn(&format!(r#"<rectangle><edge presence="hidden"/><fill><color value="255,255,0"/>{over}</fill></rectangle>"#)));
    let (plain, one) = fill("");
    assert_eq!((plain.len(), one), (0, vec![YELLOW]));
    // Six patterns: each draws its lines, inside the box, over the colour.
    for (kind, crossed) in
        [("horizontal", false), ("vertical", false), ("diagonalLeft", false), ("diagonalRight", false), ("crossHatch", true), ("crossDiagonal", true)]
    {
        let (points, fills) = fill(&format!(r#"<pattern type="{kind}"/>"#));
        assert_eq!(fills, [YELLOW], "{kind}");
        assert!(points.iter().all(|(x, y)| (9.99..=110.01).contains(x) && (9.99..=60.01).contains(y)), "{kind}: {points:?}");
        let turns = points.chunks(2).map(|p| (p[1].0 - p[0].0).abs() > (p[1].1 - p[0].1).abs()).collect::<std::collections::BTreeSet<_>>();
        assert!(!points.is_empty() && (kind == "crossDiagonal" || kind.starts_with("diagonal") || (turns.len() == 2) == crossed), "{kind}");
    }
    // A shading ends in its second colour; a stipple gives one between the two.
    let (_, shaded) = fill(r#"<linear type="toBottom"><color value="0,0,255"/></linear>"#);
    assert_eq!((shaded.first(), shaded.last()), (Some(&YELLOW), Some(&[0.0, 0.0, 1.0])));
    let (_, stippled) = fill(r#"<stipple rate="50"><color value="0,0,0"/></stipple>"#);
    assert_eq!(stippled, [[0.5, 0.5, 0.0]]);
}

/// A barcode field `kind` holding `value`, in a 200 × 100 point box at (50, 50): the page's items and warnings.
fn barcode(kind: &str, value: &str) -> (Vec<Item>, Vec<String>) {
    let xml = format!(
        r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="form" layout="tb">
<pageSet><pageArea name="p"><contentArea x="0pt" y="0pt" w="600pt" h="700pt"/><medium short="612pt" long="792pt"/></pageArea></pageSet>
<subform name="s" layout="position" w="600pt" h="300pt"><field name="code" x="50pt" y="50pt" w="200pt" h="100pt"><ui><barcode type="{kind}"/></ui><value><text>{value}</text></value></field></subform>
</subform></template>"#
    );
    let mut form = layout_xml(&xml).unwrap();
    (form.pages.remove(0).items, form.warnings)
}

/// The black fills drawn, as a picture of the box at 4 pixels a point, read back.
fn read_back(items: &[Item], format: rxing::BarcodeFormat) -> Option<String> {
    let (w, h) = (800usize, 400usize);
    let mut luma = vec![255u8; w * h];
    for item in items {
        let Item::Fill { rect, color: [0.0, 0.0, 0.0] } = item else { continue };
        assert!(rect.x >= 50.0 && rect.y >= 50.0 && rect.right() <= 250.0 + 1e-6 && rect.bottom() <= 150.0 + 1e-6, "{rect:?} in the box");
        let px = |v: f64, from: f64| (((v - from) * 4.0).round().max(0.0)) as usize;
        for y in px(rect.y, 50.0)..px(rect.bottom(), 50.0).min(h) {
            for x in px(rect.x, 50.0)..px(rect.right(), 50.0).min(w) {
                luma[y * w + x] = 0;
            }
        }
    }
    let mut hints = rxing::DecodeHints::default();
    rxing::helpers::detect_in_luma_with_hints(luma, w as u32, h as u32, Some(format), &mut hints).ok().map(|r| r.getText().to_owned())
}

#[test]
fn barcode_fields_are_drawn_as_bars_that_read_back() {
    for (kind, format) in
        [("QRCode", rxing::BarcodeFormat::QR_CODE), ("pdf417", rxing::BarcodeFormat::PDF_417), ("dataMatrix", rxing::BarcodeFormat::DATA_MATRIX)]
    {
        let (items, warnings) = barcode(kind, "Brother Pdfly 4711");
        assert_eq!(read_back(&items, format).as_deref(), Some("Brother Pdfly 4711"), "{kind}: {warnings:?}");
        assert!(!warnings.iter().any(|w| w.contains("barcode")), "{kind}: {warnings:?}");
    }
    // A kind it doesn't draw shows the value as text, and says so.
    let (items, warnings) = barcode("code128A", "12345");
    assert!(items.iter().any(|i| matches!(i, Item::Text(_))) && !items.iter().any(|i| matches!(i, Item::Fill { .. })));
    assert!(warnings.iter().any(|w| w.contains("code128A")), "{warnings:?}");
}
