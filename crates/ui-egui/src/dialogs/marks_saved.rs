//! Saved settings of the Header & Footer, Watermark and Background dialogs: what is set, kept under a name for the next
//! document, as Acrobat's "Save Settings" does. The pages and a picked file aren't part of them.

use std::collections::BTreeMap;

use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Entry, Props as _, Show as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, Param};
use craft::ui::pickers::Select;
use craft::ui::text::TextField;

/// The dialog's names of the saved settings, one a line, so the row shows one saved while it is open.
pub(super) const NAMES: &str = "saved.names";
/// The name chosen or typed.
const NAME: &str = "saved.name";
/// What a button asked for: `use`, `save` or `delete`.
const ASKED: &str = "saved.asked";

/// The most kept for one dialog, and the longest name.
const MOST: usize = 50;
const LONGEST: usize = 60;

/// Field values by the field's key.
type Values = BTreeMap<String, FieldValue>;

/// By dialog, then by name.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct SavedMarks(BTreeMap<String, BTreeMap<String, Values>>);

/// What a dialog's pass does for the button pressed.
#[derive(Debug, PartialEq)]
pub(super) enum Answer {
    /// Put these values in the dialog.
    Fill(Values),
    /// Tell the reader; the names changed.
    Say(&'static str, String),
}

/// Whether the field `key` is a setting: not the pages, the file, or what the dialog keeps for itself.
fn is_setting(key: &str) -> bool {
    !(key == "range"
        || key == "source"
        || key.starts_with("file.")
        || key.starts_with("saved.")
        || matches!(key, "hf.which" | "hf.range_kept" | "hf.focused"))
}

impl SavedMarks {
    /// The names saved for `dialog`, for [`NAMES`].
    pub(super) fn names(&self, dialog: &str) -> FieldValue {
        FieldValue::Text(self.0.get(dialog).map(|by_name| by_name.keys().cloned().collect::<Vec<_>>().join("\n")).unwrap_or_default())
    }

    /// Does what the row's buttons asked for in `fields`; `settings` are the dialog's values as they are kept.
    pub(super) fn answer(&mut self, dialog: &str, fields: &DialogFields, settings: &DialogFields) -> Option<Answer> {
        let asked = fields.text(ASKED).filter(|asked| !asked.is_empty())?;
        let name: String = fields.text(NAME).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LONGEST).collect();
        let saved = self.0.entry(dialog.to_owned()).or_default();
        match asked {
            "use" => saved.get(&name).cloned().map(Answer::Fill),
            "delete" => saved.remove(&name).map(|_| Answer::Say("Deleted the settings “{name}”.", name)),
            _ if name.is_empty() => None,
            _ if saved.len() >= MOST && !saved.contains_key(&name) => {
                Some(Answer::Say("Too many saved settings: delete one before saving “{name}”.", name))
            }
            _ => {
                let values = settings.iter().filter(|(key, _)| is_setting(key)).map(|(key, value)| (key.to_string(), value.clone())).collect();
                saved.insert(name.clone(), values);
                Some(Answer::Say("Saved the settings as “{name}”.", name))
            }
        }
    }

    /// The fields a pass clears once it has answered a button.
    pub(super) fn answered() -> (&'static str, FieldValue) {
        (ASKED, FieldValue::Text(String::new()))
    }
}

/// The row that saves the dialog's settings under a name and takes saved ones up again.
pub(super) fn row() -> Param {
    Param::custom("saved", tl!("Saved settings"), |ui, fields, _| {
        let names: Vec<String> = fields.text(NAMES).unwrap_or_default().lines().map(str::to_owned).collect();
        let mut name = fields.text(NAME).unwrap_or_default().to_owned();
        let mut asked = None;
        let shown = Row::new().show(ui, |ui, _| {
            Text::new(tl!("Saved settings")).show(ui);
            if !names.is_empty() {
                let entries: Vec<Entry<Option<usize>>> = names.iter().enumerate().map(|(k, n)| Entry::new(Some(k), n.clone())).collect();
                let current = names.iter().position(|n| *n == name);
                let picked = Select::new(tl!("Saved settings"), Bind::given(current), &entries).show(ui);
                if let Some(chosen) = picked.value().copied().flatten().and_then(|k| names.get(k)) {
                    chosen.clone_into(&mut name);
                    asked = Some("use");
                }
            }
            let field = TextField::new(tl!("Name for these settings"), Bind::given(name.clone())).placeholder(tl!("Name")).show(ui);
            if let Some(typed) = field.value() {
                typed.clone_into(&mut name);
            }
            let known = names.contains(&name);
            if Button::new(tl!("Save settings")).enabled(!name.trim().is_empty()).show(ui).response.clicked() {
                asked = Some("save");
            }
            if known && Button::new(tl!("Delete settings")).show(ui).response.clicked() {
                asked = Some("delete");
            }
        });
        fields.set(NAME, FieldValue::Text(name));
        if let Some(asked) = asked {
            fields.set(ASKED, FieldValue::Text(asked.into()));
        }
        shown.output
    })
    .companions([NAME, ASKED, NAMES])
    .full_width()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(values: &[(&str, FieldValue)]) -> DialogFields {
        let mut f = DialogFields::new();
        for (key, value) in values {
            f.set(*key, value.clone());
        }
        f
    }

    fn text(s: &str) -> FieldValue {
        FieldValue::Text(s.into())
    }

    #[test]
    fn settings_are_kept_by_name_through_the_settings_file_without_the_pages() {
        let mut saved = SavedMarks::default();
        let now =
            fields(&[("hf.text.0", text("Draft")), ("hf.size", FieldValue::Number(9.0)), ("range", text("1-3")), ("file.path", text("logo.png"))]);
        let press = |asked: &str, name: &str| fields(&[(ASKED, text(asked)), (NAME, text(name))]);
        assert_eq!(saved.answer("hf", &press("", "Office"), &now), None);
        assert!(matches!(saved.answer("hf", &press("save", " Office  memo "), &now), Some(Answer::Say(_, name)) if name == "Office memo"));
        assert_eq!(saved.answer("hf", &press("save", "  "), &now), None, "a name is needed");
        let mut saved: SavedMarks = serde_json::from_str(&serde_json::to_string(&saved).unwrap()).unwrap();
        assert_eq!(saved.names("hf"), text("Office memo"));
        assert_eq!(saved.names("wm"), text(""), "each dialog has its own");
        let Some(Answer::Fill(values)) = saved.answer("hf", &press("use", "Office memo"), &now) else { panic!("not found") };
        assert_eq!(values.keys().collect::<Vec<_>>(), ["hf.size", "hf.text.0"]);
        assert_eq!(values["hf.size"], FieldValue::Number(9.0));
        saved.answer("hf", &press("delete", "Office memo"), &now);
        assert_eq!(saved.names("hf"), text(""));
    }
}
