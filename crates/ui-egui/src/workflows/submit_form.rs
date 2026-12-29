//! The one request that sends a form, made after the reader's yes ([`super::submit_ui`]). Nothing is kept between two of
//! them: no cookies, and no redirect is followed, since that would send the entries, or tell of them, somewhere the reader
//! wasn't asked about.

use std::io::Read as _;
use std::time::Duration;

use pdfcraft_engine::PreparedForm;

use super::submit_ui::Answer;

/// The most of a server's answer that is read.
const MAX_ANSWER_BYTES: u64 = 256 * 1024;

/// Sends `form` once and waits for the answer. An error may come after the form arrived.
pub(crate) fn send(form: &PreparedForm) -> Result<Answer, String> {
    let agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
        .proxy(craft::update::proxy::pick())
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(180)))
        .http_status_as_error(false)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(pdfcraft_brand::SLUG)
        .build()
        .new_agent();
    let sent = if form.in_address {
        agent.get(&form.url).call()
    } else {
        agent.post(&form.url).header("Content-Type", form.mime).send(form.body.as_slice())
    };
    let mut response = sent.map_err(|e| match e {
        // Its message would repeat the address, which can hold the entries.
        ureq::Error::BadUri(_) => "the address isn't a web address".to_owned(),
        other => other.to_string(),
    })?;
    let header = |name: &str| response.headers().get(name).and_then(|v| v.to_str().ok()).map(str::to_owned);
    let location = header("location");
    let mime = header("content-type").unwrap_or_default().split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let status = response.status().as_u16();
    let mut body = Vec::new();
    // The status has said whether the form was taken; an answer cut short is shown as far as it goes.
    let _ = response.body_mut().as_reader().take(MAX_ANSWER_BYTES).read_to_end(&mut body);
    Ok(Answer { status, location, mime, body })
}
