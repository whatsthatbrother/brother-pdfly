//! `watch`: runs a script on every PDF that arrives in a folder (#3613).

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use pdfcraft_automation::Automation;
use pdfcraft_automation::file_access::AutomationRoots;
use serde_json::{Value, json};

use super::options::{OptionSpec, positional, validate_options, value_of_flag};
use super::{CliError, stdout_line};

const OPTIONS: &[OptionSpec] = &[
    OptionSpec { name: "--in", takes_value: true },
    OptionSpec { name: "--script", takes_value: true },
    OptionSpec { name: "--out", takes_value: true },
    OptionSpec { name: "--done", takes_value: true },
    OptionSpec { name: "--errors", takes_value: true },
    OptionSpec { name: "--every", takes_value: true },
    OptionSpec { name: "--log", takes_value: true },
    OptionSpec { name: "--once", takes_value: false },
];

/// A file's size and time of change: the same twice in a row means nobody is still writing it.
type Stamp = (u64, Option<SystemTime>);

struct Watch {
    inbox: PathBuf,
    out: PathBuf,
    done: PathBuf,
    errors: PathBuf,
    steps: Vec<Value>,
    log: Option<PathBuf>,
}

pub(crate) fn run(args: &[String]) -> Result<(), CliError> {
    validate_options("watch", args, OPTIONS)?;
    if let Some(extra) = positional(args, OPTIONS).first() {
        return Err(format!("watch: unexpected {extra:?}; the folder goes after --in").into());
    }
    let value = |name: &str| value_of_flag("watch", args, OPTIONS, name);
    let needed = |name: &str| value(name)?.filter(|v| !v.is_empty()).ok_or_else(|| CliError::Message(format!("watch: {name} is needed")));
    // Not `canonicalize`: Windows answers with a `\\\\?\\` path, which takes no `/` after it.
    let folder = |path: &Path| -> Result<PathBuf, CliError> {
        std::fs::create_dir_all(path).and_then(|()| std::path::absolute(path)).map_err(|e| format!("watch: {}: {e}", path.display()).into())
    };
    let inbox = needed("--in")?;
    if !Path::new(inbox).is_dir() {
        return Err(format!("watch: --in {inbox} is not a folder").into());
    }
    let inbox = folder(Path::new(inbox))?;
    let script = needed("--script")?;
    let text = std::fs::read_to_string(script).map_err(|e| format!("watch: {script}: {e}"))?;
    let steps: Vec<Value> = serde_json::from_str(&text).map_err(|e| format!("watch: {script}: {e}"))?;
    if steps.is_empty() || steps.iter().any(|s| s["tool"].as_str().is_none()) {
        return Err(format!("watch: {script}: every step needs a \"tool\"").into());
    }
    let every = match value("--every")? {
        None => 2.0,
        Some(v) => v.parse::<f64>().ok().filter(|s| (0.1..=86_400.0).contains(s)).ok_or("watch: --every takes seconds, 0.1 to 86400".to_string())?,
    };
    let beside = |name: &str, default: &str| -> Result<PathBuf, CliError> { Ok(value(name)?.map_or_else(|| inbox.join(default), PathBuf::from)) };
    let watch = Watch {
        out: folder(Path::new(needed("--out")?))?,
        done: folder(&beside("--done", "done")?)?,
        errors: folder(&beside("--errors", "failed")?)?,
        steps,
        log: value("--log")?.map(PathBuf::from),
        inbox,
    };
    // A result or a finished file that landed in the folder would be taken for a new one, for ever.
    for (name, dir) in [("--out", &watch.out), ("--done", &watch.done), ("--errors", &watch.errors)] {
        if dir.canonicalize().ok() == watch.inbox.canonicalize().ok() {
            return Err(format!("watch: {name} may not be the watched folder").into());
        }
    }
    let once = args.iter().any(|a| a == "--once");
    let mut seen: HashMap<PathBuf, Stamp> = HashMap::new();
    let mut failed = 0usize;
    loop {
        let now = watch.waiting()?;
        for (file, stamp) in &now {
            if seen.get(file) == Some(stamp) {
                failed += usize::from(!watch.process(file)?);
            }
        }
        let first = seen.is_empty();
        seen = now.into_iter().filter(|(file, _)| file.exists()).collect();
        if once && (seen.is_empty() || !first) {
            break;
        }
        std::thread::sleep(Duration::from_secs_f64(every));
    }
    if failed > 0 { Err(format!("watch: {failed} files failed; they are in {}", watch.errors.display()).into()) } else { Ok(()) }
}

