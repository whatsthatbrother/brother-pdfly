//! What Setup installs and how: each app is its own Windows Installer package, run by `msiexec` in the
//! background. The offline setup carries the packages; the online one downloads the chosen ones from the release
//! and checks each against the checksum it was built with before running it.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::Duration;

use sha2::{Digest as _, Sha256};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

/// The suite's version, which every package of this setup shares.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// An app of the suite and whether this setup can install it.
pub struct App {
    pub id: &'static str,
    pub name: &'static str,
    /// Its icon, a PNG (`packaging/icons.sh` renders it from the SVG beside it).
    pub icon: &'static [u8],
    /// What it is for, in English and in Albanian.
    pub en: &'static str,
    pub sq: &'static str,
    /// Its package, when it has one; `None` for an app that is not out yet.
    pub package: Option<Package>,
}

/// A Windows Installer package of an app.
pub struct Package {
    /// The release's file name.
    pub file: String,
    /// Where the release keeps it.
    pub url: String,
    /// The package's bytes when the setup carries it (the offline setup).
    pub embedded: Option<&'static [u8]>,
    /// Its SHA-256 and size, as the release built it, for the online setup to check what it downloads.
    pub sha256: Option<&'static str>,
    pub size: Option<u64>,
    /// The folder under the suite's folder that the package installs to.
    pub folder: &'static str,
    /// The registry key (under HKCU or HKLM `Software\`) where the package records `InstallDir`.
    pub registry_key: &'static str,
    /// The app's program in that folder.
    pub exe: &'static str,
}

impl Package {
    /// Bytes the setup takes for this package: its size, when known.
    pub fn bytes(&self) -> Option<u64> {
        self.embedded.map(|b| b.len() as u64).or(self.size)
    }
}

/// The suite, in the order Setup lists it.
pub fn apps() -> Vec<App> {
    let pdfly_file = format!("brother-pdfly-{VERSION}-windows-x64.msi");
    let pdfly = Package {
        url: format!("https://github.com/whatsthatbrother/brother-pdfly/releases/download/v{VERSION}/{pdfly_file}"),
        file: pdfly_file,
        embedded: embedded::EMBEDDED_PDFLY,
        sha256: option_env!("WORKLY_PDFLY_SHA256"),
        size: option_env!("WORKLY_PDFLY_SIZE").and_then(|s| s.parse().ok()),
        folder: "Brother Pdfly",
        registry_key: "BrotherPdfly",
        exe: "brother-pdfly.exe",
    };
    vec![
        App {
            id: "pdfly",
            name: "Brother Pdfly",
            icon: include_bytes!("../../../assets/brand/apps/pdfly.png"),
            en: "Read, comment on and sign PDFs, with Albanian OCR",
            sq: "Lexo, komento, nënshkruaj PDF & OCR në shqip",
            package: Some(pdfly),
        },
        App {
            id: "slidely",
            name: "Brother Slidely",
            icon: include_bytes!("../../../assets/brand/apps/slidely.png"),
            en: "Clean slides and full-screen presentations",
            sq: "Prezantime të pastra në ekran të plotë",
            package: None,
        },
        App {
            id: "docly",
            name: "Brother Docly",
            icon: include_bytes!("../../../assets/brand/apps/docly.png"),
            en: "Documents, letters and focused reports",
            sq: "Dokumente, letra dhe raporte pa shpërqendrim",
            package: None,
        },
        App {
            id: "sheetly",
            name: "Brother Sheetly",
            icon: include_bytes!("../../../assets/brand/apps/sheetly.png"),
            en: "Fast spreadsheets, formulas and charts",
            sq: "Tabela të shpejta, formula dhe grafikë",
            package: None,
        },
        App {
            id: "notely",
            name: "Brother Notely",
            icon: include_bytes!("../../../assets/brand/apps/notely.png"),
            en: "Local Markdown notes and instant search",
            sq: "Shënime lokale Markdown & kërkim i çastit",
            package: None,
        },
    ]
}

/// Whether this setup carries its packages.
pub fn offline() -> bool {
    embedded::EMBEDDED_PDFLY.is_some()
}

/// Who the apps are installed for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    /// The signed-in user: no administrator permission, under the user's own programs folder.
    User,
    /// Everyone on this computer: Windows asks for permission once per package, under Program Files.
    Machine,
}

/// The suite's folder for `scope`, as Windows names it on this computer.
pub fn default_folder(scope: Scope) -> PathBuf {
    let base = match scope {
        Scope::User => std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs")),
        Scope::Machine => std::env::var_os("ProgramFiles").map(PathBuf::from),
    };
    base.unwrap_or_else(|| PathBuf::from(if scope == Scope::User { r"C:\Users\Public\Programs" } else { r"C:\Program Files" }))
        .join(pdfcraft_brand::SUITE)
}

/// What the person chose.
#[derive(Clone)]
pub struct Plan {
    pub apps: Vec<&'static str>,
    pub scope: Scope,
    /// The suite's folder; each app goes in its own folder under it.
    pub folder: PathBuf,
    pub desktop_shortcut: bool,
}

