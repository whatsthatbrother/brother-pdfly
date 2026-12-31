//! Asks a timestamp server for a timestamp (RFC 3161 over HTTP, RFC 3161 § 3.4).
//!
//! The request carries a hash of what is signed and a random number, nothing else: not the file,
//! its name or who signs it. It goes only to the server the person named, once, with no cookies,
//! and no redirect is followed, so it never reaches a server they didn't name. The answer is read
//! up to [`MAX_ANSWER`] bytes; whether it is a valid timestamp for this hash is checked by the
//! signing code, not here.

use std::io::Read as _;
use std::time::Duration;

/// The most of an answer that is read: a token with its certificate chain is a few KiB.
pub const MAX_ANSWER: u64 = 256 * 1024;
/// How long a server may take to answer.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Whether `url` can name a timestamp server: an `http` or `https` address with a host and no
/// user name or password in it (the answer is signed, so `http` is allowed, as most servers use it).
pub fn check_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    let rest =
        url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).ok_or("a timestamp server's address starts with http:// or https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if host.is_empty() {
        return Err("the timestamp server's address has no host".into());
    }
    if host.contains('@') {
        return Err("the timestamp server's address can't hold a user name or password".into());
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("the timestamp server's address can't hold spaces".into());
    }
    Ok(())
}

/// Sends the timestamp `request` (DER `TimeStampReq`) to `url` and returns the server's answer
/// (DER `TimeStampResp`).
pub fn ask(url: &str, request: &[u8]) -> Result<Vec<u8>, String> {
    check_url(url)?;
    let agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .proxy(craft::update::proxy::pick())
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(TIMEOUT))
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(pdfcraft_brand::SLUG)
        .build()
        .new_agent();
    let mut response = agent
        .post(url.trim())
        .header("Content-Type", "application/timestamp-query")
        .header("Accept", "application/timestamp-reply")
        .send(request)
        .map_err(|e| format!("the timestamp server couldn't be reached: {e}"))?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("the timestamp server answered with HTTP status {status}"));
    }
    let mut body = Vec::new();
    response
        .body_mut()
        .with_config()
        .limit(MAX_ANSWER + 1)
        .reader()
        .take(MAX_ANSWER + 1)
        .read_to_end(&mut body)
        .map_err(|e| format!("the timestamp server's answer couldn't be read: {e}"))?;
    if body.len() as u64 > MAX_ANSWER {
        return Err(format!("the timestamp server's answer is larger than {} KiB", MAX_ANSWER / 1024));
    }
    if body.is_empty() {
        return Err("the timestamp server sent an empty answer".into());
    }
    Ok(body)
}
