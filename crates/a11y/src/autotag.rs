//! Create a valid, reviewable structure tree for untagged PDFs.
//!
//! Each text object becomes a paragraph, or a heading when its size or weight sets it apart from
//! the body text ([`crate::autotag_roles`]); either can be retagged with the existing tag-property
//! tool after human review. Typed lists ([`crate::autotag_lists`]) become `L`, and link annotations
//! `Link` elements beside or around the text they lie over. Running headers, footers and page numbers, found by repetition across
//! the pages ([`crate::autotag_running`]), are wrapped in
//! `/Artifact <</Type /Pagination /Subtype /Header>> BDC … EMC` (or `/Footer`) instead of being
//! tagged. Painted paths, shadings and images outside text objects
//! are wrapped in `/Artifact BMC … EMC` so the resulting page passes the tagged-content check.

use std::collections::{HashMap, HashSet};

use pdfcraft_content::{Op, Pieces, serialize_ops};
use pdfcraft_cos::{DecodeBudget, Dict, Document, ObjRef, Object, PdfString, Stream};

use crate::autotag_lists;
use crate::autotag_roles::{self, Evidence};
use crate::autotag_running::{self, Edge, Frame, PageText};

const MAX_PAGES: usize = 1_000;
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_OPERATORS: usize = 100_000;
/// What all pages together may decode and keep: pages can share one stream, so the per-page limits
/// alone let a small file retain a plan for every page. Real documents stay far under these.
const MAX_TOTAL_BYTES: usize = 128 * 1024 * 1024;
const MAX_TOTAL_OPERATORS: usize = 2_000_000;
const MAX_TEXT_OBJECTS: usize = 4_096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoTagResult {
    pub pages: usize,
    pub paragraphs: usize,
    pub headings: usize,
    /// Text objects marked as running header artifacts.
    pub headers: usize,
    /// Text objects marked as running footer artifacts, page numbers included.
    pub footers: usize,
}

