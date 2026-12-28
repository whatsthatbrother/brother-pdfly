//! What a helper process may take and touch (#7191). It reads files nobody has vouched for, so it gets less than
//! the app: a limit on memory everywhere, and on Linux no files but fonts and no network.
//!
//! The workspace has no `unsafe`, so only what a safe interface offers is here. Windows and macOS have ways to
//! take a process's rights away, none of them through one: there a helper has the app's rights.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use pdfcraft_render::Work;
use sysinfo::{MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System};

const GIB: u64 = 1 << 30;
/// How often a helper at work looks at what it takes.
const LOOK_EVERY: Duration = Duration::from_millis(50);
/// The helper's exit code when it took too much.
pub(crate) const TOO_MUCH: i32 = 70;

/// The memory a helper may take besides its file: half of the computer's, at least 2 GiB and at most 6. The largest
/// page drawn takes 256 MiB, and one with many transparent groups a few times that.
pub(crate) fn allowance() -> u64 {
    let system = System::new_with_specifics(RefreshKind::nothing().with_memory(MemoryRefreshKind::nothing().with_ram()));
    (system.total_memory() / 2).clamp(2 * GIB, 6 * GIB)
}

/// Ends this process when it takes more than its allowance while it works, before the computer runs short and the
/// system ends something else.
#[derive(Clone)]
pub(crate) struct Watch {
    /// The most it may take now; 0 while it has nothing to do.
    most: Arc<AtomicU64>,
    allowance: u64,
    thread: std::thread::Thread,
}

impl Watch {
    pub(crate) fn start(allowance: u64) -> std::io::Result<Self> {
        let most = Arc::new(AtomicU64::new(0));
        let limit = most.clone();
        let thread = std::thread::Builder::new().name("pdfcraft-memory".into()).spawn(move || {
            let mut system = System::new();
            let Ok(me) = sysinfo::get_current_pid() else { return };
            loop {
                let most = limit.load(Ordering::Acquire);
                if most == 0 {
                    std::thread::park();
                    continue;
                }
                system.refresh_processes_specifics(ProcessesToUpdate::Some(&[me]), false, ProcessRefreshKind::nothing().with_memory());
                if system.process(me).is_some_and(|process| taken(process) > most) {
                    std::process::exit(TOO_MUCH);
                }
                std::thread::sleep(LOOK_EVERY);
            }
        })?;
        Ok(Self { most, allowance, thread: thread.thread().clone() })
    }

    pub(crate) fn tell(&self, work: Work) {
        let most = match work {
            // The file, and what is unpacked of it.
            Work::On(size) => self.allowance.saturating_add((size as u64).saturating_mul(3)),
            Work::Done => 0,
        };
        self.most.store(most, Ordering::Release);
        if most > 0 {
            self.thread.unpark();
        }
    }
}

/// The memory a process takes: on Windows what it was promised, which is what runs out there; elsewhere what it
/// uses, as programs reserve far more than that.
fn taken(process: &sysinfo::Process) -> u64 {
    if cfg!(windows) { process.virtual_memory() } else { process.memory() }
}

/// Linux: from now on this thread, and those it starts, can write no file, start no program, open no TCP connection
/// and read only fonts and what every program reads. Call it before any other thread starts. `false` when the kernel
/// can't (Landlock came with 5.13, its network part with 6.7).
#[cfg(target_os = "linux")]
pub(crate) fn give_up_rights() -> bool {
    use landlock::{ABI, Access, AccessFs, AccessNet, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetStatus, path_beneath_rules};
    let abi = ABI::V5;
    let mut readable = pdfcraft_render::font_folders();
    // Shared libraries and what they load, the time zone, and the processors a helper may use.
    readable.extend(["/usr", "/lib", "/lib64", "/etc", "/nix/store", "/sys/fs/cgroup", "/proc/self"].map(Into::into));
    let confined = Ruleset::default()
        .handle_access(AccessFs::from_all(abi))
        .and_then(|rules| rules.handle_access(AccessNet::from_all(abi)))
        .and_then(Ruleset::create)
        .and_then(|rules| rules.add_rules(path_beneath_rules(readable, AccessFs::ReadFile | AccessFs::ReadDir)))
        .and_then(|rules| rules.restrict_self());
    confined.is_ok_and(|status| status.ruleset != RulesetStatus::NotEnforced)
}

#[cfg(test)]
mod tests;