impl Watch {
    /// The PDFs in the folder itself, in name order. Links are left alone: they may lead anywhere.
    fn waiting(&self) -> Result<Vec<(PathBuf, Stamp)>, CliError> {
        let entries = std::fs::read_dir(&self.inbox).map_err(|e| format!("watch: {}: {e}", self.inbox.display()))?;
        let mut found: Vec<(PathBuf, Stamp)> = entries
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")))
            .filter_map(|e| {
                let meta = e.path().symlink_metadata().ok().filter(std::fs::Metadata::is_file)?;
                Some((e.path(), (meta.len(), meta.modified().ok())))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(found)
    }

    /// Runs the script on `file`, moves it out of the folder and writes its line. `false` when it failed. An
    /// original that can't be moved ends the watch, as it would be read again for ever.
    fn process(&self, file: &Path) -> Result<bool, CliError> {
        let start = Instant::now();
        let ran = self.script(file);
        let target = free_name(if ran.is_ok() { &self.done } else { &self.errors }, file);
        move_file(file, &target).map_err(|e| format!("watch: {} could not be moved to {}: {e}", file.display(), target.display()))?;
        let mut line = json!({
            "file": file.to_string_lossy(), "ok": ran.is_ok(), "moved_to": target.to_string_lossy(),
            "steps": self.steps.len(), "seconds": (start.elapsed().as_secs_f64() * 100.0).round() / 100.0,
        });
        if let Err(e) = &ran {
            line["error"] = json!(e);
        }
        stdout_line(format_args!("{line}"))?;
        if let Some(log) = &self.log {
            let written = std::fs::OpenOptions::new().create(true).append(true).open(log).and_then(|mut f| writeln!(f, "{line}"));
            written.map_err(|e| format!("watch: --log {}: {e}", log.display()))?;
        }
        Ok(ran.is_ok())
    }

    /// The steps over `file`, each document session its own: they read only the watched folder and write only
    /// to `--out`.
    fn script(&self, file: &Path) -> Result<(), String> {
        let roots = AutomationRoots::new(Some(&self.inbox), Some(&self.out))?;
        let mut auto = Automation::new().with_automation_roots(roots);
        let words = [
            ("{file}", file.to_string_lossy().into_owned()),
            ("{name}", file.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
            ("{out}", self.out.to_string_lossy().into_owned()),
        ];
        for (i, step) in self.steps.iter().enumerate() {
            let tool = step["tool"].as_str().unwrap_or_default();
            auto.call(tool, &filled(&step["args"], &words)).map_err(|e| format!("step {} ({tool}): {e}", i + 1))?;
        }
        Ok(())
    }
}

/// `value` with `{file}`, `{name}` and `{out}` in its strings replaced. A file name that holds such a word
/// itself is not read again.
fn filled(value: &Value, words: &[(&str, String)]) -> Value {
    match value {
        Value::String(s) => {
            let mut out = String::new();
            let mut rest = s.as_str();
            while let Some((at, (word, with))) = words.iter().filter_map(|w| Some((rest.find(w.0)?, w))).min_by_key(|(at, _)| *at) {
                out.push_str(rest.get(..at).unwrap_or_default());
                out.push_str(with);
                rest = rest.get(at + word.len()..).unwrap_or_default();
            }
            out.push_str(rest);
            Value::String(out)
        }
        Value::Array(items) => items.iter().map(|v| filled(v, words)).collect(),
        Value::Object(map) => map.iter().map(|(k, v)| (k.clone(), filled(v, words))).collect(),
        other => other.clone(),
    }
}

/// `file`'s name in `folder`, with a number when it is taken: nothing there is written over.
fn free_name(folder: &Path, file: &Path) -> PathBuf {
    let plain = folder.join(file.file_name().unwrap_or_default());
    let (stem, ext) = (file.file_stem().unwrap_or_default().to_string_lossy(), file.extension().unwrap_or_default().to_string_lossy());
    std::iter::once(plain).chain((2..).map(|n: u32| folder.join(format!("{stem} ({n}).{ext}")))).find(|p| !p.exists()).unwrap_or_default()
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::rename(from, to).or_else(|_| {
        // Another disk: copied, and the original goes only once the copy is whole.
        std::fs::copy(from, to)?;
        std::fs::remove_file(from)
    })
}
