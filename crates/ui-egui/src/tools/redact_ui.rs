//! Redact a PDF (execution plan M8.5–M8.6): mark text and areas with the Redact tool (drag across
//! text to mark it, drag elsewhere to mark a box), mark whole pages, find text or patterns and
//! mark every match, set the default box colour and overlay text, and apply all marks (with a
//! confirmation, as Acrobat asks) or clear them.

use pdfcraft_engine::{Edit, NewAnnotation, REDACTION_CODE_SETS, RedactPattern, RedactionCodeSet, Rgb, Shape, Style, rect_quad};

use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};
use crate::workflows::job_count::JobCount;

pub(crate) mod dialogs;
pub(crate) mod tool;

/// Redaction Tool Properties: what new marks look like once applied.
#[derive(Clone, Debug, PartialEq)]
pub struct RedactPrefs {
    /// Box colour (`None` = no box, the content just disappears).
    pub fill: Option<Rgb>,
    pub use_overlay: bool,
    pub overlay: String,
    /// The overlay text is the picked redaction codes instead of `overlay`.
    pub use_code: bool,
    pub code_set: RedactionCodeSet,
    pub codes: Vec<&'static str>,
    /// Overlay text font, size (0 = auto), colour, alignment and repetition.
    pub look: pdfcraft_engine::OverlayLook,
    /// How an unapplied mark looks on the page: its outline colour (`/C`), the fill shown while
    /// the pointer is over it (a preference, not written to the file) and its opacity (`/CA`).
    pub outline: Rgb,
    pub hover_fill: Rgb,
    pub opacity: f64,
    /// "Make properties default": OK also keeps these values for the next run. Off, they last
    /// for this run only and the saved defaults stay what they were.
    pub remember: bool,
}

impl Default for RedactPrefs {
    fn default() -> Self {
        Self {
            fill: Some([0.0, 0.0, 0.0]),
            use_overlay: false,
            overlay: String::new(),
            use_code: false,
            // Infallible: a non-empty constant array.
            code_set: REDACTION_CODE_SETS[0],
            codes: Vec::new(),
            look: Default::default(),
            outline: [0.89, 0.13, 0.13],
            hover_fill: [0.89, 0.13, 0.13],
            opacity: 1.0,
            remember: true,
        }
    }
}

impl RedactPrefs {
    pub fn overlay_text(&self) -> String {
        match (self.use_overlay, self.use_code) {
            (false, _) => String::new(),
            (true, false) => self.overlay.clone(),
            // `codes` only ever holds codes of `code_set`, so this can't fail.
            (true, true) => self.code_set.overlay(&self.codes).unwrap_or_default(),
        }
    }

