//! Edit ▸ Search in a folder: the Search panel's results for every PDF of a folder. A click on one opens its file there.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use craft::behavior::{DisplayOrder, ItemSource, SelectionChange};
use craft::host::queue::JobQueue;
#[cfg(not(target_arch = "wasm32"))]
use craft::host::{PickRequest, queue::Priority};
use craft::ui::contract::{CollectionEvent, Props as _, SelectMode, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::list::{List, ListRow};
use craft::ui::runtime::env::Label;
use craft::ui::style::Span;
use craft::ui::{buttons::Button, choice::Checkbox, contract::Bind};
use pdfcraft_engine::{FileHits, FolderQuery};

use crate::PdfCraftApp;
use crate::i18n::fmt;

/// The most matches listed.
const MAX_ROWS: usize = 2_000;

type Found = Result<FileHits, String>;

/// A search over a folder: what was looked for, and what has come in.
pub(crate) struct FolderSearch {
    /// (run, file number) of a file being searched.
    jobs: JobQueue<(u64, usize), Found>,
    run: u64,
    stop: Arc<AtomicBool>,
    folder: PathBuf,
    query: FolderQuery,
    files: Vec<PathBuf>,
    /// There were more files than a search takes.
    more: bool,
    found: Vec<Option<Found>>,
    /// Also in the folders in it.
    inside: bool,
    /// Its results show in the Search panel.
    shown: bool,
    /// The file and page clicked, until the file is open.
    going: Option<(String, usize)>,
}

impl FolderSearch {
    pub(crate) fn new(jobs: JobQueue<(u64, usize), Found>) -> Self {
        Self {
            jobs,
            run: 0,
            stop: Arc::default(),
            folder: PathBuf::new(),
            query: FolderQuery::default(),
            files: Vec::new(),
            more: false,
            found: Vec::new(),
            inside: true,
            shown: false,
            going: None,
        }
    }

    pub(crate) fn shown(&self) -> bool {
        self.shown
    }

    fn done(&self) -> usize {
        self.found.iter().filter(|f| f.is_some()).count()
    }

    /// Drops the files not looked at yet.
    fn cancel(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.jobs.reprioritize(|_, _| None);
    }

    /// The matches so far, for the control channel and tests.
    pub(crate) fn matches(&self) -> usize {
        self.found.iter().flatten().flatten().map(|f| f.count).sum()
    }

    /// Whether a search is running.
    pub(crate) fn busy(&self) -> bool {
        self.done() < self.found.len() && !self.stop.load(Ordering::Relaxed)
    }
}

/// A row of the results: a file, or one of its matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Hit {
    File(usize),
    Match(usize, usize),
}

struct Results {
    rows: Vec<Hit>,
    at: HashMap<Hit, usize>,
}

impl DisplayOrder<Hit> for Results {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn key(&self, at: usize) -> Hit {
        self.rows.get(at).copied().unwrap_or(Hit::File(0))
    }

    fn index_of(&self, key: &Hit) -> Option<usize> {
        self.at.get(key).copied()
    }
}

impl ItemSource<Hit> for Results {}

impl PdfCraftApp {
    /// Edit ▸ Search in a folder: asks for the folder, then searches its PDFs for what the Search panel holds.
    pub(crate) fn search_folder(&mut self) {
        let query = self.active.and_then(|i| self.views.get(i)).and_then(|v| v.find.as_ref()).map(|f| FolderQuery {
            text: f.query.trim().to_owned(),
            case_sensitive: f.options.match_case,
            whole_words: f.options.whole_word,
        });
        let Some(query) = query.filter(|q| !q.text.is_empty()) else {
            self.notify_tr("Type what to search for first, then choose the folder.");
            return;
        };
        #[cfg(not(target_arch = "wasm32"))]
        self.pick_first(PickRequest::folder("edit.search_folder").title(tl!("Choose the folder to search").to_string()), None, move |app, _, dir| {
            app.search_in(dir, query);
        });
        #[cfg(target_arch = "wasm32")]
        {
            let _ = query;
            self.notify_tr("A browser can't search a folder.");
        }
    }

    /// Searches the PDFs of `folder`, in the background.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn search_in(&mut self, folder: PathBuf, query: FolderQuery) {
        if let Err(refused) = crate::agent_scope::check(&folder, crate::agent_scope::FileUse::Read) {
            self.notify(refused);
            return;
        }
        let s = &mut self.folder_search;
        s.cancel();
        s.run = s.run.wrapping_add(1);
        s.stop = Arc::default();
        (s.files, s.more) = pdfcraft_engine::pdfs_in(&folder, s.inside);
        (s.folder, s.query, s.shown) = (folder, query, true);
        s.found = vec![None; s.files.len()];
        for (i, path) in s.files.iter().enumerate() {
            let (path, query, stop) = (path.clone(), s.query.clone(), Arc::clone(&s.stop));
            s.jobs.submit((s.run, i), Priority::BACKGROUND, move |_| pdfcraft_engine::search_file(&path, &query, &|| stop.load(Ordering::Relaxed)));
        }
    }

    /// Takes in what the search found, and goes to the match clicked once its file is open.
    pub(crate) fn poll_folder_search(&mut self) {
        let s = &mut self.folder_search;
        while let Some(done) = s.jobs.try_recv() {
            if done.key.0 == s.run
                && let Some(slot) = s.found.get_mut(done.key.1)
            {
                *slot = Some(done.result);
            }
        }
        let Some((path, page)) = s.going.clone() else { return };
        let Some(i) = self.tab_showing(&path).filter(|i| self.active == Some(*i)) else { return };
        let query = self.folder_search.query.clone();
        self.folder_search.going = None;
        self.choose_right_panel(Some(crate::RightPanel::Search));
        if let Some(view) = self.views.get_mut(i) {
            view.go_to_page(page);
            let find = view.find.get_or_insert_with(Default::default);
            find.in_panel = true;
            find.query = query.text;
            (find.options.match_case, find.options.whole_word) = (query.case_sensitive, query.whole_words);
            view.rerun_find();
        }
    }
}

