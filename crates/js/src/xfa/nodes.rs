use super::globals::{recalculate, relayout};
use super::host::{HNode, XHost, host};
use super::instances::{instance_manager, list_object};
use super::model::{MAX_DEPTH, XfaEffect};
use super::{
    Attribute, Context, JsObject, JsProxy, JsResult, JsString, JsValue, NativeFunction, ObjectInitializer, arg, as_number, clip, error, function,
    js_string, s, text,
};
use super::{objects, props};

// ── node objects ────────────────────────────────────────────────────────────────────────────

const IDX: &str = "__xfaNode";

pub(super) fn node_index(target: &JsValue, ctx: &mut Context) -> JsResult<usize> {
    let o = target.as_object().ok_or_else(|| error("not an XFA node"))?;
    let v = o.get(JsString::from(IDX), ctx)?;
    let n = v.to_number(ctx)?;
    if !n.is_finite() || n < 0.0 {
        return Err(error("not an XFA node"));
    }
    Ok(n as usize)
}

/// A Proxy standing for node `idx`.
pub(super) fn node_object(ctx: &mut Context, idx: usize) -> JsResult<JsValue> {
    let target = ObjectInitializer::new(ctx).property(JsString::from(IDX), JsValue::from(idx as f64), Attribute::READONLY).build();
    let proxy = JsProxy::builder(target).get(node_get).set(node_set).has(node_has).build(ctx)?;
    Ok(proxy.into())
}

/// An object that takes any property read or write without complaint (`this.border.fill…`,
/// `this.fillColor = …`): what a script sets there changes nothing here.
pub(super) fn sink(ctx: &mut Context) -> JsResult<JsValue> {
    let target = ObjectInitializer::new(ctx).build();
    let proxy = JsProxy::builder(target).get(sink_get).set(sink_set).build(ctx)?;
    Ok(proxy.into())
}

fn sink_get(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let key = arg(args, 1);
    if key.as_symbol().is_some() {
        return Ok(JsValue::undefined());
    }
    match text(&key, ctx)?.as_str() {
        "value" | "toString" | "valueOf" => Ok(s("")),
        _ => sink(ctx),
    }
}

fn sink_set(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(true))
}

fn node_has(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::from(true))
}

fn value_js(h: &HNode) -> JsValue {
    if h.value.is_empty() {
        return JsValue::null();
    }
    if h.numeric
        && let Some(n) = as_number(&h.value)
    {
        return JsValue::from(n);
    }
    s(&h.value)
}

/// `(idx, name)` of the child of `parent` named `name`, first instance.
pub(crate) fn child_named(h: &XHost, parent: usize, name: &str) -> Option<usize> {
    let p = h.nodes.get(parent)?;
    p.children.iter().copied().find(|&c| h.nodes.get(c).is_some_and(|n| !n.gone && &*n.name == name))
}

/// Every live instance named `name` under `parent`, in order.
pub(crate) fn instances(h: &XHost, parent: usize, name: &str) -> Vec<usize> {
    h.nodes
        .get(parent)
        .map(|p| p.children.iter().copied().filter(|&c| h.nodes.get(c).is_some_and(|n| !n.gone && &*n.name == name)).collect())
        .unwrap_or_default()
}

/// Split a SOM string at periods that separate steps. Keep `\.` in a segment's spelling
/// until it is matched against a node's name, so joining segments preserves the expression.
/// The node-name reader also stops at the start of an index.
pub(super) fn som_segments(expr: &str, split_indexes: bool) -> impl Iterator<Item = &str> {
    let mut backslash = false;
    expr.split(move |c| {
        let separator = (split_indexes && c == '[') || (c == '.' && !backslash);
        backslash = c == '\\';
        separator
    })
}

