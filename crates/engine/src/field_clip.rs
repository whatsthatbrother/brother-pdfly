//! Form fields copied from one document into another (#2543).

use std::collections::BTreeSet;

use pdfcraft_cos::{Dict, ObjRef, Object};

use crate::{Document, EditError};

/// Fields copied from a document, each with the widgets picked (every one when none is named). Keeps the
/// document as it was, so the copy outlives it.
#[derive(Clone)]
pub struct FieldClip {
    source: pdfcraft_cos::Document,
    fields: Vec<(String, Vec<usize>)>,
}

impl PartialEq for FieldClip {
    fn eq(&self, other: &Self) -> bool {
        self.fields == other.fields && self.source.source_identity() == other.source.source_identity()
    }
}

impl std::fmt::Debug for FieldClip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FieldClip").field("fields", &self.fields).finish()
    }
}

impl FieldClip {
    /// How many fields a paste adds.
    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

impl Document {
    /// Copy of `fields` for [`Edit::PasteFieldsFrom`](crate::Edit::PasteFieldsFrom), in this document or another. Refused when the
    /// document doesn't allow copying, or a field or widget doesn't exist or is on no page.
    pub fn copy_fields(&self, fields: Vec<(String, Vec<usize>)>) -> Result<FieldClip, EditError> {
        self.check_copying()?;
        let editor = self.editor.as_ref().ok_or_else(|| EditError::ReadOnly("the document can't be read".into()))?;
        if fields.is_empty() {
            return Err(EditError::Invalid("no fields to copy".into()));
        }
        for (name, widgets) in &fields {
            let field = self.form.iter().find(|f| &f.name == name).ok_or_else(|| pdfcraft_forms::FormError::NoSuchField(name.clone()))?;
            let on_page = |i: &usize| field.widgets.get(*i).is_some_and(|w| w.page.is_some());
            if !widgets.iter().all(on_page) || !field.widgets.iter().any(|w| w.page.is_some()) {
                return Err(EditError::Invalid(format!("the field {name:?} is not on a page")));
            }
        }
        Ok(FieldClip { source: editor.cos.clone(), fields })
    }
}

/// Runs [`Edit::PasteFieldsFrom`](crate::Edit::PasteFieldsFrom): the pages the fields are on come into `doc` bare, with nothing but the copied
/// widgets, by the import that brings fonts, renames what clashes and keeps the source's other objects out; the
/// fields are pasted from there onto `page`, moved by `offset`, and those pages go again. A copy keeps its
/// name where it is free.
pub(crate) fn paste(doc: &mut pdfcraft_cos::Document, clip: &FieldClip, page: usize, offset: [f64; 2]) -> Result<(), EditError> {
    let all = pdfcraft_forms::fields(&clip.source);
    // The pages of the picked widgets, and each field's picked widgets as page and place among those pages.
    let mut picked: Vec<(String, Vec<(usize, ObjRef)>)> = Vec::new();
    let mut pages = BTreeSet::new();
    for (name, widgets) in &clip.fields {
        let field = all.iter().find(|f| &f.name == name).ok_or_else(|| pdfcraft_forms::FormError::NoSuchField(name.clone()))?;
        let chosen = field.widgets.iter().enumerate().filter(|(i, _)| widgets.is_empty() || widgets.contains(i));
        let on: Vec<(usize, ObjRef)> = chosen.filter_map(|(_, w)| Some((w.page?, w.obj))).collect();
        pages.extend(on.iter().map(|(p, _)| *p));
        picked.push((name.clone(), on));
    }
    let pages: Vec<usize> = pages.into_iter().collect();
    let keep: BTreeSet<ObjRef> = picked.iter().flat_map(|(_, on)| on.iter().map(|(_, r)| *r)).collect();
    let bare = bare_pages(&clip.source, &pages, &keep)?;
    let own = pdfcraft_organize::page_count(doc)?;
    if page >= own {
        return Err(EditError::Invalid(format!("page {} does not exist", page + 1)));
    }
    let before: BTreeSet<String> = pdfcraft_forms::fields(doc).into_iter().map(|f| f.name).collect();
    let brought = pdfcraft_organize::import_pages_with(doc, &bare, &pages, own, pdfcraft_organize::FieldConflicts::Rename)?;
    let arrived = |name: &str| brought.renamed_fields.iter().find(|(old, _)| old == name).map_or_else(|| name.to_string(), |(_, new)| new.clone());
    let mut pasted = Vec::new();
    for (name, _) in &picked {
        // Only the picked widgets came along, so all the field has now are the copy's.
        pasted.push((name.clone(), pdfcraft_forms::paste_field(doc, &arrived(name), &[], page, offset)?));
    }
    let made: BTreeSet<&String> = pasted.iter().map(|(_, n)| n).collect();
    let extra: Vec<String> = pdfcraft_forms::fields(doc).into_iter().map(|f| f.name).filter(|n| !before.contains(n) && !made.contains(n)).collect();
    for name in extra {
        pdfcraft_forms::delete_field(doc, &name)?;
    }
    pdfcraft_organize::delete_pages(doc, &(own..own + pages.len()).collect::<Vec<_>>())?;
    for (name, made) in pasted {
        let taken: Vec<String> = pdfcraft_forms::fields(doc).into_iter().map(|f| f.name).filter(|n| *n != made).collect();
        let wanted = pdfcraft_forms::name_for_copy(&name, &taken);
        if wanted != made {
            let props = pdfcraft_forms::FieldProps { name: Some(wanted), ..Default::default() };
            pdfcraft_forms::set_props(doc, &made, &props)?;
        }
    }
    Ok(())
}

/// `source` with nothing on `pages` but the widgets of `keep`: their content, comments, links and actions
/// must not come along.
fn bare_pages(source: &pdfcraft_cos::Document, pages: &[usize], keep: &BTreeSet<ObjRef>) -> Result<pdfcraft_cos::Document, EditError> {
    let mut bare = source.clone();
    let listed = pdfcraft_model::pages(source);
    for p in pages.iter().filter_map(|p| listed.get(*p)) {
        let annots = p.dict.get(b"Annots").map(|a| source.resolve(a)).and_then(|a| a.as_array().cloned()).unwrap_or_default();
        let kept: Vec<Object> = annots.into_iter().filter(|a| matches!(a, Object::Ref(r) if keep.contains(r))).collect();
        bare.update_dict(p.obj, |d| {
            let page: Dict = [&b"Type"[..], b"Parent", b"MediaBox", b"CropBox", b"Rotate", b"UserUnit"]
                .iter()
                .filter_map(|k| Some((k.to_vec(), d.get(k)?.clone())))
                .collect();
            *d = page;
            d.set(b"Annots".to_vec(), Object::Array(kept));
        })
        .map_err(|e| EditError::Write(e.to_string()))?;
    }
    Ok(bare)
}
