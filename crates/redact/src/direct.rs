//! Names, numbers and Booleans given by reference, written out where they are used.
//!
//! Any value may be given by reference (ISO 32000-2 §7.3.10), and the renderer follows it. Code here that read a
//! `/Subtype` or an `/MCID` only when it was written directly passed the object over, and what is under a mark
//! stayed in the file, one key at a time (#7791). So redaction, the removal of hidden information and the proof
//! work on a document in which every such value is where it is used.

use std::collections::HashMap;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

/// How deep arrays and dictionaries inside one object are followed; the parser allows no more.
const MAX_DEPTH: usize = 256;

fn simple(object: &Object) -> bool {
    matches!(object, Object::Name(_) | Object::Int(_) | Object::Real(_) | Object::Bool(_))
}

/// `doc` with those values written out, or `None` when none is given by reference.
pub(crate) fn written_out(doc: &Document) -> Option<Document> {
    // Read through the scan's own cache, so that a large document isn't held parsed. A reference to a
    // reference is left: not every reader follows it, so what is measured with one is refused elsewhere.
    let values: HashMap<ObjRef, Object> =
        doc.scan_objects().filter(|(_, object)| simple(object)).map(|(at, object)| (at, (*object).clone())).collect();
    if values.is_empty() {
        return None;
    }
    let mut out: Option<Document> = None;
    for (at, object) in doc.scan_objects() {
        let written = match &*object {
            // The writer sets a stream's length; the file's own tables aren't part of the document.
            Object::Stream(stream) if !matches!(stream.dict.name(b"Type"), Some(b"XRef" | b"ObjStm")) => {
                dict(&stream.dict, &values, true, 0).map(|dict| {
                    let mut stream = stream.clone();
                    stream.dict = dict;
                    Object::Stream(stream)
                })
            }
            Object::Dict(_) | Object::Array(_) => value(&object, &values, 0),
            _ => None,
        };
        if let Some(written) = written {
            out.get_or_insert_with(|| doc.clone()).set(at, written);
        }
    }
    out
}

/// `object` with the values in it written out; `None` when it holds none by reference.
fn value(object: &Object, values: &HashMap<ObjRef, Object>, depth: usize) -> Option<Object> {
    if depth > MAX_DEPTH {
        return None;
    }
    match object {
        Object::Ref(r) => values.get(r).cloned(),
        Object::Dict(d) => dict(d, values, false, depth).map(Object::Dict),
        Object::Array(items) => {
            let mut out: Option<Vec<Object>> = None;
            for (i, item) in items.iter().enumerate() {
                if let Some(written) = value(item, values, depth + 1)
                    && let Some(slot) = out.get_or_insert_with(|| items.clone()).get_mut(i)
                {
                    *slot = written;
                }
            }
            out.map(Object::Array)
        }
        _ => None,
    }
}

fn dict(d: &Dict, values: &HashMap<ObjRef, Object>, of_stream: bool, depth: usize) -> Option<Dict> {
    let mut out: Option<Dict> = None;
    for (key, item) in d.iter() {
        if of_stream && **key == *b"Length" {
            continue;
        }
        if let Some(written) = value(item, values, depth + 1) {
            out.get_or_insert_with(|| d.clone()).set(key.clone(), written);
        }
    }
    out
}
