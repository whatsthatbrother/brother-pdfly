//! Field Properties ▸ Actions: what a field does on each trigger (§12.6.3, Table 197: the
//! widget's `/A` for Mouse Up and its `/AA` D, E, X, Fo, Bl for the others).

use pdfcraft_cos::{Dict, Document, Object, PdfString};

use crate::{DocumentTrigger, FormError, fields};

/// The Actions tab's triggers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Trigger {
    MouseUp,
    MouseDown,
    MouseEnter,
    MouseExit,
    OnFocus,
    OnBlur,
}

impl Trigger {
    pub const ALL: [Trigger; 6] = [Trigger::MouseUp, Trigger::MouseDown, Trigger::MouseEnter, Trigger::MouseExit, Trigger::OnFocus, Trigger::OnBlur];

    pub fn label(self) -> &'static str {
        match self {
            Trigger::MouseUp => "Mouse Up",
            Trigger::MouseDown => "Mouse Down",
            Trigger::MouseEnter => "Mouse Enter",
            Trigger::MouseExit => "Mouse Exit",
            Trigger::OnFocus => "On Focus",
            Trigger::OnBlur => "On Blur",
        }
    }

    /// Snake-case id (agents).
    pub fn id(self) -> &'static str {
        match self {
            Trigger::MouseUp => "mouse_up",
            Trigger::MouseDown => "mouse_down",
            Trigger::MouseEnter => "mouse_enter",
            Trigger::MouseExit => "mouse_exit",
            Trigger::OnFocus => "on_focus",
            Trigger::OnBlur => "on_blur",
        }
    }

    pub fn from_id(id: &str) -> Option<Trigger> {
        Trigger::ALL.into_iter().find(|t| t.id() == id)
    }

    /// The `/AA` key (`None`: Mouse Up lives in `/A`).
    fn key(self) -> Option<&'static [u8]> {
        match self {
            Trigger::MouseUp => None,
            Trigger::MouseDown => Some(b"D"),
            Trigger::MouseEnter => Some(b"E"),
            Trigger::MouseExit => Some(b"X"),
            Trigger::OnFocus => Some(b"Fo"),
            Trigger::OnBlur => Some(b"Bl"),
        }
    }
}

/// The Actions tab's "Select Action" choices.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldAction {
    /// Run a JavaScript.
    JavaScript(String),
    /// Open a web link.
    Uri(String),
    /// Reset a form: the listed fields, or every field when empty.
    Reset(Vec<String>),
    /// Execute a menu item (a named action: Print, NextPage, PrevPage, FirstPage, LastPage).
    Named(String),
    /// Go to a page view (0-based page).
    GoTo(usize),
    /// Show/hide a field.
    ShowHide { fields: Vec<String>, hide: bool },
    /// Submit a form.
    Submit(String),
    /// An action of another type, kept as it is.
    Other(String),
}

impl FieldAction {
    /// How the Actions tab lists it.
    pub fn describe(&self) -> String {
        match self {
            FieldAction::JavaScript(_) => "Run a JavaScript".into(),
            FieldAction::Uri(u) => format!("Open a web link: {u}"),
            FieldAction::Reset(f) if f.is_empty() => "Reset a form".into(),
            FieldAction::Reset(f) => format!("Reset a form: {}", f.join(", ")),
            FieldAction::Named(n) => format!("Execute a menu item: {n}"),
            FieldAction::GoTo(p) => format!("Go to a page view: page {}", p + 1),
            FieldAction::ShowHide { fields, hide } => format!("{} a field: {}", if *hide { "Hide" } else { "Show" }, fields.join(", ")),
            FieldAction::Submit(u) => format!("Submit a form: {u}"),
            FieldAction::Other(s) => s.clone(),
        }
    }
}

/// The action `o`, by its type's name where this module can't say more of it (a destination it can't follow, say).
fn read(doc: &Document, o: &Object, pages: &[pdfcraft_cos::ObjRef], scripts: &mut pdfcraft_cos::DecodeBudget) -> Option<FieldAction> {
    read_known(doc, o, pages, scripts).or_else(|| {
        let action = doc.resolve(o);
        Some(FieldAction::Other(String::from_utf8_lossy(action.as_dict()?.name(b"S")?).into_owned()))
    })
}

