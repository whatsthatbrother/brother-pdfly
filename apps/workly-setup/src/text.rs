//! Setup's words.

pub struct Words {
    pub window: &'static str,
    pub strip_meta: &'static str,
    pub step_choose: &'static str,
    pub step_install: &'static str,
    pub step_ready: &'static str,
    pub choose_a: &'static str,
    pub choose_b: &'static str,
    pub select_all: &'static str,
    pub clear_all: &'static str,
    pub core: &'static str,
    pub soon: &'static str,
    pub summary: &'static str,
    pub offline_setup: &'static str,
    pub offline_note: &'static str,
    pub online_setup: &'static str,
    pub online_note: &'static str,
    pub install_for: &'static str,
    pub for_me: &'static str,
    pub for_everyone: &'static str,
    pub everyone_note: &'static str,
    pub folder: &'static str,
    pub change: &'static str,
    pub desktop: &'static str,
    pub default_pdf: &'static str,
    pub trust_offline: &'static str,
    pub trust_online: &'static str,
    pub installing_title: &'static str,
    pub installing_offline: &'static str,
    pub installing_online: &'static str,
    pub preparing: &'static str,
    pub ready_title: &'static str,
    pub ready_text: &'static str,
    pub restart: &'static str,
    pub default_note: &'static str,
    pub open_default_apps: &'static str,
    pub launch: &'static str,
    pub launched: &'static str,
    pub not_found: &'static str,
    pub finish: &'static str,
    pub failed_title: &'static str,
    pub back: &'static str,
    pub open_log: &'static str,
    pub not_windows: &'static str,
    pub preview: &'static str,
}

impl Words {
    pub fn install_n(&self, n: usize) -> String {
        match n {
            1 => "Install 1 app".to_owned(),
            n => format!("Install {n} apps"),
        }
    }

    pub fn count_n(&self, n: usize) -> String {
        match n {
            1 => "1 app".to_owned(),
            n => format!("{n} apps"),
        }
    }

    pub fn downloading(&self, name: &str) -> String {
        format!("Downloading {name}…")
    }

    pub fn checking(&self, name: &str) -> String {
        format!("Checking {name}…")
    }

    pub fn installing(&self, name: &str) -> String {
        format!("Installing {name}…")
    }

    /// Why the install of `name` stopped.
    pub fn reason(&self, name: &str, reason: &crate::install::Reason) -> String {
        use crate::install::Reason::*;
        match reason {
            NotWindows => "This setup installs on Windows only.".to_owned(),
            NoChecksum => {
                format!("This online setup has no checksum for {name}, so it will not run a download it cannot check. Use the offline setup.")
            }
            Download(e) => format!("{name} could not be downloaded: {e}"),
            ChecksumMismatch => format!("The downloaded {name} is not the file this setup expects, so it was deleted and not run."),
            PermissionRefused => "Windows did not get permission to install for everyone. Try again, or install for yourself only.".to_owned(),
            Cancelled => format!("The installation of {name} was cancelled."),
            Installer(code) => format!("Windows Installer stopped with error {code} while installing {name}."),
            Io(e) => format!("Setup could not prepare {name}: {e}"),
        }
    }
}

pub static WORDS: Words = Words {
    window: "Brother Workly Office Setup",
    strip_meta: "Ctrl+K command palette · works offline",
    step_choose: "Choose apps",
    step_install: "Installing",
    step_ready: "Ready to work",
    choose_a: "Choose your",
    choose_b: "office.",
    select_all: "Select all",
    clear_all: "Clear all",
    core: "Core",
    soon: "Coming soon",
    summary: "INSTALL SUMMARY",
    offline_setup: "Offline setup",
    offline_note: "Every app is inside this file. It never connects to the internet.",
    online_setup: "Online setup",
    online_note: "Downloads only the apps you choose from GitHub Releases, and checks each one before running it.",
    install_for: "Install for",
    for_me: "Only me",
    for_everyone: "Everyone",
    everyone_note: "Windows asks for permission.",
    folder: "Install location",
    change: "Change",
    desktop: "Create Desktop shortcuts",
    default_pdf: "Offer Pdfly as the default PDF viewer",
    trust_offline: "0 KB sent online",
    trust_online: "Downloads the apps only, nothing else",
    installing_title: "Installing Brother Workly Office…",
    installing_offline: "Everything installs from this file, without the internet.",
    installing_online: "Downloading and installing the apps you chose.",
    preparing: "Preparing…",
    ready_title: "You're all set!",
    ready_text: "Brother Workly Office is installed. Launch any app right from here.",
    restart: "Windows asks for a restart to finish the installation.",
    default_note: "Windows doesn't let a setup pick the PDF viewer itself. Choose Brother Pdfly in Settings › Default apps.",
    open_default_apps: "Open Default apps",
    launch: "Launch",
    launched: "Started",
    not_found: "Find it in the Start menu",
    finish: "Finish",
    failed_title: "The installation stopped",
    back: "Back",
    open_log: "Open the installer's log",
    not_windows: "This setup installs on Windows only.",
    preview: "Preview: nothing is installed",
};
