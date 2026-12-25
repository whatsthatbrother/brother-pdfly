//! Replacement text given on a structure element (`/ActualText`, ISO 32000-2 §14.9.4), such as the
//! corrected words of an OCR layer (upstream #3660). Marked content that carries its own replacement
//! is the interpreter's to report; here is the text of the elements that hold one marked-content
//! sequence of a page or a form.

use std::collections::{HashMap, HashSet};

use super::MarkScope;
use craft_pdf::syntax::Pdf;
use craft_pdf::syntax::object::{Array, Dict, MaybeRef, Name, Number, Object, ObjectIdentifier, Stream, String as PdfText};
use craft_pdf::syntax::page::Page;

/// Most nodes of the parent tree looked at, and how deep it is followed.
const MAX_NODES: usize = 100_000;
const MAX_DEPTH: usize = 32;
/// Most forms looked at for marked content of their own.
const MAX_FORMS: usize = 256;

/// The replacement text of the marked content of the page and of the forms it draws, by the stream that
/// numbers it and its number. Only an element whose whole content is one sequence has one here: the
/// words of a longer replacement can't be shared out.
pub(super) fn replacements(pdf: &Pdf, page: &Page<'_>) -> HashMap<(MarkScope, i32), Vec<u8>> {
    let mut out = HashMap::new();
    let xref = pdf.xref();
    let tree = xref.get::<Dict<'_>>(xref.root_id()).and_then(|c| c.get::<Dict<'_>>("StructTreeRoot")).and_then(|t| t.get::<Dict<'_>>("ParentTree"));
    let Some(tree) = tree else { return out };
    let mut forms = HashSet::new();
    if let Some(resources) = page.raw().get::<Dict<'_>>("Resources") {
        form_keys(&resources, &mut HashSet::new(), &mut forms);
    }
    let page_key = page.raw().get::<i32>("StructParents").map(|key| (MarkScope::Page, key));
    let mut left = MAX_NODES;
    for (scope, key) in page_key.into_iter().chain(forms.into_iter().map(|key| (MarkScope::Form(key), key))) {
        let Some(parents) = in_tree(&tree, key, 0, &mut left) else { continue };
        for (number, element) in parents.iter::<Object<'_>>().enumerate() {
            let (Object::Dict(element), Ok(number)) = (element, i32::try_from(number)) else { continue };
            if let Some(text) = element.get::<PdfText<'_>>("ActualText")
                && holds_only(&element, number, scope != MarkScope::Page)
            {
                out.insert((scope, number), text.as_bytes().to_vec());
            }
        }
    }
    out
}

/// The array the number tree `node` holds for `key`.
fn in_tree<'a>(node: &Dict<'a>, key: i32, depth: usize, left: &mut usize) -> Option<Array<'a>> {
    *left = left.checked_sub(1)?;
    if depth > MAX_DEPTH {
        return None;
    }
    if let Some(nums) = node.get::<Array<'a>>("Nums") {
        let mut items = nums.iter::<Object<'a>>();
        while let (Some(k), Some(v)) = (items.next(), items.next()) {
            *left = left.checked_sub(1)?;
            if matches!(&k, Object::Number(n) if as_int(n) == key) {
                return if let Object::Array(a) = v { Some(a) } else { None };
            }
        }
    }
    let within = |kid: &Dict<'a>| {
        kid.get::<Array<'a>>("Limits").is_none_or(|l| {
            let ends: Vec<i32> = l.iter::<Number>().map(|n| as_int(&n)).collect();
            !matches!(ends.as_slice(), [lo, hi] if key < *lo || key > *hi)
        })
    };
    let kids = node.get::<Array<'a>>("Kids")?;
    kids.iter::<Dict<'a>>().filter(within).find_map(|kid| in_tree(&kid, key, depth.saturating_add(1), left))
}

fn as_int(n: &Number) -> i32 {
    n.as_f64() as i32
}

/// Whether the marked content `number` is all the element holds: of a form (`/Stm`) when `in_form`, else
/// of the page.
fn holds_only(element: &Dict<'_>, number: i32, in_form: bool) -> bool {
    let is_it = |o: &Object<'_>| match o {
        Object::Number(n) => !in_form && as_int(n) == number,
        Object::Dict(d) => d.get::<i32>("MCID") == Some(number) && d.contains_key("Stm") == in_form,
        _ => false,
    };
    match element.get::<Object<'_>>("K") {
        Some(Object::Array(kids)) => {
            let mut kids = kids.iter::<Object<'_>>();
            kids.next().is_some_and(|k| is_it(&k)) && kids.next().is_none()
        }
        Some(kid) => is_it(&kid),
        None => false,
    }
}

/// Adds to `out` the `/StructParents` of the forms these resources name, and of those they draw.
fn form_keys(resources: &Dict<'_>, seen: &mut HashSet<ObjectIdentifier>, out: &mut HashSet<i32>) {
    let Some(xobjects) = resources.get::<Dict<'_>>("XObject") else { return };
    for (name, value) in xobjects.entries() {
        if seen.len() > MAX_FORMS || matches!(value, MaybeRef::Ref(r) if !seen.insert(r.into())) {
            continue;
        }
        let Some(form) = xobjects.get::<Stream<'_>>(&name) else { continue };
        let form = form.dict();
        if form.get::<Name<'_>>("Subtype").as_deref() != Some(b"Form") {
            continue;
        }
        out.extend(form.get::<i32>("StructParents"));
        if let Some(own) = form.get::<Dict<'_>>("Resources") {
            form_keys(&own, seen, out);
        }
    }
}