fn read_known(doc: &Document, o: &Object, pages: &[pdfcraft_cos::ObjRef], scripts: &mut pdfcraft_cos::DecodeBudget) -> Option<FieldAction> {
    let a = doc.resolve(o);
    let d = a.as_dict()?;
    Some(match d.name(b"S")? {
        b"JavaScript" => FieldAction::JavaScript(crate::script(doc, o, scripts).unwrap_or_default()),
        b"URI" => FieldAction::Uri(d.get(b"URI").and_then(|u| doc.resolve(u).as_string().map(|s| s.to_text())).unwrap_or_default()),
        b"ResetForm" => FieldAction::Reset(d.get(b"Fields").map(|f| crate::read::action_fields(doc, f)).unwrap_or_default()),
        b"Named" => FieldAction::Named(d.name(b"N").map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default()),
        b"GoTo" => {
            let dest = d.get(b"D").map(|x| doc.resolve(x))?;
            let target = dest.as_array()?.first()?.as_ref()?;
            FieldAction::GoTo(pages.iter().position(|p| *p == target)?)
        }
        b"Hide" => FieldAction::ShowHide {
            fields: d.get(b"T").map(|t| crate::read::action_fields(doc, t)).unwrap_or_default(),
            hide: !d.get(b"H").is_some_and(|h| matches!(&*doc.resolve(h), Object::Bool(false))),
        },
        b"SubmitForm" => FieldAction::Submit(
            d.get(b"F")
                .map(|f| doc.resolve(f))
                .and_then(|f| {
                    f.as_string()
                        .map(|s| s.to_text())
                        .or_else(|| f.as_dict().and_then(|fd| fd.get(b"F")).and_then(|x| doc.resolve(x).as_string().map(|s| s.to_text())))
                })
                .unwrap_or_default(),
        ),
        other => FieldAction::Other(String::from_utf8_lossy(other).into_owned()),
    })
}

/// The JavaScript widget annotation `widget` runs for `trigger` (ISO 32000-2 Table 197: `/A`
/// or `/AA /U` for Mouse Up, the other `/AA` entries for the rest): that action's, when it is a
/// JavaScript action, then those of the actions chained after it with `/Next`, in the order
/// they run (bounded as [`crate::document_action_scripts`] is). Reads only the widget's own
/// dictionary, so a pointer moving over a large form costs nothing per field.
pub fn widget_scripts(doc: &Document, widget: pdfcraft_cos::ObjRef, trigger: Trigger) -> Vec<String> {
    let w = doc.get(widget);
    let Some(wd) = w.as_dict() else { return Vec::new() };
    let action = match trigger.key() {
        None => wd.get(b"A").cloned().or_else(|| wd.get(b"AA").map(|a| doc.resolve(a)).and_then(|a| a.as_dict()?.get(b"U").cloned())),
        Some(k) => wd.get(b"AA").map(|a| doc.resolve(a)).and_then(|a| a.as_dict()?.get(k).cloned()),
    };
    crate::scripting::chained_scripts(doc, action)
}

/// The actions of field `name` (its first widget), by trigger, in the tab's order. A trigger has one entry for each of its
/// actions, in the order they run: its own, then those chained after it.
pub fn field_actions(doc: &Document, name: &str) -> Result<Vec<(Trigger, FieldAction)>, FormError> {
    let all = fields(doc);
    let f = all.iter().find(|f| f.name == name).ok_or_else(|| FormError::NoSuchField(name.into()))?;
    let pages = crate::page_refs(doc);
    let Some(w) = f.widgets.first() else { return Ok(Vec::new()) };
    let wd = doc.get(w.obj).as_dict().cloned().unwrap_or_default();
    let mut scripts = crate::script_budget();
    let mut out = Vec::new();
    for t in Trigger::ALL {
        let (actions, _) = crate::scripting::action_chain(doc, on_trigger(doc, &wd, t));
        out.extend(actions.iter().filter_map(|a| read(doc, a, &pages, &mut scripts)).map(|a| (t, a)));
    }
    Ok(out)
}

