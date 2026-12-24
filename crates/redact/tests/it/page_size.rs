//! Which text a redaction area covers is worked out from the page's size as the model reads it; the page is
//! drawn by another reader of the same numbers. The two have to agree on the ones with no value.

use std::sync::Arc;

use pdfcraft_cos::Document;
use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest, device_pixels, effective_scale};

/// #6477
#[test]
fn numbers_past_any_value_give_one_page_size() {
    let long = format!("1{}", "0".repeat(400));
    for entries in [
        format!("/MediaBox [0 0 300 100] /UserUnit {long}"),
        format!("/MediaBox [0 0 {long} 100]"),
        format!("/MediaBox [0 0 300 100] /CropBox [0 0 {long}.5 50]"),
        format!("/MediaBox [0 0 300 100] /CropBox [-{long} 0 200 50]"),
        "/MediaBox [0 0 1e400 100]".to_owned(),
        "/MediaBox [0 0 +inf 100]".to_owned(),
        "/MediaBox [0 0 +Infinity 100]".to_owned(),
        "/MediaBox [0 0 300 100] /CropBox [-nan 0 200 50]".to_owned(),
        "/MediaBox [0 0 300 100] /UserUnit +nan".to_owned(),
        // Boxes that show nothing give way to the inherited ones too.
        "/MediaBox [0 0 300 100] /CropBox [400 400 500 500]".to_owned(),
        "/MediaBox [9 9 9 9]".to_owned(),
        // A number that has a value, but no area can be measured with it.
        format!("/MediaBox [0 0 1{} 100]", "0".repeat(308)),
    ] {
        let mut file = b"%PDF-1.7\n".to_vec();
        let page = format!("<< /Type /Page /Parent 2 0 R {entries} >>");
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 280 90] /CropBox [0 0 150 100] >>",
            page.as_str(),
        ];
        let offsets: Vec<usize> = (1..)
            .zip(objects)
            .map(|(n, object)| {
                let at = file.len();
                file.extend(format!("{n} 0 obj\n{object}\nendobj\n").bytes());
                at
            })
            .collect();
        let xref = file.len();
        file.extend_from_slice(b"xref\n0 4\n0000000000 65535 f \n");
        offsets.iter().for_each(|at| file.extend(format!("{at:010} 00000 n \n").bytes()));
        file.extend(format!("trailer << /Size 4 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").bytes());
        let doc = Document::open(Arc::new(file.clone())).unwrap();
        let (width, height) = pdfcraft_model::pages(&doc)[0].display_size(&doc);
        let (width, height) = (width as f32, height as f32);
        let image = PageRenderer::new(Arc::new(file), RenderConfig::default()).render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
        let scale = effective_scale(width, height, 1.0);
        let start: String = entries.chars().take(60).collect();
        assert!(image.error.is_none(), "{start}: {:?}", image.error);
        assert_eq!((image.width, image.height), (device_pixels(width, scale), device_pixels(height, scale)), "{start}");
    }
}