    pub fn mark(&self, page: usize, quads: Vec<[f64; 8]>, author: &str) -> Edit {
        let shape = Shape::Redact { quads, overlay: self.overlay_text(), look: self.look };
        let mut style = Style::default_for(&shape);
        style.fill = self.fill;
        style.color = self.outline;
        style.opacity = self.opacity.clamp(0.0, 1.0);
        Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: String::new(), author: author.to_string() })
    }

    /// The settings as saved between runs (`"redact_prefs"` in the settings file): the values
    /// the dialog's last OK with "Make properties default" ticked left.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "fill": self.fill,
            "use_overlay": self.use_overlay,
            "overlay": self.overlay,
            "use_code": self.use_code,
            "code_set": self.code_set.id,
            "codes": self.codes,
            "font": self.look.font.resource(),
            "size": self.look.size,
            "color": self.look.color,
            "align": self.look.align,
            "repeat": self.look.repeat,
            "outline": self.outline,
            "hover_fill": self.hover_fill,
            "opacity": self.opacity,
        })
    }

    /// Settings are untrusted: each value is taken only when it reads as what it should be;
    /// anything else keeps the default. `None` when nothing was saved.
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        if !v.is_object() {
            return None;
        }
        let rgb = |x: &serde_json::Value| -> Option<Rgb> {
            let a = x.as_array()?;
            if a.len() != 3 {
                return None;
            }
            let mut out = [0.0f64; 3];
            for (slot, n) in out.iter_mut().zip(a) {
                *slot = n.as_f64().filter(|n| (0.0..=1.0).contains(n))?;
            }
            Some(out)
        };
        let mut d = Self::default();
        // `"fill": null` is a saved "no colour"; a missing or malformed fill keeps the default.
        match v.get("fill") {
            Some(serde_json::Value::Null) => d.fill = None,
            Some(x) => {
                if let Some(c) = rgb(x) {
                    d.fill = Some(c);
                }
            }
            None => {}
        }
        if let Some(b) = v["use_overlay"].as_bool() {
            d.use_overlay = b;
        }
        if let Some(t) = v["overlay"].as_str() {
            d.overlay = t.chars().take(1000).collect();
        }
        if let Some(b) = v["use_code"].as_bool() {
            d.use_code = b;
        }
        if let Some(set) = v["code_set"].as_str().and_then(RedactionCodeSet::from_id) {
            d.code_set = set;
        }
        if let Some(codes) = v["codes"].as_array() {
            // Only codes of the saved set, each once, in the set's order.
            d.codes = d.code_set.codes.iter().copied().filter(|c| codes.iter().any(|x| x.as_str() == Some(c))).collect();
        }
        if let Some(f) = v["font"].as_str() {
            d.look.font = pdfcraft_engine::OverlayFont::from_resource(f);
        }
        if let Some(n) = v["size"].as_f64().filter(|n| (0.0..=400.0).contains(n)) {
            d.look.size = n;
        }
        if let Some(c) = rgb(&v["color"]) {
            d.look.color = c;
        }
        if let Some(a) = v["align"].as_u64().filter(|a| *a <= 2) {
            d.look.align = a as u8;
        }
        if let Some(b) = v["repeat"].as_bool() {
            d.look.repeat = b;
        }
        if let Some(c) = rgb(&v["outline"]) {
            d.outline = c;
        }
        if let Some(c) = rgb(&v["hover_fill"]) {
            d.hover_fill = c;
        }
        if let Some(o) = v["opacity"].as_f64().filter(|o| (0.0..=1.0).contains(o)) {
            d.opacity = o;
        }
        Some(d)
    }
}

/// What Find text and redact looks for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchMode {
    #[default]
    Phrase,
    /// Every word or phrase of a list, one per line.
    Words,
    Patterns,
}

/// Find text and redact.
#[derive(Clone, Debug, PartialEq)]
pub struct SearchDraft {
    pub mode: SearchMode,
    pub text: String,
    /// The word list, one word or phrase per line.
    pub words: String,
    pub case_sensitive: bool,
    pub whole_words: bool,
    pub pattern: RedactPattern,
    /// Patterns: how many letters and digits at the end of a match stay readable.
    pub keep: usize,
    /// The result of the last search (matches marked), shown in the dialog.
    pub found: Option<usize>,
    /// Pages (0-based) the last search couldn't read whole, where matches may be left.
    pub unread: Vec<usize>,
}

impl Default for SearchDraft {
    fn default() -> Self {
        Self {
            mode: SearchMode::Phrase,
            text: String::new(),
            words: String::new(),
            case_sensitive: false,
            whole_words: false,
            pattern: RedactPattern::Phone,
            keep: 0,
            found: None,
            unread: Vec::new(),
        }
    }
}

/// The largest word list file Import list accepts.
pub(crate) const MAX_WORD_LIST_BYTES: usize = 1 << 20;

/// A document of at most this many pages is searched at once, on the frame.
const QUICK_PAGES: usize = 12;

/// What the search found.
#[derive(Default)]
pub(crate) struct Searched {
    /// The quads to mark on each page (0-based).
    found: Vec<(usize, Vec<[f64; 8]>)>,
    /// The pages that couldn't be read, or not whole.
    unread: Vec<usize>,
}

pub(crate) type Found = Result<Searched, String>;

/// A search running on a long document: which one, its edit count when it began, and the count the
/// job and the progress card share.
pub(crate) struct RedactRun {
    id: pdfcraft_engine::DocId,
    edits: u64,
    progress: std::sync::Arc<JobCount>,
}