/// The action widget `wd` has for `t`.
fn on_trigger(doc: &Document, wd: &Dict, t: Trigger) -> Option<Object> {
    let additional = |key: &[u8]| wd.get(b"AA").map(|a| doc.resolve(a)).and_then(|a| a.as_dict()?.get(key).cloned());
    match t.key() {
        None => wd.get(b"A").cloned().or_else(|| additional(b"U")),
        Some(key) => additional(key),
    }
}

fn write(doc: &mut Document, a: &FieldAction, pages: &[pdfcraft_cos::ObjRef]) -> Result<Option<Object>, FormError> {
    let mut d = Dict::new();
    d.set(b"Type".to_vec(), Object::name("Action"));
    let list = |v: &[String]| Object::Array(v.iter().map(|s| Object::String(PdfString::text(s))).collect());
    match a {
        FieldAction::JavaScript(js) => {
            d.set(b"S".to_vec(), Object::name("JavaScript"));
            d.set(b"JS".to_vec(), PdfString::text(js));
        }
        FieldAction::Uri(u) => {
            d.set(b"S".to_vec(), Object::name("URI"));
            d.set(b"URI".to_vec(), PdfString::literal(u.as_bytes().to_vec()));
        }
        FieldAction::Reset(f) => {
            d.set(b"S".to_vec(), Object::name("ResetForm"));
            if !f.is_empty() {
                d.set(b"Fields".to_vec(), list(f));
            }
        }
        FieldAction::Named(n) => {
            d.set(b"S".to_vec(), Object::name("Named"));
            d.set(b"N".to_vec(), Object::name(n));
        }
        FieldAction::GoTo(p) => {
            let page = *pages.get(*p).ok_or_else(|| FormError::Invalid(format!("the document has no page {}", p + 1)))?;
            d.set(b"S".to_vec(), Object::name("GoTo"));
            d.set(b"D".to_vec(), Object::Array(vec![Object::Ref(page), Object::name("Fit")]));
        }
        FieldAction::ShowHide { fields, hide } => {
            d.set(b"S".to_vec(), Object::name("Hide"));
            d.set(b"T".to_vec(), list(fields));
            d.set(b"H".to_vec(), Object::Bool(*hide));
        }
        FieldAction::Submit(u) => {
            d.set(b"S".to_vec(), Object::name("SubmitForm"));
            let mut fs = Dict::new();
            fs.set(b"FS".to_vec(), Object::name("URL"));
            fs.set(b"F".to_vec(), PdfString::literal(u.as_bytes().to_vec()));
            d.set(b"F".to_vec(), Object::Dict(fs));
            // HTML form format, as Acrobat's default for web servers (ExportFormat, bit 3).
            d.set(b"Flags".to_vec(), Object::Int(4));
        }
        FieldAction::Other(_) => return Ok(None),
    }
    Ok(Some(Object::Ref(doc.add(Object::Dict(d)))))
}

/// An action of the document, and what it reads as.
type Known = (Object, FieldAction);

/// The chain `wanted` as the document's own: its first action, each one with the next after it. An action that is
/// already there (in `own`, or else in `others`) is taken with the keys this module doesn't read; `None` for no actions.
fn write_chain(
    doc: &mut Document,
    pages: &[pdfcraft_cos::ObjRef],
    wanted: &[&FieldAction],
    own: &[Known],
    others: &[Known],
) -> Result<Option<Object>, FormError> {
    // Only the first changed: what is chained after it stays as the document has it.
    if let (Some((first, rest)), Some((old, kept))) = (wanted.split_first(), own.split_first())
        && !matches!(first, FieldAction::Other(_))
        && rest.iter().copied().eq(kept.iter().map(|(_, action)| action))
    {
        let next = doc.resolve(&old.0).as_dict().and_then(|d| d.get(b"Next").cloned());
        let new = write(doc, first, pages)?;
        if let (Some(Object::Ref(r)), Some(next)) = (&new, next) {
            doc.update_dict(*r, |d| d.set(b"Next".to_vec(), next))?;
        }
        return Ok(new);
    }
    let mut free: Vec<&Known> = own.iter().chain(others).collect();
    let mut chain = Vec::with_capacity(wanted.len());
    for action in wanted {
        let same = free.iter().position(|(_, known)| known == *action);
        let written = match same.map(|at| free.remove(at)) {
            // A copy: the action may be another field's too, and has its own place in this chain.
            Some((object, _)) => {
                let mut copy = doc.resolve(object).as_dict().cloned().unwrap_or_default();
                copy.remove(b"Next");
                Object::Ref(doc.add(Object::Dict(copy)))
            }
            None => write(doc, action, pages)?
                .ok_or_else(|| FormError::Invalid(format!("an action of the type {} can only be kept", action.describe())))?,
        };
        chain.push(written);
    }
    for pair in chain.windows(2) {
        if let [Object::Ref(before), after] = pair {
            doc.update_dict(*before, |d| d.set(b"Next".to_vec(), after.clone()))?;
        }
    }
    Ok(chain.into_iter().next())
}

