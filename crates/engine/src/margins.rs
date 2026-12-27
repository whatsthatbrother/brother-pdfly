//! Pages ▸ Remove white margins: the crop box drawn in to what a page shows.

use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest};

use crate::{BoxSpec, Document, Edit, PageBox, guard};

/// Pixels per point the page is looked at in: a hairline still darkens one.
const SCALE: f32 = 2.0;
/// How far a channel is from white where something is drawn.
const INK: u8 = 12;
const MAX_PAGES: usize = 500;

/// The box of what differs from white in `rgba`, in whole pixels: left, top, right, bottom.
fn inked(rgba: &[u8], width: usize) -> Option<[usize; 4]> {
    let mut out: Option<[usize; 4]> = None;
    for (y, row) in rgba.chunks_exact(width.checked_mul(4)?.max(4)).enumerate() {
        // Premultiplied: what is clear shows the white paper.
        let dark = |[r, g, b, a]: &[u8; 4]| [r, g, b].iter().any(|c| (**c).saturating_add(255 - *a) < 255 - INK);
        let pixels = row.as_chunks::<4>().0;
        let (Some(x0), Some(x1)) = (pixels.iter().position(dark), pixels.iter().rposition(dark)) else { continue };
        let b = out.get_or_insert([x0, y, x1 + 1, y + 1]);
        *b = [b[0].min(x0), b[1], b[2].max(x1 + 1), y + 1];
    }
    out
}

impl Document {
    /// The edit that crops each of `pages` to what it shows, with `margin` points of white kept around it. A page that
    /// is blank, or has no more white than that, stays as it is; when none changes, why not.
    pub fn trim_margins(&self, pages: &[usize], margin: f64) -> Result<Edit, String> {
        if !margin.is_finite() || !(0.0..=1000.0).contains(&margin) {
            return Err("the margin must be between 0 and 1000 points".into());
        }
        if pages.len() > MAX_PAGES {
            return Err(format!("choose at most {MAX_PAGES} pages at a time"));
        }
        let config = RenderConfig { password: self.password.as_deref().map(std::sync::Arc::from), ..Default::default() };
        let mut renderer = PageRenderer::new(self.bytes.clone(), config);
        let mut edits = Vec::new();
        for &page in pages {
            let info = self.info.pages.get(page).ok_or("no such page")?;
            let out = guard(|| renderer.render(RenderRequest { page, scale: SCALE, ..Default::default() }))?;
            if let Some(e) = out.error {
                return Err(format!("page {} can't be looked at: {e}", page + 1));
            }
            let (w, h) = (f64::from(out.width).max(1.0), f64::from(out.height).max(1.0));
            let Some([x0, y0, x1, y1]) = inked(&out.rgba, out.width as usize) else { continue };
            // Points of the displayed page, whatever scale a very large one was drawn at.
            let (pw, ph) = (f64::from(info.width), f64::from(info.height));
            let at = |x: usize, y: usize| (x as f64 / w * pw, y as f64 / h * ph);
            let ((l, t), (r, b)) = (at(x0, y0), at(x1, y1));
            let (l, t, r, b) = ((l - margin).max(0.0), (t - margin).max(0.0), (r + margin).min(pw), (b + margin).min(ph));
            if l < 0.5 && t < 0.5 && r > pw - 0.5 && b > ph - 0.5 {
                continue;
            }
            let (p, q) = (info.view_to_user(l as f32, t as f32), info.view_to_user(r as f32, b as f32));
            let rect = [p[0].min(q[0]), p[1].min(q[1]), p[0].max(q[0]), p[1].max(q[1])].map(f64::from);
            edits.push(Edit::SetPageBox { pages: vec![page], which: PageBox::Crop, spec: BoxSpec::Rect(rect) });
        }
        if edits.is_empty() {
            return Err("these pages have no white margins to remove".into());
        }
        Ok(Edit::Batch { label: "Crop pages".into(), edits })
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_drawn_is_found_between_the_white_and_the_clear() {
        let mut page = vec![255_u8; 10 * 6 * 4];
        assert_eq!(super::inked(&page, 10), None, "white");
        page[0..4].copy_from_slice(&[0, 0, 0, 0]);
        assert_eq!(super::inked(&page, 10), None, "a clear pixel shows the paper");
        for (x, y) in [(2, 1), (7, 4)] {
            page[(y * 10 + x) * 4] = 0;
        }
        assert_eq!(super::inked(&page, 10), Some([2, 1, 8, 5]));
    }
}