/// Resolve a SOM expression from node `from`: `$`, `$form`, `$record`, `$host`, `xfa.form…`,
/// `parent`, `..name` (descendant search), `name[n]`, `name[*]`, `_name`.
pub(crate) fn resolve_som(h: &XHost, from: usize, expr: &str) -> Vec<usize> {
    let expr = expr.trim();
    if expr.is_empty() {
        return vec![from];
    }
    let root = 0usize;
    let mut cur: Vec<usize> = vec![from];
    let mut rest = expr;
    let starts =
        [("$form", root), ("xfa.form", root), ("$record", root), ("xfa.datasets.data", root), ("xfa.record", root), ("$", from), ("this", from)];
    for (prefix, at) in starts {
        if let Some(r) = rest.strip_prefix(prefix)
            && (r.is_empty() || r.starts_with('.') || r.starts_with('['))
        {
            cur = vec![at];
            rest = r;
            break;
        }
    }
    let mut depth = 0;
    while !rest.is_empty() && depth < MAX_DEPTH {
        depth += 1;
        let descend = rest.starts_with("..");
        rest = rest.trim_start_matches('.');
        let end = som_segments(rest, true).next().map_or(rest.len(), str::len);
        let (name, after) = rest.split_at(end);
        let name = name.trim();
        let unescaped;
        let name = if name.contains(r"\.") {
            unescaped = name.replace(r"\.", ".");
            unescaped.as_str()
        } else {
            name
        };
        let (index, after) = match after.strip_prefix('[') {
            Some(a) => {
                let close = a.find(']').unwrap_or(a.len());
                let idx = a.get(..close).map(str::trim).unwrap_or("");
                (Some(idx.to_string()), a.get(close + 1..).unwrap_or(""))
            }
            None => (None, after),
        };
        rest = after;
        let mut next = Vec::new();
        for &c in &cur {
            match name {
                "" => {}
                "parent" => {
                    if let Some(p) = h.nodes.get(c).and_then(|n| n.parent) {
                        next.push(p);
                    }
                }
                _ => {
                    let mut found: Vec<usize> = if descend { descendant_instances(h, c, name, 0) } else { instances(h, c, name) };
                    // A relative name a node has no child for is looked for among its siblings
                    // and in each enclosing container, nearest first (so a field's script can
                    // say `resolveNode("otherField")`).
                    if found.is_empty() && depth == 1 && !descend {
                        let mut at = h.nodes.get(c).and_then(|n| n.parent);
                        let mut guard = 0;
                        while let Some(p) = at
                            && guard < MAX_DEPTH
                        {
                            found = instances(h, p, name);
                            if !found.is_empty() {
                                break;
                            }
                            at = h.nodes.get(p).and_then(|n| n.parent);
                            guard += 1;
                        }
                    }
                    match index.as_deref() {
                        Some("*") => next.extend(found),
                        Some(i) => {
                            if let Some(k) = i.parse::<usize>().ok().and_then(|i| found.get(i)) {
                                next.push(*k);
                            }
                        }
                        None => next.extend(found.first()),
                    }
                }
            }
        }
        // Each node once: `row[*].parent.row[*]` would otherwise multiply the list by the
        // number of rows at every step.
        let mut seen = std::collections::HashSet::with_capacity(next.len());
        next.retain(|i| seen.insert(*i));
        cur = next;
        if cur.is_empty() {
            break;
        }
    }
    cur
}

/// The sibling instances of the first matching live descendant, in document order.
pub(crate) fn descendant_instances(h: &XHost, from: usize, name: &str, depth: usize) -> Vec<usize> {
    if depth > MAX_DEPTH {
        return Vec::new();
    }
    let Some(parent) = h.nodes.get(from) else { return Vec::new() };
    for &child in parent.children.iter() {
        if let Some(node) = h.nodes.get(child)
            && !node.gone
        {
            if &*node.name == name {
                return instances(h, from, name);
            }
            let found = descendant_instances(h, child, name, depth + 1);
            if !found.is_empty() {
                return found;
            }
        }
    }
    Vec::new()
}