/// What the install reports to the window.
pub enum Event {
    /// Downloading app `index` of the plan: bytes so far and the total when known.
    Downloading {
        index: usize,
        done: u64,
        total: Option<u64>,
    },
    Checking {
        index: usize,
    },
    Installing {
        index: usize,
    },
    /// App `index` is installed; its program, when Setup could find it.
    Installed {
        index: usize,
        exe: Option<PathBuf>,
    },
    /// The install stopped; nothing after `index` was tried. The text says why, and `log` is the installer's log.
    Failed {
        index: usize,
        reason: Reason,
        log: PathBuf,
    },
    /// Every app of the plan is installed. `restart` when Windows asks for a restart to finish.
    Finished {
        restart: bool,
    },
}

/// Why an install stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reason {
    NotWindows,
    NoChecksum,
    Download(String),
    ChecksumMismatch,
    PermissionRefused,
    Cancelled,
    Installer(i32),
    Io(String),
}

/// Runs `plan` and reports each step on `tx`. Call it on its own thread: it waits for downloads and installers.
pub fn run(plan: &Plan, tx: &Sender<Event>, wake: &dyn Fn()) {
    let apps = apps();
    let send = |event| {
        let _ = tx.send(event);
        wake();
    };
    let temp = std::env::temp_dir().join("brother-workly-setup");
    let mut restart = false;
    for (index, id) in plan.apps.iter().enumerate() {
        let log = temp.join(format!("{id}-install.log"));
        let Some(package) = apps.iter().find(|a| a.id == *id).and_then(|a| a.package.as_ref()) else { continue };
        let fail = |reason| send(Event::Failed { index, reason, log: log.clone() });
        if !cfg!(windows) {
            return fail(Reason::NotWindows);
        }
        if let Err(e) = std::fs::create_dir_all(&temp) {
            return fail(Reason::Io(e.to_string()));
        }
        let msi = temp.join(&package.file);
        if let Some(bytes) = package.embedded {
            if let Err(e) = std::fs::write(&msi, bytes) {
                return fail(Reason::Io(e.to_string()));
            }
        } else {
            let Some(expected) = package.sha256 else { return fail(Reason::NoChecksum) };
            if let Err(reason) = download(&package.url, &msi, package.size, &|done, total| send(Event::Downloading { index, done, total })) {
                return fail(reason);
            }
            send(Event::Checking { index });
            match sha256_of(&msi) {
                Ok(actual) if actual.eq_ignore_ascii_case(expected) => {}
                Ok(_) => {
                    let _ = std::fs::remove_file(&msi);
                    return fail(Reason::ChecksumMismatch);
                }
                Err(e) => return fail(Reason::Io(e.to_string())),
            }
        }
        send(Event::Installing { index });
        let code = match msiexec(&msi, plan, package, &log) {
            Ok(code) => code,
            Err(reason) => return fail(reason),
        };
        let _ = std::fs::remove_file(&msi);
        match code {
            0 => {}
            3010 => restart = true,
            1602 => return fail(Reason::Cancelled),
            1223 => return fail(Reason::PermissionRefused),
            other => return fail(Reason::Installer(other)),
        }
        send(Event::Installed { index, exe: installed_exe(plan.scope, package) });
    }
    send(Event::Finished { restart });
}

/// Downloads `url` to `to` with Windows' own `curl.exe`, reporting the bytes on disk as they grow.
fn download(url: &str, to: &Path, total: Option<u64>, progress: &dyn Fn(u64, Option<u64>)) -> Result<(), Reason> {
    let mut child = Command::new("curl.exe")
        .args(["--location", "--fail", "--silent", "--show-error", "--output"])
        .arg(to)
        .arg(url)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| Reason::Download(e.to_string()))?;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                if status.success() {
                    progress(std::fs::metadata(to).map(|m| m.len()).unwrap_or(0), total);
                    return Ok(());
                }
                let mut err = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ = stderr.read_to_string(&mut err);
                }
                return Err(Reason::Download(err.trim().to_owned()));
            }
            Ok(None) => progress(std::fs::metadata(to).map(|m| m.len()).unwrap_or(0), total),
            Err(e) => return Err(Reason::Download(e.to_string())),
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The file's SHA-256 in lower-case hex.
fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The installer's arguments for `msi` under `plan`.
fn msi_arguments(msi: &Path, plan: &Plan, package: &Package, log: &Path) -> Vec<String> {
    let mut args = vec!["/i".to_owned(), msi.display().to_string(), "/qn".to_owned(), "/norestart".to_owned()];
    match plan.scope {
        Scope::User => args.extend(["ALLUSERS=2".to_owned(), "MSIINSTALLPERUSER=1".to_owned()]),
        Scope::Machine => args.push("ALLUSERS=1".to_owned()),
    }
    args.push(format!("INSTALLDESKTOPSHORTCUT={}", u8::from(plan.desktop_shortcut)));
    if plan.folder != default_folder(plan.scope) {
        args.push(format!("INSTALLFOLDER={}", plan.folder.join(package.folder).display()));
    }
    args.extend(["/l*v".to_owned(), log.display().to_string()]);
    args
}

