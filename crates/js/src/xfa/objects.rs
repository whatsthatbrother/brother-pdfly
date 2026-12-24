//! Script objects: the named `<script>`s and values a subform's `<variables>` holds (XFA 3.3,
//! "The variables element"). A form keeps the functions its events share there and calls them as
//! `Checks.required(field)` from any object below the subform.
//!
//! Each object runs once in a script's run, when it is first named, in a global scope of its own
//! that falls back to the run's: what it declares with `function` and `var` are its members, and
//! `xfa`, `event`, `app` and the names in scope are there as in the script that named it. Like
//! every other variable, an object's are new in each script's run; the forms seen here keep what
//! must last in hidden fields.

use super::host::{XHost, host};
use super::model::{MAX_DEPTH, XfaKind};
use super::props::XfaProp;
use super::{Attribute, Context, JsResult, JsString, JsValue, ObjectInitializer, Source, error, js_string, refuse_past, s};

/// The global that holds the script objects made so far in the run, each under its node's index and
/// its name, and the run's own global object under `run`.
const MADE: &str = "__xfa_objects";

/// Longest script object, in bytes: one form seen keeps its labels in ten languages, 1 MB each.
const MAX_OBJECT_BYTES: usize = 2 << 20;

/// Get ready for a run's script objects.
pub(super) fn install(ctx: &mut Context) -> JsResult<()> {
    let run = ctx.global_object();
    let made = ObjectInitializer::new(ctx).property(js_string!("run"), run, Attribute::READONLY).build();
    ctx.register_global_property(JsString::from(MADE), made, Attribute::empty())
}

/// The entries of the `<variables>` of node `idx` that a script reaches by name.
fn entries(h: &XHost, idx: usize) -> impl Iterator<Item = (&str, &XfaProp)> {
    let node = h.nodes.get(idx).filter(|n| !n.gone && n.kind == XfaKind::Subform);
    node.into_iter()
        .flat_map(|n| n.props.elements.iter())
        .filter(|p| p.tag == "variables")
        .flat_map(|p| p.children.iter())
        .filter_map(|p| Some((attribute(p, "name").filter(|n| !n.is_empty())?, p)))
        // A FormCalc script object would need the other interpreter: left out, so its name stays
        // undefined and the script that needs it says so.
        .filter(|(_, p)| p.tag != "script" || attribute(p, "contentType").is_some_and(|t| t.to_ascii_lowercase().contains("javascript")))
}

fn attribute<'a>(p: &'a XfaProp, name: &str) -> Option<&'a str> {
    p.attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

/// The names in the `<variables>` of node `idx`.
pub(super) fn names(h: &XHost, idx: usize) -> Vec<String> {
    entries(h, idx).map(|(name, _)| name.to_string()).collect()
}

/// The nearest node, from `from` outwards, whose `<variables>` holds `name`.
pub(super) fn holder(h: &XHost, from: usize, name: &str) -> Option<usize> {
    let mut at = Some(from);
    for _ in 0..MAX_DEPTH {
        let node = at?;
        if entries(h, node).any(|(n, _)| n == name) {
            return Some(node);
        }
        at = h.nodes.get(node).and_then(|n| n.parent);
    }
    None
}

/// The object `name` of the `<variables>` of node `idx`, made now if the run hasn't named it yet;
/// `None` when there is none of that name.
pub(super) fn object(ctx: &mut Context, idx: usize, name: &str) -> JsResult<Option<JsValue>> {
    let found = {
        let h = host(ctx)?.borrow();
        entries(&h, idx).find(|(n, _)| *n == name).map(|(_, p)| (p.tag == "script", p.text.clone()))
    };
    let Some((is_script, content)) = found else { return Ok(None) };
    let content = content.unwrap_or_default();
    if !is_script {
        let value = ObjectInitializer::new(ctx)
            .property(js_string!("name"), s(name), Attribute::READONLY)
            .property(js_string!("value"), s(&content), Attribute::all())
            .build();
        return Ok(Some(value.into()));
    }
    let kept = ctx.global_object().get(JsString::from(MADE), ctx)?;
    let made = kept.as_object().ok_or_else(|| error("script objects are not set up"))?;
    let key = JsString::from(format!("{idx} {name}"));
    let known = made.get(key.clone(), ctx)?;
    if !known.is_undefined() {
        return Ok(Some(known));
    }
    if let Some(why) = refuse_past(&content, MAX_OBJECT_BYTES) {
        return Err(error(format!("script object {name}: {why}")));
    }
    let run = made.get(js_string!("run"), ctx)?;
    let realm = ctx.create_realm()?;
    let outer = ctx.enter_realm(realm);
    let scope = ctx.global_object();
    // The run's own globals (`xfa`, the names in scope) are found behind the object's. The
    // engine's built-ins are in both, so the fallback only gives what the object lacks.
    scope.set_prototype(run.as_object());
    // Kept before it runs: script objects name each other, and themselves.
    let kept = made.set(key, scope.clone(), false, ctx);
    let ran = kept.and_then(|_| ctx.eval(Source::from_bytes(content.as_bytes())));
    ctx.enter_realm(outer);
    ran.map_err(|e| error(format!("script object {name}: {e}")))?;
    Ok(Some(scope.into()))
}