/// A property read on a form node's Proxy: its value (and `formattedValue` as its picture shows
/// it), attributes, relatives, methods, instance managers and children by name.
fn node_get(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let idx = node_index(&arg(args, 0), ctx)?;
    let key = arg(args, 1);
    if key.as_symbol().is_some() {
        return Ok(JsValue::undefined());
    }
    let key = text(&key, ctx)?;
    let snapshot = {
        let h = host(ctx)?.borrow();
        let Some(n) = h.nodes.get(idx) else { return Ok(JsValue::undefined()) };
        (n.name.clone(), n.som.clone(), n.kind, n.value.clone(), n.presence.clone(), n.access.clone(), n.index, n.parent, n.children.clone())
    };
    let (name, som, kind, value, presence, access, index, parent, children) = snapshot;
    // A child named like one of the members read from the properties comes first, as for the
    // properties themselves (XFA 3.3 p. 99).
    let shadowing = if props::NODE_MEMBERS.contains(&key.as_str()) { child_named(&host(ctx)?.borrow(), idx, &key) } else { None };
    if let Some(c) = shadowing {
        return node_object(ctx, c);
    }
    Ok(match key.as_str() {
        IDX => JsValue::from(idx as f64),
        "rawValue" | "value" => host(ctx)?.borrow().nodes.get(idx).map_or(JsValue::null(), value_js),
        "formattedValue" => s(&host(ctx)?.borrow().nodes.get(idx).and_then(|n| n.formatted.as_deref().map(str::to_string)).unwrap_or(value)),
        "name" => s(&name),
        "somExpression" => s(&som),
        "className" => s(kind.class_name()),
        "index" | "instanceIndex" => JsValue::from(index as f64),
        "presence" => s(&presence),
        "access" => s(&access),
        "isNull" => JsValue::from(value.is_empty()),
        "mandatory" => s(&props::node_mandatory(&host(ctx)?.borrow(), idx)),
        "fillColor" | "fontColor" | "borderColor" => {
            let path = props::shorthand_color(&key).unwrap_or_default();
            s(&props::node_color(&host(ctx)?.borrow(), idx, path))
        }
        "validationMessage" | "formatMessage" | "mandatoryMessage" => {
            let test = props::message_test(&key).unwrap_or_default();
            s(&props::node_message(&host(ctx)?.borrow(), idx, test))
        }
        "parent" => match parent {
            Some(p) => node_object(ctx, p)?,
            None => JsValue::null(),
        },
        "nodes" => {
            let live: Vec<usize> = {
                let h = host(ctx)?.borrow();
                children.iter().copied().filter(|&c| h.nodes.get(c).is_some_and(|n| !n.gone)).collect()
            };
            list_object(ctx, &live)?
        }
        "all" => {
            let live = match parent {
                Some(p) => instances(&host(ctx)?.borrow(), p, &name),
                None => vec![idx],
            };
            list_object(ctx, &live)?
        }
        "instanceManager" => match parent {
            Some(p) => instance_manager(ctx, p, &name)?,
            None => JsValue::undefined(),
        },
        "selectedIndex" => {
            let h = host(ctx)?.borrow();
            JsValue::from(selected_index(&h, idx).map_or(-1.0, |i| i as f64))
        }
        "length" if kind == super::model::XfaKind::Field => JsValue::from(props::item_pairs(&host(ctx)?.borrow(), idx).len() as f64),
        "boundItem" => list_method(ctx, idx, |h, idx, args| {
            // The value a list saves for the text it shows (a text it doesn't list, as it is).
            let shown = args.first().cloned().unwrap_or_default();
            Some(props::item_pairs(h, idx).into_iter().find(|(text, _)| *text == shown).map_or(shown, |(_, saved)| saved))
        }),
        "getDisplayItem" => list_method(ctx, idx, |h, idx, args| Some(entry(h, idx, args)?.0)),
        "getSaveItem" => list_method(ctx, idx, |h, idx, args| Some(entry(h, idx, args)?.1)),
        "clearItems" => list_method(ctx, idx, |h, idx, _| {
            h.set_items(idx, Vec::new());
            None
        }),
        "addItem" => list_method(ctx, idx, |h, idx, args| {
            let shown = args.first().cloned().unwrap_or_default();
            let mut items = props::item_pairs(h, idx);
            if items.len() < props::MAX_LIST {
                items.push((shown.clone(), args.get(1).cloned().unwrap_or(shown)));
                h.set_items(idx, items);
            }
            None
        }),
        "deleteItem" => list_method(ctx, idx, |h, idx, args| {
            let at = args.first().and_then(|a| as_number(a)).filter(|n| *n >= 0.0)? as usize;
            let mut items = props::item_pairs(h, idx);
            if at < items.len() {
                items.remove(at);
                h.set_items(idx, items);
            }
            None
        }),
        "setItems" => list_method(ctx, idx, |h, idx, args| {
            let list = args.first().cloned().unwrap_or_default();
            h.set_items(idx, list.split(',').map(str::trim).take(props::MAX_LIST).map(|t| (t.to_string(), t.to_string())).collect());
            None
        }),
        "execEvent" => list_method(ctx, idx, |h, idx, args| {
            let activity = args.first().map(|a| a.trim().to_string()).filter(|a| !a.is_empty())?;
            let som = h.nodes.get(idx).filter(|n| !n.gone)?.som.to_string();
            h.push(XfaEffect::ExecEvent { som, activity });
            None
        }),
        "execInitialize" => list_method(ctx, idx, |h, idx, _| {
            let som = h.nodes.get(idx).filter(|n| !n.gone)?.som.to_string();
            h.push(XfaEffect::ExecEvent { som, activity: "initialize".into() });
            None
        }),
        "resolveNode" => resolver(ctx, idx, false)?,
        "resolveNodes" => resolver(ctx, idx, true)?,
        "recalculate" => function(ctx, NativeFunction::from_fn_ptr(recalculate)).into(),
        "remerge" => function(ctx, NativeFunction::from_fn_ptr(relayout)).into(),
        "getAttribute" => node_method(ctx, idx, props::get_attribute),
        "getElement" => node_method(ctx, idx, props::get_element),
        "isPropertySpecified" => node_method(ctx, idx, props::is_property_specified),
        "setAttribute" | "execCalculate" | "execValidate" | "setElement" | "loadXML" | "saveXML" | "clone" => {
            function(ctx, NativeFunction::from_fn_ptr(noop)).into()
        }
        "toString" | "valueOf" | "toJSON" => function(ctx, NativeFunction::from_fn_ptr(node_to_string)).into(),
        "length" => JsValue::undefined(),
        other => {
            if let Some(child) = other.strip_prefix('_') {
                let exists = child_named(&host(ctx)?.borrow(), idx, child).is_some();
                return if exists { instance_manager(ctx, idx, child) } else { Ok(JsValue::undefined()) };
            }
            // `#border`: the property, whatever the children are called.
            if let Some(prop) = other.strip_prefix('#').filter(|p| props::NODE_PROPS.contains(p)) {
                return props::prop_object(ctx, idx, &props::node_prop_path(prop));
            }
            let found = child_named(&host(ctx)?.borrow(), idx, other);
            match found {
                Some(c) => node_object(ctx, c)?,
                // A child of the name comes first, for every name below: "XFA SOM resolves the
                // name clash in favor of the explicit naming" (XFA 3.3 p. 99).
                // Property objects (p. 78): read with the spec's defaults, written for this run
                // only.
                None if props::NODE_PROPS.contains(&other) => props::prop_object(ctx, idx, &props::node_prop_path(other))?,
                // Members not modelled yet take any read or write without complaint.
                None if SINK_MEMBERS.contains(&other) => sink(ctx)?,
                None => objects::object(ctx, idx, other)?.unwrap_or_default(),
            }
        }
    })
}

