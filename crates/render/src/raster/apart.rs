//! Pages for the window are drawn in a process of their own (#7191), so a page that stops the
//! program stops that helper instead of the window with every open document.
//!
//! `catch_unwind` holds back a panic. It doesn't hold back what ends the whole process: a stack
//! that overflows, memory that can't be had, or a fault in a decoder that uses `unsafe`.
//!
//! [`draw_page`] borrows a helper, this program started again ([`serve`]), for one page. The helper
//! keeps the document for the next one, so a page isn't read out of the whole file each time. It has
//! one page at a time, so when it ends, that page ended it: the page is tried once more, and then
//! answered with an error.
//!
//! A program that didn't call [`draw_apart`] (the CLI, tests, the web) draws in its own process.

use std::io::{BufReader, BufWriter, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

use super::{PageRenderer, Pixels, RenderConfig, RenderRequest, RenderedPage, RequestKind, lock};

mod wire;
use wire::{Answer, Request};

/// The most helpers at once, and those kept while nothing is drawn.
const MAX_HELPERS: usize = 4;
const MAX_IDLE: usize = 2;
/// Every helper holds the file: a large one has fewer.
const MAX_HELD_BYTES: usize = 256 << 20;
/// A helper nobody asks anything lets its document go after this long.
const KEEP_FOR: Duration = Duration::from_secs(30);
/// A document this many pages of which end the helper isn't drawn any further.
const MAX_ENDED: usize = 12;

/// What goes through a pipe at once: a system holds about as much.
const PIPE: usize = 64 * 1024;

/// How the helper is started.
type Start = Arc<dyn Fn() -> std::io::Result<Command> + Send + Sync>;

static HELPERS: Helpers = Helpers::none();

/// Draw pages for the window in helpers from now on: `start` makes the command whose process calls
/// [`serve`]. One is started at once, so the first page doesn't wait for it.
pub fn draw_apart(start: impl Fn() -> std::io::Result<Command> + Send + Sync + 'static) {
    HELPERS.use_from_now(Arc::new(start));
    let warm = || {
        if let Some(helper) = HELPERS.borrow(0, None) {
            HELPERS.give_back(helper);
        }
    };
    if let Err(e) = std::thread::Builder::new().name("pdfcraft-draw-start".into()).spawn(warm) {
        log::warn!("no thread to start the helper that draws pages: {e}");
    }
}

/// One page of the document `bytes` for the window, drawn in a helper where there is one. Never panics.
pub fn draw_page(bytes: &Arc<Vec<u8>>, config: &RenderConfig, request: RenderRequest) -> RenderedPage {
    HELPERS.draw(bytes, config, request).unwrap_or_else(|| PageRenderer::new(bytes.clone(), config.clone()).render(request))
}

/// The helper's side of a [`draw_apart`] command: draws what it is asked for until the app is gone.
pub fn serve(input: impl Read, output: impl Write + Send) -> std::io::Result<()> {
    let mut input = BufReader::new(input);
    let (tx, requests) = channel::<Request>();
    std::thread::scope(|scope| {
        // Drawn on a thread of the size the app's own are: the main thread's stack is smaller on
        // Windows, and a page that nests deeply would end the helper and not the app.
        let drawing = std::thread::Builder::new().name("pdfcraft-draw".into()).spawn_scoped(scope, move || {
            let mut output = BufWriter::with_capacity(PIPE, output);
            wire::write_begun(&mut output)?;
            let mut document: Option<PageRenderer> = None;
            loop {
                match requests.recv_timeout(KEEP_FOR) {
                    Ok(Request::Open { config, bytes }) => document = Some(PageRenderer::new(bytes, config)),
                    Ok(Request::Draw(request)) => {
                        #[cfg(test)]
                        tests::end_on_some_page(request);
                        let page = document.as_mut().map(|document| Box::new(document.render(request)));
                        wire::write_answer(&mut output, &page.map_or(Answer::NoDocument, Answer::Page))?;
                    }
                    Err(RecvTimeoutError::Timeout) => document = None,
                    Err(RecvTimeoutError::Disconnected) => return Ok(()),
                }
            }
        })?;
        while let Ok(request) = wire::read_request(&mut input) {
            if tx.send(request).is_err() {
                break;
            }
        }
        // The app is gone, or this helper's answers have nowhere to go: a page still being drawn is for nobody.
        if !drawing.is_finished() {
            std::process::exit(0);
        }
        drawing.join().unwrap_or_else(|_| Err(std::io::Error::other("drawing ended")))
    })
}

/// A running helper. Dropping it ends it.
struct Helper {
    child: Child,
    to: BufWriter<ChildStdin>,
    from: BufReader<ChildStdout>,
    /// The document it was given last. Weak: its memory is let go with the tab.
    document: Option<(Weak<Vec<u8>>, RenderConfig)>,
}

impl Helper {
    fn start(start: &Start) -> std::io::Result<Self> {
        let mut child = start()?.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(std::io::Error::other("no input or output"));
        };
        let mut helper = Self { child, to: BufWriter::new(to), from: BufReader::with_capacity(PIPE, from), document: None };
        wire::read_begun(&mut helper.from)?;
        Ok(helper)
    }

    fn holds(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig) -> bool {
        self.document.as_ref().is_some_and(|(held, with)| std::ptr::eq(held.as_ptr(), Arc::as_ptr(bytes)) && with == config)
    }

    /// `Err` once the helper has ended.
    fn draw(&mut self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, request: RenderRequest) -> std::io::Result<RenderedPage> {
        for _ in 0..2 {
            if !self.holds(bytes, config) {
                wire::write_request(&mut self.to, &Request::Open { config: config.clone(), bytes: bytes.clone() })?;
                self.document = Some((Arc::downgrade(bytes), config.clone()));
            }
            wire::write_request(&mut self.to, &Request::Draw(request))?;
            match wire::read_answer(&mut self.from)? {
                Answer::Page(page) if page.request == request => return Ok(*page),
                Answer::Page(_) => return Err(std::io::Error::other("the answer to another question")),
                // It let the document go meanwhile.
                Answer::NoDocument => self.document = None,
            }
        }
        Err(std::io::Error::other("the helper doesn't keep the document"))
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The helpers there are, for every document of the window.
struct Helpers {
    state: Mutex<State>,
    less: Condvar,
}

struct State {
    /// `None` where pages are drawn in this process.
    start: Option<Start>,
    /// Least recently used first.
    idle: Vec<Helper>,
    busy: usize,
    /// Pages that ended a helper twice.
    ended: Vec<(Weak<Vec<u8>>, usize, RequestKind)>,
}

impl Helpers {
    const fn none() -> Self {
        Self { state: Mutex::new(State { start: None, idle: Vec::new(), busy: 0, ended: Vec::new() }), less: Condvar::new() }
    }

    fn use_from_now(&self, start: Start) {
        lock(&self.state).start = Some(start);
    }

    /// A helper for a file of `size` bytes, best the one that `wants` its document, once one is free.
    /// `None` when there are none to be had.
    fn borrow(&self, size: usize, wants: Option<(&Arc<Vec<u8>>, &RenderConfig)>) -> Option<Helper> {
        let most = (MAX_HELD_BYTES / size.max(1)).clamp(1, MAX_HELPERS);
        let mut state = lock(&self.state);
        while state.start.is_some() && state.busy >= most {
            state = self.less.wait(state).unwrap_or_else(std::sync::PoisonError::into_inner);
        }
        let start = state.start.clone()?;
        state.busy += 1;
        let holding = wants.and_then(|(bytes, config)| state.idle.iter().position(|helper| helper.holds(bytes, config)));
        let mut idle = match holding {
            Some(nth) => Some(state.idle.remove(nth)),
            None if state.idle.is_empty() => None,
            None => Some(state.idle.remove(0)),
        };
        drop(state);
        // One that ended while it had nothing to do is no page's doing.
        if idle.as_mut().is_some_and(|helper| !matches!(helper.child.try_wait(), Ok(None))) {
            idle = None;
        }
        match idle.map_or_else(|| Helper::start(&start), Ok) {
            Ok(helper) => Some(helper),
            Err(e) => {
                // One that can't be started won't be the next time either, and each try would hold a page up.
                log::warn!("pages are drawn without a helper: {e}");
                lock(&self.state).start = None;
                self.one_less();
                None
            }
        }
    }

    fn give_back(&self, helper: Helper) {
        let extra = {
            let mut state = lock(&self.state);
            if state.idle.len() < MAX_IDLE {
                state.idle.push(helper);
                None
            } else {
                Some(helper)
            }
        };
        // Ended without holding up the others.
        drop(extra);
        self.one_less();
    }

    fn one_less(&self) {
        let mut state = lock(&self.state);
        state.busy = state.busy.saturating_sub(1);
        drop(state);
        self.less.notify_all();
    }

    /// `None` when this process has to draw the page itself.
    fn draw(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, request: RenderRequest) -> Option<RenderedPage> {
        if lock(&self.state).refuses(bytes, request) {
            return Some(stopped(request));
        }
        // Twice: the system may have ended it, short of memory, or somebody did.
        for last in [false, true] {
            let mut helper = self.borrow(bytes.len(), Some((bytes, config)))?;
            match helper.draw(bytes, config, request) {
                Ok(page) => {
                    self.give_back(helper);
                    return Some(page);
                }
                Err(e) => {
                    let _ = helper.child.kill();
                    let how = helper.child.wait().map_or_else(|e| e.to_string(), |status| status.to_string());
                    log::error!("page {} ended the helper that draws pages ({how}; {e})", request.page + 1);
                    drop(helper);
                    if last {
                        lock(&self.state).ended.push((Arc::downgrade(bytes), request.page, request.kind));
                    }
                    self.one_less();
                }
            }
        }
        Some(stopped(request))
    }
}

impl State {
    /// Whether `request` ended helpers before, at this size or another, or too many pages of its document did.
    fn refuses(&mut self, bytes: &Arc<Vec<u8>>, request: RenderRequest) -> bool {
        self.ended.retain(|(of, ..)| of.strong_count() > 0);
        let of_this = || self.ended.iter().filter(|(of, ..)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(bytes)));
        of_this().any(|(_, page, kind)| (*page, *kind) == (request.page, request.kind)) || of_this().count() >= MAX_ENDED
    }
}

/// The answer for a page that ends the helper.
fn stopped(request: RenderRequest) -> RenderedPage {
    RenderedPage {
        request,
        width: 0,
        height: 0,
        rgba: Pixels::default(),
        error: Some(format!("page {} makes the program stop, so it isn't drawn", request.page + 1)),
        text: None,
        warnings: Vec::new(),
        millis: 0,
    }
}

#[cfg(test)]
mod tests;
