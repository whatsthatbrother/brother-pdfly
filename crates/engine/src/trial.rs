//! A file is opened first in a process of its own (#7191), so one that stops the program stops
//! that helper instead of the window with every open document.
//!
//! `catch_unwind` holds back a panic. It doesn't hold back what ends the whole process: a stack
//! that overflows, memory that can't be had, or a fault in a decoder that uses `unsafe`. The
//! helper is this program started again with [`FLAG`]. It opens the file as the app will, draws
//! the first page and reads its text; if it gets to the end, the app opens the file itself.
//!
//! What it doesn't cover: the pages after the first, and what happens to a document once it is
//! open. Those still run in the app.

use std::io::{BufRead as _, Read as _, Write as _};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use pdfcraft_render::{PageRenderer, RenderRequest, RequestKind};

use crate::{OpenContext, Session, display_config};

/// The argument that makes the program the helper.
const FLAG: &str = "--try-file";
/// The helper has the file and starts on it. If it ends after this and before [`DONE`], the file ended it.
const BEGUN: &str = "trial: begun";
/// The file is open; its first page is still to be drawn.
const OPENED: &str = "trial: opened";
const DONE: &str = "trial: done";
/// How long the app waits for the helper. A file that takes longer is slow, which stops nothing:
/// the app then opens it without waiting for the answer.
pub const PATIENCE: Duration = Duration::from_secs(20);

/// How long the app waits for the first page once the file is open. Drawing takes most of the time a heavy page
/// needs, and the reader would wait for it twice; a page that takes longer than this is drawn untried.
const DRAWING: Duration = Duration::from_millis(400);

/// Whether this program answers as its own helper ([`helper_main`]). A test binary, or another
/// program built on this crate, doesn't, and must not be started again in the belief that it does.
static READY: AtomicBool = AtomicBool::new(false);

/// What came of trying a file in the helper.
#[derive(Debug, PartialEq, Eq)]
pub enum Trial {
    /// The helper got to the end. The file may still be refused: a wrong password, or no PDF.
    Passed,
    /// The file ended the helper: how, for the log.
    Stopped(String),
    /// There is no answer, and why: the file opens as if it hadn't been tried.
    Unknown(String),
}

/// The app calls this in `main`, before a log, a profile or a window, and exits with the code it
/// gets. Started as the helper it tries the file on its standard input; started by the user it
/// gets `None`, and [`try_file`] works from then on.
pub fn helper_main() -> Option<i32> {
    if std::env::args_os().nth(1).is_some_and(|a| a == FLAG) {
        return Some(match answer(std::io::stdin().lock(), std::io::stdout()) {
            Ok(()) => 0,
            Err(_) => 1,
        });
    }
    READY.store(true, Ordering::Relaxed);
    None
}

/// Try `bytes` in the helper, opened as `context` opens them. Returns early once `cancelled`.
pub fn try_file(context: &OpenContext, bytes: &Arc<Vec<u8>>, password: Option<&str>, cancelled: impl Fn() -> bool) -> Trial {
    if !READY.load(Ordering::Relaxed) {
        return Trial::Unknown("this program has no helper".into());
    }
    match std::env::current_exe() {
        Ok(exe) => {
            let mut command = Command::new(exe);
            command.arg(FLAG);
            try_with(command, context, bytes, password, PATIENCE, cancelled)
        }
        Err(e) => Trial::Unknown(e.to_string()),
    }
}

