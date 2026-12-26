//! `brother-pdfly-cli watch`: a script on every PDF put in a folder (#3613).

use std::path::PathBuf;
use std::process::{Command, Output};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn dir(test: &str) -> Dir {
    let dir = std::env::temp_dir().join(format!("brother-pdfly-cli-watch-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    Dir(dir)
}

fn cli(dir: &Dir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_brother-pdfly-cli")).current_dir(&dir.0).args(args).output().unwrap()
}

fn blank(dir: &Dir, name: &str) {
    let o = cli(dir, &["run", "--script", "make.json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    std::fs::rename(dir.0.join("made.pdf"), dir.0.join("in").join(name)).unwrap();
}

#[test]
fn every_pdf_in_the_folder_is_processed_once_and_moved() {
    let d = dir("once");
    let make = r#"[{"tool":"doc_create","args":{"from":"blank","width":100,"height":200}},{"tool":"doc_save","args":{"doc":1,"path":"made.pdf"}}]"#;
    std::fs::write(d.0.join("make.json"), make).unwrap();
    let steps = r#"[{"tool":"doc_open","args":{"path":"{file}"}},{"tool":"page_rotate","args":{"doc":1,"pages":[1],"degrees":90}},{"tool":"doc_save","args":{"doc":1,"path":"{out}/{name}-turned.pdf"}}]"#;
    std::fs::write(d.0.join("steps.json"), steps).unwrap();
    blank(&d, "one.pdf");
    blank(&d, "{out}.PDF");
    std::fs::write(d.0.join("in/broken.pdf"), "not a PDF").unwrap();
    std::fs::write(d.0.join("in/notes.txt"), "left alone").unwrap();
    let run = ["watch", "--in", "in", "--script", "steps.json", "--out", "out", "--every", "0.1", "--log", "log.txt", "--once"];
    let o = cli(&d, &run);
    assert_eq!(o.status.code(), Some(1), "one file failed");
    assert!(String::from_utf8_lossy(&o.stderr).contains("1 files failed"), "{}", String::from_utf8_lossy(&o.stderr));
    let there = |p: &str| d.0.join(p).exists();
    assert!(there("out/one-turned.pdf") && there("out/{out}-turned.pdf"), "the name is put in as it is");
    assert!(there("in/done/one.pdf") && there("in/done/{out}.PDF") && there("in/failed/broken.pdf") && there("in/notes.txt"));
    assert!(!there("in/one.pdf") && !there("in/broken.pdf"));
    let log = std::fs::read_to_string(d.0.join("log.txt")).unwrap();
    let lines: Vec<serde_json::Value> = log.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(lines.iter().filter(|l| l["ok"] == true).count(), 2, "{log}");
    assert!(lines.iter().any(|l| l["ok"] == false && l["error"].as_str().is_some_and(|e| e.starts_with("step 1 (doc_open)"))), "{log}");
    // The same name again: the first original is not written over.
    blank(&d, "one.pdf");
    assert!(cli(&d, &run).status.success());
    assert!(there("in/done/one (2).pdf"));
}

#[test]
fn a_watch_reads_its_folder_and_writes_its_output_and_nothing_else() {
    let d = dir("roots");
    std::fs::write(d.0.join("in/a.pdf"), "x").unwrap();
    std::fs::write(d.0.join("secret.txt"), "x").unwrap();
    for steps in [
        r#"[{"tool":"doc_open","args":{"path":"{out}/../secret.txt"}}]"#,
        r#"[{"tool":"doc_create","args":{"from":"blank"}},{"tool":"doc_save","args":{"doc":1,"path":"{file}"}}]"#,
    ] {
        std::fs::write(d.0.join("steps.json"), steps).unwrap();
        std::fs::write(d.0.join("in/a.pdf"), "x").unwrap();
        let o = cli(&d, &["watch", "--in", "in", "--script", "steps.json", "--out", "out", "--every", "0.1", "--once"]);
        assert_eq!(o.status.code(), Some(1));
        let line = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(line.contains("root"), "refused for the roots: {line}");
    }
    for (args, says) in [
        (vec!["watch", "--in", "in", "--script", "steps.json", "--out", "in"], "may not be the watched folder"),
        (vec!["watch", "--in", "in", "--out", "out"], "--script is needed"),
        (vec!["watch", "--in", "in", "--script", "steps.json", "--out", "out", "--every", "0"], "--every takes seconds"),
        (vec!["watch", "in"], "unexpected"),
    ] {
        let o = cli(&d, &args);
        assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains(says), "{}", String::from_utf8_lossy(&o.stderr));
    }
}
