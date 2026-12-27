//! Settings an administrator fixes for every user of a computer (#3992): a `policy.json` beside the
//! installed program, or `/etc/brother-pdfly/policy.json`, where a person without administrator rights
//! can't change it. What it names is applied over the person's own choice and can't be changed in
//! Preferences or by a launch option; what it leaves out stays theirs.

use crate::{PdfCraftApp, SafeViewFor};

/// The file's name.
#[cfg(not(target_arch = "wasm32"))]
const FILE: &str = "policy.json";

/// The largest policy read; a real one is a few lines.
#[cfg(not(target_arch = "wasm32"))]
const MAX_BYTES: u64 = 64 * 1024;

/// What the administrator fixed.
#[derive(Clone, Debug, Default, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Scripts in documents run.
    pub javascript: Option<bool>,
    /// Brother Pdfly looks for updates, at start and from Help. Off, the administrator installs them.
    pub updates: Option<bool>,
    /// Which files open in safe view.
    pub safe_view: Option<SafeViewFor>,
    /// Web and email links in documents can be opened.
    pub web_links: Option<bool>,
}

impl Policy {
    /// Reads a policy's JSON. A name it doesn't know is an error, so a misspelt rule isn't taken for one
    /// that holds.
    pub fn parse(json: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(json).map_err(|e| e.to_string())
    }

    /// The policy of this computer: none when no file sets one, or why the file can't be read.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn of_this_computer() -> Result<Self, String> {
        let beside = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join(FILE)));
        let system = cfg!(unix).then(|| std::path::Path::new("/etc").join(pdfcraft_brand::SLUG).join(FILE));
        match system.into_iter().chain(beside).find(|path| path.is_file()) {
            Some(path) => Self::read(&path).map_err(|e| format!("{}: {e}", path.display())),
            None => Ok(Self::default()),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read(path: &std::path::Path) -> Result<Self, String> {
        use std::io::Read as _;
        let mut json = Vec::new();
        std::fs::File::open(path).and_then(|file| file.take(MAX_BYTES).read_to_end(&mut json)).map_err(|e| e.to_string())?;
        Self::parse(&json)
    }
}

impl PdfCraftApp {
    /// Hands the app the administrator's settings, or why they couldn't be read: that is said, and nothing is fixed.
    pub fn attach_policy(&mut self, policy: Result<Policy, String>) {
        match policy {
            Ok(policy) => self.policy = policy,
            Err(e) => self.notify_fmt("The administrator's settings couldn't be read, so none are applied: {e}", &[("e", &e)]),
        }
        self.enforce_policy();
    }

    /// Puts what the administrator fixed back in place, after anything that may have changed it.
    pub(crate) fn enforce_policy(&mut self) {
        let Policy { javascript, updates, safe_view, web_links } = self.policy;
        if let Some(on) = javascript
            && self.session.javascript() != on
        {
            self.session.set_javascript(on);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if updates == Some(false) {
            self.updates_on = false;
        }
        self.update_check_at_start = updates.unwrap_or(self.update_check_at_start);
        self.safe_view = safe_view.unwrap_or(self.safe_view);
        self.web_links = web_links.unwrap_or(self.web_links);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_policy_with_a_misspelt_rule_is_refused_whole() {
        let policy = Policy::parse(br#"{"javascript": false, "safe_view": "internet"}"#).unwrap();
        assert_eq!((policy.javascript, policy.safe_view, policy.updates), (Some(false), Some(SafeViewFor::Internet), None));
        assert!(Policy::parse(br#"{"javascript": false, "safeview": "all"}"#).is_err());
        assert!(Policy::parse(br#"{"safe_view": "sometimes"}"#).is_err());
    }
}
