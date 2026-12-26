//! A page as an SVG drawing (#2879): paths, shadings and text as outlines, pictures embedded.

use std::panic::{AssertUnwindSafe, catch_unwind};

use craft_pdf::interpret::InterpreterSettings;
use craft_pdf::syntax::Pdf;

/// `page` of `pdf` as one SVG document, one unit to a point, with no background: what the page leaves
/// empty stays see-through.
pub(crate) fn page_svg(pdf: &Pdf, page: usize, settings: &InterpreterSettings) -> Result<String, (String, bool)> {
    let drawn = catch_unwind(AssertUnwindSafe(|| {
        let pages = pdf.pages();
        let source = pages.get(page).ok_or_else(|| format!("page {} does not exist", page.saturating_add(1)))?;
        let (w, h) = source.render_dimensions();
        if !(w.is_finite() && h.is_finite()) || w < 0.5 || h < 0.5 {
            return Err(format!("page {} has an empty or invalid page box ({w}×{h} pt)", page.saturating_add(1)));
        }
        Ok(hayro_svg::convert(source, &hayro_svg::RenderCache::new(), settings, &hayro_svg::SvgRenderSettings::default()))
    }));
    match drawn {
        Ok(Ok(svg)) => Ok(svg),
        Ok(Err(e)) => Err((e, false)),
        Err(_) => Err((format!("page {} could not be drawn as SVG", page.saturating_add(1)), true)),
    }
}
