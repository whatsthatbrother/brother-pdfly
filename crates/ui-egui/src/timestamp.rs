//! The timestamp server of Preferences ▸ Fill & Sign: a digital signature takes its timestamp
//! from it (PAdES B-T), and Add document timestamp stamps the file with it. The web app has none.

/// Whether `url` can name a timestamp server.
pub(crate) fn server_ok(url: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    return pdfcraft_tsa::check_url(url).is_ok();
    #[cfg(target_arch = "wasm32")]
    {
        let _ = url;
        false
    }
}

/// A timestamp server asked over HTTP ([`pdfcraft_tsa`]).
#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct HttpTsa(pub String);

#[cfg(not(target_arch = "wasm32"))]
impl pdfcraft_engine::sign::TimestampAuthority for HttpTsa {
    fn timestamp(&self, request: &[u8]) -> Result<Vec<u8>, pdfcraft_engine::sign::SignError> {
        pdfcraft_tsa::ask(&self.0, request).map_err(pdfcraft_engine::sign::SignError::Pdf)
    }
}