/// A method of node `idx` given its arguments as text; it answers text, or nothing.
fn list_method(ctx: &mut Context, idx: usize, f: fn(&mut XHost, usize, &[String]) -> Option<String>) -> JsValue {
    let call = NativeFunction::from_copy_closure(move |_, args, ctx| {
        let given = args.iter().take(2).filter(|a| !a.is_undefined()).map(|a| text(a, ctx)).collect::<JsResult<Vec<String>>>()?;
        Ok(f(&mut host(ctx)?.borrow_mut(), idx, &given).map_or(JsValue::null(), |t| s(&t)))
    });
    function(ctx, call).into()
}

/// The entry of a choice list a method's first argument counts to, from 0.
fn entry(h: &XHost, idx: usize, args: &[String]) -> Option<(String, String)> {
    let at = args.first().and_then(|a| as_number(a)).filter(|n| *n >= 0.0)?;
    props::item_pairs(h, idx).into_iter().nth(at as usize)
}

/// The place, from 0, of a choice list's value among its items; `None` with none picked.
fn selected_index(h: &XHost, idx: usize) -> Option<usize> {
    let value = &h.nodes.get(idx).filter(|n| !n.value.is_empty())?.value;
    props::item_pairs(h, idx).iter().position(|(_, saved)| saved == value)
}

