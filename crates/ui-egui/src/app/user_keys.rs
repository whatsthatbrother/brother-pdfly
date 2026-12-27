//! The person's own shortcuts (Help ▸ Keyboard shortcuts) and the single keys that pick tools (#3831).

use std::collections::HashMap;
use std::sync::Arc;

use craft::keymap::{Chord, Key, Keymap, Mods, Overrides, Platform, Scopes};
use craft::ui::runtime::commands::CommandRef;

use crate::PdfCraftApp;

/// The keys that pick a tool without Ctrl or ⌘ while Preferences ▸ Single keys pick tools is on, beside V and H, which
/// always do. They wait while text is typed, as every plain key does.
pub(crate) const SINGLE_KEYS: &[(&str, &str)] = &[
    ("comment.note", "S"),
    ("comment.highlight", "U"),
    ("comment.freetext", "X"),
    ("comment.callout", "Q"),
    ("comment.ink", "D"),
    ("comment.line", "L"),
    ("comment.arrow", "A"),
    ("comment.square", "R"),
    ("comment.circle", "O"),
    ("comment.cloud", "G"),
    ("comment.stamp", "K"),
    ("comment.attach", "J"),
    ("comment.eraser", "E"),
    ("measure.distance", "M"),
    ("page.crop", "C"),
    ("view.marquee_zoom", "Z"),
];

/// The single key of the command `id`, as a chord.
pub(crate) fn single_key(id: &str) -> Option<Chord> {
    let (_, key) = SINGLE_KEYS.iter().find(|(command, _)| *command == id)?;
    Some(Chord::new(Mods::default(), Key::parse(key)?))
}

/// The bindings changed from the ones the app comes with.
#[derive(Default)]
pub(crate) struct UserKeys {
    /// Single keys pick tools.
    pub single: bool,
    changed: Arc<Overrides>,
    /// The first key of every command whose keys were changed (`None`: it has none now), for the menus.
    shown: Option<HashMap<String, Option<Chord>>>,
}

impl UserKeys {
    pub(crate) fn overrides(&self) -> Arc<Overrides> {
        Arc::clone(&self.changed)
    }

    pub(crate) fn set_overrides(&mut self, changed: Overrides) {
        if *self.changed != changed {
            self.changed = Arc::new(changed);
            self.shown = None;
        }
    }

    /// As the settings file keeps them.
    pub(crate) fn to_json(&self) -> Option<String> {
        serde_json::to_string(&*self.changed).ok().filter(|_| !self.changed.is_empty())
    }

    pub(crate) fn load(&mut self, single: Option<bool>, changed: Option<&str>) {
        self.single = single.unwrap_or(self.single);
        if let Some(changed) = changed.and_then(|text| serde_json::from_str(text).ok()) {
            self.set_overrides(changed);
        }
    }

    /// The chord a menu shows for `id` in place of its own: `None` when its keys are as the app has them.
    pub(crate) fn shown(&self, id: &str) -> Option<Option<Chord>> {
        self.shown
            .as_ref()
            .and_then(|shown| shown.get(id).copied())
            .or_else(|| (self.single && !self.changed_key(id)).then(|| single_key(id)).flatten().map(Some))
    }

    fn changed_key(&self, id: &str) -> bool {
        self.changed.get(id).is_some()
    }
}

impl PdfCraftApp {
    /// Reads anew which keys the menus show, after a change. Needs the window's platform, so once per frame.
    pub(crate) fn refresh_shown_keys(&mut self, ctx: &egui::Context) {
        if self.user_keys.shown.is_some() {
            return;
        }
        let (mac, windows) = (crate::commands::mac_shortcuts(ctx), crate::commands::windows_shortcuts(ctx));
        let defs = crate::commands::catalog::shared_catalog(mac, windows, self.user_keys.single).map(|c| c.defs().to_vec()).unwrap_or_default();
        let keymap = Keymap::new(defs, Scopes::new(), Platform::of_egui(ctx.os())).with_overrides((*self.user_keys.changed).clone());
        let shown = self.user_keys.changed.iter().map(|(id, _)| (id.to_owned(), keymap.shown_chord(&CommandRef::new(id.to_owned())))).collect();
        self.user_keys.shown = Some(shown);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shortcut changed in the dialog is what the menus show and what comes back from the settings file.
    #[test]
    fn a_changed_shortcut_is_shown_and_kept() {
        let mut app = PdfCraftApp::for_unit_tests();
        let mut changed = Overrides::new();
        assert!(changed.insert("page.crop", vec!["Cmd+Shift+K".into()]) && changed.insert("file.save", Vec::new()));
        app.user_keys.set_overrides(changed);
        app.refresh_shown_keys(&egui::Context::default());
        assert!(app.user_keys.shown("page.crop").flatten().is_some_and(|c| c.portable().ends_with('K')));
        assert_eq!(app.user_keys.shown("file.save"), Some(None), "no key any more");
        assert_eq!(app.user_keys.shown("file.open"), None, "as the app has it");
        let mut again = UserKeys::default();
        again.load(Some(true), app.user_keys.to_json().as_deref());
        assert_eq!(again.overrides(), app.user_keys.overrides());
        assert!(again.shown("comment.note").flatten().is_some(), "the single key of a tool");
    }

    /// No single key is taken twice, or by a command the app already gives a plain key.
    #[test]
    fn every_single_key_has_one_command() {
        let plain =
            pdfcraft_engine::commands::COMMANDS.iter().filter_map(|c| c.shortcut_for(false)).filter(|s| s.modifier_count() == 0).map(|s| s.key);
        let mut keys: Vec<&str> = SINGLE_KEYS.iter().map(|(_, key)| *key).chain(plain).collect();
        let all = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), all);
        assert!(SINGLE_KEYS.iter().all(|(id, _)| pdfcraft_engine::commands::command(id).is_some()));
    }
}
