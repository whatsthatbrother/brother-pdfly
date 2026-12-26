//! The fonts of fields copied from another file (#7279). A field's `/DA` names its font in the form's
//! `/DR`, which each file has of its own: without the font under a name the destination's form knows, the
//! next value typed is drawn in Helvetica, or in whatever font that form calls by the same name.

use std::collections::{HashMap, HashSet};

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};

use super::Copier;
use crate::OrganizeError;

/// At most this many fields and widgets have their fonts carried.
const MAX_NODES: usize = 100_000;

fn form(doc: &Document) -> Option<Dict> {
    let catalog = doc.get(doc.root()?);
    doc.resolve(catalog.as_dict()?.get(b"AcroForm")?).as_dict().cloned()
}

/// The dictionary under `key` of `d`, and its object when it is one.
fn held(doc: &Document, d: &Dict, key: &[u8]) -> (Option<ObjRef>, Dict) {
    let Some(o) = d.get(key) else { return (None, Dict::new()) };
    (o.as_ref(), doc.resolve(o).as_dict().cloned().unwrap_or_default())
}

fn form_fonts(doc: &Document) -> Dict {
    form(doc).map(|f| held(doc, &held(doc, &f, b"DR").1, b"Font").1).unwrap_or_default()
}

/// Where the font's name is in the default appearance `da`, without its slash: what `Tf` selects last.
fn font_name(da: &[u8]) -> Option<std::ops::Range<usize>> {
    let mut words: Vec<std::ops::Range<usize>> = Vec::new();
    let mut from = 0;
    for part in da.split_inclusive(|b| b.is_ascii_whitespace()) {
        let word = part.trim_ascii_end();
        if !word.is_empty() {
            words.push(from..from + word.len());
        }
        from += part.len();
    }
    let tf = words.iter().rposition(|w| da.get(w.clone()) == Some(b"Tf"))?;
    let name = words.get(tf.checked_sub(2)?)?;
    let name = name.start + 1..name.end;
    (da.get(name.start - 1) == Some(&b'/') && !name.is_empty()).then_some(name)
}

/// Whether two fonts draw the same: the same dictionary, or one standard font described the same way.
fn same_font(doc: &Document, a: &Object, b: &Object) -> bool {
    let (a, b) = (doc.resolve(a), doc.resolve(b));
    let (Some(a), Some(b)) = (a.as_dict(), b.as_dict()) else { return false };
    let plain = |d: &Dict| !d.contains(b"FontDescriptor") && !d.contains(b"DescendantFonts") && !d.contains(b"ToUnicode");
    let encoding = |d: &Dict| d.get(b"Encoding").map(|e| doc.resolve(e).as_ref().clone());
    a == b
        || (plain(a)
            && plain(b)
            && a.name(b"BaseFont") == b.name(b"BaseFont")
            && a.name(b"Subtype") == b.name(b"Subtype")
            && encoding(a) == encoding(b))
}

/// Gives the destination's form the fonts the copied fields are written in, each under its own name or, where
/// that names another font there, a new one, which the fields then use.
pub(super) fn carry_field_fonts(dst: &mut Document, copier: &mut Copier<'_>) -> Result<(), OrganizeError> {
    let roots = copier.fields.clone();
    let Some(source) = form(copier.src).filter(|_| !roots.is_empty()) else { return Ok(()) };
    let theirs = form_fonts(copier.src);
    let default = source.get(b"DA").map(|d| copier.src.resolve(d)).and_then(|d| d.as_string().cloned());
    let mut ours = form_fonts(dst);
    // The name each of their fonts has here.
    let mut names: HashMap<Vec<u8>, Option<Vec<u8>>> = HashMap::new();
    let (mut seen, mut changed) = (HashSet::new(), false);
    let mut nodes: Vec<(ObjRef, bool)> = roots.iter().map(|r| (*r, true)).collect();
    while let Some((node, root)) = nodes.pop() {
        if seen.len() >= MAX_NODES || !seen.insert(node) {
            continue;
        }
        let Some(d) = dst.get(node).as_dict().cloned() else { continue };
        let kids = d.get(b"Kids").map(|k| dst.resolve(k)).and_then(|k| k.as_array().cloned()).unwrap_or_default();
        nodes.extend(kids.iter().filter_map(Object::as_ref).map(|k| (k, false)));
        let own = d.get(b"DA").map(|o| dst.resolve(o)).and_then(|o| o.as_string().cloned());
        // A field without a default appearance had its own form's.
        let inherited = own.is_none() && root;
        let Some(da) = own.or_else(|| default.clone().filter(|_| inherited)) else { continue };
        let Some(at) = font_name(&da.bytes) else { continue };
        let name = da.bytes.get(at.clone()).unwrap_or_default().to_vec();
        if !names.contains_key(&name) {
            let here = match theirs.get(&name) {
                Some(font) => {
                    let font = copier.copy_value(dst, font, None)?;
                    let mut free = name.clone();
                    let mut n = 1;
                    while ours.get(&free).is_some_and(|taken| !same_font(dst, taken, &font)) {
                        n += 1;
                        free = [&name[..], b"_", n.to_string().as_bytes()].concat();
                    }
                    if !ours.contains(&free) {
                        ours.set(free.clone(), font);
                        changed = true;
                    }
                    Some(free)
                }
                None => None,
            };
            names.insert(name.clone(), here);
        }
        let here = names.get(&name).cloned().flatten().unwrap_or_else(|| name.clone());
        if here != name || inherited {
            let mut bytes = da.bytes.clone();
            bytes.splice(at, here);
            dst.update_dict(node, |d| d.set(b"DA".to_vec(), Object::String(PdfString::literal(bytes))))?;
        }
    }
    if changed { set_form_fonts(dst, ours) } else { Ok(()) }
}

/// Writes the fonts of the form's `/DR`, each dictionary in the object that holds it.
fn set_form_fonts(dst: &mut Document, fonts: Dict) -> Result<(), OrganizeError> {
    let root = dst.root().ok_or(OrganizeError::NoPageTree)?;
    let catalog = dst.get(root).as_dict().cloned().ok_or(OrganizeError::NoPageTree)?;
    let (form_ref, mut form) = held(dst, &catalog, b"AcroForm");
    let (dr_ref, mut dr) = held(dst, &form, b"DR");
    if let Some(r) = held(dst, &dr, b"Font").0 {
        dst.set(r, fonts);
        return Ok(());
    }
    dr.set(b"Font".to_vec(), Object::Dict(fonts));
    if let Some(r) = dr_ref {
        dst.set(r, dr);
        return Ok(());
    }
    form.set(b"DR".to_vec(), Object::Dict(dr));
    match form_ref {
        Some(r) => dst.set(r, form),
        None => dst.update_dict(root, |c| c.set(b"AcroForm".to_vec(), Object::Dict(form)))?,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::font_name;

    #[test]
    fn the_font_of_a_default_appearance_is_what_tf_selects() {
        let name = |da: &[u8]| font_name(da).and_then(|at| da.get(at)).map(<[u8]>::to_vec);
        assert_eq!(name(b"/F1 18 Tf 0 g").as_deref(), Some(&b"F1"[..]));
        assert_eq!(name(b"0 g /A 1 Tf\n/Helv  0  Tf").as_deref(), Some(&b"Helv"[..]));
        for none in [&b""[..], b"Tf", b"0 Tf", b"F1 0 Tf", b"/ 0 Tf", b"/F1 0 g"] {
            assert_eq!(name(none), None);
        }
    }
}
