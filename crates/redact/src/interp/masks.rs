//! Soft-mask groups under a mark (upstream report #7884).
//!
//! `gs` can set a soft mask whose shape is a transparency group: a content stream of its own,
//! which can show text and images just as a form does. The page shows them through whatever is
//! painted next, so what lies under a mark leaves the group too, and the resources are pointed at
//! the cleaned copy.

use super::{Dict, Document, HashSet, ObjRef, Object, Op, Output, RedactError, Scope, Walk, fresh_name, res_dict, xobject};
use pdfcraft_content::Pieces;

/// An ExtGState this pass wrote in place of one whose mask group held something under a mark.
pub(crate) struct MaskState {
    /// The name the rewritten content sets it by.
    pub name: Vec<u8>,
    pub state: ObjRef,
}

/// What `gs` found: the graphics state's name and matrix, and the name that replaces it, if any.
pub(super) type MaskSeen = (Vec<u8>, [f64; 6], Option<Vec<u8>>);

/// The mask group an ExtGState sets, when it is a stream of its own.
fn group_of(doc: &Document, state: &Object) -> Option<ObjRef> {
    let mask = doc.resolve(doc.resolve(state).as_dict()?.get(b"SMask")?);
    let group = mask.as_dict()?.get(b"G")?.as_ref()?;
    matches!(&*doc.resolve(&Object::Ref(group)), Object::Stream(_)).then_some(group)
}

impl Walk {
    /// Cleans the mask group the `gs` operator `op` sets, under the matrix in force (the group is
    /// placed by it, ISO 32000-2 §11.6.5.1). Returns the operator that sets the cleaned copy, or
    /// `None` when nothing in the group lies under a mark.
    pub(super) fn soft_mask(&mut self, doc: &mut Document, scope: &mut Scope<'_>, resources: &Dict, op: &Op) -> Option<Op> {
        // Remove Hidden Information has no marks: it doesn't read masks.
        if scope.rects.is_empty() {
            return None;
        }
        let name = op.last_name()?.to_vec();
        let state = self.ext_gstates.get(&name)?.clone();
        let group = group_of(doc, &state)?;
        let ctm = self.gs.ctm.0;
        // A page can set the same state for every object it draws: each place is read once.
        if let Some((_, _, new)) = self.masks.iter().find(|(n, m, _)| *n == name && *m == ctm) {
            return new.clone().map(|new| Op::new("gs", vec![Object::Name(new)]));
        }
        const GROUP: &[u8] = b"G";
        let mut drawn = Dict::from_iter([(GROUP.to_vec(), Object::Ref(group))]);
        let mut out = Output::default();
        let draw = Op::new("Do", vec![Object::Name(GROUP.to_vec())]);
        let result = xobject(doc, scope, &draw, &self.gs, resources, &mut drawn, &mut out);
        let cleaned = out.xobjects.pop().map(|(_, r)| r);
        self.absorb(out);
        let new = match (result, cleaned) {
            (None, _) => None,
            (Some(Some(_)), Some(cleaned)) => {
                let mut state = doc.resolve(&state).as_dict().cloned().unwrap_or_default();
                let mut mask = state.get(b"SMask").and_then(|m| doc.resolve(m).as_dict().cloned()).unwrap_or_default();
                mask.set(b"G".to_vec(), Object::Ref(cleaned));
                state.set(b"SMask".to_vec(), Object::Dict(mask));
                let state = doc.add(Object::Dict(state));
                let new = fresh_name(scope, &self.ext_gstates);
                self.ext_gstates.set(new.clone(), Object::Ref(state));
                self.out.masks.push(MaskState { name: new.clone(), state });
                self.out.doomed_groups.push(group);
                Some(new)
            }
            // Without its mask the paint would show in full, so a mask that can't be read refuses.
            _ => {
                self.out.error.get_or_insert_with(|| RedactError::Refused("a transparency mask under a mark can't be read".into()));
                None
            }
        };
        self.masks.push((name, ctm, new.clone()));
        new.map(|new| Op::new("gs", vec![Object::Name(new)]))
    }

    /// Takes over what reading a mask group found.
    fn absorb(&mut self, inner: Output) {
        let out = &mut self.out;
        out.doomed.extend(inner.doomed);
        out.doomed_groups.extend(inner.doomed_groups);
        out.patterns_painted.extend(inner.patterns_painted);
        out.keeps_all_patterns |= inner.keeps_all_patterns;
        out.retired_properties.extend(inner.retired_properties);
        out.residue += inner.residue;
        out.vertical |= inner.vertical;
        out.dropped_codes |= inner.dropped_codes;
        out.ambiguous |= inner.ambiguous;
        out.unparsed |= inner.unparsed;
        out.tag_changes.extend(inner.tag_changes);
        if out.error.is_none() {
            out.error = inner.error;
        }
    }
}