/// Replace field `name`'s actions (on every widget) with `actions`: those of one trigger run in the order listed, each
/// chained after the one before; triggers not listed lose theirs. A trigger whose actions read the same as before is
/// left as it is, and an action that stays keeps the keys this module doesn't read.
pub fn set_field_actions(doc: &mut Document, name: &str, actions: &[(Trigger, FieldAction)]) -> Result<(), FormError> {
    let all = fields(doc);
    let f = all.iter().find(|f| f.name == name).ok_or_else(|| FormError::NoSuchField(name.into()))?.clone();
    let pages = crate::page_refs(doc);
    let mut scripts = crate::script_budget();
    // What the field has now, by widget and trigger.
    let mut before: Vec<Vec<(Vec<Known>, bool)>> = Vec::with_capacity(f.widgets.len());
    for w in &f.widgets {
        let wd = doc.get(w.obj).as_dict().cloned().unwrap_or_default();
        let mut own = Vec::with_capacity(Trigger::ALL.len());
        for t in Trigger::ALL {
            let (chain, cut) = crate::scripting::action_chain(doc, on_trigger(doc, &wd, t));
            own.push((chain.into_iter().filter_map(|o| read(doc, &o, &pages, &mut scripts).map(|a| (o, a))).collect(), cut));
        }
        before.push(own);
    }
    let others: Vec<Known> = before.iter().flatten().flat_map(|(known, _)| known.iter().cloned()).collect();
    for (w, own) in f.widgets.iter().zip(&before) {
        let mut changed = Vec::new();
        for (t, (known, cut)) in Trigger::ALL.into_iter().zip(own) {
            let wanted: Vec<&FieldAction> = actions.iter().filter(|(x, _)| *x == t).map(|(_, a)| a).collect();
            if wanted.iter().copied().eq(known.iter().map(|(_, action)| action)) {
                continue;
            }
            if *cut && !wanted.is_empty() {
                return Err(FormError::Invalid(format!("{} has too many actions to change them", t.label())));
            }
            changed.push((t, write_chain(doc, &pages, &wanted, known, &others)?));
        }
        if changed.is_empty() {
            continue;
        }
        let mut aa =
            doc.get(w.obj).as_dict().and_then(|d| d.get(b"AA").map(|a| doc.resolve(a))).and_then(|a| a.as_dict().cloned()).unwrap_or_default();
        for (t, action) in changed.iter().filter(|(t, _)| t.key().is_some()) {
            let Some(key) = t.key() else { continue };
            match action {
                Some(action) => aa.set(key.to_vec(), action.clone()),
                None => {
                    aa.remove(key);
                }
            }
        }
        let up = changed.into_iter().find(|(t, _)| t.key().is_none()).map(|(_, action)| action);
        if up.is_some() {
            aa.remove(b"U");
        }
        doc.update_dict(w.obj, |d| {
            match up {
                Some(Some(action)) => d.set(b"A".to_vec(), action),
                Some(None) => {
                    d.remove(b"A");
                }
                None => {}
            }
            if aa.is_empty() {
                d.remove(b"AA");
            } else {
                d.set(b"AA".to_vec(), Object::Dict(aa));
            }
        })?;
    }
    Ok(())
}

