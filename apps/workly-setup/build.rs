//! Embeds the apps' Windows packages into an offline setup.
//!
//! `WORKLY_SETUP_EMBED_PDFLY` names Brother Pdfly's .msi: the setup then carries it and installs without the
//! internet. Without it the setup is the online one, which downloads the package from the release and checks it
//! against `WORKLY_PDFLY_SHA256` (read by the setup itself, with `WORKLY_PDFLY_SIZE`).

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=WORKLY_SETUP_EMBED_PDFLY");
    println!("cargo:rerun-if-env-changed=WORKLY_PDFLY_SHA256");
    println!("cargo:rerun-if-env-changed=WORKLY_PDFLY_SIZE");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR"));
    let code = match env::var_os("WORKLY_SETUP_EMBED_PDFLY") {
        Some(path) => {
            let path = fs::canonicalize(&path).unwrap_or_else(|e| panic!("WORKLY_SETUP_EMBED_PDFLY {path:?}: {e}"));
            println!("cargo:rerun-if-changed={}", path.display());
            format!("pub const EMBEDDED_PDFLY: Option<&[u8]> = Some(include_bytes!({:?}));\n", path.display().to_string())
        }
        None => "pub const EMBEDDED_PDFLY: Option<&[u8]> = None;\n".to_owned(),
    };
    fs::write(out.join("embedded.rs"), code).expect("write embedded.rs");
}