/// Everything the search reads, so that it can run off the window's thread.
struct SearchJob {
    draft: SearchDraft,
    needles: Vec<String>,
    bytes: std::sync::Arc<Vec<u8>>,
    configs: Vec<pdfcraft_render::RenderConfig>,
    pages: Vec<pdfcraft_render::PageInfo>,
}

impl SearchJob {
    /// The matches of every page; `step` hears how many pages are done and says whether to go on.
    fn run(&self, mut step: impl FnMut(usize) -> bool) -> Searched {
        let d = &self.draft;
        let mut readers: Vec<_> = self.configs.iter().map(|c| pdfcraft_render::PageRenderer::new(self.bytes.clone(), c.clone())).collect();
        let mut out = Searched::default();
        for (page, page_info) in self.pages.iter().enumerate() {
            if !step(page) {
                break;
            }
            let request = pdfcraft_render::RenderRequest { page, kind: pdfcraft_render::RequestKind::Text, scale: 1.0, ..Default::default() };
            let texts: Vec<_> = readers.iter_mut().filter_map(|r| r.render(request).text).collect();
            if texts.len() < self.configs.len() || texts.iter().any(|t| t.truncated) {
                out.unread.push(page);
            }
            let readings: Vec<&pdfcraft_render::PageText> = texts.iter().map(|t| &**t).collect();
            let hits = pdfcraft_engine::redaction_matches(page_info, &readings, |text| {
                let found = match d.mode {
                    SearchMode::Patterns => text.find_with(|c| {
                        pdfcraft_engine::find_pattern(d.pattern, c).into_iter().map(|r| pdfcraft_engine::leave_last(c, r, d.keep)).collect()
                    }),
                    _ => self.needles.iter().flat_map(|w| text.find_opts(w, d.case_sensitive, d.whole_words)).collect(),
                };
                found.into_iter().map(|range| ((), range)).collect()
            });
            out.found.extend(hits.into_iter().map(|((), quads)| (page, quads)));
        }
        out
    }
}

impl PdfCraftApp {
    /// Mark every match of the search draft on every page. The dialog shows how many were marked once
    /// it is done: at once for a few pages, else after a run that leaves the window free (#3920).
    pub fn redact_search(&mut self, ctx: &egui::Context) {
        self.redact_search.found = None;
        self.redact_search.unread.clear();
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        if self.redact_run.is_some() {
            return self.notify_tr("The text is already being searched");
        }
        let d = self.redact_search.clone();
        let needles = match d.mode {
            SearchMode::Phrase if !d.text.trim().is_empty() => vec![d.text.clone()],
            SearchMode::Words => pdfcraft_engine::redact_word_list(&d.words),
            SearchMode::Phrase | SearchMode::Patterns => Vec::new(),
        };
        if d.mode != SearchMode::Patterns && needles.is_empty() {
            self.redact_search.found = Some(0);
            return;
        }
        let config = pdfcraft_render::RenderConfig { password: doc.password.as_deref().map(std::sync::Arc::from), ..Default::default() };
        // Text on a layer that opens hidden is in the file all the same: it is searched too.
        let shown = pdfcraft_engine::all_layers_shown(&doc.info.layers, &config);
        let configs = std::iter::once(config).chain(shown).collect();
        let job = SearchJob { draft: d, needles, bytes: doc.bytes.clone(), configs, pages: doc.info.pages.clone() };
        let total = job.pages.len();
        if total <= QUICK_PAGES {
            return self.mark_found(ctx, job.run(|_| true));
        }
        let run = RedactRun { id, edits: doc.edit_generation(), progress: Default::default() };
        run.progress.set(0, total);
        let (count, wake) = (run.progress.clone(), self.wake.clone());
        self.redact_searches.submit((), Default::default(), move |_| {
            pdfcraft_engine::guard(|| {
                job.run(|done| {
                    count.set(done, total);
                    wake.wake();
                    !count.cancelled()
                })
            })
        });
        self.redact_run = Some(run);
        self.post_redact_progress();
    }

    /// Mark what the search found in the active document, as one step to undo.
    fn mark_found(&mut self, ctx: &egui::Context, Searched { found, unread }: Searched) {
        self.redact_search.unread = unread;
        let author = self.comment_prefs.author.clone();
        let edits: Vec<Edit> = found.into_iter().map(|(page, quads)| self.redact_prefs.mark(page, quads, &author)).collect();
        let n = edits.len();
        if n == 0 || self.apply_edit(ctx, Edit::Batch { label: "Mark for redaction".into(), edits }) {
            self.redact_search.found = Some(n);
        }
    }

