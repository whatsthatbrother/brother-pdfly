//! Taking the digital signatures out of a document (#3445), for a copy that is no longer signed.

use pdfcraft_cos::{CosError, Document, Object};

use super::listing::{is_document_timestamp, sig_fields};

/// Clears every signature: each signature field stays, empty, to be signed again, with its other keys; what
/// drew the signature goes. The certification and usage rights (`/Perms`), the signatures' validation data
/// (`/DSS`) and the mark that the form is signed go too, and a document timestamp's field is taken off its
/// page. The pages and every other value stay. Returns how many signatures were cleared.
pub fn clear_signatures(doc: &mut Document) -> Result<usize, CosError> {
    let mut cleared = 0;
    for field in sig_fields(doc) {
        let Some(value) = field.dict.get(b"V").map(|v| doc.resolve(v)) else { continue };
        let Some(r) = field.r.filter(|_| value.as_dict().is_some()) else { continue };
        let timestamp = is_document_timestamp(&value);
        cleared += 1;
        let widgets = field.widgets.iter().filter_map(|(r, _)| *r);
        for held in widgets.chain([r]) {
            doc.update_dict(held, |d| {
                d.remove(b"V");
                d.remove(b"AP");
                d.remove(b"AS");
                if timestamp {
                    // Hidden: it never showed, and nobody signs it by hand.
                    d.set(b"F".to_vec(), Object::Int(d.int(b"F").unwrap_or(0) | 2));
                }
            })?;
        }
    }
    if cleared == 0 {
        return Ok(0);
    }
    let Some(root) = doc.root() else { return Ok(cleared) };
    let form = doc.get(root).as_dict().and_then(|c| c.get(b"AcroForm").cloned());
    match form {
        Some(Object::Ref(r)) => doc.update_dict(r, |f| {
            f.remove(b"SigFlags");
        })?,
        Some(Object::Dict(mut f)) => {
            f.remove(b"SigFlags");
            doc.update_dict(root, |c| c.set(b"AcroForm".to_vec(), Object::Dict(f)))?;
        }
        _ => {}
    }
    doc.update_dict(root, |c| {
        c.remove(b"Perms");
        c.remove(b"DSS");
    })?;
    Ok(cleared)
}
