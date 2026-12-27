//! What an attached file's name says about it.

/// Kinds of file that Windows, macOS or Linux runs, or hands to something that runs commands, when they
/// are opened. Office files with macros aren't here: Office asks about those itself.
const RUNS: &[&str] = &[
    "ade",
    "adp",
    "app",
    "appimage",
    "application",
    "appref-ms",
    "appx",
    "appxbundle",
    "bat",
    "chm",
    "cmd",
    "com",
    "command",
    "cpl",
    "deb",
    "desktop",
    "diagcab",
    "dll",
    "dmg",
    "exe",
    "gadget",
    "hta",
    "img",
    "inf",
    "ins",
    "iso",
    "isp",
    "jar",
    "jnlp",
    "js",
    "jse",
    "lnk",
    "mde",
    "msc",
    "msh",
    "msi",
    "msix",
    "msixbundle",
    "msp",
    "mst",
    "ocx",
    "pif",
    "pkg",
    "prf",
    "ps1",
    "ps2",
    "psc1",
    "psm1",
    "reg",
    "rpm",
    "run",
    "scf",
    "scr",
    "sct",
    "settingcontent-ms",
    "sh",
    "shb",
    "sys",
    "terminal",
    "url",
    "vb",
    "vbe",
    "vbs",
    "vhd",
    "vhdx",
    "vsmacros",
    "website",
    "ws",
    "wsc",
    "wsf",
    "wsh",
    "xll",
];

/// Whether a file named `name` runs when it is opened, by its last extension. Windows ignores dots and
/// spaces at the end of a name, so `setup.exe. ` counts.
pub fn runs_when_opened(name: &str) -> bool {
    let name = name.trim_end_matches(|c: char| c == '.' || c.is_whitespace() || c.is_control());
    name.rsplit_once('.').is_some_and(|(_, extension)| RUNS.binary_search(&extension.trim().to_ascii_lowercase().as_str()).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_extension_decides_and_disguises_do_not_hide_it() {
        for name in ["setup.exe", "Invoice.pdf.EXE", "report.pdf.lnk", "tool.ps1", "setup.exe. ", "disk.iso"] {
            assert!(runs_when_opened(name), "{name}");
        }
        for name in ["report.pdf", "exe", "notes.exe.txt", "table.xlsx", "", "."] {
            assert!(!runs_when_opened(name), "{name}");
        }
        assert!(RUNS.is_sorted(), "searched by halves");
    }
}
