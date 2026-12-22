//! Brother Pdfly patch: small upright text drawn for the screen stands on the pixel grid.
//!
//! At 72 to 144 dpi a letter's baseline and the top of its small letters fall between two rows of pixels, so both
//! rows come out grey and the text looks blurred. A render made inside [`with_screen_text`] moves the baseline of a
//! small, upright, filled glyph to the nearest pixel edge and stretches the glyph about it, so its font's x-height is
//! a whole number of pixels. Nothing moves or changes along the line: letter spacing and line lengths stay the
//! document's. Print, export and text recognition do not opt in, so they keep the exact outlines.

use kurbo::{Affine, BezPath, Shape};
use std::cell::Cell;
use std::collections::HashMap;

/// The sizes of an em, in pixels, that are fitted: below, letters are a few pixels of grey either way; above, the
/// blur is a small part of a letter and a stretch would show.
const FITTED_EM: std::ops::RangeInclusive<f64> = 7.0..=40.0;
/// The most an x-height is stretched or shrunk by.
const MAX_STRETCH: f64 = 0.12;

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// Runs `render` with small text fitted to the pixel grid, on this thread.
pub fn with_screen_text<T>(render: impl FnOnce() -> T) -> T {
    /// Puts the setting back, also when `render` panics.
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            ON.set(self.0);
        }
    }
    let _restore = Restore(ON.replace(true));
    render()
}

/// The x-heights of the fonts met so far, in glyph units (1000 to the em), by font cache key.
pub(crate) type XHeights = HashMap<u128, f64>;

/// Whether renders on this thread fit small text.
pub(crate) fn on() -> bool {
    ON.get()
}

/// Notes the x-height of `font` when `text` is a letter with a flat top and no ascender.
pub(crate) fn learn(heights: &mut XHeights, font: u128, text: Option<char>, outline: &BezPath) {
    if !matches!(text, Some('x' | 'z' | 'v' | 'w' | 'u')) || heights.contains_key(&font) {
        return;
    }
    let bounds = outline.bounding_box();
    if bounds.y1.is_finite() && (250.0..=750.0).contains(&bounds.y1) {
        heights.insert(font, bounds.y1);
    }
}

/// The transform that draws a glyph fitted to the pixel rows, `None` when it is to be drawn as it is: turned or
/// slanted lines, text outside [`FITTED_EM`], and text that is not a plain scale.
pub(crate) fn fitted(transform: Affine, x_height: Option<f64>) -> Option<Affine> {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    let em = d.abs() * 1000.0;
    // An oblique style is a shear along the line (`c`), which leaves the rows level; a turned line has `b`.
    if !(a.is_finite() && d.is_finite() && f.is_finite()) || b.abs() > 1e-9 || c.abs() > d.abs() || a <= 0.0 || !FITTED_EM.contains(&em) {
        return None;
    }
    let stretch = x_height.map_or(1.0, |height| {
        let pixels = height * d.abs();
        let whole = pixels.round().max(1.0) / pixels;
        if (whole - 1.0).abs() <= MAX_STRETCH { whole } else { 1.0 }
    });
    Some(Affine::new([a, b, c, d * stretch, e, f.round()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glyph(scale: f64, y: f64) -> Affine {
        Affine::new([scale, 0.0, 0.0, -scale, 10.3, y])
    }

    #[test]
    fn a_small_line_stands_on_a_pixel_row_and_keeps_its_place_along_the_line() {
        let drawn = glyph(0.0146, 100.4);
        let [a, _, _, d, e, f] = fitted(drawn, Some(500.0)).expect("small upright text is fitted").as_coeffs();
        assert_eq!((a, e), (drawn.as_coeffs()[0], drawn.as_coeffs()[4]), "nothing moves along the line");
        assert!(f.fract().abs() < 1e-9 && (f - 100.4).abs() <= 0.5);
        let tall = 500.0 * d.abs();
        assert!((tall - tall.round()).abs() < 1e-6, "the x-height is whole pixels, not {tall}");
    }

    #[test]
    fn turned_large_and_tiny_text_keeps_its_exact_outline() {
        assert!(fitted(Affine::rotate(0.2) * glyph(0.0146, 100.4), Some(500.0)).is_none());
        assert!(fitted(glyph(0.2, 100.4), Some(500.0)).is_none());
        assert!(fitted(glyph(0.003, 100.4), Some(500.0)).is_none());
    }

    #[test]
    fn the_setting_ends_with_the_render() {
        assert!(!on());
        assert!(with_screen_text(on));
        assert!(std::panic::catch_unwind(|| with_screen_text(|| panic!("a failed render"))).is_err());
        assert!(!on());
    }
}