    /// Stop a running search (nothing is marked).
    pub(crate) fn cancel_redact_search(&mut self) {
        let Some(run) = &self.redact_run else { return };
        run.progress.cancel();
        self.post_redact_progress();
    }

    fn post_redact_progress(&mut self) {
        let Some(run) = &self.redact_run else { return };
        let (done, total) = run.progress.read();
        let cancelling = run.progress.cancelled();
        let percent = done.min(total).saturating_mul(100).checked_div(total).unwrap_or(100);
        let label = if cancelling {
            tl!("Cancelling…").to_string()
        } else {
            crate::i18n::fmt(tl!("Finding text to redact… {n}%"), &[("n", &percent.to_string())])
        };
        notices::set_progress(self, ProgressKey::RedactSearch, ProgressNotice { label, fraction: percent as f32 / 100.0, cancellable: !cancelling });
    }

    /// Show how far a search is; mark what it found once it is done.
    pub(crate) fn poll_redact_search(&mut self, ctx: &egui::Context) {
        let Some(run) = self.redact_run.as_ref() else { return };
        let Some(finished) = self.redact_searches.try_recv() else {
            if run.progress.take_change().is_some() {
                self.post_redact_progress();
            }
            return;
        };
        notices::end_progress(self, ProgressKey::RedactSearch);
        let Some(run) = self.redact_run.take() else { return };
        if run.progress.cancelled() {
            return self.notify_tr("The search was cancelled, and nothing was marked for redaction");
        }
        let found = match finished.result {
            Ok(found) => found,
            Err(e) => return self.notify_error(e),
        };
        // Never mark pages that aren't the ones searched, and never leave that unsaid.
        let same =
            self.active_ids().is_some_and(|(_, id)| id == run.id) && self.session.get(run.id).is_some_and(|d| d.edit_generation() == run.edits);
        if !same {
            return self.notify_error(
                tl!("The document changed or another one was opened while its text was searched, so nothing was marked for redaction. Search again.")
                    .to_string(),
            );
        }
        self.mark_found(ctx, found);
    }

    /// Mark whole `pages` (0-based) with the current redaction properties.
    pub fn redact_pages(&mut self, ctx: &egui::Context, pages: &[usize]) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        let author = self.comment_prefs.author.clone();
        let edits: Vec<Edit> = pages
            .iter()
            .filter_map(|&p| {
                let c = doc.info.pages.get(p)?.crop;
                Some(self.redact_prefs.mark(p, vec![rect_quad([c[0] as f64, c[1] as f64, c[2] as f64, c[3] as f64])], &author))
            })
            .collect();
        match <[Edit; 1]>::try_from(edits) {
            Ok([one]) => {
                self.apply_edit(ctx, one);
            }
            Err(edits) if edits.is_empty() => {}
            Err(edits) => {
                self.apply_edit(ctx, Edit::Batch { label: "Mark pages for redaction".into(), edits });
            }
        }
    }
}

/// Remove Hidden Information: each category with what was found, checked by default when
/// something was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HiddenDraft {
    pub found: Vec<(pdfcraft_engine::Hidden, usize, bool)>,
}

impl PdfCraftApp {
    pub fn open_remove_hidden(&mut self) {
        let Some((_, id)) = self.active_ids() else { return };
        let Some(doc) = self.session.get(id) else { return };
        self.hidden_draft = Some(HiddenDraft { found: doc.hidden_info().into_iter().map(|(h, n)| (h, n, n > 0)).collect() });
    }
}

