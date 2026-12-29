//! What a submit-form action asks for (ISO 32000-2 §12.7.6.2, Tables 239 and 240). Nothing is sent here: the caller asks
//! the reader first.

use pdfcraft_cos::{Dict, Document, Object, PdfString};

use crate::{Field, FieldKind, flags as field_flags};

/// How a form's entries are written for the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SubmitFormat {
    /// As a web page's own form.
    Html,
    Fdf,
    Xfdf,
    /// The whole document.
    Pdf,
}

impl SubmitFormat {
    pub const ALL: [SubmitFormat; 4] = [SubmitFormat::Html, SubmitFormat::Fdf, SubmitFormat::Xfdf, SubmitFormat::Pdf];

    pub fn label(self) -> &'static str {
        match self {
            SubmitFormat::Html => "Web form data (HTML)",
            SubmitFormat::Fdf => "Form data (FDF)",
            SubmitFormat::Xfdf => "Form data (XFDF)",
            SubmitFormat::Pdf => "The whole document (PDF)",
        }
    }

    /// Lowercase id (agents).
    pub fn id(self) -> &'static str {
        match self {
            SubmitFormat::Html => "html",
            SubmitFormat::Fdf => "fdf",
            SubmitFormat::Xfdf => "xfdf",
            SubmitFormat::Pdf => "pdf",
        }
    }

    pub fn from_id(id: &str) -> Option<SubmitFormat> {
        SubmitFormat::ALL.into_iter().find(|f| f.id() == id)
    }
}

/// A submit-form action: the address, the fields it names and its flags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Submission {
    pub url: String,
    /// The fields sent, or with [`Self::EXCLUDE`] those left out; a name stands for the fields under it too. None: all.
    pub fields: Vec<String>,
    /// `/Flags` as the action has them, those not read here included.
    pub flags: u32,
}

impl Submission {
    pub const EXCLUDE: u32 = 1;
    /// Fields without a value are sent too.
    pub const EMPTY: u32 = 1 << 1;
    pub const HTML: u32 = 1 << 2;
    /// The entries go into the address, for web form data.
    pub const GET: u32 = 1 << 3;
    pub const XFDF: u32 = 1 << 5;
    /// The comments go along, in FDF.
    pub const COMMENTS: u32 = 1 << 7;
    pub const PDF: u32 = 1 << 8;
    /// The document's file name is left out.
    pub const NO_FILE_NAME: u32 = 1 << 11;

    /// Entries sent to `url` as a web form's, which is what most servers take.
    pub fn web(url: impl Into<String>) -> Self {
        Self { url: url.into(), fields: Vec::new(), flags: Self::HTML }
    }

    pub fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    pub fn format(&self) -> SubmitFormat {
        if self.has(Self::PDF) {
            SubmitFormat::Pdf
        } else if self.has(Self::XFDF) {
            SubmitFormat::Xfdf
        } else if self.has(Self::HTML) {
            SubmitFormat::Html
        } else {
            SubmitFormat::Fdf
        }
    }

    pub fn set_format(&mut self, format: SubmitFormat) {
        self.flags &= !(Self::PDF | Self::XFDF | Self::HTML);
        self.flags |= match format {
            SubmitFormat::Html => Self::HTML,
            SubmitFormat::Fdf => 0,
            SubmitFormat::Xfdf => Self::XFDF,
            SubmitFormat::Pdf => Self::PDF,
        };
    }

    /// Whether the entries go into the address.
    pub fn in_address(&self) -> bool {
        self.has(Self::GET) && self.format() == SubmitFormat::Html
    }

    /// The fields of `all` this sends, in their order: neither buttons nor signatures, nor a field marked not to be
    /// exported.
    pub fn sent<'a>(&self, all: &'a [Field]) -> Vec<&'a Field> {
        all.iter().filter(|f| self.names(f) && !f.has(field_flags::NO_EXPORT) && (self.has(Self::EMPTY) || filled(f))).collect()
    }

    /// The names of the fields that must have a value before the form is sent, and have none (Table 227, Required).
    pub fn missing(&self, all: &[Field]) -> Vec<String> {
        let whole = self.format() == SubmitFormat::Pdf;
        all.iter().filter(|f| (whole && has_data(f) || self.names(f)) && f.has(field_flags::REQUIRED) && !filled(f)).map(|f| f.name.clone()).collect()
    }

    fn names(&self, f: &Field) -> bool {
        let listed = || self.fields.iter().any(|n| f.name.strip_prefix(n.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.')));
        has_data(f) && (self.fields.is_empty() || listed() != self.has(Self::EXCLUDE))
    }

    /// The action dictionary `d` read.
    pub(crate) fn read(doc: &Document, d: &Dict) -> Self {
        let text = |o: &Object| doc.resolve(o).as_string().map(|s| s.to_text());
        let url = d.get(b"F").and_then(|f| {
            let spec = doc.resolve(f);
            match spec.as_dict() {
                Some(spec) => spec.get(b"F").and_then(text),
                None => text(f),
            }
        });
        let flags = d.get(b"Flags").and_then(|f| doc.resolve(f).as_int()).and_then(|f| u32::try_from(f).ok()).unwrap_or(0);
        Self { url: url.unwrap_or_default(), fields: d.get(b"Fields").map(|f| crate::read::action_fields(doc, f)).unwrap_or_default(), flags }
    }

    /// Writes itself into the action dictionary `d`.
    pub(crate) fn write(&self, d: &mut Dict) {
        d.set(b"S".to_vec(), Object::name("SubmitForm"));
        let mut spec = Dict::new();
        spec.set(b"FS".to_vec(), Object::name("URL"));
        spec.set(b"F".to_vec(), PdfString::literal(self.url.as_bytes().to_vec()));
        d.set(b"F".to_vec(), Object::Dict(spec));
        if !self.fields.is_empty() {
            d.set(b"Fields".to_vec(), Object::Array(self.fields.iter().map(|n| Object::String(PdfString::text(n))).collect()));
        }
        d.set(b"Flags".to_vec(), Object::Int(i64::from(self.flags)));
    }
}

fn has_data(f: &Field) -> bool {
    !matches!(f.kind, FieldKind::PushButton | FieldKind::Signature) && f.barcode.is_none()
}

fn filled(f: &Field) -> bool {
    let off = matches!(f.kind, FieldKind::CheckBox | FieldKind::Radio);
    f.value.iter().any(|v| !v.is_empty() && !(off && v == "Off"))
}
