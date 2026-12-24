//! Brother Pdfly patch: letters a substitute font lacks (upstream reports #2908, #3604).
//!
//! Text in a font the file doesn't embed is drawn from the standard 14 faces, which have no Greek
//! and no Cyrillic: such letters left blank space and nothing said so. The host can name a face to
//! take them from, letter by letter.

use hayro_interpret::font::OutlineGlyph;
use hayro_interpret::hayro_cmap::BfString;
use kurbo::{Affine, BezPath, Shape};
use std::sync::OnceLock;

/// The outline of a letter, 1000 units to the em with y up, and how far it advances.
pub type SpareLetter = fn(char) -> Option<(BezPath, f32)>;

static SPARE: OnceLock<SpareLetter> = OnceLock::new();

/// Take the letters substitute fonts lack from `letters`. The first call counts.
pub fn set_spare_letters(letters: SpareLetter) {
    if SPARE.set(letters).is_ok() {
        // Where the file gives no widths either, they come from the same face.
        hayro_interpret::font::set_spare_widths(|letter| spare(letter).map(|(_, advance)| advance));
    }
}

/// The spare for a Latin, Greek or Cyrillic letter; `None` for any other character.
fn spare(letter: char) -> Option<(BezPath, f32)> {
    // The glyph list reads the names `Omega` and `Delta` as the ohm and increment signs.
    let letter = match letter {
        '\u{2126}' => '\u{3A9}',
        '\u{2206}' => '\u{394}',
        other => other,
    };
    if !letter.is_alphabetic() || !matches!(u32::from(letter), 0xC0..=0x52F | 0x1E00..=0x1FFF) {
        return None;
    }
    SPARE.get()?(letter)
}

/// What to draw for `glyph`, whose own outline `own` is empty: the spare letter, narrowed to the
/// width the file gives it. `None` for a font with a program of its own (its blank letters are
/// meant: scanned pages carry text so), and for a character that isn't a letter.
pub(crate) fn for_blank(glyph: &OutlineGlyph, own: &BezPath) -> Option<BezPath> {
    if !own.elements().is_empty() || glyph.font_data().is_some() {
        return None;
    }
    let Some(BfString::Char(letter)) = glyph.as_unicode() else {
        return None;
    };
    let (outline, advance) = spare(letter)?;
    let given = glyph.advance_width().filter(|w| w.is_finite() && *w > 0.0);
    let narrowed = given.map_or(1.0, |w| f64::from(w / advance.max(1.0)).clamp(0.5, 1.0));
    let fitted = Affine::scale_non_uniform(narrowed, 1.0) * outline;
    fitted.bounding_box().is_finite().then_some(fitted)
}
