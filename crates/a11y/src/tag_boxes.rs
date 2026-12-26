//! Where a tag's content lies on the pages, for an outline around it (#7070).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use pdfcraft_cos::{Dict, Document, ObjRef, Object};

use crate::alt::{self, ContentRef};

/// Entries of the tag read, and the levels followed. A larger tag gives the boxes found so far.
const MAX_VISITS: usize = 200_000;
const MAX_DEPTH: usize = 512;

/// The box `(page, [x0, y0, x1, y1])` around everything `object` and the tags in it hold, one for each page,
/// in page order and user space: marked content of the page and of forms on it, and annotations. Pages where
/// nothing it holds is drawn have none.
pub fn tag_boxes(doc: &Document, object: ObjRef) -> Vec<(usize, [f64; 4])> {
    let pages = pdfcraft_model::pages(doc);
    let index: HashMap<ObjRef, usize> = pages.iter().enumerate().map(|(i, p)| (p.obj, i)).collect();
    let mut streams: HashMap<usize, HashSet<ObjRef>> = HashMap::new();
    let mut marks: BTreeMap<usize, HashSet<ContentRef>> = BTreeMap::new();
    let mut boxes: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
    let mut seen = HashSet::from([object]);
    // The page a tag above names: the tag itself may leave it to its parent.
    let inherited = alt::elements(doc).list.into_iter().find(|e| e.object == object).and_then(|e| e.page);
    let mut stack = vec![(doc.get(object), inherited, 0usize)];
    let mut visits = MAX_VISITS;
    while let Some((item, page, depth)) = stack.pop() {
        visits -= 1;
        if visits == 0 || depth > MAX_DEPTH {
            break;
        }
        match &*item {
            Object::Ref(r) if seen.insert(*r) => stack.push((doc.get(*r), page, depth + 1)),
            Object::Array(items) if items.len() <= visits => stack.extend(items.iter().map(|i| (Arc::new(i.clone()), page, depth + 1))),
            Object::Int(mcid) => {
                if let Some(i) = page.and_then(|p| index.get(&p)) {
                    marks.entry(*i).or_default().insert((None, *mcid));
                }
            }
            Object::Dict(d) => match d.name(b"Type") {
                Some(b"MCR") => {
                    let Some(mcid) = d.get(b"MCID").and_then(|m| doc.resolve(m).as_int()) else { continue };
                    let Some(i) = alt::mcr_page(d, page).and_then(|p| index.get(&p).copied()) else { continue };
                    let own = streams.entry(i).or_insert_with(|| alt::page_streams(doc, pages.get(i).map(|p| &p.dict)));
                    marks.entry(i).or_default().insert((alt::content_stream(alt::mcr_stm(d), own), mcid));
                }
                Some(b"OBJR") => {
                    let Some(i) = alt::mcr_page(d, page).and_then(|p| index.get(&p).copied()) else { continue };
                    if let Some(rect) = d.get(b"Obj").map(|o| doc.resolve(o)).as_deref().and_then(Object::as_dict).and_then(|a| rect_of(doc, a)) {
                        add(&mut boxes, i, rect);
                    }
                }
                _ => {
                    let page = match d.get(b"Pg") {
                        Some(Object::Ref(r)) => Some(*r),
                        _ => page,
                    };
                    if let Some(kids) = d.get(b"K") {
                        stack.push((Arc::new(kids.clone()), page, depth + 1));
                    }
                }
            },
            _ => {}
        }
    }
    for (i, ids) in marks {
        let Some(page) = pages.get(i) else { continue };
        for rect in alt::content_bboxes(doc, &page.dict, &ids).into_values() {
            add(&mut boxes, i, rect);
        }
    }
    boxes.into_iter().collect()
}

fn add(boxes: &mut BTreeMap<usize, [f64; 4]>, page: usize, r: [f64; 4]) {
    if r.iter().all(|v| v.is_finite()) {
        let b = boxes.entry(page).or_insert(r);
        *b = [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
    }
}

/// An annotation's `/Rect`, its corners in order.
fn rect_of(doc: &Document, annotation: &Dict) -> Option<[f64; 4]> {
    let rect = doc.resolve(annotation.get(b"Rect")?);
    let v: Vec<f64> = rect.as_array()?.iter().filter_map(|n| doc.resolve(n).as_f64()).collect();
    let [a, b, c, d] = v[..] else { return None };
    Some([a.min(c), b.min(d), a.max(c), b.max(d)])
}