/// Runs the installer and returns its exit code. For everyone, it runs through PowerShell's `Start-Process -Verb
/// RunAs`, so Windows asks for permission; a refusal there comes back as 1223.
fn msiexec(msi: &Path, plan: &Plan, package: &Package, log: &Path) -> Result<i32, Reason> {
    // msiexec reads its own command line: a value with spaces goes in double quotes after its `KEY=`.
    let line =
        msi_arguments(msi, plan, package, log).iter().map(|a| if a.contains(' ') { quote(a) } else { a.clone() }).collect::<Vec<_>>().join(" ");
    let status = match plan.scope {
        Scope::User => raw(Command::new("msiexec"), &line).status(),
        Scope::Machine => {
            // Single quotes doubled for PowerShell's string.
            let script = format!(
                "try {{ $p = Start-Process -FilePath msiexec -ArgumentList '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode }} catch {{ exit 1223 }}",
                line.replace('\'', "''")
            );
            Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &script]).status()
        }
    };
    status.map(|s| s.code().unwrap_or(1603)).map_err(|e| Reason::Io(e.to_string()))
}

/// `command` with `line` as its arguments, exactly as written (Windows); elsewhere nothing runs it.
#[cfg(windows)]
fn raw(mut command: Command, line: &str) -> Command {
    use std::os::windows::process::CommandExt as _;
    command.raw_arg(line);
    command
}

#[cfg(not(windows))]
fn raw(mut command: Command, line: &str) -> Command {
    command.args(line.split(' '));
    command
}

/// `a` in double quotes for msiexec's command line; a `KEY=value` keeps the key outside them.
fn quote(a: &str) -> String {
    match a.split_once('=') {
        Some((key, value)) if !key.contains(' ') && !key.contains('\\') => format!("{key}=\"{value}\""),
        _ => format!("\"{a}\""),
    }
}

/// The installed program, read from where the package records its folder.
fn installed_exe(scope: Scope, package: &Package) -> Option<PathBuf> {
    let hive = if scope == Scope::User { "HKCU" } else { "HKLM" };
    let out = Command::new("reg").args(["query", &format!(r"{hive}\Software\{}", package.registry_key), "/v", "InstallDir"]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let dir = text.lines().find_map(|l| l.split_once("REG_SZ").map(|(_, v)| v.trim().to_owned()))?;
    let exe = PathBuf::from(dir).join(package.exe);
    exe.is_file().then_some(exe)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(scope: Scope) -> Plan {
        Plan { apps: vec!["pdfly"], scope, folder: default_folder(scope), desktop_shortcut: true }
    }

    #[test]
    fn a_user_install_needs_no_permission_and_a_machine_one_installs_for_everyone() {
        let apps = apps();
        let package = apps[0].package.as_ref().unwrap();
        let user = msi_arguments(Path::new("x.msi"), &plan(Scope::User), package, Path::new("l.log"));
        assert!(user.contains(&"MSIINSTALLPERUSER=1".to_owned()) && !user.contains(&"ALLUSERS=1".to_owned()));
        let machine = msi_arguments(Path::new("x.msi"), &plan(Scope::Machine), package, Path::new("l.log"));
        assert!(machine.contains(&"ALLUSERS=1".to_owned()) && !machine.iter().any(|a| a.starts_with("MSIINSTALLPERUSER")));
    }

    #[test]
    fn only_a_chosen_folder_overrides_the_packages_own() {
        let apps = apps();
        let package = apps[0].package.as_ref().unwrap();
        let default = msi_arguments(Path::new("x.msi"), &plan(Scope::User), package, Path::new("l.log"));
        assert!(!default.iter().any(|a| a.starts_with("INSTALLFOLDER=")));
        let mut moved = plan(Scope::User);
        moved.folder = PathBuf::from(r"D:\Apps\Suite");
        let args = msi_arguments(Path::new("x.msi"), &moved, package, Path::new("l.log"));
        let folder = args.iter().find(|a| a.starts_with("INSTALLFOLDER=")).expect("the chosen folder is passed");
        assert!(folder.contains("Suite") && folder.contains(package.folder), "{folder}");
    }

    #[test]
    fn the_desktop_shortcut_follows_the_choice() {
        let apps = apps();
        let package = apps[0].package.as_ref().unwrap();
        let mut no = plan(Scope::User);
        no.desktop_shortcut = false;
        let args = msi_arguments(Path::new("x.msi"), &no, package, Path::new("l.log"));
        assert!(args.contains(&"INSTALLDESKTOPSHORTCUT=0".to_owned()));
    }

    #[test]
    fn a_quoted_property_keeps_its_name_outside_the_quotes() {
        assert_eq!(quote(r"INSTALLFOLDER=D:\My Apps\X"), "INSTALLFOLDER=\"D:\\My Apps\\X\"");
        assert_eq!(quote(r"C:\Temp dir\x.msi"), "\"C:\\Temp dir\\x.msi\"");
    }
}
