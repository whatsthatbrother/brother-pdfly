//! Explicit data references (`<bind match="dataRef" ref="$.ORDER.NUMBER"/>`, XFA 3.3, "The bind
//! Element"): the data node an object binds to in place of the one of its own name.
//!
//! Followed: a path of plain names under the current data node (`$.a.b`, `a.b`), the record
//! (`$record.a`) or the data (`$data.form.a`, `xfa.datasets.data.form.a`), each with an index
//! (`a[2]`), and `[*]` on the last one. Anything else (a predicate, `..`, `#` classes, a data
//! connection) is not followed, and the object binds by its own name.

use super::{DataNode, DataPath, MAX_DEPTH, MAX_INDEX, Template, data_path};
use crate::model::{DataRef, DataRefBase, Node, Subform};

/// Reads a `ref`; `None` when it is not one that is followed.
pub(crate) fn parse_data_ref(text: &str) -> Option<DataRef> {
    let mut rest = text.trim();
    let mut base = DataRefBase::Here;
    // The longest first: `$record` is not the current node `$` and a name.
    for (prefix, of) in [
        ("xfa.datasets.data", DataRefBase::Data),
        ("xfa.record", DataRefBase::Record),
        ("$record", DataRefBase::Record),
        ("$data", DataRefBase::Data),
        ("$", DataRefBase::Here),
    ] {
        if let Some(after) = rest.strip_prefix(prefix).and_then(|r| r.strip_prefix('.')) {
            (rest, base) = (after, of);
            break;
        }
    }
    let segments: Vec<&str> = rest.split('.').collect();
    let (last, _) = segments.split_last()?;
    let mut path = Vec::with_capacity(segments.len());
    let mut every = false;
    for (i, seg) in segments.iter().enumerate() {
        let (name, index) = match seg.split_once('[') {
            None => (*seg, 0),
            Some((name, index)) => match index.strip_suffix(']')?.trim() {
                "*" if i + 1 == segments.len() => {
                    every = true;
                    (name, 0)
                }
                n => (name, n.parse().ok().filter(|n| *n <= MAX_INDEX)?),
            },
        };
        let name = name.trim();
        let plain = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
        if !name.starts_with(|c: char| c.is_alphabetic() || c == '_') || !name.chars().all(plain) || name == "xfa" {
            return None;
        }
        path.push((name.to_string(), index));
    }
    let indexed = last.contains('[') && !every;
    Some(DataRef { base, path, indexed })
}

/// The path `r` names from the data node at `here`; `instance`: which of the object's repeats it
/// is, each of which takes the next node of the name.
pub(super) fn resolve(r: &DataRef, tpl: &Template, here: &[(String, usize)], instance: usize) -> DataPath {
    let mut out: DataPath = match r.base {
        DataRefBase::Here => here.to_vec(),
        DataRefBase::Record => match here.first() {
            Some(record) => vec![record.clone()],
            None => tpl.root.common.name.iter().map(|n| (n.clone(), 0)).collect(),
        },
        DataRefBase::Data => DataPath::new(),
    };
    out.extend(r.path.iter().cloned());
    if !r.indexed
        && let Some((_, index)) = out.last_mut()
    {
        *index = instance;
    }
    out
}

/// The reference `node` binds through, if it has one that is followed.
pub(super) fn data_ref(node: &Node) -> Option<&DataRef> {
    match node {
        Node::Subform(sf) => sf.data_ref.as_ref(),
        Node::Field(f) => f.data_ref.as_ref(),
        Node::ExclGroup(g) => g.data_ref.as_ref(),
        Node::Area(_) | Node::Draw(_) => None,
    }
}

/// Whether any of `nodes`, or what they hold, binds through a reference that is followed.
pub(crate) fn any_data_ref(nodes: &[Node], depth: usize) -> bool {
    depth <= MAX_DEPTH
        && nodes.iter().any(|n| {
            data_ref(n).is_some()
                || match n {
                    Node::Subform(sf) => {
                        let on_pages = sf.page_set.as_ref().is_some_and(|set| set.areas.iter().any(|a| any_data_ref(&a.items, depth + 1)));
                        on_pages || any_data_ref(&sf.children, depth + 1)
                    }
                    Node::Area(a) => any_data_ref(&a.children, depth + 1),
                    _ => false,
                }
        })
}

/// How many instances of the repeating subform `sf`, in the container at `parent_som`, the data
/// holds: the nodes of its name, or of the one its data reference names. 0 for a subform that
/// doesn't repeat.
pub(crate) fn instances_in_data(tpl: &Template, data: &DataNode, sf: &Subform, parent_som: &str) -> usize {
    let Some(name) = sf.common.name.as_deref().filter(|_| sf.occur.max != Some(1)) else { return 0 };
    let parent = data_path(tpl, parent_som);
    match &sf.data_ref {
        Some(r) if !r.indexed => {
            let mut path = resolve(r, tpl, &parent, 0);
            path.pop().map_or(0, |(name, _)| data.count(&path, &name))
        }
        Some(_) => 0,
        None => data.count(&parent, name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(body: &str) -> Template {
        let xml = format!(r#"<template xmlns="http://www.xfa.org/schema/xfa-template/3.3/"><subform name="data">{body}</subform></template>"#);
        crate::parse::parse(&xml).unwrap().0
    }

    fn bound(name: &str, to: &str) -> String {
        format!(r#"<field name="{name}"><bind match="dataRef" ref="{to}"/></field>"#)
    }

    /// Fields bound through a reference read and write the node it names (#5442).
    #[test]
    fn a_data_reference_names_the_data_node() {
        let inner =
            format!(r#"<subform name="Box">{}{}{}</subform>"#, bound("Near", "$.X"), bound("Far", "$record.H.X"), bound("Top", "$data.other.X"));
        let tpl = template(&format!("{}{}{inner}", bound("Id", "$.HEAD.REQUEST_ID"), bound("Odd", "$..X")));
        let path = |som: &str| data_path(&tpl, som).iter().map(|(n, i)| format!("{n}{i}")).collect::<Vec<_>>().join("/");
        assert_eq!(path("data[0].Id[0]"), "data0/HEAD0/REQUEST_ID0");
        assert_eq!(path("data[0].Box[0].Near[0]"), "data0/Box0/X0");
        assert_eq!(path("data[0].Box[0].Far[0]"), "data0/H0/X0");
        assert_eq!(path("data[0].Box[0].Top[0]"), "other0/X0");
        assert_eq!(path("data[0].Odd[0]"), "data0/Odd0", "a reference that is not followed binds by name");
    }

    /// A repeating section bound to `$.ITEMS.ROW[*]` repeats once for each of those nodes.
    #[test]
    fn a_repeating_section_follows_its_reference() {
        let tpl = template(&format!(
            r#"<subform name="Row"><occur max="-1"/><bind match="dataRef" ref="$.ITEMS.ROW[*]"/>{}</subform>"#,
            bound("Name", "$.TEXT")
        ));
        let data = super::super::parse_datasets(
            r#"<datasets xmlns="http://www.xfa.org/schema/xfa-data/1.0/"><data><data><ITEMS><ROW><TEXT>a</TEXT></ROW><ROW><TEXT>b</TEXT></ROW></ITEMS></data></data></datasets>"#,
        )
        .unwrap();
        let Some(Node::Subform(row)) = tpl.root.children.first() else { panic!("the section") };
        assert_eq!(instances_in_data(&tpl, &data, row, "data[0]"), 2);
        assert_eq!(data.text_at(&data_path(&tpl, "data[0].Row[1].Name[0]")), Some("b"));
    }
}
