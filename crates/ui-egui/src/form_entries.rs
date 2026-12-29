//! Preferences ▸ Forms ▸ Suggest what I typed before: the text typed into form fields, kept on this computer to be
//! offered again when a field is typed into. Off unless the person turns it on; nothing is kept from password fields,
//! and Clear takes it all away.

/// The most entries kept, newest first.
pub const MAX_ENTRIES: usize = 300;
/// The longest entry kept, in characters.
const MAX_ENTRY: usize = 200;

/// What has been typed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormEntries {
    /// Whether entries are kept and offered.
    pub on: bool,
    /// Newest first, each once.
    pub list: Vec<String>,
}

/// Whether `text` is worth keeping: words, not one character, not a long number such as a card's, which isn't kept.
fn keepable(text: &str) -> bool {
    let chars = text.chars().count();
    let digits = text.chars().filter(char::is_ascii_digit).count();
    (2..=MAX_ENTRY).contains(&chars) && digits < 9 && !text.contains('\n')
}

impl FormEntries {
    /// Keeps `text`, typed into a field, as the newest entry.
    pub fn remember(&mut self, text: &str) {
        let text = text.trim();
        if !self.on || !keepable(text) {
            return;
        }
        self.list.retain(|e| e != text);
        self.list.insert(0, text.to_string());
        self.list.truncate(MAX_ENTRIES);
    }

    /// The newest entry that goes on from `typed` (letter case aside), when entries are offered.
    pub fn suggest(&self, typed: &str) -> Option<&str> {
        if !self.on || typed.trim().is_empty() {
            return None;
        }
        let typed = typed.to_lowercase();
        self.list.iter().map(String::as_str).find(|e| e.chars().count() > typed.chars().count() && e.to_lowercase().starts_with(&typed))
    }

    /// The entries as the settings file keeps them.
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.list).unwrap_or_default()
    }

    /// Entries read from the settings file; anything that doesn't read is none.
    pub fn read_json(&mut self, json: &str) {
        let list: Vec<String> = serde_json::from_str(json).unwrap_or_default();
        self.list = list.into_iter().filter(|e| keepable(e)).take(MAX_ENTRIES).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_offered_newest_first_and_only_when_on() {
        let mut e = FormEntries::default();
        e.remember("Prishtina");
        assert!(e.list.is_empty(), "nothing is kept while it is off");
        e.on = true;
        for typed in ["Prizren", "Prishtina", "  Prishtina ", "x", "4111 1111 1111 1111"] {
            e.remember(typed);
        }
        assert_eq!(e.list, ["Prishtina", "Prizren"], "once each, newest first; one letter and card numbers aren't kept");
        assert_eq!(e.suggest("pri"), Some("Prishtina"));
        assert_eq!(e.suggest("Priz"), Some("Prizren"));
        assert_eq!(e.suggest("Prishtina"), None, "nothing to add");
        assert_eq!(e.suggest(""), None);
        let mut back = FormEntries { on: true, ..Default::default() };
        back.read_json(&e.to_json());
        assert_eq!(back.list, e.list);
        e.on = false;
        assert_eq!(e.suggest("pri"), None);
    }
}