/// The switch to a folder under the panel's search field.
pub(crate) fn chooser(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    Checkbox::new(Bind::bound(&mut app.folder_search.inside)).label(tl!("Also in the folders in it").to_string()).show(ui);
    Button::command("edit.search_folder").show(ui);
}

/// The results of the folder, in place of the open document's.
pub(crate) fn results(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let s = &mut app.folder_search;
    let name = s.folder.file_name().map_or_else(|| s.folder.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    let (done, all, busy) = (s.done(), s.files.len(), s.busy());
    let head = fmt(tl!("“{query}” in {folder}"), &[("query", &s.query.text), ("folder", &name)]);
    Text::new(head).show(ui);
    let with = s.found.iter().flatten().flatten().filter(|f| f.count > 0).count();
    let failed: Vec<(usize, &String)> = s.found.iter().enumerate().filter_map(|(i, f)| Some((i, f.as_ref()?.as_ref().err()?))).collect();
    let mut status =
        fmt(tl!("{n} matches in {f} of {all} files"), &[("n", &s.matches().to_string()), ("f", &with.to_string()), ("all", &all.to_string())]);
    if busy {
        status += &fmt(tl!(" (searching… {s} of {p} files)"), &[("s", &done.to_string()), ("p", &all.to_string())]);
    } else if done < all {
        status += tl!(" (stopped)");
    }
    Text::new(status).show(ui);
    if s.more {
        let most = pdfcraft_engine::MAX_SEARCHED_FILES.to_string();
        Text::new(fmt(tl!("The folder has more PDFs than one search takes: the first {n} are searched."), &[("n", &most)])).show(ui);
    }
    let (mut stop, mut back) = (false, false);
    Row::new().show(ui, |ui, _| {
        stop = busy && Button::new(tl!("Stop")).show(ui).clicked();
        back = Button::new(tl!("Search this document")).show(ui).clicked();
    });
    if !failed.is_empty() {
        let first = failed.first().and_then(|(i, why)| Some((s.files.get(*i)?.file_name()?.to_string_lossy().into_owned(), *why)));
        if let Some((file, why)) = first {
            let words = [("n", failed.len().to_string()), ("file", file), ("why", why.clone())];
            let words: Vec<(&str, &str)> = words.iter().map(|(k, v)| (*k, v.as_str())).collect();
            Text::new(fmt(tl!("{n} files couldn't be searched, such as {file}: {why}"), &words)).show(ui);
        }
    }
    let mut rows = Vec::new();
    for (i, found) in s.found.iter().enumerate() {
        let Some(Ok(found)) = found.as_ref().filter(|f| f.as_ref().is_ok_and(|f| f.count > 0)) else { continue };
        rows.push(Hit::File(i));
        rows.extend((0..found.hits.len()).map(|k| Hit::Match(i, k)));
        if rows.len() >= MAX_ROWS {
            rows.truncate(MAX_ROWS);
            break;
        }
    }
    let at = rows.iter().enumerate().map(|(i, h)| (*h, i)).collect();
    let list = Results { rows, at };
    let file_of = |i: usize| s.found.get(i).and_then(|f| f.as_ref()).and_then(|f| f.as_ref().ok());
    let out = List::<Hit>::new(tl!("Files with matches").to_string()).select(SelectMode::Single).natural_height(true).show_items(
        ui,
        &list,
        &mut |key, _| match *key {
            Hit::File(i) => {
                let count = file_of(i).map_or(0, |f| f.count);
                let path = s.files.get(i).map(|p| p.strip_prefix(&s.folder).unwrap_or(p).to_string_lossy().into_owned()).unwrap_or_default();
                ListRow::new(format!("{path} ({count})")).section_heading()
            }
            Hit::Match(i, k) => {
                let Some(hit) = file_of(i).and_then(|f| f.hits.get(k)) else { return ListRow::new(Label::Empty) };
                let page = fmt(tl!("Page {label}"), &[("label", &(hit.page + 1).to_string())]);
                let name = format!("{page}: …{} {} {}…", hit.before, hit.found, hit.after);
                ListRow::new(Label::Empty)
                    .lines(vec![
                        Span::new(format!("{page}  …{} ", hit.before)).muted(),
                        Span::new(hit.found.clone()).highlight().strong(),
                        Span::new(format!(" {}…", hit.after)).muted(),
                    ])
                    .accessible_name(name)
                    .tooltip(tl!("Open the file at this result").to_string())
            }
        },
    );
    let mut go = None;
    for event in &out.events {
        match event {
            CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } => go = keys.last().copied(),
            CollectionEvent::Activate(hit) => go = Some(*hit),
            _ => {}
        }
    }
    if let Some(Hit::Match(i, k)) = go
        && let (Some(hit), Some(path)) = (file_of(i).and_then(|f| f.hits.get(k)), s.files.get(i))
    {
        s.going = Some((path.to_string_lossy().into_owned(), hit.page));
    }
    if stop {
        s.cancel();
    }
    if back {
        s.cancel();
        s.shown = false;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if let Some((path, _)) = s.going.clone().filter(|_| go.is_some()) {
        app.open_path(&path);
    }
}
