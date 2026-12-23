//! Which layers (optional content groups, ISO 32000-2 §8.11) are off as a document opens.

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

fn sub(doc: &Document, d: &Dict, key: &[u8]) -> Option<Dict> {
    d.get(key).and_then(|o| doc.resolve(o).as_dict().cloned())
}

/// `o` with references followed, a reference to a reference too, as a viewer follows them.
fn resolve_chain(doc: &Document, o: &Object) -> std::sync::Arc<Object> {
    let mut o = doc.resolve(o);
    for _ in 0..16 {
        if !matches!(*o, Object::Ref(_)) {
            break;
        }
        o = doc.resolve(&o);
    }
    o
}

/// The layers that are off in the default configuration: listed off (or not listed on, under
/// `/BaseState /OFF`), or turned off on screen by one of its usage rules (`/AS`, ISO 32000-2,
/// 8.11.4.4): a rule for the View event in the View category hides a layer whose
/// `/Usage /View /ViewState` is OFF. Rules that turn a layer on, or apply only when printing or
/// exporting, leave it as the lists say.
pub fn hidden(doc: &Document) -> Vec<ObjRef> {
    let Some(cat) = doc.root().and_then(|r| doc.get(r).as_dict().cloned()) else { return Vec::new() };
    let Some(oc) = sub(doc, &cat, b"OCProperties") else { return Vec::new() };
    let Some(d) = sub(doc, &oc, b"D") else { return Vec::new() };
    let refs = |o: Option<&Object>| -> Vec<ObjRef> {
        o.and_then(|g| doc.resolve(g).as_array().map(|a| a.iter().filter_map(Object::as_ref).collect())).unwrap_or_default()
    };
    let all = refs(oc.get(b"OCGs"));
    // sets: the lists are the document's, and a filter over every group would scan them each time
    let (on, off): (std::collections::HashSet<ObjRef>, std::collections::HashSet<ObjRef>) =
        (refs(d.get(b"ON")).into_iter().collect(), refs(d.get(b"OFF")).into_iter().collect());
    // The default state is /BaseState, then /ON turns groups on and /OFF turns them off, so a
    // group both lists name ends up off (§8.11.4.3, Table 101) — the viewer reads it the same way.
    let base_off = d.get(b"BaseState").map(|b| resolve_chain(doc, b)).is_some_and(|b| b.as_name() == Some(b"OFF".as_slice()));
    let mut hidden: Vec<ObjRef> = all.iter().copied().filter(|g| off.contains(g) || (base_off && !on.contains(g))).collect();
    // Each rule, layer list and layer is read once, however often the rules name them: many rules
    // can share one long list.
    let known: std::collections::HashSet<ObjRef> = all.iter().copied().collect();
    let mut looked: std::collections::HashSet<ObjRef> = hidden.iter().copied().collect();
    let mut read = std::collections::HashSet::new();
    let rules = d.get(b"AS").and_then(|a| doc.resolve(a).as_array().cloned()).unwrap_or_default();
    for rule in &rules {
        if let Some(r) = rule.as_ref()
            && !read.insert(r)
        {
            continue;
        }
        let Some(rule) = doc.resolve(rule).as_dict().cloned() else { continue };
        let categories = rule.get(b"Category").and_then(|c| doc.resolve(c).as_array().cloned()).unwrap_or_default();
        if rule.name(b"Event") != Some(b"View") || !categories.iter().any(|c| c.as_name() == Some(b"View")) {
            continue;
        }
        if let Some(r) = rule.get(b"OCGs").and_then(Object::as_ref)
            && !read.insert(r)
        {
            continue;
        }
        for g in refs(rule.get(b"OCGs")) {
            if !known.contains(&g) || !looked.insert(g) {
                continue;
            }
            let usage = doc.get(g).as_dict().and_then(|layer| sub(doc, layer, b"Usage"));
            if usage.and_then(|u| sub(doc, &u, b"View")).is_some_and(|v| v.name(b"ViewState") == Some(b"OFF")) {
                hidden.push(g);
            }
        }
    }
    hidden
}