/// Ends the helper however the wait for it ends.
struct Helper(Child);

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn try_with(
    mut command: Command,
    context: &OpenContext,
    bytes: &Arc<Vec<u8>>,
    password: Option<&str>,
    patience: Duration,
    cancelled: impl Fn() -> bool,
) -> Trial {
    let mut child = match command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() {
        Ok(child) => Helper(child),
        Err(e) => return Trial::Unknown(format!("the helper didn't start: {e}")),
    };
    let (Some(mut input), Some(output)) = (child.0.stdin.take(), child.0.stdout.take()) else {
        return Trial::Unknown("the helper has no input or output".into());
    };
    // The password goes the same way as the file: other programs can read a process's arguments.
    let head = zeroize::Zeroizing::new(head(context, password));
    let file = bytes.clone();
    // Both ends are served by threads: a helper that ends early must not leave the app writing to it.
    let sending = std::thread::Builder::new()
        .name("pdfcraft-trial-send".into())
        .spawn(move || input.write_all(&head).and_then(|()| input.write_all(&file)).is_ok());
    let (tx, rx) = std::sync::mpsc::channel();
    let reading = std::thread::Builder::new().name("pdfcraft-trial-read".into()).spawn(move || {
        for line in std::io::BufReader::new(output).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    if sending.is_err() || reading.is_err() {
        return Trial::Unknown("no thread could be started".into());
    }
    let start = Instant::now();
    let mut begun = false;
    let mut opened: Option<Instant> = None;
    loop {
        match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(line) if line.ends_with(BEGUN) => begun = true,
            Ok(line) if line.ends_with(OPENED) => opened = Some(Instant::now()),
            Ok(line) if line.ends_with(DONE) => return Trial::Passed,
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) if cancelled() => return Trial::Unknown("the open was cancelled".into()),
            Err(RecvTimeoutError::Timeout) if opened.is_some_and(|at| at.elapsed() > DRAWING) => {
                return Trial::Unknown("it opened, but its first page takes long to draw".into());
            }
            Err(RecvTimeoutError::Timeout) if start.elapsed() > patience => {
                return Trial::Unknown(format!("the helper took longer than {} s", patience.as_secs()));
            }
            Err(RecvTimeoutError::Timeout) => {}
            // It closed its output without an answer: it ended.
            Err(RecvTimeoutError::Disconnected) => {
                let how = child.0.wait().map_or_else(|e| e.to_string(), |status| status.to_string());
                return if begun { Trial::Stopped(how) } else { Trial::Unknown(format!("the helper ended before it had the file: {how}")) };
            }
        }
    }
}

/// What precedes the file: how it opens, whether there is a password, its length and itself.
fn head(context: &OpenContext, password: Option<&str>) -> Vec<u8> {
    let (js_off, safe_view) = context.trial_flags();
    let mut head = vec![u8::from(js_off), u8::from(safe_view), u8::from(password.is_some())];
    let password = password.unwrap_or_default().as_bytes();
    head.extend((password.len() as u32).to_le_bytes());
    head.extend(password);
    head
}

/// The helper's side: read the request, say so, open and draw the file, and say that it's done.
fn answer(mut input: impl std::io::Read, mut output: impl std::io::Write + Send) -> std::io::Result<()> {
    let mut fixed = [0u8; 7];
    input.read_exact(&mut fixed)?;
    let [js_off, safe_view, has_password, length @ ..] = fixed;
    let mut password = zeroize::Zeroizing::new(Vec::new());
    input.by_ref().take(u64::from(u32::from_le_bytes(length))).read_to_end(&mut password)?;
    let password = std::str::from_utf8(&password).map_err(std::io::Error::other)?;
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    writeln!(output, "{BEGUN}")?;
    output.flush()?;
    let password = (has_password != 0).then_some(password);
    // On a thread of the size the app opens and draws files on: the main thread's stack is smaller
    // on Windows and larger elsewhere, and a file that nests deeply would do well here and not there.
    std::thread::scope(|scope| {
        let work =
            std::thread::Builder::new().spawn_scoped(scope, || open_and_draw(js_off != 0, safe_view != 0, password, Arc::new(bytes), &mut output))?;
        work.join().map_err(|_| std::io::Error::other("trying the file failed"))?
    })?;
    writeln!(output, "{DONE}")?;
    output.flush()
}

/// What the app does with a file until its first page is on the screen. A file that is refused, or a panic, is the
/// app's to report: it meets the same one.
fn open_and_draw(
    js_off: bool,
    safe_view: bool,
    password: Option<&str>,
    bytes: Arc<Vec<u8>>,
    output: &mut (impl std::io::Write + Send),
) -> std::io::Result<()> {
    let renderer = crate::guard(|| {
        let mut session = Session::default();
        session.set_javascript(!js_off);
        let opened = if safe_view { session.open_safe_view("", None, bytes, password) } else { session.open("", None, bytes, password) };
        let document = session.get(opened.ok()?)?;
        Some(PageRenderer::new(document.display.clone(), display_config(&document.config)))
    });
    let Ok(Some(mut renderer)) = renderer else { return Ok(()) };
    writeln!(output, "{OPENED}")?;
    output.flush()?;
    for kind in [RequestKind::Pixels, RequestKind::Text] {
        drop(renderer.render(RenderRequest { kind, scale: 1.0, ..RenderRequest::default() }));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