/// A text object auto-tag marks as a running header or footer instead of tagging it.
#[derive(Clone, Debug, PartialEq)]
pub struct RunningText {
    /// 0-based page index.
    pub page: usize,
    /// `"Header"` or `"Footer"`, the artifact subtype written.
    pub subtype: &'static str,
    /// The text shown, at most 256 characters.
    pub text: String,
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum AutoTagError {
    #[error("the document already has a structure tree; review its existing tags instead")]
    AlreadyTagged,
    #[error("the document has no text objects to tag")]
    NoText,
    #[error("the document has too many pages to auto-tag in one edit (maximum {MAX_PAGES})")]
    TooManyPages,
    #[error("page {page}: {reason}")]
    Unsupported { page: usize, reason: String },
    #[error("the PDF has no document catalog")]
    NoCatalog,
    #[error(transparent)]
    Cos(#[from] pdfcraft_cos::CosError),
}

struct Plan {
    page: ObjRef,
    ops: Vec<Op>,
    spans: Vec<(usize, usize)>,
    evidence: Vec<Evidence>,
    artifacts: HashMap<usize, usize>,
    frame: Frame,
    links: Vec<PageLink>,
}

/// What a text object's span is wrapped in.
#[derive(Clone, Copy)]
enum Mark {
    Tag(usize, &'static str),
    Running(Edge),
}

fn unsupported(page: usize, reason: impl Into<String>) -> AutoTagError {
    AutoTagError::Unsupported { page: page + 1, reason: reason.into() }
}

fn content_pieces(doc: &Document, page: &pdfcraft_model::Page, index: usize) -> Result<Pieces, AutoTagError> {
    let Some(contents) = page.dict.get(b"Contents") else { return Ok(Pieces::join::<&[u8]>(&[])) };
    let resolved = doc.resolve(contents);
    let items: Vec<Object> = match &*resolved {
        Object::Array(items) => items.clone(),
        Object::Stream(_) => vec![contents.clone()],
        _ => return Err(unsupported(index, "contents are not a stream or array of streams")),
    };
    let mut pieces = Vec::with_capacity(items.len());
    let mut total = 0usize;
    for item in items {
        let value = doc.resolve(&item);
        let Object::Stream(stream) = &*value else { return Err(unsupported(index, "contents include a non-stream object")) };
        let remaining = MAX_PAGE_BYTES.saturating_sub(total.saturating_add(1));
        if remaining == 0 {
            return Err(unsupported(index, "decoding the content takes more than 16 MiB"));
        }
        // Strictly, and with `/DecodeParms` given by reference: the content is written back from it.
        let mut budget = DecodeBudget::new(remaining, 0);
        let decoded = budget.decode_strict(doc, stream).map_err(|e| {
            // The allowance counts what every filter stage decodes, as a page's does.
            if budget.remaining() == 0 {
                unsupported(index, "decoding the content takes more than 16 MiB")
            } else {
                // The decoder's own reason: `CosError::Filter`'s text would say again that the data
                // couldn't be decoded.
                let why = match e {
                    pdfcraft_cos::CosError::Filter(why) => why,
                    other => other.to_string(),
                };
                unsupported(index, format!("content cannot be decoded strictly: {why}"))
            }
        })?;
        total = total.saturating_add(decoded.len()).saturating_add(1);
        pieces.push(decoded);
    }
    Ok(Pieces::join(&pieces))
}

fn page_xobjects(doc: &Document, page: &Dict) -> Dict {
    page.get(b"Resources")
        .map(|r| doc.resolve(r))
        .and_then(|r| r.as_dict().and_then(|r| r.get(b"XObject").map(|x| doc.resolve(x))))
        .and_then(|x| x.as_dict().cloned())
        .unwrap_or_default()
}

fn page_fonts(doc: &Document, page: &Dict) -> Dict {
    page.get(b"Resources")
        .map(|r| doc.resolve(r))
        .and_then(|r| r.as_dict().and_then(|r| r.get(b"Font").map(|x| doc.resolve(x))))
        .and_then(|x| x.as_dict().cloned())
        .unwrap_or_default()
}

/// Marked-content tags the text editor writes inside a text object.
const EDITOR_MARKS: [&[u8]; 4] = [b"Span", b"PCSoft", b"PCHard", b"P"];

/// Whether `op` opens one of the text editor's marked-content sequences. One that carries an
/// `/MCID` is another writer's structure content and would collide with the new MCIDs; `/OC`
/// layers and the like are not the editor's. An imported PDF can carry surplus operands, which the
/// renderer reads from the end, so the operand count (one for BMC, two for BDC) is checked first.
fn editor_mark(op: &Op) -> bool {
    match (op.op.as_slice(), op.operands.len()) {
        (b"BMC", 1) => op.name(0).is_some_and(|tag| EDITOR_MARKS.contains(&tag)),
        (b"BDC", 2) => {
            op.name(0).is_some_and(|tag| EDITOR_MARKS.contains(&tag))
                && op.operands.get(1).and_then(Object::as_dict).is_some_and(|d| !d.contains(b"MCID"))
        }
        _ => false,
    }
}

fn harmless_outside(op: &[u8]) -> bool {
    matches!(
        op,
        b"q" | b"Q"
            | b"cm"
            | b"w"
            | b"J"
            | b"j"
            | b"M"
            | b"d"
            | b"ri"
            | b"i"
            | b"gs"
            // Text state is legal outside BT/ET and carries into the next text object; a text edit
            // writes it there after its own text object.
            | b"Tf"
            | b"Tc"
            | b"Tw"
            | b"Tz"
            | b"TL"
            | b"Tr"
            | b"Ts"
            | b"G"
            | b"g"
            | b"RG"
            | b"rg"
            | b"K"
            | b"k"
            | b"CS"
            | b"cs"
            | b"SC"
            | b"sc"
            | b"SCN"
            | b"scn"
            | b"m"
            | b"l"
            | b"c"
            | b"v"
            | b"y"
            | b"h"
            | b"re"
            | b"W"
            | b"W*"
            | b"n"
    )
}

fn painted_outside(doc: &Document, xobjects: &Dict, op: &Op) -> bool {
    match op.op.as_slice() {
        b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s" | b"sh" | b"BI" => true,
        b"Do" => op
            .name(0)
            .and_then(|n| xobjects.get(n))
            .map(|o| doc.resolve(o))
            .and_then(|o| match &*o {
                Object::Stream(s) => s.dict.name(b"Subtype").map(<[u8]>::to_vec),
                _ => None,
            })
            .is_some_and(|st| st == b"Image"),
        _ => false,
    }
}

fn harmless_inside(op: &[u8]) -> bool {
    matches!(
        op,
        b"Tf"
            | b"Tc"
            | b"Tw"
            | b"Tz"
            | b"TL"
            | b"Tr"
            | b"Ts"
            | b"Td"
            | b"TD"
            | b"Tm"
            | b"T*"
            | b"G"
            | b"g"
            | b"RG"
            | b"rg"
            | b"K"
            | b"k"
            | b"CS"
            | b"cs"
            | b"SC"
            | b"sc"
            | b"SCN"
            | b"scn"
    )
}

/// `totals` is the decoded bytes and operators of the pages planned so far, bounded by
/// `MAX_TOTAL_BYTES` and `MAX_TOTAL_OPERATORS`.
fn plan_page(
    doc: &Document,
    page: &pdfcraft_model::Page,
    index: usize,
    totals: &mut (usize, usize),
    fonts: &mut autotag_roles::Fonts,
    seen: &mut HashSet<u32>,
) -> Result<Plan, AutoTagError> {
    if page.dict.contains(b"StructParents") {
        return Err(unsupported(index, "page already has a structure parent key"));
    }
    let links = page_links(doc, page, index, seen)?;
    let pieces = content_pieces(doc, page, index)?;
    totals.0 = totals.0.saturating_add(pieces.data().len());
    let parsed = pieces.parse();
    if parsed.skipped > 0 || parsed.ambiguous_images > 0 || parsed.ops.len() > MAX_OPERATORS {
        return Err(unsupported(index, "content has malformed or too many operators"));
    }
    totals.1 = totals.1.saturating_add(parsed.ops.len());
    if totals.0 > MAX_TOTAL_BYTES || totals.1 > MAX_TOTAL_OPERATORS {
        return Err(unsupported(index, "the document has too much content to auto-tag in one edit"));
    }
    let xobjects = page_xobjects(doc, &page.dict);
    let (mut start, mut has_text, mut spans, mut artifacts) = (None, false, Vec::new(), HashMap::new());
    // The text editor's own marked content (`/Span` keeps an /ActualText, `/PCSoft` and `/PCHard`
    // mark wrapped lines, `/P` a paragraph), in or between text objects. It stays in the stream,
    // around or inside the paragraph's own marked content, and must be balanced: `open` counts the
    // sequences now open, `base` those open at the current BT, which an EMC inside it may not close.
    let (mut open, mut base) = (0usize, 0usize);
    // Marked-content boundaries must enclose the whole path, not just its paint operator. `events`
    // counts every mark opened or closed so far and the path keeps its value at the first operator:
    // any mark opened or closed inside the path (even one that leaves `open` as it was, such as a
    // close followed by another open) would cross the artifact wrapper added around it.
    let (mut events, mut path): (usize, Option<(usize, usize)>) = (0, None);
    for (at, op) in parsed.ops.iter().enumerate() {
        if path.is_some() && matches!(op.op.as_slice(), b"BT" | b"Do" | b"BI" | b"sh") {
            return Err(unsupported(index, "painted content interrupts an unfinished path"));
        }
        match op.op.as_slice() {
            b"BT" if start.is_none() => (start, has_text, base) = (Some(at), false, open),
            b"ET" if start.is_some() && open != base => return Err(unsupported(index, "unterminated marked content in a text object")),
            b"ET" => {
                let Some(first) = start.take() else { return Err(unsupported(index, "unmatched ET operator")) };
                if has_text {
                    spans.push((first, at));
                    if spans.len() > MAX_TEXT_OBJECTS {
                        return Err(unsupported(index, "too many text objects (maximum 4096)"));
                    }
                }
            }
            b"Tj" | b"TJ" | b"'" | b"\"" if start.is_some() => has_text = true,
            name if start.is_some() && harmless_inside(name) => {}
            b"BDC" | b"BMC" if editor_mark(op) => (open, events) = (open + 1, events + 1),
            b"EMC" if op.operands.is_empty() && open > if start.is_some() { base } else { 0 } => (open, events) = (open - 1, events + 1),
            name if start.is_none() && harmless_outside(name) => match name {
                b"m" | b"re" => {
                    path.get_or_insert((at, events));
                }
                b"n" => path = None,
                _ => {}
            },
            _ if start.is_none() && painted_outside(doc, &xobjects, op) => {
                let first = if matches!(op.op.as_slice(), b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" | b"S" | b"s") {
                    match path.take() {
                        Some((_, seen)) if seen != events => return Err(unsupported(index, "marked content opens or closes inside a path")),
                        Some((first, _)) => first,
                        None => at,
                    }
                } else {
                    at
                };
                artifacts.insert(first, at);
            }
            _ => return Err(unsupported(index, format!("unsupported or painted operator {}", String::from_utf8_lossy(&op.op)))),
        }
    }
    if open > 0 {
        return Err(unsupported(index, "unterminated marked content"));
    }
    if start.is_some() {
        return Err(unsupported(index, "unterminated BT text object"));
    }
    if path.is_some() {
        return Err(unsupported(index, "unterminated path object"));
    }
    let resources = page_fonts(doc, &page.dict);
    let evidence = autotag_roles::evidence(doc, fonts, &resources, &parsed.ops, &spans);
    let frame = Frame { rotation: page.rotation(doc), crop: page.crop(doc) };
    Ok(Plan { page: page.obj, ops: parsed.ops, spans, evidence, artifacts, frame, links })
}

fn plan(doc: &Document) -> Result<Vec<Plan>, AutoTagError> {
    let root = doc.root().ok_or(AutoTagError::NoCatalog)?;
    let catalog = doc.get(root);
    let catalog = catalog.as_dict().ok_or(AutoTagError::NoCatalog)?;
    if catalog.contains(b"StructTreeRoot") {
        return Err(AutoTagError::AlreadyTagged);
    }
    if catalog.contains(b"AcroForm") {
        return Err(unsupported(0, "form fields need their own tags; this text-only action cannot tag them"));
    }
    let pages = pdfcraft_model::pages(doc);
    if pages.len() > MAX_PAGES {
        return Err(AutoTagError::TooManyPages);
    }
    let mut out = Vec::with_capacity(pages.len());
    let mut total = 0usize;
    let mut totals = (0usize, 0usize);
    let mut fonts = autotag_roles::Fonts::default();
    let mut seen = HashSet::new();
    for (index, page) in pages.iter().enumerate() {
        let planned = plan_page(doc, page, index, &mut totals, &mut fonts, &mut seen)?;
        total = total.saturating_add(planned.spans.len());
        out.push(planned);
    }
    if total == 0 {
        return Err(AutoTagError::NoText);
    }
    Ok(out)
}

fn mark_ops(ops: Vec<Op>, starts: &HashMap<usize, Mark>, ends: &HashSet<usize>, artifacts: &HashMap<usize, usize>) -> Result<Vec<Op>, AutoTagError> {
    let artifact_ends: HashSet<usize> = artifacts.values().copied().collect();
    let extra = starts.len().saturating_add(artifacts.len()).saturating_mul(2);
    let mut marked = Vec::with_capacity(ops.len().saturating_add(extra));
    for (at, op) in ops.into_iter().enumerate() {
        let is_artifact = artifacts.contains_key(&at);
        if let Some(&mark) = starts.get(&at) {
            let mut properties = Dict::new();
            let tag = match mark {
                Mark::Tag(mcid, role) => {
                    properties.set(b"MCID".to_vec(), Object::Int(i64::try_from(mcid).map_err(|_| AutoTagError::TooManyPages)?));
                    role
                }
                Mark::Running(edge) => {
                    properties.set(b"Type".to_vec(), Object::name("Pagination"));
                    properties.set(b"Subtype".to_vec(), Object::name(edge.subtype()));
                    "Artifact"
                }
            };
            marked.push(Op::new("BDC", vec![Object::name(tag), Object::Dict(properties)]));
        } else if is_artifact {
            marked.push(Op::new("BMC", vec![Object::name("Artifact")]));
        }
        marked.push(op);
        if ends.contains(&at) || artifact_ends.contains(&at) {
            marked.push(Op::new("EMC", Vec::new()));
        }
    }
    Ok(marked)
}

fn write_structure(
    next: &mut Document,
    catalog: ObjRef,
    root: ObjRef,
    document: ObjRef,
    children: Vec<Object>,
    numbers: Vec<Object>,
    keys: usize,
) -> Result<(), AutoTagError> {
    let mut tree = Dict::new();
    tree.set(b"Nums".to_vec(), Object::Array(numbers));
    let parent_tree = next.add(tree);
    let mut doc_element = Dict::new();
    doc_element.set(b"Type".to_vec(), Object::name("StructElem"));
    doc_element.set(b"S".to_vec(), Object::name("Document"));
    doc_element.set(b"P".to_vec(), Object::Ref(root));
    doc_element.set(b"K".to_vec(), Object::Array(children));
    next.set(document, doc_element);
    let mut structure = Dict::new();
    structure.set(b"Type".to_vec(), Object::name("StructTreeRoot"));
    structure.set(b"K".to_vec(), Object::Ref(document));
    structure.set(b"ParentTree".to_vec(), Object::Ref(parent_tree));
    structure.set(b"ParentTreeNextKey".to_vec(), Object::Int(i64::try_from(keys).map_err(|_| AutoTagError::TooManyPages)?));
    next.set(root, structure);
    let mark_info = next.get(catalog).as_dict().and_then(|d| d.get(b"MarkInfo")).map(|m| next.resolve(m)).and_then(|m| m.as_dict().cloned());
    let mut mark_info = mark_info.unwrap_or_default();
    mark_info.set(b"Marked".to_vec(), Object::Bool(true));
    next.update_dict(catalog, |d| {
        d.set(b"StructTreeRoot".to_vec(), Object::Ref(root));
        d.set(b"MarkInfo".to_vec(), Object::Dict(mark_info));
    })?;
    Ok(())
}

/// The edge each planned text object repeats at, for running text, per page and span.
fn running(plans: &[Plan]) -> Vec<Vec<Option<Edge>>> {
    let pages: Vec<PageText<'_>> = plans.iter().map(|p| PageText { frame: p.frame, objects: &p.evidence }).collect();
    autotag_running::find(&pages, autotag_roles::body_size(plans.iter().flat_map(|p| &p.evidence)))
}

/// The running headers, footers and page numbers [`autotag_text`] would mark as artifacts, in page
/// order. Refuses what `autotag_text` refuses, and changes nothing.
pub fn running_text(doc: &Document) -> Result<Vec<RunningText>, AutoTagError> {
    let plans = plan(doc)?;
    let mut out = Vec::new();
    for (page, (plan, edges)) in plans.iter().zip(running(&plans)).enumerate() {
        for (evidence, edge) in plan.evidence.iter().zip(edges) {
            if let Some(edge) = edge {
                out.push(RunningText { page, subtype: edge.subtype(), text: evidence.text.clone() });
            }
        }
    }
    Ok(out)
}

/// What [`autotag_text`] has written so far.
struct Written {
    children: Vec<Object>,
    numbers: Vec<Object>,
    /// Each link annotation tagged, with its element.
    links: Vec<(ObjRef, ObjRef)>,
    result: AutoTagResult,
}

/// A page's structure elements while they are put together.
#[derive(Default)]
struct Elements(Vec<Element>);

struct Element {
    role: &'static str,
    /// The element it is in; the document's own for `None`.
    parent: Option<usize>,
    kids: Vec<Kid>,
    numbering: Option<&'static str>,
}

enum Kid {
    Content(usize),
    Element(usize),
    Annotation(ObjRef),
}

impl Elements {
    fn add(&mut self, role: &'static str, parent: Option<usize>) -> usize {
        let at = self.0.len();
        self.0.push(Element { role, parent, kids: Vec::new(), numbering: None });
        if let Some(parent) = parent {
            self.hold(parent, Kid::Element(at));
        }
        at
    }

    fn hold(&mut self, element: usize, kid: Kid) {
        if let Some(e) = self.0.get_mut(element) {
            e.kids.push(kid);
        }
    }

    /// Writes the elements, and returns the object of each.
    fn write(&self, next: &mut Document, document: ObjRef, page: ObjRef) -> Result<Vec<ObjRef>, AutoTagError> {
        let refs: Vec<ObjRef> = self.0.iter().map(|_| next.add(Object::Null)).collect();
        let of = |i: usize| refs.get(i).copied().unwrap_or(document);
        for (e, r) in self.0.iter().zip(&refs) {
            let mut kids = Vec::with_capacity(e.kids.len());
            for kid in &e.kids {
                kids.push(match kid {
                    Kid::Content(mcid) => Object::Int(i64::try_from(*mcid).map_err(|_| AutoTagError::TooManyPages)?),
                    Kid::Element(i) => Object::Ref(of(*i)),
                    Kid::Annotation(annotation) => {
                        let mut d = Dict::new();
                        d.set(b"Type".to_vec(), Object::name("OBJR"));
                        d.set(b"Pg".to_vec(), Object::Ref(page));
                        d.set(b"Obj".to_vec(), Object::Ref(*annotation));
                        Object::Dict(d)
                    }
                });
            }
            let mut d = Dict::new();
            d.set(b"Type".to_vec(), Object::name("StructElem"));
            d.set(b"S".to_vec(), Object::name(e.role));
            d.set(b"P".to_vec(), Object::Ref(e.parent.map_or(document, of)));
            d.set(b"Pg".to_vec(), Object::Ref(page));
            let one = if kids.len() == 1 { kids.pop() } else { None };
            d.set(b"K".to_vec(), one.unwrap_or(Object::Array(kids)));
            if let Some(numbering) = e.numbering {
                let mut a = Dict::new();
                a.set(b"O".to_vec(), Object::name("List"));
                a.set(b"ListNumbering".to_vec(), Object::name(numbering));
                d.set(b"A".to_vec(), Object::Dict(a));
            }
            next.set(*r, d);
        }
        Ok(refs)
    }
}

/// A link annotation of a page: where it is, in user space, and whether it has `/Contents`.
struct PageLink {
    annotation: ObjRef,
    rect: [f64; 4],
    described: bool,
    /// Its web address, for a link that has no other description.
    uri: Option<String>,
}

/// The page's link annotations. Annotations of any other kind need tags of their own, as does a link
/// that is not an object of its own or already belongs to a structure tree.
fn page_links(doc: &Document, page: &pdfcraft_model::Page, index: usize, seen: &mut HashSet<u32>) -> Result<Vec<PageLink>, AutoTagError> {
    let Some(annots) = page.dict.get(b"Annots").map(|a| doc.resolve(a)) else { return Ok(Vec::new()) };
    let refuse = || unsupported(index, "annotations need separate structure tags");
    let items = annots.as_array().ok_or_else(refuse)?;
    let mut links = Vec::new();
    for item in items {
        let annotation = item.as_ref().ok_or_else(refuse)?;
        let held = doc.get(annotation);
        let d = held.as_dict().filter(|d| d.name(b"Subtype") == Some(b"Link") && !d.contains(b"StructParent")).ok_or_else(refuse)?;
        if !seen.insert(annotation.num) {
            return Err(unsupported(index, "a link listed twice can't have one place in the structure"));
        }
        let sides = d.get(b"Rect").map(|r| doc.resolve(r));
        let sides: Vec<f64> = sides.as_deref().and_then(Object::as_array).into_iter().flatten().filter_map(|v| doc.resolve(v).as_f64()).collect();
        let [x0, y0, x1, y1] = <[f64; 4]>::try_from(sides).unwrap_or_default();
        let text = |d: &Dict, key: &[u8]| d.get(key).map(|o| doc.resolve(o)).and_then(|o| o.as_string().map(|s| s.to_text()));
        links.push(PageLink {
            annotation,
            rect: [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)],
            described: text(d, b"Contents").is_some_and(|t| !t.trim().is_empty()),
            uri: d.get(b"A").map(|a| doc.resolve(a)).and_then(|a| a.as_dict().and_then(|a| text(a, b"URI"))),
        });
    }
    Ok(links)
}

/// The text object a link lies over: the smallest whose extent holds the link's centre, and whether the
/// link covers all of it.
fn linked_text(evidence: &[Evidence], tagged: &[Option<usize>], rect: [f64; 4]) -> Option<(usize, bool)> {
    let [cx, cy] = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
    // An extent reaches from the baseline up; a link's area takes in the descenders too.
    let slack = |e: [f64; 4]| (e[3] - e[1]) * 0.3;
    let area = |e: [f64; 4]| (e[2] - e[0]) * (e[3] - e[1]);
    let (at, extent) = evidence
        .iter()
        .enumerate()
        .filter(|(i, _)| tagged.get(*i).copied().flatten().is_some())
        .filter_map(|(i, e)| Some((i, e.extent?)))
        .filter(|(_, e)| cx >= e[0] && cx <= e[2] && cy >= e[1] - slack(*e) && cy <= e[3])
        .min_by(|a, b| area(a.1).total_cmp(&area(b.1)))?;
    let slack = slack(extent);
    let whole = rect[0] <= extent[0] + slack && rect[2] >= extent[2] - slack && rect[1] <= extent[1] + slack && rect[3] >= extent[3] - slack * 1.5;
    Some((at, whole))
}

/// Tag or mark one page's text objects, and write its marked content.
fn tag_page(
    next: &mut Document,
    document: ObjRef,
    page: Plan,
    edges: &[Option<Edge>],
    roles: &mut impl Iterator<Item = &'static str>,
    written: &mut Written,
) -> Result<(), AutoTagError> {
    let key = i64::try_from(written.result.pages).map_err(|_| AutoTagError::TooManyPages)?;
    let running = |at: usize| edges.get(at).copied().flatten();
    // The role of each text object that is tagged, in order.
    let roles: Vec<Option<&'static str>> =
        (0..page.spans.len()).map(|at| if running(at).is_some() { None } else { Some(roles.next().unwrap_or("P")) }).collect();
    let mut elements = Elements::default();
    let mut owners: Vec<Option<usize>> = vec![None; page.spans.len()];
    let plain: Vec<bool> = roles.iter().map(|r| *r == Some("P") && page.frame.rotation == 0).collect();
    let mut lists = autotag_lists::find(&page.evidence, &plain).into_iter().peekable();
    for at in 0..page.spans.len() {
        let Some(role) = roles.get(at).copied().flatten() else { continue };
        if owners.get(at).copied().flatten().is_some() {
            continue;
        }
        if let Some(list) = lists.next_if(|l| l.items.first().is_some_and(|i| i.label == Some(at) || i.body.first() == Some(&at))) {
            let l = elements.add("L", None);
            if let Some(e) = elements.0.get_mut(l) {
                e.numbering = Some(list.numbering);
            }
            for item in list.items {
                let li = elements.add("LI", Some(l));
                let mut own = |at: usize, element: usize| {
                    if let Some(o) = owners.get_mut(at) {
                        *o = Some(element);
                    }
                };
                if let Some(label) = item.label {
                    own(label, elements.add("Lbl", Some(li)));
                }
                let body = elements.add("LBody", Some(li));
                item.body.into_iter().for_each(|at| own(at, body));
            }
        } else if let Some(o) = owners.get_mut(at) {
            *o = Some(elements.add(role, None));
        }
    }
    // A link that covers a text object holds its text; one over part of it stands beside it, in the
    // same element; one over no text of its own comes after the page's text.
    let placed: Vec<Option<(usize, bool)>> = page.links.iter().map(|l| linked_text(&page.evidence, &owners, l.rect)).collect();
    let (mut starts, mut ends, mut parents) = (HashMap::new(), HashSet::new(), Vec::new());
    let mut links: Vec<(&PageLink, usize, Option<usize>)> = Vec::new();
    for (at, &(first, last)) in page.spans.iter().enumerate() {
        ends.insert(last);
        let Some(owner) = owners.get(at).copied().flatten() else {
            let edge = running(at).unwrap_or(Edge::Top);
            starts.insert(first, Mark::Running(edge));
            let count = if edge == Edge::Top { &mut written.result.headers } else { &mut written.result.footers };
            *count = count.saturating_add(1);
            continue;
        };
        let mcid = parents.len();
        let mut holder = owner;
        let over = page.links.iter().zip(&placed).filter_map(|(l, p)| p.filter(|(text, _)| *text == at).map(|(_, whole)| (l, whole)));
        let (mut whole, mut part): (Vec<&PageLink>, Vec<&PageLink>) = (Vec::new(), Vec::new());
        over.for_each(|(l, all)| if all && whole.is_empty() { whole.push(l) } else { part.push(l) });
        for link in whole {
            holder = elements.add("Link", Some(owner));
            links.push((link, holder, Some(at)));
        }
        elements.hold(holder, Kid::Content(mcid));
        for link in part {
            links.push((link, elements.add("Link", Some(owner)), None));
        }
        parents.push(holder);
        let role = elements.0.get(holder).map_or("P", |e| e.role);
        starts.insert(first, Mark::Tag(mcid, role));
        let heading = roles.get(at).copied().flatten().is_some_and(|r| r != "P");
        let count = if heading { &mut written.result.headings } else { &mut written.result.paragraphs };
        *count = count.saturating_add(1);
    }
    for (link, _) in page.links.iter().zip(&placed).filter(|(_, p)| p.is_none()) {
        links.push((link, elements.add("Link", None), None));
    }
    for (link, element, _) in &links {
        elements.hold(*element, Kid::Annotation(link.annotation));
    }
    let refs = elements.write(next, document, page.page)?;
    written.children.extend(elements.0.iter().zip(&refs).filter(|(e, _)| e.parent.is_none()).map(|(_, r)| Object::Ref(*r)));
    for (link, element, text) in links {
        written.links.extend(refs.get(element).map(|r| (link.annotation, *r)));
        if !link.described {
            let words = text.and_then(|at| page.evidence.get(at)).map(|e| e.text.trim().to_string()).filter(|t| !t.is_empty());
            let contents = words.or_else(|| link.uri.clone()).unwrap_or_else(|| "Link".into());
            next.update_dict(link.annotation, |d| d.set(b"Contents".to_vec(), Object::String(PdfString::text(&contents))))?;
        }
    }
    if !page.links.is_empty() {
        next.update_dict(page.page, |d| d.set(b"Tabs".to_vec(), Object::name("S")))?;
    }
    if !parents.is_empty() {
        next.update_dict(page.page, |d| d.set(b"StructParents".to_vec(), Object::Int(key)))?;
        let parents = parents.iter().filter_map(|p| refs.get(*p)).map(|r| Object::Ref(*r)).collect();
        written.numbers.extend([Object::Int(key), Object::Array(parents)]);
        written.result.pages = written.result.pages.saturating_add(1);
    }
    let marked = mark_ops(page.ops, &starts, &ends, &page.artifacts)?;
    let stream = next.add(Stream::flate(Dict::new(), &serialize_ops(&marked)));
    next.update_dict(page.page, |d| d.set(b"Contents".to_vec(), Object::Ref(stream)))?;
    Ok(())
}

/// Tag every text object in an untagged PDF as a paragraph or a heading, mark running headers,
/// footers and page numbers as pagination artifacts, and mark painted paths, shadings and
/// images outside text objects as artifacts. The full structure tree, parent tree and
/// marked-content IDs are written together. Unsupported operators are refused before any
/// mutation. On success the caller can use tag-property edits to correct the roles after review.
pub fn autotag_text(doc: &mut Document) -> Result<AutoTagResult, AutoTagError> {
    let plans = plan(doc)?;
    let running = running(&plans);
    // Running text is left out of the body style and the heading levels, as it is out of the tags.
    let tagged: Vec<Evidence> = plans
        .iter()
        .zip(&running)
        .flat_map(|(p, edges)| p.evidence.iter().zip(edges).filter(|(_, edge)| edge.is_none()).map(|(e, _)| e.clone()))
        .collect();
    let mut roles = autotag_roles::roles(&tagged).into_iter();
    let mut next = doc.clone();
    let catalog = next.root().ok_or(AutoTagError::NoCatalog)?;
    let (root, document) = (next.add(Object::Null), next.add(Object::Null));
    let result = AutoTagResult { pages: 0, paragraphs: 0, headings: 0, headers: 0, footers: 0 };
    let mut written = Written { children: Vec::new(), numbers: Vec::new(), links: Vec::new(), result };
    for (page, edges) in plans.into_iter().zip(running) {
        if page.spans.is_empty() && page.artifacts.is_empty() && page.links.is_empty() {
            continue;
        }
        tag_page(&mut next, document, page, &edges, &mut roles, &mut written)?;
    }
    let Written { children, mut numbers, links, result } = written;
    // The links' keys follow the pages'.
    let keys = result.pages.saturating_add(links.len());
    for (key, (annotation, element)) in (result.pages..).zip(links) {
        let key = i64::try_from(key).map_err(|_| AutoTagError::TooManyPages)?;
        next.update_dict(annotation, |d| d.set(b"StructParent".to_vec(), Object::Int(key)))?;
        numbers.extend([Object::Int(key), Object::Ref(element)]);
    }
    write_structure(&mut next, catalog, root, document, children, numbers, keys)?;
    *doc = next;
    Ok(result)
}
