//! Comments and form fields on layers that are off (`/OC` in an annotation, ISO 32000-2 §12.5.2):
//! the interpreter asks the layers for page content and form XObjects but not for annotations, so
//! what a drawing program puts on a layer as an annotation stayed on the page (upstream #2986).

use std::collections::HashSet;
use std::sync::Arc;

use craft_pdf::interpret::InterpreterSettings;
use craft_pdf::syntax::Pdf;
use craft_pdf::syntax::object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier};

/// Most entries of a page's `/Annots` looked at.
const MAX_ANNOTS: usize = 100_000;

/// `settings` with the annotations of `page` hidden whose layer is off, as `settings` shows the
/// layers; `None` when there are none, as on almost every page. What a viewer already shows or hides
/// itself stays so. A visibility expression (`/VE`) and the View event's auto state are not read:
/// the annotation then shows unless its groups are off.
pub(super) fn hide(pdf: &Pdf, page: usize, settings: &InterpreterSettings) -> Option<InterpreterSettings> {
    let pages = pdf.pages();
    let annots = pages.get(page)?.raw().get::<Array<'_>>("Annots")?;
    let xref = pdf.xref();
    let mut off: Option<HashSet<ObjectIdentifier>> = None;
    let mut hidden: Vec<(i32, i32, bool)> = Vec::new();
    for item in annots.raw_iter().take(MAX_ANNOTS) {
        let MaybeRef::Ref(r) = item else { continue };
        let id: ObjectIdentifier = r.into();
        let Some(annot) = xref.get::<Dict<'_>>(id).filter(|a| a.contains_key("OC")) else { continue };
        let off = off.get_or_insert_with(|| layers_off(pdf, settings));
        if !off.is_empty() && !shows(&annot, off) {
            hidden.push((id.obj_number, id.gen_number, false));
        }
    }
    if hidden.is_empty() {
        return None;
    }
    // The first entry for an annotation decides: the viewer's own come before.
    let overrides = settings.annotation_overrides.iter().copied().chain(hidden).collect();
    Some(InterpreterSettings { annotation_overrides: Arc::new(overrides), ..settings.clone() })
}

/// The layers that are off: as the default configuration has them, then as the viewer does.
fn layers_off(pdf: &Pdf, settings: &InterpreterSettings) -> HashSet<ObjectIdentifier> {
    let mut off = HashSet::new();
    let xref = pdf.xref();
    let catalog = xref.get::<Dict<'_>>(xref.root_id());
    if let Some(props) = catalog.and_then(|c| c.get::<Dict<'_>>("OCProperties"))
        && let Some(config) = props.get::<Dict<'_>>("D")
    {
        let ids = |list: Option<Array<'_>>| -> Vec<ObjectIdentifier> {
            list.map(|l| l.raw_iter().filter_map(|o| if let MaybeRef::Ref(r) = o { Some(r.into()) } else { None }).collect()).unwrap_or_default()
        };
        if config.get::<Name<'_>>("BaseState").as_deref() == Some(b"OFF") {
            off.extend(ids(props.get("OCGs")));
        }
        for id in ids(config.get("ON")) {
            off.remove(&id);
        }
        off.extend(ids(config.get("OFF")));
    }
    for (number, generation, shown) in settings.ocg_overrides.iter() {
        let id = ObjectIdentifier::new(*number, *generation);
        if *shown {
            off.remove(&id);
        } else {
            off.insert(id);
        }
    }
    off
}

/// Whether the annotation's `/OC`, a layer or a membership in several, lets it show.
fn shows(annot: &Dict<'_>, off: &HashSet<ObjectIdentifier>) -> bool {
    let membership = annot.get::<Dict<'_>>("OC").filter(|d| d.get::<Name<'_>>("Type").as_deref() == Some(b"OCMD"));
    let Some(membership) = membership else {
        return annot.get_ref("OC").is_none_or(|r| !off.contains(&r.into()));
    };
    if membership.contains_key("VE") {
        return true;
    }
    let groups: Vec<ObjectIdentifier> = match membership.get_ref("OCGs") {
        Some(r) if membership.get::<Array<'_>>("OCGs").is_none() => vec![r.into()],
        _ => membership
            .get::<Array<'_>>("OCGs")
            .map(|l| l.raw_iter().filter_map(|o: MaybeRef<Object<'_>>| if let MaybeRef::Ref(r) = o { Some(r.into()) } else { None }).collect())
            .unwrap_or_default(),
    };
    if groups.is_empty() {
        return true;
    }
    let is_off = |g: &ObjectIdentifier| off.contains(g);
    match membership.get::<Name<'_>>("P").as_deref() {
        Some(b"AllOn") => !groups.iter().any(is_off),
        Some(b"AnyOff") => groups.iter().any(is_off),
        Some(b"AllOff") => groups.iter().all(is_off),
        _ => !groups.iter().all(is_off),
    }
}
