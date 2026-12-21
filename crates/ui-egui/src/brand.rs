//! Brother Pdfly's mark: the app icon, drawn from `assets/app-icon/pdfcraft-small.svg` (original artwork,
//! MIT OR Apache-2.0). The picture comes from the framework's SVG source, which bounds the decode and
//! draws nothing for bytes it cannot read.

use craft::ui::contract::Show as _;
use craft::ui::display::{Picture, PictureSize};

pub(crate) const MARK: &[u8] = include_bytes!("../../../assets/app-icon/pdfcraft-small.svg");

/// The square Brother Pdfly mark at `size`.
pub(crate) fn mark(ui: &mut egui::Ui, size: PictureSize) {
    let _ = Picture::svg(pdfcraft_brand::NAME.to_string(), MARK).extent(size).show(ui);
}

pub(crate) const SUITE_MARK: &[u8] = include_bytes!("../../../assets/brand/workly-mark.svg");

/// The Brother Workly Office mark (four tiles, one per app) at the icon size, named for the suite.
pub(crate) fn suite_mark(ui: &mut egui::Ui) {
    let _ = Picture::svg(pdfcraft_brand::SUITE.to_string(), SUITE_MARK).extent(PictureSize::Icon).show(ui);
}
