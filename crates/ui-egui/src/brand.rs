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
