//! Two-dimensional barcodes for form fields: PDF417, QR Code and Data Matrix, as rows of modules for the caller to draw.
//! Standalone: no PDF in here.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

mod patterns;
mod pdf417;

/// More than any symbol holds (7089 digits, in the largest QR code).
const MAX_TEXT: usize = 7_100;

/// The kinds of barcode a field can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Symbology {
    QrCode,
    Pdf417,
    DataMatrix,
}

impl Symbology {
    pub const ALL: [Symbology; 3] = [Symbology::QrCode, Symbology::Pdf417, Symbology::DataMatrix];

    pub fn label(self) -> &'static str {
        match self {
            Symbology::QrCode => "QR Code",
            Symbology::Pdf417 => "PDF417",
            Symbology::DataMatrix => "Data Matrix",
        }
    }

    /// Snake-case id (agents).
    pub fn id(self) -> &'static str {
        match self {
            Symbology::QrCode => "qr",
            Symbology::Pdf417 => "pdf417",
            Symbology::DataMatrix => "data_matrix",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.id() == id)
    }
}

/// A barcode's modules.
#[derive(Clone, Debug, PartialEq)]
pub struct Symbol {
    /// From the top; every row as long, a dark module as true.
    pub rows: Vec<Vec<bool>>,
    /// How many modules' width each row is high.
    pub row_height: usize,
    /// The empty space around it, in modules, that a reader needs.
    pub quiet: usize,
}

impl Symbol {
    /// Width and height in modules, with the space around.
    pub fn size(&self) -> (usize, usize) {
        (self.rows.first().map_or(0, Vec::len) + 2 * self.quiet, self.rows.len() * self.row_height + 2 * self.quiet)
    }
}

/// The symbol that holds `text`, for a box `aspect` times as wide as it is high. `level` is the error correction: 0 to 3
/// for a QR code, 0 to 8 for PDF417, and Data Matrix has none to choose. `None` when no symbol holds that much, or for no
/// text.
pub fn encode(symbology: Symbology, text: &str, level: Option<u8>, aspect: f64) -> Option<Symbol> {
    if text.is_empty() || text.len() > MAX_TEXT {
        return None;
    }
    match symbology {
        Symbology::QrCode => {
            let level = match level {
                Some(0) => qrcodegen::QrCodeEcc::Low,
                None | Some(1) => qrcodegen::QrCodeEcc::Medium,
                Some(2) => qrcodegen::QrCodeEcc::Quartile,
                Some(_) => qrcodegen::QrCodeEcc::High,
            };
            let code = qrcodegen::QrCode::encode_text(text, level).ok()?;
            let rows = (0..code.size()).map(|y| (0..code.size()).map(|x| code.get_module(x, y)).collect()).collect();
            Some(Symbol { rows, row_height: 1, quiet: 4 })
        }
        Symbology::DataMatrix => {
            let sizes = datamatrix::SymbolList::default().enforce_square();
            let code = datamatrix::DataMatrix::encode_str(text, sizes).ok()?;
            let map = code.bitmap();
            let mut rows = vec![vec![false; map.width()]; map.height()];
            for (x, y) in map.pixels() {
                if let Some(module) = rows.get_mut(y).and_then(|row| row.get_mut(x)) {
                    *module = true;
                }
            }
            Some(Symbol { rows, row_height: 1, quiet: 2 })
        }
        Symbology::Pdf417 => Some(Symbol { rows: pdf417::encode(text, level, aspect)?, row_height: pdf417::ROW_HEIGHT, quiet: 2 }),
    }
}
