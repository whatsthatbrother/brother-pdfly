//! In the app, documents are read and their pages drawn in a process of their own (#7191), so a page
//! that stops the program stops that helper instead of the window with every open document.
//!
//! `catch_unwind` holds back a panic. It doesn't hold back what ends the whole process: a stack
//! that overflows, memory that can't be had, or a fault in a decoder that uses `unsafe`.
//!
//! [`PageRenderer`] and [`RenderPool`](super::RenderPool) borrow a helper, this program started again
//! ([`serve`]), for one page. The helper keeps the document for the next one, so a page isn't read out
//! of the whole file each time. It has one page at a time, so when it ends, that page ended it: the
//! page is tried once more, and then answered with an error.
//!
//! A program that didn't call [`draw_apart`] (the CLI, tests, the web) draws in its own process.

use std::io::{BufReader, BufWriter, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

use crate::PageText;
use crate::text::TextFilter;

use super::{PageRenderer, Pixels, RenderConfig, RenderRequest, RenderWarning, RenderedPage, RequestKind, lock};

mod wire;
use wire::{Answer, Question, Request};

/// Helpers kept while nothing is drawn.
const MAX_IDLE: usize = 2;
/// Every helper holds the file: a large one has fewer.
const MAX_HELD_BYTES: usize = 512 << 20;
/// A helper nobody asks anything lets its document go after this long.
const KEEP_FOR: Duration = Duration::from_secs(30);
/// A document this many pages of which end the helper isn't drawn any further.
const MAX_ENDED: usize = 12;

/// What goes through a pipe at once: a system holds about as much.
const PIPE: usize = 64 * 1024;

/// How the helper is started.
type Start = Arc<dyn Fn() -> std::io::Result<Command> + Send + Sync>;

static HELPERS: Helpers = Helpers::none();

/// Read and draw documents in helpers from now on: `start` makes the command whose process calls
/// [`serve`]. One is started at once, so the first page doesn't wait for it.
pub fn draw_apart(start: impl Fn() -> std::io::Result<Command> + Send + Sync + 'static) {
    HELPERS.use_from_now(Arc::new(start));
    let warm = || {
        if let Some(helper) = HELPERS.borrow(0, true, None) {
            HELPERS.give_back(helper);
        }
    };
    if let Err(e) = std::thread::Builder::new().name("pdfcraft-draw-start".into()).spawn(warm) {
        log::warn!("no thread to start the helper that draws pages: {e}");
    }
}

/// How many helpers work at once: as many as there are processors, as each export thread has one.
fn most_helpers() -> usize {
    std::thread::available_parallelism().map_or(4, std::num::NonZeroUsize::get).clamp(2, 8)
}

/// What a helper is doing, for the one that watches how much memory it takes.
#[derive(Clone, Copy, Debug)]
pub enum Work {
    /// Reads or draws, holding a file of this many bytes.
    On(usize),
    /// Waits to be asked.
    Done,
}

/// The helper's side of a [`draw_apart`] command: draws what it is asked for until the app is gone, and tells
/// `watch` when it works.
pub fn serve(input: impl Read, output: impl Write + Send, watch: impl Fn(Work) + Send) -> std::io::Result<()> {
    let mut input = BufReader::new(input);
    let (tx, requests) = channel::<Request>();
    std::thread::scope(|scope| {
        // Drawn on a thread of the size the app's own are: the main thread's stack is smaller on
        // Windows, and a page that nests deeply would end the helper and not the app.
        let drawing = std::thread::Builder::new().name("pdfcraft-draw".into()).spawn_scoped(scope, move || {
            let mut output = BufWriter::with_capacity(PIPE, output);
            wire::write_begun(&mut output)?;
            let mut document: Option<PageRenderer> = None;
            let mut size = 0;
            loop {
                match requests.recv_timeout(KEEP_FOR) {
                    Ok(Request::Open { config, bytes }) => {
                        size = bytes.len();
                        watch(Work::On(size));
                        document = Some(PageRenderer::new(bytes, config));
                        watch(Work::Done);
                    }
                    Ok(Request::Ask(question)) => {
                        watch(Work::On(size));
                        let answer = document.as_mut().map_or(Answer::NoDocument, |document| answer(document, question));
                        watch(Work::Done);
                        wire::write_answer(&mut output, &answer)?;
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

fn answer(document: &mut PageRenderer, question: Question) -> Answer {
    match question {
        Question::Draw(request) => {
            #[cfg(test)]
            tests::end_on_some_page(request);
            Answer::Drawn(Box::new(document.render(request)))
        }
        Question::Pages => Answer::Pages(document.pages()),
        Question::Text(page, filter) => Answer::Text(document.filtered_text(page, filter)),
        Question::Svg(page) => Answer::Svg(document.svg(page)),
    }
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
    fn ask(&mut self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, question: &Question) -> std::io::Result<Answer> {
        for _ in 0..2 {
            if !self.holds(bytes, config) {
                wire::write_request(&mut self.to, &Request::Open { config: config.clone(), bytes: bytes.clone() })?;
                self.document = Some((Arc::downgrade(bytes), config.clone()));
            }
            wire::write_request(&mut self.to, &Request::Ask(question.clone()))?;
            match wire::read_answer(&mut self.from)? {
                // It let the document go meanwhile.
                Answer::NoDocument => self.document = None,
                answer => return Ok(answer),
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

/// The helpers there are, for every document.
pub(super) struct Helpers {
    state: Mutex<State>,
    less: Condvar,
}

/// What a question is about: a page that ended a helper isn't tried again at another size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    /// The file: it can't be read at all.
    File,
    Pixels(usize),
    Text(usize),
}

impl From<&Question> for About {
    fn from(question: &Question) -> Self {
        match question {
            Question::Draw(request) if request.kind == RequestKind::Text => Self::Text(request.page),
            Question::Draw(RenderRequest { page, .. }) | Question::Svg(page) => Self::Pixels(*page),
            Question::Text(page, _) => Self::Text(*page),
            Question::Pages => Self::File,
        }
    }
}

struct State {
    /// `None` where pages are drawn in this process.
    start: Option<Start>,
    /// Least recently used first.
    idle: Vec<Helper>,
    busy: usize,
    /// What ended a helper twice, and of which document.
    ended: Vec<(Weak<Vec<u8>>, About)>,
}

impl Helpers {
    const fn none() -> Self {
        Self { state: Mutex::new(State { start: None, idle: Vec::new(), busy: 0, ended: Vec::new() }), less: Condvar::new() }
    }

    /// The helpers of this program, once it has any.
    pub(super) fn in_use() -> Option<&'static Self> {
        lock(&HELPERS.state).start.is_some().then_some(&HELPERS)
    }

    fn use_from_now(&self, start: Start) {
        lock(&self.state).start = Some(start);
    }

    /// A helper for a file of `size` bytes, best the one that `wants` its document, once one is free.
    /// `None` when there are none to be had. The window has one more than an export or a search, so its pages
    /// don't wait for theirs, and the window's own thread never waits: it is one, so that is one helper more at most.
    fn borrow(&self, size: usize, window: bool, wants: Option<(&Arc<Vec<u8>>, &RenderConfig)>) -> Option<Helper> {
        let most = (MAX_HELD_BYTES / size.max(1)).clamp(1, most_helpers()) + usize::from(window);
        let mut state = lock(&self.state);
        let may_wait = std::thread::current().name() != Some("main");
        while may_wait && state.start.is_some() && state.busy >= most {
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

    /// One page; `None` when this process has to draw it itself, here and below.
    pub(super) fn draw(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, request: RenderRequest) -> Option<RenderedPage> {
        Some(match self.ask(bytes, config, &Question::Draw(request))? {
            Ok(Answer::Drawn(page)) if page.request == request => *page,
            _ => stopped(request),
        })
    }

    pub(super) fn pages(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig) -> Option<Result<usize, String>> {
        Some(match self.ask(bytes, config, &Question::Pages)? {
            Ok(Answer::Pages(count)) => count,
            _ => Err("this file makes the program stop, so it isn't read".into()),
        })
    }

    pub(super) fn text(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, page: usize, filter: &TextFilter) -> Option<Result<PageText, String>> {
        Some(match self.ask(bytes, config, &Question::Text(page, filter.clone()))? {
            Ok(Answer::Text(text)) => text,
            _ => Err(format!("page {} makes the program stop, so it isn't read", page + 1)),
        })
    }

    pub(super) fn svg(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, page: usize) -> Option<Result<(String, Vec<RenderWarning>), String>> {
        Some(match self.ask(bytes, config, &Question::Svg(page))? {
            Ok(Answer::Svg(drawing)) => drawing,
            _ => Err(format!("page {} makes the program stop, so it isn't drawn", page + 1)),
        })
    }

    /// `None` when there is no helper, and `Some(Err)` when the question ends each one.
    fn ask(&self, bytes: &Arc<Vec<u8>>, config: &RenderConfig, question: &Question) -> Option<Result<Answer, Ended>> {
        let about = About::from(question);
        if lock(&self.state).refuses(bytes, about) {
            return Some(Err(Ended));
        }
        // Twice: the system may have ended it, short of memory, or somebody did.
        for last in [false, true] {
            let mut helper = self.borrow(bytes.len(), config.system_fonts, Some((bytes, config)))?;
            match helper.ask(bytes, config, question) {
                Ok(answer) => {
                    self.give_back(helper);
                    return Some(Ok(answer));
                }
                Err(e) => {
                    let _ = helper.child.kill();
                    let how = helper.child.wait().map_or_else(|e| e.to_string(), |status| status.to_string());
                    log::error!("{about:?} (pages from 0) ended the helper that reads documents ({how}; {e})");
                    drop(helper);
                    if last {
                        lock(&self.state).ended.push((Arc::downgrade(bytes), about));
                    }
                    self.one_less();
                }
            }
        }
        Some(Err(Ended))
    }
}

/// A question that ends the helper it is put to.
struct Ended;

impl State {
    /// Whether what `about` names ended helpers before, or too much of its document did.
    fn refuses(&mut self, bytes: &Arc<Vec<u8>>, about: About) -> bool {
        self.ended.retain(|(of, _)| of.strong_count() > 0);
        let of_this = || self.ended.iter().filter(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(bytes)));
        of_this().any(|(_, what)| *what == about) || of_this().count() >= MAX_ENDED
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
