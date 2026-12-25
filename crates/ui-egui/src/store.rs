//! A copy the Microsoft Store installed. Windows keeps such a package in a `WindowsApps` folder, on whichever
//! drive the person picked, in a folder named `<name>_<version>_<processor>_<resource>_<publisher's hash>`;
//! the Store replaces it to update it, and what the app writes under `%APPDATA%` and `%LOCALAPPDATA%` goes to a
//! private place of the package's.

use std::path::{Path, PathBuf};

/// The folder of the package that `exe` belongs to, by its name; `None` for a copy from anywhere else.
/// Read as text, so the rule is the same wherever it is tested.
fn package(exe: &str) -> Option<&str> {
    let mut parts = exe.split(['\\', '/']);
    parts.find(|part| part.eq_ignore_ascii_case("WindowsApps"))?;
    parts.next()
}

/// Whether the Microsoft Store installed the program at `exe`, and so updates it.
pub fn owns(exe: &Path) -> bool {
    package(&exe.to_string_lossy()).is_some()
}

/// The folder in `local` (`%LOCALAPPDATA%`) that Windows gives the package of the program at `exe`. Unlike the rest of
/// `%LOCALAPPDATA%` it is the same to every program, so a socket made there can be reached; one made elsewhere can't,
/// even by the package's own next start. `AC`, the shortest of its folders: a socket's path has 107 letters at most.
pub fn own_folder(exe: &Path, local: &Path) -> Option<PathBuf> {
    let exe = exe.to_string_lossy();
    let (name, rest) = package(&exe)?.split_once('_')?;
    let (_, hash) = rest.rsplit_once('_')?;
    Some(local.join("Packages").join(format!("{name}_{hash}")).join("AC"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Program Files\WindowsApps\DiarFazliu.BrotherPdfly_1.24.1.0_x64__m8z88z54g2w36\brother-pdfly.exe";

    #[test]
    fn only_a_copy_in_the_store_s_folder_is_the_store_s() {
        assert!(owns(Path::new(EXE)));
        assert!(owns(Path::new(&EXE.replace(r"C:\Program Files\WindowsApps", r"D:\windowsapps"))));
        assert!(!owns(Path::new(r"C:\Program Files\Brother Workly Office\Brother Pdfly\brother-pdfly.exe")));
        assert!(!owns(Path::new(r"C:\Users\a\WindowsApps backup\brother-pdfly.exe")));
    }

    /// The folder is named after the package, without the version, so it outlives an update.
    #[test]
    fn an_update_keeps_the_package_s_folder() {
        let local = Path::new("local");
        let folder = own_folder(Path::new(EXE), local).unwrap();
        assert!(folder.starts_with(local.join("Packages").join("DiarFazliu.BrotherPdfly_m8z88z54g2w36")));
        assert_eq!(own_folder(Path::new(&EXE.replace("1.24.1.0", "1.25.0.0")), local), Some(folder));
        assert_eq!(own_folder(Path::new("/usr/bin/brother-pdfly"), local), None);
    }
}