fn node_set(_: &JsValue, args: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let idx = node_index(&arg(args, 0), ctx)?;
    let key = arg(args, 1);
    if key.as_symbol().is_some() {
        return Ok(JsValue::from(true));
    }
    let key = text(&key, ctx)?;
    let value = arg(args, 2);
    let value = if value.is_null() || value.is_undefined() { String::new() } else { text(&value, ctx)? };
    let mut h = host(ctx)?.borrow_mut();
    let Some(n) = h.nodes.get(idx) else { return Ok(JsValue::from(true)) };
    let som = n.som.to_string();
    match key.as_str() {
        "rawValue" | "value" | "formattedValue" => {
            // Not a field: the property doesn't exist, as in Acrobat, and nothing is recorded.
            h.set_value(idx, value);
        }
        "selectedIndex" => {
            // Past the list, and -1, nothing is picked.
            let items = props::item_pairs(&h, idx);
            if items.is_empty() {
                return Ok(JsValue::from(true));
            }
            let picked =
                as_number(&value).filter(|n| *n >= 0.0).and_then(|n| items.get(n as usize)).map(|(_, saved)| saved.clone()).unwrap_or_default();
            h.set_value(idx, picked);
        }
        "presence" => {
            let p = match value.as_str() {
                "hidden" | "invisible" | "inactive" | "visible" => value.clone(),
                _ => return Ok(JsValue::from(true)),
            };
            h.set_state(idx, XfaEffect::SetPresence { som, presence: p });
        }
        "access" => {
            let a = match value.as_str() {
                "open" | "readOnly" | "protected" | "nonInteractive" => value.clone(),
                _ => return Ok(JsValue::from(true)),
            };
            h.set_state(idx, XfaEffect::SetAccess { som, access: a });
        }
        // A child of the same name is what a read of the member gives (see `node_get`), so a
        // write names that child too, and doesn't reach the property; writes to a child by name
        // are not modelled, as for every other child name.
        k if props::NODE_MEMBERS.contains(&k) && child_named(&h, idx, k).is_some() => {}
        "mandatory" | "validationMessage" | "formatMessage" | "mandatoryMessage" => h.set_validation(idx, &key, clip(value)),
        "fillColor" | "fontColor" | "borderColor" => h.set_color(idx, &key, clip(value)),
        _ => {}
    }
    Ok(JsValue::from(true))
}

fn node_to_string(this: &JsValue, _: &[JsValue], ctx: &mut Context) -> JsResult<JsValue> {
    let idx = node_index(this, ctx)?;
    Ok(s(&host(ctx)?.borrow().nodes.get(idx).map(|n| n.value.clone()).unwrap_or_default()))
}

