//! Replacement text given on a structure element (`/ActualText`, ISO 32000-2 §14.9.4), such as the
//! corrected words of an OCR layer: what an export writes in place of the element's glyphs, as the
//! viewer copies it (#3660).

use std::collections::{HashMap, HashSet};

use pdfcraft_content::Op;
use pdfcraft_cos::{Dict, Document, Object};

use crate::EditError;

/// Most nodes of the parent tree looked at, and how deep it is followed.
const MAX_NODES: usize = 100_000;
const MAX_DEPTH: usize = 32;
/// The longest replacement read, in bytes, and the most of one page.
const MAX_TEXT: usize = 4_000_000;

/// The replacement text of `page`'s own marked content, by its number. Only an element whose whole
/// content is one sequence has one here: the words of a longer replacement can't be shared out.
pub(super) fn replacements(doc: &Document, page: &Dict) -> HashMap<i64, String> {
    let mut out = HashMap::new();
    let Some(parents) = parents(doc, page) else { return out };
    let mut left = MAX_TEXT;
    for (number, element) in (0i64..).zip(&parents) {
        let element = doc.resolve(element);
        let Some(element) = element.as_dict() else { continue };
        let Some(text) = element.get(b"ActualText").map(|t| doc.resolve(t)) else { continue };
        let Object::String(text) = &*text else { continue };
        if !holds_only(doc, element, number) {
            continue;
        }
        let Some(rest) = left.checked_sub(text.bytes.len()) else { break };
        left = rest;
        out.insert(number, text.to_text());
    }
    out
}

/// The structure elements of `page`'s marked content, by its number.
fn parents(doc: &Document, page: &Dict) -> Option<Vec<Object>> {
    let tree = doc.root().and_then(|r| doc.get(r).as_dict()?.get(b"StructTreeRoot").and_then(|t| doc.dict(t)))?;
    in_tree(doc, &doc.dict(tree.get(b"ParentTree")?)?, page.int(b"StructParents")?, 0, &mut MAX_NODES.clone())
}

/// The heading level (1 to 6) the tags of `page`'s own marked content give it, by its number: that of
/// the nearest element it is in named `H1` to `H6`, through the document's role map (#3659), or `H`, whose level is
/// how many sections it is in.
pub(super) fn headings(doc: &Document, page: &Dict) -> HashMap<i64, u8> {
    let Some(parents) = parents(doc, page) else { return HashMap::new() };
    let roles = doc
        .root()
        .and_then(|r| doc.get(r).as_dict()?.get(b"StructTreeRoot").and_then(|t| doc.dict(t)))
        .and_then(|tree| doc.dict(tree.get(b"RoleMap")?))
        .unwrap_or_default();
    let mut known: HashMap<pdfcraft_cos::ObjRef, Option<u8>> = HashMap::new();
    let mut out = HashMap::new();
    for (number, element) in (0i64..).zip(&parents) {
        let level = match element.as_ref() {
            Some(r) => *known.entry(r).or_insert_with(|| element_heading(doc, element, &roles)),
            None => element_heading(doc, element, &roles),
        };
        if let Some(level) = level {
            out.insert(number, level);
        }
    }
    out
}

/// The heading level of a structure element, or of the nearest one it is in.
fn element_heading(doc: &Document, element: &Object, roles: &Dict) -> Option<u8> {
    let mut at = doc.dict(element)?;
    // For a heading tagged `H`: the sections met above it.
    let mut sections: Option<u8> = None;
    for _ in 0..MAX_DEPTH {
        // The structure tree itself, above the last element, has no type.
        let Some(mut role) = at.name(b"S").map(<[u8]>::to_vec) else { break };
        for _ in 0..MAX_DEPTH {
            match (role.as_slice(), &mut sections) {
                (b"H", None) => sections = Some(0),
                (b"Sect" | b"Part" | b"Art", Some(n)) => *n = n.saturating_add(1),
                (role, None) if heading_level(role).is_some() => return heading_level(role),
                _ => {
                    let Some(mapped) = roles.name(&role) else { break };
                    role = mapped.to_vec();
                    continue;
                }
            }
            break;
        }
        let Some(above) = at.get(b"P").and_then(|above| doc.dict(above)) else { break };
        at = above;
    }
    sections.map(|n| n.clamp(1, 6))
}

/// The level of a standard heading type, `H1` to `H6`.
pub(super) fn heading_level(role: &[u8]) -> Option<u8> {
    match role {
        [b'H', n @ b'1'..=b'6'] => Some(n - b'0'),
        _ => None,
    }
}

