//! Explicit data references (`<bind match="dataRef" ref="$.ORDER.NUMBER"/>`, XFA 3.3, "The bind
//! Element"): the data node an object binds to in place of the one of its own name.
//!
//! Followed: a path of plain names under the current data node (`$.a.b`, `a.b`), the record
//! (`$record.a`) or the data (`$data.form.a`, `xfa.datasets.data.form.a`), each with an index
//! (`a[2]`), and `[*]` on the last one. Anything else (a predicate, `..`, `#` classes, a data
//! connection) is not followed, and the object binds by its own name.

use std::collections::HashMap;

use super::{DataNode, DataPath, MAX_DEPTH, MAX_INDEX, Template, data_path};
use crate::model::{DataRef, DataRefBase, Node, SomIndices, Subform};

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

/// Most data nodes looked through for the names of global fields.
const MAX_GLOBAL_NODES: usize = 200_000;

/// Binds what `match="global"` names (XFA 3.3, "The bind Element"; upstream report #5484). Such an
/// object takes the data node of its name in its own scope when the data has one there. Without it,
/// it takes the first value of that name anywhere in the data, or the node of the first global
/// object of the name, so all of them share one. `data`: the data the form is bound to.
pub(crate) fn resolve_globals(tpl: &mut Template, data: Option<&DataNode>) {
    fn is_global(n: &Node) -> bool {
        match n {
            Node::Field(f) => f.data_global && f.data_ref.is_none(),
            Node::ExclGroup(g) => g.data_global && g.data_ref.is_none(),
            _ => false,
        }
    }
    /// The global objects under `nodes`, in document order, each with its SOM path.
    fn collect(nodes: &[Node], som: &str, out: &mut Vec<(String, String)>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        let sibs = SomIndices::of(nodes);
        for (i, n) in nodes.iter().enumerate() {
            let name = n.common().name.as_deref();
            let here = name.map_or_else(|| som.to_string(), |name| format!("{som}.{name}[{}]", sibs.at(i)));
            match n {
                Node::Subform(sf) => collect(&sf.children, &here, out, depth + 1),
                Node::Area(a) => collect(&a.children, &here, out, depth + 1),
                // One without a name binds to nothing, and is only counted.
                _ if is_global(n) => out.push((name.unwrap_or_default().to_string(), here)),
                _ => {}
            }
        }
    }
    /// Gives them `refs`, in the same order.
    fn bind(nodes: &mut [Node], refs: &mut impl Iterator<Item = Option<DataRef>>, depth: usize) {
        if depth > MAX_DEPTH {
            return;
        }
        for n in nodes {
            let global = is_global(n);
            match n {
                Node::Subform(sf) => bind(&mut sf.children, refs, depth + 1),
                Node::Area(a) => bind(&mut a.children, refs, depth + 1),
                Node::Field(f) if global => f.data_ref = refs.next().flatten(),
                Node::ExclGroup(g) if global => g.data_ref = refs.next().flatten(),
                _ => {}
            }
        }
    }
    /// The first value of each of `names` in the data.
    fn find(n: &DataNode, names: &mut HashMap<String, Option<DataPath>>, path: &mut DataPath, budget: &mut usize) {
        if path.len() > MAX_DEPTH {
            return;
        }
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for c in &n.children {
            let Some(left) = budget.checked_sub(1) else { return };
            *budget = left;
            let count = seen.entry(c.name.as_str()).or_default();
            path.push((c.name.clone(), *count));
            *count += 1;
            if let Some(slot @ None) = names.get_mut(&c.name)
                && !c.group
                && (c.children.is_empty() || c.holds_picks())
            {
                *slot = Some(path.clone());
            }
            find(c, names, path, budget);
            path.pop();
        }
    }

    let mut globals = Vec::new();
    let root = tpl.root.common.name.as_ref().map(|n| format!("{n}[0]")).unwrap_or_default();
    collect(&tpl.root.children, &root, &mut globals, 0);
    if globals.is_empty() {
        return;
    }
    let mut at: HashMap<String, Option<DataPath>> = globals.iter().map(|(name, _)| (name.clone(), None)).collect();
    if let Some(data) = data {
        find(data, &mut at, &mut DataPath::new(), &mut { MAX_GLOBAL_NODES });
    }
    let refs: Vec<Option<DataRef>> = globals
        .iter()
        .map(|(name, som)| {
            let own = data_path(tpl, som);
            if name.is_empty() || data.is_some_and(|d| d.get(&own).is_some()) {
                return None;
            }
            match at.get_mut(name)? {
                Some(path) => Some(DataRef { base: DataRefBase::Data, path: path.clone(), indexed: true }),
                slot => {
                    *slot = Some(own);
                    None
                }
            }
        })
        .collect();
    tpl.data_refs |= refs.iter().any(Option::is_some);
    bind(&mut tpl.root.children, &mut refs.into_iter(), 0);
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

    /// #5484: a global group or field with no data node of its own takes the value of its name from
    /// elsewhere in the data; one that has its own keeps it, and those the data doesn't hold share one.
    #[test]
    fn a_global_object_finds_its_value_anywhere_in_the_data() {
        let global = |name: &str| format!(r#"<exclGroup name="{name}"><bind match="global"/></exclGroup>"#);
        let field = |name: &str| format!(r#"<field name="{name}"><bind match="global"/></field>"#);
        let section = |name: &str| format!(r#"<subform name="{name}">{}{}{}</subform>"#, global("Pizza"), field("Own"), field("New"));
        let mut tpl = template(&format!("{}{}", section("One"), section("Two")));
        let data = super::super::parse_datasets(
            r#"<datasets xmlns="http://www.xfa.org/schema/xfa-data/1.0/"><data><data><One><Own>a</Own></One><Two><Own>b</Own></Two><Pizza>Yes</Pizza></data></data></datasets>"#,
        )
        .unwrap();
        resolve_globals(&mut tpl, Some(&data));
        let at = |som: &str| data.text_at(&data_path(&tpl, som));
        assert_eq!(at("data[0].One[0].Pizza[0]"), Some("Yes"));
        assert_eq!(at("data[0].Two[0].Pizza[0]"), Some("Yes"));
        assert_eq!(at("data[0].One[0].Own[0]"), Some("a"));
        assert_eq!(at("data[0].Two[0].Own[0]"), Some("b"));
        assert_eq!(data_path(&tpl, "data[0].One[0].New[0]"), data_path(&tpl, "data[0].Two[0].New[0]"));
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
