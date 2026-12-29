//! Submitting a form: what would be sent, and where. Nothing is sent here, and nothing is sent without the reader's yes.

use std::sync::Arc;

use pdfcraft_forms::{Submission, SubmitFormat};

use crate::doc_state::guard;
use crate::{DocId, EditError, Session, links};

/// The most a form puts into a web address: servers refuse longer ones.
const MAX_ADDRESS: usize = 8 * 1024;

/// A form ready to be sent, exactly as the reader is shown it.
#[derive(Clone, Debug, PartialEq)]
pub struct PreparedForm {
    /// Where it goes: a web or an email address, with the entries in it when the form asks for that.
    pub url: String,
    pub format: SubmitFormat,
    /// Whether the entries are in the address, with nothing sent beside it.
    pub in_address: bool,
    pub mime: &'static str,
    /// The ending of a file that holds the data.
    pub extension: &'static str,
    pub body: Arc<Vec<u8>>,
    /// Each entry's field and value, a password's as stars. Empty when the whole document goes.
    pub entries: Vec<(String, String)>,
    /// The document's comments go along.
    pub comments: bool,
}

impl PreparedForm {
    /// The address without the entries put into it.
    pub fn address(&self) -> &str {
        if self.in_address { self.url.split('?').next().unwrap_or_default() } else { &self.url }
    }

    /// The bytes that carry the entries, wherever they go.
    pub fn data(&self) -> &[u8] {
        if self.in_address { self.url.split_once('?').map_or(&[][..], |(_, q)| q.as_bytes()) } else { &self.body }
    }
}

impl Session {
    /// What `action` would send from document `id`. An address a document may not open, and a form with an empty
    /// required field, are errors.
    pub fn prepare_form(&self, id: DocId, action: &Submission) -> Result<PreparedForm, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let mut url = links::document_url(&action.url).map_err(|e| EditError::Invalid(format!("the form can't be sent: {e}")))?;
        let missing = action.missing(&doc.form);
        if !missing.is_empty() {
            let more = if missing.len() > 5 { ", …" } else { "" };
            let names = missing.iter().take(5).map(String::as_str).collect::<Vec<_>>().join(", ");
            return Err(EditError::Invalid(format!("fill in the required fields before you send the form: {names}{more}")));
        }
        let data = {
            let opened;
            let cos = match doc.editor.as_ref() {
                Some(e) => &e.cos,
                None => {
                    opened = pdfcraft_cos::Document::open_with_password(doc.bytes.clone(), doc.password.as_deref())
                        .map_err(|e| EditError::Write(e.to_string()))?;
                    &opened
                }
            };
            guard(|| pdfcraft_xfdf::form_data(cos, action, &doc.name)).map_err(EditError::Write)?.map_err(|e| EditError::Write(e.to_string()))?
        };
        let format = action.format();
        // An email's data goes in a file, never in its address.
        let in_address = action.in_address() && !url.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("mailto:"));
        let mut body = if format == SubmitFormat::Pdf { self.save_bytes(id)? } else { Arc::new(data.body) };
        if in_address {
            let mut address = url::Url::parse(&url).map_err(|e| EditError::Invalid(e.to_string()))?;
            address.set_query(std::str::from_utf8(&body).ok());
            url = address.to_string();
            if url.len() > MAX_ADDRESS {
                return Err(EditError::Invalid("the form can't be sent: its entries are too long for the web address it puts them in".into()));
            }
            body = Arc::default();
        }
        let comments = format == SubmitFormat::Fdf && action.has(Submission::COMMENTS);
        Ok(PreparedForm { url, format, in_address, mime: data.mime, extension: data.extension, body, entries: data.entries, comments })
    }
}
