//! Every script of a form as one text to read and edit: the document's own scripts, what it does before and after it
//! is closed, saved or printed, and each field's keystroke, format, validate, calculate and Mouse Up scripts. Each part
//! starts with a heading line; saving changes what was changed, as one undoable step.

use pdfcraft_forms::{DocumentTrigger, FieldAction, Trigger};

use crate::{DocId, Edit, EditError, Session};

/// What starts and ends a heading line.
const OPEN: &str = "// ==== ";
const CLOSE: &str = " ====";
/// The most text the editor takes back.
pub const MAX_ALL_SCRIPTS: usize = 8 << 20;

/// Where a script is kept.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ScriptPlace {
    /// A document-level script, by name.
    Document(String),
    /// What the document does before or after it is closed, saved or printed.
    DocumentAction(DocumentTrigger),
    /// A field's script for `event` (`keystroke`, `format`, `validate`, `calculate`, `mouse_up`).
    Field { name: String, event: &'static str },
}

const FIELD_EVENTS: [(&str, &str); 5] =
    [("keystroke", "Keystroke"), ("format", "Format"), ("validate", "Validate"), ("calculate", "Calculate"), ("mouse_up", "Mouse Up")];

impl ScriptPlace {
    /// The heading's text.
    pub fn heading(&self) -> String {
        match self {
            ScriptPlace::Document(name) => format!("Document script: {name}"),
            ScriptPlace::DocumentAction(t) => format!("Document action: {}", t.label()),
            ScriptPlace::Field { name, event } => {
                let label = FIELD_EVENTS.iter().find(|(e, _)| e == event).map_or(*event, |(_, l)| l);
                format!("Field {name}: {label}")
            }
        }
    }

    /// The place a heading's text names.
    fn read(heading: &str) -> Option<ScriptPlace> {
        if let Some(name) = heading.strip_prefix("Document script: ") {
            return (!name.trim().is_empty()).then(|| ScriptPlace::Document(name.to_string()));
        }
        if let Some(label) = heading.strip_prefix("Document action: ") {
            return DocumentTrigger::EDITED.into_iter().find(|t| t.label() == label).map(ScriptPlace::DocumentAction);
        }
        let rest = heading.strip_prefix("Field ")?;
        let (name, label) = rest.rsplit_once(": ")?;
        let event = FIELD_EVENTS.iter().find(|(_, l)| *l == label)?.0;
        Some(ScriptPlace::Field { name: name.to_string(), event })
    }
}

/// The scripts as one text.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AllScripts {
    pub text: String,
    /// The scripts in it, in order.
    pub places: Vec<ScriptPlace>,
    /// Scripts that aren't in the text, and why.
    pub left_out: Vec<String>,
}

/// Whether `line` would read as a heading.
fn is_heading(line: &str) -> bool {
    line.starts_with(OPEN) && line.ends_with(CLOSE) && line.len() > OPEN.len() + CLOSE.len()
}

/// `text` in parts: each heading's place and the script under it.
pub fn parse(text: &str) -> Result<Vec<(ScriptPlace, String)>, String> {
    let mut out: Vec<(ScriptPlace, String)> = Vec::new();
    let mut body: Vec<&str> = Vec::new();
    let mut started = false;
    let finish = |out: &mut Vec<(ScriptPlace, String)>, body: &mut Vec<&str>| {
        if let Some(last) = out.last_mut() {
            while body.last().is_some_and(|l| l.trim().is_empty()) {
                body.pop();
            }
            last.1 = body.join("\n");
        }
        body.clear();
    };
    for (n, line) in text.lines().enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if is_heading(line) {
            finish(&mut out, &mut body);
            let heading = &line[OPEN.len()..line.len() - CLOSE.len()];
            let place = ScriptPlace::read(heading).ok_or_else(|| format!("line {}: \"{heading}\" is not a place for a script", n + 1))?;
            if out.iter().any(|(p, _)| *p == place) {
                return Err(format!("line {}: \"{heading}\" is there twice", n + 1));
            }
            out.push((place, String::new()));
            started = true;
        } else if started {
            body.push(line);
        } else if !line.trim().is_empty() {
            return Err(format!("line {}: a script must come under a heading such as \"{OPEN}Document script: name{CLOSE}\"", n + 1));
        }
    }
    finish(&mut out, &mut body);
    Ok(out)
}

/// The script `js` under `place`'s heading, unless a line in it would read as a heading itself.
fn section(out: &mut AllScripts, place: ScriptPlace, js: &str) {
    if js.lines().any(is_heading) {
        out.left_out.push(format!("{}: a line in it looks like a heading", place.heading()));
        return;
    }
    out.text.push_str(&format!("{OPEN}{}{CLOSE}\n{}\n\n", place.heading(), js.trim_end()));
    out.places.push(place);
}