/// The catalog's actions the viewer runs on `trigger`, as one script, and the types of those that are no script.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DocumentAction {
    pub script: String,
    pub others: Vec<String>,
}

fn document_chain(doc: &Document, trigger: DocumentTrigger) -> (Vec<Known>, bool) {
    let Some(root) = doc.root() else { return (Vec::new(), false) };
    let catalog = doc.get(root).as_dict().cloned().unwrap_or_default();
    let first = trigger.key().and_then(|key| doc.resolve(catalog.get(b"AA")?).as_dict()?.get(key).cloned());
    let (chain, cut) = crate::scripting::action_chain(doc, first);
    let mut scripts = crate::script_budget();
    (chain.into_iter().filter_map(|o| read(doc, &o, &[], &mut scripts).map(|a| (o, a))).collect(), cut)
}

/// What the document does before it is closed, saved or printed, or after it was. The open action isn't kept with these.
pub fn document_actions(doc: &Document) -> Vec<(DocumentTrigger, DocumentAction)> {
    let mut out = Vec::new();
    for trigger in DocumentTrigger::EDITED {
        let (chain, _) = document_chain(doc, trigger);
        if chain.is_empty() {
            continue;
        }
        let mut own = DocumentAction::default();
        let mut scripts = Vec::new();
        for (_, action) in chain {
            match action {
                FieldAction::JavaScript(js) => scripts.push(js),
                other => own.others.push(other.describe()),
            }
        }
        own.script = scripts.join("\n");
        out.push((trigger, own));
    }
    out
}

