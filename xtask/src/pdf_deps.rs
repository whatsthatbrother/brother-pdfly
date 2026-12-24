//! Keep the shared reader pinned while preserving the app-owned inspector boundary.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

use serde_json::Value;

const SHARED_REV: &str = "3d597d241e1480be136940bfa5b5ec39f19d73ee";
const PACKAGES: &[(&str, &str)] = &[("hayro-jbig2", "0.3.0"), ("hayro-cmap", "0.1.0")];

/// The packages this repository keeps a changed copy of in `vendor/`.
const LOCAL: [(&str, &str); 5] =
    [("lopdf", "0.45.0"), ("hayro", "0.7.1"), ("hayro-interpret", "0.7.0"), ("hayro-syntax", "0.7.2"), ("craft-pdf", "0.1.0")];

pub fn run(root: &Path) -> Result<(), String> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(["metadata", "--locked", "--format-version", "1"])
        .output()
        .map_err(|e| format!("cargo metadata: {e}"))?;
    if !output.status.success() {
        return Err(format!("cargo metadata: {}", String::from_utf8_lossy(&output.stderr)));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout).map_err(|e| format!("cargo metadata: {e}"))?;
    validate(root, &metadata)?;
    println!("PDF reader: the Hayro JBIG2 and CMap packages pinned to {SHARED_REV}; craft-pdf, lopdf and the rest of Hayro from vendor/");
    Ok(())
}

fn validate(root: &Path, metadata: &Value) -> Result<(), String> {
    let packages = metadata.get("packages").and_then(Value::as_array).ok_or("cargo metadata has no packages")?;
    let one_package = |name: &str| -> Result<&Value, String> {
        let matches: Vec<_> = packages.iter().filter(|p| p.get("name").and_then(Value::as_str) == Some(name)).collect();
        if matches.len() != 1 {
            return Err(format!("{name}: expected one resolved package, found {}", matches.len()));
        }
        matches.first().copied().ok_or_else(|| format!("missing {name}"))
    };
    let source = format!("git+https://github.com/storytold/craft-libs?rev={SHARED_REV}#{SHARED_REV}");
    for &(name, version) in PACKAGES {
        let package = one_package(name)?;
        if package.get("version").and_then(Value::as_str) != Some(version) || package.get("source").and_then(Value::as_str) != Some(source.as_str()) {
            return Err(format!("{name}: expected {version} from {source}; got {package}"));
        }
    }
    // Kept here with changes of our own (vendor/README.md), so each must be exactly the copy in this repository.
    for (name, version) in LOCAL {
        let package = one_package(name)?;
        let manifest = root.join("vendor").join(name).join("Cargo.toml");
        if package.get("version").and_then(Value::as_str) != Some(version)
            || package.get("source") != Some(&Value::Null)
            || package.get("manifest_path").and_then(Value::as_str).map(Path::new) != Some(manifest.as_path())
        {
            return Err(format!("{name}: expected the local vendor/{name} at version {version}; got {package}"));
        }
    }
    let nodes = metadata.get("resolve").and_then(|r| r.get("nodes")).and_then(Value::as_array).ok_or("cargo metadata has no resolved nodes")?;
    let shared_id = one_package("craft-pdf")?.get("id").and_then(Value::as_str).ok_or("craft-pdf has no package id")?;
    let node = nodes.iter().find(|n| n.get("id").and_then(Value::as_str) == Some(shared_id)).ok_or("craft-pdf has no resolved node")?;
    let features = node.get("features").and_then(Value::as_array).ok_or("craft-pdf has no resolved features")?;
    let actual: BTreeSet<_> = features.iter().filter_map(Value::as_str).collect();
    let expected: BTreeSet<_> = ["read", "interpret", "raster"].into_iter().collect();
    if !expected.is_subset(&actual) {
        return Err(format!("craft-pdf: expected reader features {expected:?}; got {features:?}"));
    }
    Ok(())
}
