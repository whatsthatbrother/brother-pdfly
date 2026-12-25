//! Viewer parser policy and error mapping; independent from a generic importer's defaults.

use std::sync::Arc;

use craft_pdf::syntax::{DecryptionError, LoadPdfError, Pdf};

use crate::OpenError;

/// The most pixels a picture may have, the renderer's own bound.
const MAX_IMAGE_PIXELS: u64 = 1 << 29;

fn open_options() -> craft_pdf::OpenOptions {
    // The existing viewer accepts an already-loaded input without a fixed byte cap.
    // File/link entry points keep their own policies; stream decoding remains bounded.
    // A scan of one bit a pixel may have more pixels than the reader's own bound (#4071): what a picture takes in
    // memory is counted where it is decoded.
    let decode_limits = craft_pdf::syntax::DecodeLimits::default().with_max_image_pixels(MAX_IMAGE_PIXELS);
    craft_pdf::OpenOptions { max_input_bytes: usize::MAX, decode_limits }
}

pub(crate) fn open(bytes: Arc<Vec<u8>>, password: Option<&str>) -> Result<Pdf, OpenError> {
    craft_pdf::open_with_options(bytes, password, &open_options()).map_err(|error| match error {
        craft_pdf::OpenError::Load(LoadPdfError::Decryption(DecryptionError::PasswordProtected)) => {
            if password.is_some() {
                OpenError::WrongPassword
            } else {
                OpenError::NeedsPassword
            }
        }
        craft_pdf::OpenError::Load(LoadPdfError::Decryption(other)) => OpenError::Unsupported(format!("encryption not supported: {other:?}")),
        craft_pdf::OpenError::Load(LoadPdfError::Invalid) => OpenError::Invalid("no readable page tree or cross-reference data was found".into()),
        craft_pdf::OpenError::BackendPanic => OpenError::Invalid("the parser crashed".into()),
        other => OpenError::Invalid(other.to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewer_policy_does_not_inherit_the_small_importer_input_limit() {
        let size = (1usize << 30) + 1;
        assert!(craft_pdf::check_input_size(size).is_err());
        assert!(craft_pdf::check_input_size_with(size, &open_options()).is_ok());
    }
}