impl Session {
    /// Every script of document `id` as one text ([`AllScripts`]).
    pub fn all_scripts(&self, id: DocId) -> Result<AllScripts, EditError> {
        let doc = self.get(id).ok_or(EditError::NoDocument)?;
        let cos = &doc.editor.as_ref().ok_or_else(|| EditError::ReadOnly(doc.read_only_reason.clone().unwrap_or_default()))?.cos;
        let mut out = AllScripts::default();
        for (name, js) in pdfcraft_forms::document_scripts_named(cos) {
            section(&mut out, ScriptPlace::Document(name), &js);
        }
        for (trigger, action) in pdfcraft_forms::document_actions(cos) {
            if !action.script.is_empty() {
                section(&mut out, ScriptPlace::DocumentAction(trigger), &action.script);
            }
        }
        let mut seen = std::collections::HashSet::new();
        for field in pdfcraft_forms::fields(cos) {
            if !seen.insert(field.name.clone()) {
                continue;
            }
            let s = &field.actions.scripts;
            for (event, js) in [("keystroke", &s.keystroke), ("format", &s.format), ("validate", &s.validate), ("calculate", &s.calculate)] {
                if let Some(js) = js.as_deref().filter(|j| !j.trim().is_empty()) {
                    section(&mut out, ScriptPlace::Field { name: field.name.clone(), event }, js);
                }
            }
            let actions = pdfcraft_forms::field_actions(cos, &field.name).unwrap_or_default();
            let up: Vec<&FieldAction> = actions.iter().filter(|(t, _)| *t == Trigger::MouseUp).map(|(_, a)| a).collect();
            match up[..] {
                [FieldAction::JavaScript(js)] => section(&mut out, ScriptPlace::Field { name: field.name.clone(), event: "mouse_up" }, js),
                [] => {}
                _ if up.iter().any(|a| matches!(a, FieldAction::JavaScript(_))) => {
                    out.left_out.push(format!("Field {}: Mouse Up runs several actions; change them in Field Properties ▸ Actions", field.name))
                }
                _ => {}
            }
            if actions.iter().any(|(t, a)| *t != Trigger::MouseUp && matches!(a, FieldAction::JavaScript(_))) {
                out.left_out.push(format!("Field {}: its scripts for other mouse and focus actions are in Field Properties ▸ Actions", field.name));
            }
        }
        Ok(out)
    }

    /// Writes back what `text` changes from [`Session::all_scripts`], as one undoable step: a script whose text changed
    /// is replaced, an empty one is removed, a new heading adds one. A script whose heading was taken out of the text
    /// is left as it is. Returns the scripts changed.
    pub fn set_all_scripts(&mut self, id: DocId, text: &str) -> Result<Vec<ScriptPlace>, EditError> {
        let (edit, changed) = self.all_scripts_edit(id, text)?;
        if let Some(edit) = edit {
            self.apply(id, edit)?;
        }
        Ok(changed)
    }

    /// The edit [`Session::set_all_scripts`] makes, not yet made, and the scripts it changes; no edit when nothing changed.
    pub fn all_scripts_edit(&self, id: DocId, text: &str) -> Result<(Option<Edit>, Vec<ScriptPlace>), EditError> {
        if text.len() > MAX_ALL_SCRIPTS {
            return Err(EditError::Invalid(format!("the scripts may be at most {} MB together", MAX_ALL_SCRIPTS >> 20)));
        }
        let parts = parse(text).map_err(EditError::Invalid)?;
        let now = self.all_scripts(id)?;
        let before: std::collections::HashMap<ScriptPlace, String> = parse(&now.text).map_err(EditError::Invalid)?.into_iter().collect();
        let fields: std::collections::HashSet<String> = {
            let doc = self.get(id).ok_or(EditError::NoDocument)?;
            doc.form.iter().map(|f| f.name.clone()).collect()
        };
        let mut edits = Vec::new();
        let mut changed = Vec::new();
        for (place, js) in parts {
            if before.get(&place).map_or(js.trim().is_empty(), |old| *old == js) {
                continue;
            }
            let script = (!js.trim().is_empty()).then(|| js.clone());
            let edit = match &place {
                ScriptPlace::Document(name) => Edit::SetDocumentScript { name: name.clone(), script },
                ScriptPlace::DocumentAction(trigger) => Edit::SetDocumentAction { trigger: *trigger, script },
                ScriptPlace::Field { name, .. } if !fields.contains(name) => {
                    return Err(EditError::Invalid(format!("there is no field named {name}")));
                }
                ScriptPlace::Field { name, event } => {
                    if now.left_out.iter().any(|l| l.starts_with(&format!("Field {name}: Mouse Up"))) && *event == "mouse_up" {
                        return Err(EditError::Invalid(format!("field {name}'s Mouse Up runs several actions; change them in Field Properties")));
                    }
                    Edit::SetFieldScript { name: name.clone(), event: (*event).to_string(), script }
                }
            };
            edits.push(edit);
            changed.push(place);
        }
        let edit = (!edits.is_empty()).then(|| Edit::Batch { label: "Edit scripts".into(), edits });
        Ok((edit, changed))
    }
}
