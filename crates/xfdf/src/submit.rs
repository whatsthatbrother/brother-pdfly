//! The entries of a form as a submit-form action sends them (ISO 32000-2 §12.7.6.2).

use pdfcraft_cos::Document;
use pdfcraft_forms::{Field, FieldKind, Submission, SubmitFormat, flags};

use crate::DataError;

/// What a form sends: the body, and the entries in it as the reader is shown them.
#[derive(Clone, Debug, PartialEq)]
pub struct FormData {
    pub mime: &'static str,
    /// The ending of a file that holds it.
    pub extension: &'static str,
    /// Empty for the whole document, which the caller writes.
    pub body: Vec<u8>,
    /// Each field sent, by its full name, and its value: a password's as stars.
    pub entries: Vec<(String, String)>,
}

/// The entries of `doc` that `action` asks for. `file` is the document's name, told to the server unless the action
/// leaves it out. The caller has checked [`Submission::missing`].
pub fn form_data(doc: &Document, action: &Submission, file: &str) -> Result<FormData, DataError> {
    let all = pdfcraft_forms::fields(doc);
    let format = action.format();
    let sent = if format == SubmitFormat::Pdf { Vec::new() } else { action.sent(&all) };
    let entries = sent.iter().map(|f| (f.name.clone(), shown(f))).collect();
    let file = (!action.has(Submission::NO_FILE_NAME)).then_some(file);
    let (mime, extension, body) = match format {
        SubmitFormat::Html => ("application/x-www-form-urlencoded", "txt", web_form(&sent).into_bytes()),
        SubmitFormat::Fdf => ("application/vnd.fdf", "fdf", crate::fdf::fdf_of(doc, action.has(Submission::COMMENTS), Some(&sent), file)?),
        SubmitFormat::Xfdf => ("application/vnd.adobe.xfdf", "xfdf", crate::xfdf::xfdf_of(doc, false, Some(&sent), file).into_bytes()),
        SubmitFormat::Pdf => ("application/pdf", "pdf", Vec::new()),
    };
    Ok(FormData { mime, extension, body, entries })
}

/// A field's values as a web form sends them: a box that is off as Off, a list's choices one by one.
fn values(f: &Field) -> Vec<String> {
    let values = f.export_values();
    if !values.is_empty() {
        return values;
    }
    vec![if matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio) { "Off".into() } else { String::new() }]
}

fn shown(f: &Field) -> String {
    let value = values(f).join(", ");
    if f.has(flags::PASSWORD) && f.kind == FieldKind::Text { "*".repeat(value.chars().count().min(12)) } else { value }
}

/// `name=value` pairs as `application/x-www-form-urlencoded`, in UTF-8.
fn web_form(fields: &[&Field]) -> String {
    let mut out = String::new();
    for f in fields {
        for value in values(f) {
            if !out.is_empty() {
                out.push('&');
            }
            encode(&f.name, &mut out);
            out.push('=');
            // A line of a form ends as on the web, whichever way the document writes it.
            encode(&value.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n"), &mut out);
        }
    }
    out
}

fn encode(text: &str, out: &mut String) {
    use std::fmt::Write as _;
    for b in text.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => out.push(char::from(b)),
            b' ' => out.push('+'),
            _ => {
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
}
