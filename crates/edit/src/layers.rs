//! What a page draws in layers that are off as the document opens, for readings that leave it out
//! (Export to Word, HTML, RTF and PowerPoint; upstream report #3211).

use std::collections::HashSet;

use pdfcraft_content::Op;

use crate::{Dict, Document, Object};
use pdfcraft_cos::ObjRef;

/// Levels and members of a visibility expression (`/VE`) that are read.
const MAX_EXPRESSION: (usize, usize) = (64, 4096);

/// The layers that are off, or none when a reading takes everything.
#[derive(Default)]
pub(crate) struct Hidden(HashSet<ObjRef>);

impl Hidden {
    pub(crate) fn of(doc: &Document) -> Self {
        Self(pdfcraft_model::layers::hidden(doc).into_iter().collect())
    }

    /// For each of `ops`, whether a hidden layer's marked content (`/OC … BDC`) is open there.
    /// Empty when nothing is.
    pub(crate) fn marks(&self, doc: &Document, ops: &[Op], resources: &Dict) -> Vec<bool> {
        if self.0.is_empty() || !ops.iter().any(|op| op.is("BDC")) {
            return Vec::new();
        }
        let properties = resources.get(b"Properties").map(|p| doc.resolve(p));
        let named = |n: &[u8]| properties.as_ref()?.as_dict()?.get(n);
        let mut open: Vec<bool> = Vec::new();
        ops.iter()
            .map(|op| {
                let hidden = open.last().copied().unwrap_or(false);
                if op.is("BDC") || op.is("BMC") {
                    let layer = (op.is("BDC") && op.name_back(1) == Some(b"OC")).then(|| op.back(0)).flatten();
                    let off = match layer {
                        Some(Object::Name(n)) => named(n).is_some_and(|o| self.hides(doc, o)),
                        Some(o) => self.hides(doc, o),
                        None => false,
                    };
                    open.push(hidden || off);
                } else if op.is("EMC") {
                    open.pop();
                }
                hidden
            })
            .collect()
    }

    /// Whether the form or image named `name` in `resources` is in a hidden layer of its own.
    pub(crate) fn hides_xobject(&self, doc: &Document, resources: &Dict, name: &[u8]) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let list = resources.get(b"XObject").map(|x| doc.resolve(x));
        let object = list.as_ref().and_then(|x| x.as_dict()).and_then(|x| x.get(name)).map(|o| doc.resolve(o));
        object.as_ref().and_then(|o| o.as_dict()).and_then(|d| d.get(b"OC")).is_some_and(|oc| self.hides(doc, oc))
    }

    /// Whether the group or membership dictionary `o` is off. One that can't be judged is shown,
    /// as the page shows it.
    fn hides(&self, doc: &Document, o: &Object) -> bool {
        if o.as_ref().is_some_and(|r| self.0.contains(&r)) {
            return true;
        }
        let d = doc.resolve(o);
        let Some(d) = d.as_dict().filter(|d| crate::ungroup::is_name(doc, d, b"Type", b"OCMD")) else { return false };
        if let Some(expression) = d.get(b"VE") {
            let mut budget = MAX_EXPRESSION.1;
            return self.shows(doc, expression, 0, &mut budget) == Some(false);
        }
        let Some(list) = d.get(b"OCGs") else { return false };
        let groups: Vec<ObjRef> = match &*doc.resolve(list) {
            Object::Array(a) => a.iter().filter_map(Object::as_ref).collect(),
            _ => list.as_ref().into_iter().collect(),
        };
        if groups.is_empty() {
            return false;
        }
        let off = |g: &ObjRef| self.0.contains(g);
        let policy = d.get(b"P").map(|p| doc.resolve(p));
        match policy.as_ref().and_then(|p| p.as_name()) {
            Some(b"AllOn") => groups.iter().any(off),
            Some(b"AnyOff") => !groups.iter().any(off),
            Some(b"AllOff") => !groups.iter().all(off),
            _ => groups.iter().all(off),
        }
    }

    /// What a visibility expression says; `None` when it is malformed or too large.
    fn shows(&self, doc: &Document, e: &Object, depth: usize, budget: &mut usize) -> Option<bool> {
        *budget = budget.checked_sub(1)?;
        if depth > MAX_EXPRESSION.0 {
            return None;
        }
        match &*doc.resolve(e) {
            Object::Dict(_) => e.as_ref().map(|r| !self.0.contains(&r)),
            Object::Array(items) => {
                let (operator, rest) = items.split_first()?;
                let mut each = || rest.iter().map(|o| self.shows(doc, o, depth + 1, budget)).collect::<Option<Vec<_>>>();
                match operator.as_name()? {
                    b"And" => Some(each()?.into_iter().all(|v| v)),
                    b"Or" => Some(each()?.into_iter().any(|v| v)),
                    b"Not" if rest.len() == 1 => each()?.first().map(|v| !v),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}
