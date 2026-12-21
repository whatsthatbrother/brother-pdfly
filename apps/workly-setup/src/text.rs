//! Setup's words in English and Albanian. Setup starts in Albanian when Windows does, otherwise in English.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Sq,
}

impl Lang {
    /// The system's language: Albanian for any `sq` locale, English for the rest.
    pub fn of_system() -> Self {
        match sys_locale::get_locale() {
            Some(l) if l.to_ascii_lowercase().starts_with("sq") => Lang::Sq,
            _ => Lang::En,
        }
    }
}

pub struct Words {
    /// The Albanian set.
    pub sq: bool,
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
    pub fn of(lang: Lang) -> &'static Words {
        match lang {
            Lang::En => &EN,
            Lang::Sq => &SQ,
        }
    }

    pub fn install_n(&self, n: usize) -> String {
        match (self.sq, n) {
            (false, 1) => "Install 1 app".to_owned(),
            (false, n) => format!("Install {n} apps"),
            (true, 1) => "Instalo 1 aplikacion".to_owned(),
            (true, n) => format!("Instalo {n} aplikacione"),
        }
    }

    pub fn count_n(&self, n: usize) -> String {
        match (self.sq, n) {
            (false, 1) => "1 app".to_owned(),
            (false, n) => format!("{n} apps"),
            (true, 1) => "1 aplikacion".to_owned(),
            (true, n) => format!("{n} aplikacione"),
        }
    }

    pub fn downloading(&self, name: &str) -> String {
        if self.sq { format!("Duke shkarkuar {name}…") } else { format!("Downloading {name}…") }
    }

    pub fn checking(&self, name: &str) -> String {
        if self.sq { format!("Duke kontrolluar {name}…") } else { format!("Checking {name}…") }
    }

    pub fn installing(&self, name: &str) -> String {
        if self.sq { format!("Duke instaluar {name}…") } else { format!("Installing {name}…") }
    }

    /// Why the install of `name` stopped.
    pub fn reason(&self, name: &str, reason: &crate::install::Reason) -> String {
        use crate::install::Reason::*;
        let sq = self.sq;
        match (reason, sq) {
            (NotWindows, false) => "This setup installs on Windows only.".to_owned(),
            (NotWindows, true) => "Ky installer punon vetëm në Windows.".to_owned(),
            (NoChecksum, false) => {
                format!("This online setup has no checksum for {name}, so it will not run a download it cannot check. Use the offline setup.")
            }
            (NoChecksum, true) => format!(
                "Ky installer online nuk ka checksum për {name}, prandaj nuk ekzekuton shkarkim që s'mund ta kontrollojë. Përdor installerin offline."
            ),
            (Download(e), false) => format!("{name} could not be downloaded: {e}"),
            (Download(e), true) => format!("{name} nuk u shkarkua: {e}"),
            (ChecksumMismatch, false) => format!("The downloaded {name} is not the file this setup expects, so it was deleted and not run."),
            (ChecksumMismatch, true) => format!("{name} i shkarkuar nuk është skedari që pret ky installer, prandaj u fshi dhe nuk u ekzekutua."),
            (PermissionRefused, false) => {
                "Windows did not get permission to install for everyone. Try again, or install for yourself only.".to_owned()
            }
            (PermissionRefused, true) => {
                "Windows nuk mori leje për të instaluar për të gjithë. Provo përsëri, ose instalo vetëm për veten.".to_owned()
            }
            (Cancelled, false) => format!("The installation of {name} was cancelled."),
            (Cancelled, true) => format!("Instalimi i {name} u anulua."),
            (Installer(code), false) => format!("Windows Installer stopped with error {code} while installing {name}."),
            (Installer(code), true) => format!("Windows Installer ndaloi me gabimin {code} gjatë instalimit të {name}."),
            (Io(e), false) => format!("Setup could not prepare {name}: {e}"),
            (Io(e), true) => format!("Installeri nuk e përgatiti dot {name}: {e}"),
        }
    }
}

static EN: Words = Words {
    sq: false,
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

static SQ: Words = Words {
    sq: true,
    window: "Brother Workly Office Setup",
    strip_meta: "Paleta e komandave Ctrl+K · punon pa internet",
    step_choose: "Zgjidh aplikacionet",
    step_install: "Instalimi",
    step_ready: "Gati për punë",
    choose_a: "Zgjidh zyrën",
    choose_b: "tënde.",
    select_all: "Zgjidh të gjitha",
    clear_all: "Hiqi të gjitha",
    core: "Kryesor",
    soon: "Së shpejti",
    summary: "PËRMBLEDHJA E INSTALIMIT",
    offline_setup: "Installer pa internet",
    offline_note: "Të gjitha aplikacionet janë brenda këtij skedari. Nuk lidhet në internet.",
    online_setup: "Installer me internet",
    online_note: "Shkarkon vetëm aplikacionet që zgjedh nga GitHub Releases dhe e kontrollon secilin para se ta ekzekutojë.",
    install_for: "Instalo për",
    for_me: "Vetëm për mua",
    for_everyone: "Për të gjithë",
    everyone_note: "Windows kërkon leje.",
    folder: "Dosja e instalimit",
    change: "Ndrysho",
    desktop: "Krijo shkurtore në Desktop",
    default_pdf: "Ofro Pdfly si lexues kryesor PDF",
    trust_offline: "0 KB të dërguara në internet",
    trust_online: "Shkarkon vetëm aplikacionet, asgjë tjetër",
    installing_title: "Duke instaluar Brother Workly Office…",
    installing_offline: "Gjithçka instalohet nga ky skedar, pa internet.",
    installing_online: "Po shkarkohen dhe instalohen aplikacionet e zgjedhura.",
    preparing: "Duke përgatitur…",
    ready_title: "Gjithçka është gati!",
    ready_text: "Brother Workly Office u instalua. Mund të hapësh cilindo aplikacion direkt nga këtu.",
    restart: "Windows kërkon rinisje për ta përfunduar instalimin.",
    default_note: "Windows nuk e lejon installerin ta zgjedhë vetë lexuesin PDF. Zgjidh Brother Pdfly te Settings › Default apps.",
    open_default_apps: "Hap Default apps",
    launch: "Hap aplikacionin",
    launched: "U hap",
    not_found: "Gjeje te menyja Start",
    finish: "Mbyll Setup-in",
    failed_title: "Instalimi u ndal",
    back: "Kthehu",
    open_log: "Hap log-un e installerit",
    not_windows: "Ky installer punon vetëm në Windows.",
    preview: "Parapamje: asgjë nuk instalohet",
};