/// Node members not modelled yet: a read gives an object that takes any read or write
/// ([`sink`]) unless a child has the name.
const SINK_MEMBERS: &[&str] = &[
    "h",
    "w",
    "x",
    "y",
    "minH",
    "maxH",
    "minW",
    "maxW",
    "layout",
    "model",
    "oneOfChild",
    "locale",
    "relevant",
    "colSpan",
    "dataNode",
    "defaultValue",
    "editValue",
    "event",
    "traversal",
];

/// The node method `f` bound to node `idx`.
fn node_method(ctx: &mut Context, idx: usize, f: fn(&JsValue, &[JsValue], &JsObject, &mut Context) -> JsResult<JsValue>) -> JsValue {
    let r = props::node_ref(ctx, idx);
    function(ctx, NativeFunction::from_copy_closure_with_captures(f, r)).into()
}

pub(super) fn noop(_: &JsValue, _: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    Ok(JsValue::undefined())
}

/// `resolveNode(som)` / `resolveNodes(som)` bound to node `from`.
pub(super) fn resolver(ctx: &mut Context, from: usize, many: bool) -> JsResult<JsValue> {
    let key = ObjectInitializer::new(ctx)
        .property(js_string!("from"), JsValue::from(from as f64), Attribute::READONLY)
        .property(js_string!("many"), JsValue::from(many), Attribute::READONLY)
        .build();
    fn resolve(_: &JsValue, args: &[JsValue], key: &JsObject, ctx: &mut Context) -> JsResult<JsValue> {
        let from = key.get(js_string!("from"), ctx)?.to_number(ctx)? as usize;
        let many = key.get(js_string!("many"), ctx)?.to_boolean();
        let expr = text(&arg(args, 0), ctx)?;
        let found = resolve_som(&host(ctx)?.borrow(), from, &expr);
        // An expression that runs into an object's properties (`ui.#textEdit`, `border.edge[1]`),
        // for some of the objects it names at least: a child named as the property comes first
        // for each object on its own, in place ((child, "")).
        let props = props::resolve_into_props(&host(ctx)?.borrow(), from, &expr);
        if let Some((node, path)) = props.first().cloned() {
            {
                // Edges and corners reached past those a border lists come into being.
                let mut h = host(ctx)?.borrow_mut();
                let reached = if many { props.as_slice() } else { props.get(..1).unwrap_or_default() };
                reached.iter().filter(|(_, p)| !p.is_empty()).for_each(|(n, p)| h.instantiate(*n, p));
            }
            return match (many, path.is_empty()) {
                (true, _) => props::list_object(ctx, props),
                (false, true) => node_object(ctx, node),
                (false, false) => props::prop_object(ctx, node, &path),
            };
        }
        if many {
            return list_object(ctx, &found);
        }
        if let Some(i) = found.first() {
            return node_object(ctx, *i);
        }
        // `Table1._Row1`: the manager of the row's instances, as `Table1._Row1` is in a script
        // (upstream report #7019). Designer writes add and remove buttons so.
        let (container, last) = expr.trim().rsplit_once('.').unwrap_or(("", expr.trim()));
        if let Some(child) = last.strip_prefix('_') {
            let parent = {
                let h = host(ctx)?.borrow();
                let parent = if container.is_empty() { Some(from) } else { resolve_som(&h, from, container).first().copied() };
                parent.filter(|p| child_named(&h, *p, child).is_some())
            };
            if let Some(parent) = parent {
                return instance_manager(ctx, parent, child);
            }
        }
        // `Checks`, `Table1.Checks`: a script object, looked for outwards as a relative name is.
        let holder = {
            let h = host(ctx)?.borrow();
            if container.is_empty() { objects::holder(&h, from, last) } else { resolve_som(&h, from, container).first().copied() }
        };
        if let Some(holder) = holder
            && !many
            && let Some(found) = objects::object(ctx, holder, last)?
        {
            return Ok(found);
        }
        Ok(JsValue::null())
    }
    Ok(function(ctx, NativeFunction::from_copy_closure_with_captures(resolve, key)).into())
}