/// The Apply redactions prompt was confirmed: apply every mark (`apply_edit` counts the step for
/// the `_Redacted` save rules), and say what the removed text left behind.
pub(crate) fn finish_apply(ctx: &egui::Context, app: &mut PdfCraftApp) {
    let marks = app.active_ids().and_then(|(_, id)| app.session.get(id)).map_or(0, |d| d.redaction_marks());
    if !app.apply_edit(ctx, Edit::ApplyRedactions { pages: None }) {
        return;
    }
    if let Some((_, id)) = app.active_ids() {
        app.renew_recovery(id);
    }
    let applied = if marks == 1 {
        tl!("Applied 1 redaction mark. Save to remove the content from the file.").to_string()
    } else {
        crate::i18n::fmt(tl!("Applied {n} redaction marks. Save to remove the content from the file."), &[("n", &marks.to_string())])
    };
    // Where the removed text is still held that applying leaves as it is, and what
    // became of a PDF/A or PDF/UA claim in the document XMP it removed: said in the
    // same notification, so neither can replace the first sentence.
    let doc = app.active_ids().and_then(|(_, id)| app.session.get(id));
    let left = doc.and_then(|d| d.redaction_elsewhere()).and_then(|e| still_holding_note(&e));
    let id = doc.and_then(|d| d.redaction_identification()).and_then(|id| identification_note(&id));
    let message = [Some(applied), left, id].into_iter().flatten().collect::<Vec<_>>().join(" ");
    app.notify(message);
}

/// The Sanitize prompt was confirmed: remove every kind of hidden information.
pub(crate) fn finish_sanitize(ctx: &egui::Context, app: &mut PdfCraftApp) {
    if app.apply_edit(ctx, Edit::Sanitize) {
        if let Some((_, id)) = app.active_ids() {
            app.renew_recovery(id);
        }
        app.notify_tr("Document sanitized. Save to finish: saving rewrites the whole file.");
    }
}

/// The sentence telling the user where the removed text is still held that applying redactions
/// leaves as it is, or `None` when it is nowhere else. When the text couldn't be searched for,
/// the places are those holding any text, and the sentence says they may hold it.
pub(crate) fn still_holding_note(e: &pdfcraft_engine::RedactionElsewhere) -> Option<String> {
    let count = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(tl!(one).to_string()),
        n => Some(crate::i18n::fmt(tl!(many), &[("n", &n.to_string())])),
    };
    let places: Vec<String> = [
        count(e.bookmarks, "1 bookmark title", "{n} bookmark titles"),
        count(e.attachments, "1 attachment", "{n} attachments"),
        count(e.comments, "1 comment", "{n} comments"),
        count(e.xmp, "1 other metadata stream", "{n} other metadata streams"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let (last, rest) = places.split_last()?;
    let list = if rest.is_empty() { last.clone() } else { crate::i18n::fmt(tl!("{list} and {last}"), &[("list", &rest.join(", ")), ("last", last)]) };
    let template = if e.unsearched {
        "The redacted text couldn't be searched for, so {places} may still hold it. Remove hidden information removes them."
    } else {
        "The redacted text also appears in {places}, which redaction doesn't change. Remove hidden information removes them."
    };
    Some(crate::i18n::fmt(tl!(template), &[("places", &list)]))
}

/// The sentence telling the user what became of the document's PDF/A or PDF/UA identification
/// when applying redactions removed the XMP packet that held it (and the redacted text), or
/// `None` when no such packet was removed.
pub(crate) fn identification_note(id: &pdfcraft_engine::RedactionIdentification) -> Option<String> {
    use pdfcraft_engine::RedactionClaim as Claim;
    let named = |claim: Claim| -> Option<String> {
        match (id.pdfa == claim, id.pdfua == claim) {
            (true, true) => Some(tl!("PDF/A and PDF/UA").to_string()),
            (true, false) => Some("PDF/A".to_string()),
            (false, true) => Some("PDF/UA".to_string()),
            (false, false) => None,
        }
    };
    let kept = named(Claim::Kept).map(|s| crate::i18n::fmt(tl!("Its {standard} identification was written back on its own."), &[("standard", &s)]));
    let lost = named(Claim::Lost).map(|s| {
        crate::i18n::fmt(
            tl!("Its {standard} identification couldn't be kept, so the file no longer says it conforms to {standard}."),
            &[("standard", &s)],
        )
    });
    if kept.is_none() && lost.is_none() {
        return None;
    }
    let head = tl!("The document's XMP metadata held the redacted text and was removed.").to_string();
    Some([Some(head), kept, lost].into_iter().flatten().collect::<Vec<_>>().join(" "))
}