/// The marked-content operators among the `drop`ped ones that a structure element of the page holds, as they
/// go back: without the replacement text, which the edit makes untrue, and still with the number the element
/// knows the content by (#3219). Replacement text the element itself gives for them goes from it.
pub(crate) fn kept(doc: &mut Document, page: &Dict, ops: &[Op], drop: &HashSet<usize>) -> Result<HashMap<usize, Op>, EditError> {
    let properties = page.get(b"Resources").and_then(|r| doc.dict(r)).and_then(|r| doc.dict(r.get(b"Properties")?));
    let mut out = HashMap::new();
    let mut numbers = Vec::new();
    // The open sequences: each one's number while nothing in it is dropped yet, and whether it goes back.
    let mut open: Vec<(Option<i64>, bool)> = Vec::new();
    for (i, op) in ops.iter().enumerate() {
        let dropped = drop.contains(&i);
        if op.is("BMC") || op.is("BDC") {
            let list = Some(op).filter(|op| op.is("BDC")).and_then(|op| match op.operands.get(1)? {
                Object::Name(name) => doc.dict(properties.as_ref()?.get(name)?),
                other => other.as_dict().cloned(),
            });
            let number = list.as_ref().and_then(|list| list.int(b"MCID"));
            open.push((number, dropped && number.is_some()));
            if let Some(mut list) = list.filter(|_| dropped && number.is_some()) {
                list.remove(b"ActualText");
                out.insert(i, Op::new("BDC", vec![op.operands.first().cloned().unwrap_or(Object::name("Span")), Object::Dict(list)]));
            }
        }
        if dropped {
            numbers.extend(open.iter_mut().filter_map(|(number, _)| number.take()));
        }
        if op.is("EMC") && open.pop().is_some_and(|(_, back)| back) && dropped {
            out.insert(i, op.clone());
        }
    }
    let parents = if numbers.is_empty() { None } else { parents(doc, page) };
    for number in numbers {
        let element = parents.as_ref().and_then(|p| p.get(usize::try_from(number).ok()?)).and_then(Object::as_ref);
        if let Some(element) = element
            && doc.get(element).as_dict().is_some_and(|e| e.contains(b"ActualText") && holds_only(doc, e, number))
        {
            doc.update_dict(element, |e| {
                e.remove(b"ActualText");
            })?;
        }
    }
    Ok(out)
}

/// The array the number tree `node` holds for `key`.
fn in_tree(doc: &Document, node: &Dict, key: i64, depth: usize, left: &mut usize) -> Option<Vec<Object>> {
    *left = left.checked_sub(1)?;
    if depth > MAX_DEPTH {
        return None;
    }
    if let Some(nums) = node.get(b"Nums").map(|n| doc.resolve(n))
        && let Some(nums) = nums.as_array()
    {
        for pair in nums.as_chunks::<2>().0 {
            *left = left.checked_sub(1)?;
            if doc.resolve(&pair[0]).as_int() == Some(key) {
                return doc.resolve(&pair[1]).as_array().cloned();
            }
        }
    }
    let kids = doc.resolve(node.get(b"Kids")?);
    kids.as_array()?.iter().find_map(|kid| {
        *left = left.checked_sub(1)?;
        let kid = doc.dict(kid)?;
        let limits = kid.get(b"Limits").map(|l| doc.resolve(l));
        let ends = limits.as_deref().and_then(Object::as_array).map(|l| l.iter().map(|n| doc.resolve(n).as_int()).collect::<Vec<_>>());
        if matches!(ends.as_deref(), Some([Some(lo), Some(hi)]) if key < *lo || key > *hi) {
            return None;
        }
        in_tree(doc, &kid, key, depth.saturating_add(1), left)
    })
}

/// Whether the page's marked content `number` is all the element holds.
fn holds_only(doc: &Document, element: &Dict, number: i64) -> bool {
    let is_it = |o: &Object| match &*doc.resolve(o) {
        Object::Int(n) => *n == number,
        Object::Dict(d) => d.int(b"MCID") == Some(number) && !d.contains(b"Stm"),
        _ => false,
    };
    let Some(kids) = element.get(b"K") else { return false };
    match &*doc.resolve(kids) {
        Object::Array(kids) => matches!(kids.as_slice(), [only] if is_it(only)),
        _ => is_it(kids),
    }
}