/// Gives the document `script` to run on `trigger`; an empty one, or `None`, takes its script away. Actions of other
/// types stay, after it.
pub fn set_document_action(doc: &mut Document, trigger: DocumentTrigger, script: Option<&str>) -> Result<(), FormError> {
    let Some(key) = trigger.key() else {
        return Err(FormError::Invalid("the open action can't be changed here".into()));
    };
    let root = doc.root().ok_or_else(|| FormError::Invalid("the document has no catalog".into()))?;
    let (known, cut) = document_chain(doc, trigger);
    if cut {
        return Err(FormError::Invalid(format!("{} has too many actions to change them", trigger.label())));
    }
    let new = script.filter(|s| !s.trim().is_empty()).map(|s| FieldAction::JavaScript(s.to_owned()));
    let kept = known.iter().map(|(_, action)| action).filter(|a| !matches!(a, FieldAction::JavaScript(_)));
    let wanted: Vec<&FieldAction> = new.iter().chain(kept).collect();
    let action = write_chain(doc, &[], &wanted, &known, &[])?;
    let mut aa = doc.get(root).as_dict().and_then(|d| d.get(b"AA").map(|a| doc.resolve(a))).and_then(|a| a.as_dict().cloned()).unwrap_or_default();
    match action {
        Some(action) => aa.set(key.to_vec(), action),
        None => {
            aa.remove(key);
        }
    }
    doc.update_dict(root, |d| {
        if aa.is_empty() {
            d.remove(b"AA");
        } else {
            d.set(b"AA".to_vec(), Object::Dict(aa));
        }
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_and_hide_actions_resolve_hierarchical_widget_and_indirect_field_targets() {
        let mut doc = Document::new_empty();
        let rect = || Object::Array(vec![0.into(), 0.into(), 50.into(), 20.into()]);

        // 1. Hierarchical child field `address.city` (merged field + widget).
        let address = doc.add(Object::Null);
        let mut city = Dict::new();
        city.set(b"Parent".to_vec(), Object::Ref(address));
        city.set(b"FT".to_vec(), Object::name("Tx"));
        city.set(b"T".to_vec(), PdfString::text("city"));
        city.set(b"Subtype".to_vec(), Object::name("Widget"));
        city.set(b"Rect".to_vec(), rect());
        let city = doc.add(Object::Dict(city));
        let mut addr_dict = Dict::new();
        addr_dict.set(b"T".to_vec(), PdfString::text("address"));
        addr_dict.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(city)]));
        doc.set(address, Object::Dict(addr_dict));

        // 2. Separated field `phone` whose widget dictionary has `/Parent` instead of `/T`.
        let phone = doc.add(Object::Null);
        let mut phone_widget = Dict::new();
        phone_widget.set(b"Subtype".to_vec(), Object::name("Widget"));
        phone_widget.set(b"Parent".to_vec(), Object::Ref(phone));
        phone_widget.set(b"Rect".to_vec(), rect());
        let phone_widget = doc.add(Object::Dict(phone_widget));
        let mut phone_dict = Dict::new();
        phone_dict.set(b"FT".to_vec(), Object::name("Tx"));
        phone_dict.set(b"T".to_vec(), PdfString::text("phone"));
        phone_dict.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(phone_widget)]));
        doc.set(phone, Object::Dict(phone_dict));

        // 3. Indirect string target `"email"`.
        let email_str = doc.add(Object::String(PdfString::text("email")));
        let targets = Object::Array(vec![Object::Ref(city), Object::Ref(phone_widget), Object::Ref(email_str)]);

        let mut reset_action = Dict::new();
        reset_action.set(b"S".to_vec(), Object::name("ResetForm"));
        reset_action.set(b"Fields".to_vec(), targets.clone());
        let reset_action = doc.add(Object::Dict(reset_action));

        let indirect_false = doc.add(Object::Bool(false));
        let mut hide_action = Dict::new();
        hide_action.set(b"S".to_vec(), Object::name("Hide"));
        hide_action.set(b"T".to_vec(), targets);
        hide_action.set(b"H".to_vec(), Object::Ref(indirect_false));
        let hide_action = doc.add(Object::Dict(hide_action));

        let mut aa = Dict::new();
        aa.set(b"D".to_vec(), Object::Ref(hide_action));
        let mut btn = Dict::new();
        btn.set(b"FT".to_vec(), Object::name("Btn"));
        btn.set(b"Ff".to_vec(), Object::Int(1 << 16));
        btn.set(b"T".to_vec(), PdfString::text("btn"));
        btn.set(b"Subtype".to_vec(), Object::name("Widget"));
        btn.set(b"Rect".to_vec(), rect());
        btn.set(b"A".to_vec(), Object::Ref(reset_action));
        btn.set(b"AA".to_vec(), Object::Dict(aa));
        let btn = doc.add(Object::Dict(btn));

        let root = doc.root().unwrap();
        let pages_ref = doc.get(root).as_dict().and_then(|d| d.reference(b"Pages")).unwrap();
        let mut page_dict = Dict::new();
        page_dict.set(b"Type".to_vec(), Object::name("Page"));
        page_dict.set(b"Parent".to_vec(), Object::Ref(pages_ref));
        page_dict.set(b"MediaBox".to_vec(), Object::Array(vec![0.into(), 0.into(), 600.into(), 800.into()]));
        page_dict.set(b"Annots".to_vec(), Object::Array(vec![Object::Ref(city), Object::Ref(phone_widget), Object::Ref(btn)]));
        let page = doc.add(Object::Dict(page_dict));
        doc.update_dict(pages_ref, |p| {
            p.set(b"Kids".to_vec(), Object::Array(vec![Object::Ref(page)]));
            p.set(b"Count".to_vec(), Object::Int(1));
        })
        .unwrap();
        let mut form = Dict::new();
        form.set(b"Fields".to_vec(), Object::Array(vec![Object::Ref(address), Object::Ref(phone), Object::Ref(btn)]));
        doc.update_dict(root, |c| c.set(b"AcroForm".to_vec(), Object::Dict(form))).unwrap();

        let expected = vec!["address.city".to_string(), "phone".to_string(), "email".to_string()];
        let btn_field = fields(&doc).into_iter().find(|f| f.name == "btn").unwrap();
        assert_eq!(btn_field.button, Some(crate::af::ButtonAction::Reset { fields: expected.clone(), exclude: false }));

        let acts = field_actions(&doc, "btn").unwrap();
        assert_eq!(
            acts,
            vec![
                (Trigger::MouseUp, FieldAction::Reset(expected.clone())),
                (Trigger::MouseDown, FieldAction::ShowHide { fields: expected, hide: false }),
            ]
        );
    }
}
