//! What moves and changes with a member of a group of comments (`/RT /Group`, ISO 32000-2 §12.5.6.2): moving one or
//! changing its look acts on the whole group (#5516).

use super::info::is_group_subordinate;
use super::lookup::{annot_dict, annots, is_comment_dict, page_ref, page_refs};
use super::modify::flags;
use super::types::FLAG_LOCKED;
use super::{AnnotError, Dict, Document, HashMap, ObjRef, Object};

/// How many subordinates of subordinates are followed up to a primary.
const MAX_DEPTH: usize = 16;

/// In a document of up to this many pages a group is found whatever pages its members are on.
const SEARCHED_PAGES: usize = 300;

/// The other members of the group `r`, on page `page`, belongs to, each once: none for a comment that is in no group.
/// Refused when one of them is locked. In a document of more than [`SEARCHED_PAGES`] pages the others are read only when
/// this one has a subordinate, so that changing an ordinary comment costs no more in a long document; there a primary
/// whose subordinates are all on other pages is missed.
pub(crate) fn others(doc: &Document, page: usize, r: ObjRef) -> Result<Vec<ObjRef>, AnnotError> {
    let grouped = |entry: &Object| entry.as_ref().is_some_and(|m| doc.get(m).as_dict().is_some_and(is_group_subordinate));
    let pages = page_refs(doc)?;
    if !annots(doc, page_ref(doc, page)?).iter().any(grouped) && pages.len() > SEARCHED_PAGES {
        return Ok(Vec::new());
    }
    // Each subordinate with the comment it hangs off.
    let mut under: HashMap<ObjRef, ObjRef> = HashMap::new();
    let mut listed = Vec::new();
    for page in pages {
        for entry in annots(doc, page) {
            let Some(member) = entry.as_ref() else { continue };
            let object = doc.get(member);
            let Some(d) = object.as_dict().filter(|d| is_group_subordinate(d) && is_comment_dict(d)) else { continue };
            if let Some(over) = d.reference(b"IRT")
                && under.insert(member, over).is_none()
            {
                listed.push(member);
            }
        }
    }
    let primary = |mut at: ObjRef| {
        for _ in 0..MAX_DEPTH {
            match under.get(&at) {
                Some(&over) => at = over,
                None => return Some(at),
            }
        }
        None
    };
    let Some(own) = primary(r) else { return Ok(Vec::new()) };
    if !doc.get(own).as_dict().is_some_and(is_comment_dict) {
        return Ok(Vec::new());
    }
    listed.retain(|&member| primary(member) == Some(own));
    if listed.is_empty() {
        return Ok(Vec::new());
    }
    listed.push(own);
    listed.retain(|&member| member != r);
    if listed.iter().any(|&member| flags(doc, member) & FLAG_LOCKED != 0) {
        return Err(AnnotError::Invalid("a comment in its group is locked".into()));
    }
    Ok(listed)
}

/// Runs `change` on each of `members`; when one refuses, they and their pop-ups are put back as they were.
pub(crate) fn all_or_nothing(
    doc: &mut Document,
    members: &[ObjRef],
    mut change: impl FnMut(&mut Document, ObjRef) -> Result<(), AnnotError>,
) -> Result<(), AnnotError> {
    let mut before: Vec<(ObjRef, Dict)> = Vec::new();
    for &member in members {
        let d = annot_dict(doc, member);
        if let Some(popup) = d.reference(b"Popup")
            && let Some(p) = doc.get(popup).as_dict()
        {
            before.push((popup, p.clone()));
        }
        before.push((member, d));
        if let Err(e) = change(doc, member) {
            for (r, d) in before.into_iter().rev() {
                doc.set(r, Object::Dict(d));
            }
            return Err(e);
        }
    }
    Ok(())
}