/// Every graphics state name that `content` sets, and those set by what draws through the same
/// resources: forms and mask groups without resources of their own. `None` when one can't be read.
fn states_set(doc: &Document, res: &Dict, content: &[Vec<u8>]) -> Option<HashSet<Vec<u8>>> {
    fn note(data: &[Vec<u8>], names: &mut HashSet<Vec<u8>>) {
        let ops = Pieces::join(data).parse().ops;
        names.extend(ops.iter().filter(|op| op.op == b"gs").filter_map(|op| op.last_name().map(<[u8]>::to_vec)));
    }
    let mut names = HashSet::new();
    note(content, &mut names);
    let forms: Vec<ObjRef> = res_dict(doc, res, b"XObject").iter().filter_map(|(_, x)| x.as_ref()).collect();
    let groups: Vec<ObjRef> = res_dict(doc, res, b"ExtGState").iter().filter_map(|(_, s)| group_of(doc, s)).collect();
    let mut seen = HashSet::new();
    for r in forms.into_iter().chain(groups) {
        let object = doc.resolve(&Object::Ref(r));
        let Object::Stream(s) = &*object else { continue };
        let image = s.dict.get(b"Subtype").is_some_and(|t| doc.resolve(t).as_name() == Some(b"Image"));
        let own = s.dict.get(b"Resources").is_some_and(|r| doc.resolve(r).as_dict().is_some());
        if image || own || !seen.insert(r) {
            continue;
        }
        note(&[doc.with_direct_parms(s).decoded().ok()?], &mut names);
    }
    Some(names)
}

/// Adds the states written for `masks` to the resources `res`, and takes out those `content` no
/// longer sets whose mask group is among `doomed`. Returns whether `res` changed.
pub(crate) fn install(
    doc: &Document,
    res: &mut Dict,
    masks: &[MaskState],
    doomed: &HashSet<ObjRef>,
    content: &[Vec<u8>],
) -> Result<bool, RedactError> {
    let mut states = res_dict(doc, res, b"ExtGState");
    let old: Vec<Vec<u8>> = states.iter().filter(|(_, s)| group_of(doc, s).is_some_and(|g| doomed.contains(&g))).map(|(n, _)| n.to_vec()).collect();
    if masks.is_empty() && old.is_empty() {
        return Ok(false);
    }
    let used = if old.is_empty() { Some(HashSet::new()) } else { states_set(doc, res, content) };
    let used = used.ok_or_else(|| RedactError::Refused("a form that may still set a redacted transparency mask can't be read".into()))?;
    let mut changed = false;
    for mask in masks {
        states.set(mask.name.clone(), Object::Ref(mask.state));
        changed = true;
    }
    for name in old.iter().filter(|name| !used.contains(*name)) {
        states.remove(name);
        changed = true;
    }
    res.set(b"ExtGState".to_vec(), Object::Dict(states));
    Ok(changed)
}

/// Takes the states of the `doomed` mask groups out of every resource dictionary a full save would
/// write, unless something that draws through it still sets them (another page shows the same
/// mask, or this one shows it outside the marks). A group that nothing shows and that some other
/// reference still keeps refuses the redaction.
pub(crate) fn unlink_groups(doc: &mut Document, doomed: &[ObjRef]) -> Result<(), RedactError> {
    if doomed.is_empty() {
        return Ok(());
    }
    let doomed = super::prune::with_aliases(doc, doomed);
    let mut users: super::HashMap<ObjRef, Vec<ObjRef>> = super::prune::resource_holders(doc).0.into_iter().collect();
    let index: super::HashMap<ObjRef, usize> = pdfcraft_model::pages(doc).iter().enumerate().map(|(i, p)| (p.obj, i)).collect();
    let mut shown = HashSet::new();
    let mut numbers: Vec<u32> = pdfcraft_cos::reachable_objects(doc)?.into_iter().collect();
    numbers.sort_unstable();
    for number in numbers {
        let r = ObjRef::new(number, doc.generation(number));
        let object = doc.get(r);
        let Some(dict) = object.as_dict() else { continue };
        let Some(mut res) = dict.get(b"Resources").and_then(|x| doc.resolve(x).as_dict().cloned()) else { continue };
        let holds = |res: &Dict| {
            res_dict(doc, res, b"ExtGState").iter().filter_map(|(_, s)| group_of(doc, s)).filter(|g| doomed.contains(g)).collect::<Vec<_>>()
        };
        if holds(&res).is_empty() {
            continue;
        }
        let mut content = Vec::new();
        if let Object::Stream(s) = &*object {
            content.push(doc.with_direct_parms(s).decoded()?);
        }
        for user in users.remove(&r).unwrap_or_default() {
            let page = doc.get(user).as_dict().cloned().unwrap_or_default();
            content.extend(crate::page_streams(doc, &page, index.get(&user).copied().unwrap_or(0))?.1);
        }
        let changed = install(doc, &mut res, &[], &doomed, &content)?;
        shown.extend(holds(&res));
        if changed {
            doc.update_dict(r, |d| d.set(b"Resources".to_vec(), Object::Dict(res)))?;
        }
    }
    let reachable = pdfcraft_cos::reachable_objects(doc)?;
    if doomed.iter().any(|g| reachable.contains(&g.num) && !shown.iter().any(|s: &ObjRef| s.num == g.num)) {
        return Err(RedactError::Refused("a transparency mask that held redacted content is still used elsewhere in the file".into()));
    }
    Ok(())
}
