//! Brother Pdfly's product identity, in one place.
//!
//! Brother Pdfly is a modified version of Brother Pdfly (<https://github.com/storytold/pdfcraft>, MIT OR
//! Apache-2.0). Internal crate names (`pdfcraft-*`) are kept on purpose so upstream fixes merge
//! cleanly; everything a person sees — the product name, window titles, IDs, folders, links,
//! installers — comes from here.
//!
//! To change the product's identity, edit this file only. Nothing else in the workspace should
//! spell the product name, an app ID or a web address.

/// The product's name as people see it.
pub const NAME: &str = "Brother Pdfly";

/// Who made Brother Pdfly and Brother Workly Office (he asked to be credited by name).
pub const AUTHOR: &str = "Diar Fazliu";

/// The suite the product belongs to.
pub const SUITE: &str = "Brother Workly Office";

/// One line under the name (About, home screen, package descriptions).
pub const TAGLINE: &str = "Read, organize, fill, sign and secure PDFs. Fast, offline and private.";

/// Who publishes the builds (installer `Manufacturer`, package `vendor`, copyright line).
pub const PUBLISHER: &str = "Diar Fazliu";

/// Lower-case, no spaces: the desktop executable and the short ID services know the app by.
pub const SLUG: &str = "brother-pdfly";

/// The name with no spaces or punctuation, for places that take only ASCII letters: a PDF name
/// (the signature's `/Prop_Build` app), a print job option.
pub const ASCII_NAME: &str = "BrotherPdfly";

/// The command-line tool's executable name.
pub const CLI_NAME: &str = "brother-pdfly-cli";

/// Reverse-DNS application ID (Linux desktop file, Wayland app ID, macOS bundle ID, AppStream).
pub const APP_ID: &str = "io.github.whatsthatbrother.BrotherPdfly";

/// The upstream product's name, as it appears in English interface strings that are translation
/// keys. [`brand_text`] swaps it for [`NAME`] after translation, so the keys (and the translations
/// made for them) stay valid.
pub const UPSTREAM_NAME: &str = "PdfCraft";

/// Folder names for settings, logs and recovery files: a fresh profile, never Brother Pdfly's.
pub mod folders {
    /// Linux / FreeBSD (`$XDG_CONFIG_HOME/<this>`, `$XDG_DATA_HOME/<this>`).
    pub const UNIX: &str = "brother-pdfly";
    /// Windows `%APPDATA%\<this>` and macOS `~/Library/Application Support/<this>`.
    pub const DESKTOP: &str = "Brother Pdfly";
    /// Portable build: the settings folder beside the executable.
    pub const PORTABLE_DATA: &str = "BrotherPdflyData";
    /// Portable build: a file beside the executable that marks it as portable.
    pub const PORTABLE_MARKER: &str = "BrotherPdfly.portable";
    /// The environment variable that points settings at another folder. The settings library
    /// derives it from [`UNIX`] (upper case, `-` as `_`), so it changes with that name.
    pub const CONFIG_DIR_ENV: &str = "BROTHER_PDFLY_CONFIG_DIR";
}

/// Where the product lives on the web. Change these when the site moves.
pub mod links {
    /// The suite's website (all Brother apps).
    pub const WEBSITE: &str = "https://whatsthatbrother.github.io/workly/";
    /// This product's page on the website.
    pub const APP_PAGE: &str = "https://whatsthatbrother.github.io/workly/pdfly/";
    /// The repository on GitHub, `owner/name`; updates come from its releases.
    pub const REPO: &str = "whatsthatbrother/brother-pdfly";
    /// Source code.
    pub const SOURCE: &str = "https://github.com/whatsthatbrother/brother-pdfly";
    /// Where people report problems.
    pub const ISSUES: &str = "https://github.com/whatsthatbrother/brother-pdfly/issues";
    /// Releases (downloads).
    pub const RELEASES: &str = "https://github.com/whatsthatbrother/brother-pdfly/releases";
    /// The project this one is built on, credited in About and NOTICE.
    pub const UPSTREAM: &str = "https://github.com/storytold/pdfcraft";
}

/// The folder AI agents get by default inside `documents` (the person's Documents folder):
/// `Documents/Brother Workly Office/Agents/Brother Pdfly`.
pub fn agents_folder(documents: &std::path::Path) -> std::path::PathBuf {
    documents.join(SUITE).join("Agents").join(NAME)
}

/// The shared Craft library names the default agents folder `Documents/ArtCraft/Agents/<app>`;
/// this is the same place under Brother Pdfly's own suite folder. `None` stays `None`.
pub fn rebase_agents_folder(craft_default: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    craft_default.and_then(|path| path.ancestors().nth(3).map(agents_folder))
}

/// How the app may update itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdatePolicy {
    /// No automatic or manual update checks. "Check for updates" opens [`links::RELEASES`].
    ManualDownload,
    /// The app asks GitHub for the newest release of [`links::REPO`], and installs it when the person says so.
    OwnReleases,
}

/// Updates come from our own releases on GitHub, and from nowhere else.
pub const UPDATES: UpdatePolicy = UpdatePolicy::OwnReleases;

/// Whether this build may ask an update feed for a new version.
pub const fn updates_enabled() -> bool {
    !matches!(UPDATES, UpdatePolicy::ManualDownload)
}

/// `text` with the upstream product name replaced by [`NAME`]. Applied to interface text after
/// translation, so English keys keep matching the translation catalogs.
pub fn brand_text(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains(UPSTREAM_NAME) { std::borrow::Cow::Owned(text.replace(UPSTREAM_NAME, NAME)) } else { std::borrow::Cow::Borrowed(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_name_is_replaced_and_other_text_is_borrowed() {
        assert_eq!(brand_text("Welcome to PdfCraft"), format!("Welcome to {NAME}"));
        assert!(matches!(brand_text("Open a file"), std::borrow::Cow::Borrowed(_)));
    }

    #[test]
    fn the_agents_folder_moves_under_the_suite_folder() {
        let documents = std::path::Path::new("/home/a/Documents");
        let craft = documents.join("ArtCraft").join("Agents").join(NAME);
        let ours = rebase_agents_folder(Some(craft)).expect("a folder");
        assert!(ours.starts_with(documents.join(SUITE)), "{ours:?}");
        assert!(!ours.to_string_lossy().contains("ArtCraft"), "{ours:?}");
    }

    // The settings library names the override variable after the folder; a rename of one alone
    // would leave the variable pointing nowhere.
    #[test]
    fn config_variable_follows_the_folder_name() {
        let derived: String = folders::UNIX.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_uppercase() } else { '_' }).collect();
        assert_eq!(folders::CONFIG_DIR_ENV, format!("{derived}_CONFIG_DIR"));
    }
}
