//! Overprint in PDF/X files (#5323): an ink over others leaves the ones it says nothing of.

use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest, Tile};
use std::sync::Arc;

/// A 100 by 100 page: black at 60 % on the left half, then over the middle a spot red with `state` in force,
/// and at the bottom a square of plain RGB. `intent` is what the output intent says the file is.
fn page(state: &str, intent: &str) -> Vec<u8> {
    let content = "0 0 0 .6 k 0 0 50 100 re f /G gs /Red cs 1 scn 25 20 50 60 re f 1 0 0 rg 0 0 10 10 re f";
    let objects = [
        format!("<< /Type /Catalog /Pages 2 0 R /OutputIntents [<< /Type /OutputIntent /S /{intent} /OutputConditionIdentifier (X) >>] >>"),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 100 100] >>".into(),
        format!(
            "<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /ExtGState << /G << {state} >> >> /ColorSpace << /Red [/Separation /Red032 /DeviceCMYK 5 0 R] >> >> >>"
        ),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
        "<< /FunctionType 2 /Domain [0 1] /C0 [0 0 0 0] /C1 [0 .9 .7 0] /N 1 >>".into(),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{body}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
    offsets.iter().for_each(|at| out.extend(format!("{at:010} 00000 n \n").bytes()));
    out.extend(format!("trailer << /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes());
    out
}

fn drawn(bytes: Vec<u8>, tile: Option<Tile>) -> impl Fn(u32, u32) -> [u8; 3] {
    let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig::default());
    let image = renderer.render(RenderRequest { page: 0, scale: 1.0, tile, ..Default::default() });
    assert!(image.error.is_none(), "{:?}", image.error);
    move |x, y| {
        let at = ((y * image.width + x) * 4) as usize;
        [image.rgba[at], image.rgba[at + 1], image.rgba[at + 2]]
    }
}

#[test]
fn a_spot_ink_printed_over_black_leaves_the_black() {
    let plain = drawn(page("/OP false", "GTS_PDFX"), None);
    let over = drawn(page("/OP true /op true /OPM 1", "GTS_PDFX"), None);
    let sum = |p: [u8; 3]| p.iter().map(|c| u32::from(*c)).sum::<u32>();
    assert_eq!(plain(40, 50), plain(60, 50), "without overprint the red hides the black");
    assert!(sum(over(40, 50)) + 100 < sum(plain(40, 50)), "{:?} over {:?}", over(40, 50), plain(40, 50));
    assert!(over(40, 50)[0] > over(40, 50)[1], "still red: {:?}", over(40, 50));
    // What overprint doesn't touch is as it was: the black alone, the red on paper, the RGB square, the paper.
    for (x, y) in [(10, 50), (60, 50), (5, 95), (90, 50)] {
        assert_eq!(over(x, y), plain(x, y), "at {x},{y}");
    }
    // A tile draws the same as the page.
    let tile = drawn(page("/OP true /op true /OPM 1", "GTS_PDFX"), Some(Tile { x: 30, y: 40, w: 20, h: 20 }));
    assert_eq!(tile(10, 10), over(40, 50));
    // Only PDF/X files are drawn so.
    let other = drawn(page("/OP true /op true /OPM 1", "GTS_PDFA1"), None);
    assert_eq!(other(40, 50), plain(40, 50));
}
