//! Compare files: the text differences between two open documents, a report, and the
//! differences marked as comments in the newer one.

use std::collections::HashMap;
use std::sync::Arc;

use pdfcraft_cos::ObjRef;

pub use pdfcraft_compare::{Change, Comparison, Kind, Side};
// How far Office export reads into form XObjects; `OfficeExport::truncated_pages` lists the pages
// that draw more.
pub use pdfcraft_edit::{MAX_FORM_DEPTH, MAX_FORM_VISITS};

use crate::{DocId, Edit, EditError, Markup, NewAnnotation, NoteIcon, Session, Shape};

/// Most bytes of encoded pictures one Office export prepares, counting each image object once
/// (the Word and PowerPoint writers keep at most 512 MiB of them as well).
pub const MAX_EXPORT_IMAGE_BYTES: usize = 512 << 20;

/// One page of a visual compare ([`Session::compare_visual_pages`]).
#[derive(Clone, Debug, PartialEq)]
pub struct VisualPage {
    /// 0-based page of the newer document.
    pub page: usize,
    /// The page of the older document it was compared with; `None` for a page that was added.
    pub old: Option<usize>,
    /// Where the newer page looks different, as user-space boxes in the newer document.
    pub regions: Vec<[f64; 4]>,
    /// How alike the two renderings look ([`pdfcraft_compare::structural_similarity`]): 1 for
    /// the same picture, lower the more they differ. `None` when the page was not compared: it was
    /// added, a render failed or the two pages render at different sizes.
    pub similarity: Option<f64>,
}

/// Acrobat's compare colours: replaced blue, inserted green, deleted red.
pub fn colour(kind: Kind) -> crate::Rgb {
    match kind {
        Kind::Replaced => [0.2, 0.45, 0.95],
        Kind::Inserted => [0.2, 0.75, 0.3],
        Kind::Deleted => [0.9, 0.25, 0.25],
    }
}

/// Merge word boxes into rectangles, keeping each rectangle on a single page. Rectangles are
/// never merged across a page boundary, so a change that spans pages keeps one rectangle per
/// page instead of attaching later-page rectangles to the first page.
fn rects_for_words(words: &[pdfcraft_compare::Word]) -> (Vec<[f64; 4]>, Vec<usize>) {
    let mut out: Vec<[f64; 4]> = Vec::new();
    let mut pages: Vec<usize> = Vec::new();
    for w in words {
        let r = w.rect;
        if let Some(last) = out.last_mut() {
            let last_page = pages.last().copied().unwrap_or(w.page);
            if last_page == w.page
                && (last[1] - r[1]).abs() < (r[3] - r[1]).max(1.0) * 0.5
                && r[0] - last[2] < (r[3] - r[1]).max(4.0) * 2.0
                && r[0] >= last[0] - 1.0
            {
                last[0] = last[0].min(r[0]);
                last[1] = last[1].min(r[1]);
                last[2] = last[2].max(r[2]);
                last[3] = last[3].max(r[3]);
                continue;
            }
        }
        out.push(r);
        pages.push(w.page);
    }
    (out, pages)
}

fn rects_overlap(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

/// The first run of `text`'s words at or after `from` that reads as `text` and, for a change
/// with a position, sits where the change was found: on its page and inside its rectangles (or
/// its anchor). `None` when the document holds no such run.
fn find_run(words: &[pdfcraft_compare::Word], text: &str, from: usize, page: usize, rects: &[[f64; 4]], near: Option<[f64; 4]>) -> Option<usize> {
    let wanted: Vec<&str> = text.split_whitespace().collect();
    let count = wanted.len();
    if count == 0 || count > words.len() || from > words.len() - count {
        return None;
    }
    let positional = !rects.is_empty() || near.is_some();
    (from..=words.len() - count).find(|&start| {
        let run = &words[start..start + count];
        run.iter().zip(&wanted).all(|(word, text)| word.text == *text)
            && run[0].page == page
            && (!positional
                || if rects.is_empty() {
                    near.is_some_and(|anchor| rects_overlap(run[0].rect, anchor))
                } else {
                    run.iter().all(|word| rects.iter().any(|rect| rects_overlap(word.rect, *rect)))
                })
    })
}

impl crate::Document {
    /// Standards ▸ Verify PDF/A: the rules the document breaks for `level`.
    ///
    /// The checks read the object graph. A document whose objects could not be read (opened
    /// read-only) was not checked, so it is an error rather than an empty list: no problems found
    /// must not be said of a file nobody looked at (ISO 19005-2 clause 6 rules are about the file's
    /// objects).
    pub fn pdfa_verify(&self, level: pdfcraft_preflight::Level) -> Result<Vec<pdfcraft_preflight::Issue>, EditError> {
        let editor = self.editor.as_ref().ok_or_else(|| {
            let why = self.read_only_reason.as_deref().unwrap_or("its structure could not be read");
            EditError::Invalid(format!("the document's objects could not be read ({why}), so it was not checked for {}", level.label()))
        })?;
        Ok(pdfcraft_preflight::verify(&editor.cos, level))
    }

    /// The standards the document declares (Standards panel).
    pub fn standards(&self) -> pdfcraft_preflight::Declared {
        self.editor.as_ref().map(|e| pdfcraft_preflight::declared(&e.cos)).unwrap_or_default()
    }

    /// Every word of the document in reading order, with page and box.
    pub fn words(&self) -> Vec<pdfcraft_compare::Word> {
        self.words_on_pages(&[])
    }

    /// [`Self::words`] of the 0-based `pages` only (every page when empty): pages not
    /// selected are skipped before any text is extracted from them.
    pub fn words_on_pages(&self, pages: &[usize]) -> Vec<pdfcraft_compare::Word> {
        CompareSide::of(self).words(pages, &mut || true)
    }
}

/// One of the two documents of a [`CompareJob`], as it was when the job was made.
struct CompareSide {
    bytes: Arc<Vec<u8>>,
    password: Option<String>,
    pages: Vec<pdfcraft_render::PageInfo>,
}

impl CompareSide {
    fn of(d: &crate::Document) -> Self {
        Self { bytes: d.bytes.clone(), password: d.password.clone(), pages: d.info.pages.clone() }
    }

    fn renderer(&self) -> pdfcraft_render::PageRenderer {
        let config = pdfcraft_render::RenderConfig { password: self.password.as_deref().map(Arc::from), ..Default::default() };
        pdfcraft_render::PageRenderer::new(self.bytes.clone(), config)
    }

    /// The words of the 0-based `pages` (every page when empty). `step` is called before each page
    /// is read, and stops the reading when it gives `false`.
    fn words(&self, pages: &[usize], step: &mut dyn FnMut() -> bool) -> Vec<pdfcraft_compare::Word> {
        let mut r = self.renderer();
        let mut out = Vec::new();
        for (page, info) in self.pages.iter().enumerate() {
            if !pages.is_empty() && !pages.contains(&page) {
                continue;
            }
            if !step() {
                break;
            }
            let res = r.render(pdfcraft_render::RenderRequest { page, kind: pdfcraft_render::RequestKind::Text, scale: 1.0, ..Default::default() });
            if let Some(t) = res.text {
                out.extend(crate::js::page_words(&t, info).into_iter().map(|(text, rect)| pdfcraft_compare::Word { text, page, rect }));
            }
        }
        out
    }
}

/// A comparison to run away from the documents, on another thread ([`Session::compare_job`]): what
/// [`Session::compare_pages`] and [`Session::compare_visual_pages`] give.
pub struct CompareJob {
    old: CompareSide,
    new: CompareSide,
    pages: Vec<usize>,
}

impl CompareJob {
    /// The steps [`CompareJob::run`] takes: each page read in both documents, and each looked at.
    pub fn total(&self) -> usize {
        let chosen = |n: usize| if self.pages.is_empty() { n } else { self.pages.iter().filter(|p| **p < n).count() };
        let (old, new) = (self.old.pages.len(), self.new.pages.len());
        chosen(old).saturating_add(chosen(new)).saturating_add(chosen(new))
    }

    /// Compare the text, then how the pages look at `dpi`. `step` is told how many steps are done
    /// of the total; when it gives `false`, the comparison stops and is [`EditError::Cancelled`].
    pub fn run(&self, dpi: f32, mut step: impl FnMut(usize, usize) -> bool) -> Result<(Comparison, Vec<VisualPage>), EditError> {
        let total = self.total();
        let (mut done, mut going) = (0usize, true);
        let mut next = || {
            going = going && step(done, total);
            done = done.saturating_add(1);
            going
        };
        let (old, new) = self.words(&mut next);
        let text = self.text(&old, &new);
        let visual = self.visual(&self.pairs(&old, &new), dpi, true, &mut next);
        if going { Ok((text, visual)) } else { Err(EditError::Cancelled) }
    }

    fn words(&self, step: &mut dyn FnMut() -> bool) -> (Vec<pdfcraft_compare::Word>, Vec<pdfcraft_compare::Word>) {
        (self.old.words(&self.pages, step), self.new.words(&self.pages, step))
    }

    /// The older document's page for each page of the newer one: the same page wherever it stands now (#3738).
    /// Chosen pages are those numbers in both documents.
    fn pairs(&self, old: &[pdfcraft_compare::Word], new: &[pdfcraft_compare::Word]) -> Vec<Option<usize>> {
        let (before, after) = (self.old.pages.len(), self.new.pages.len());
        if self.pages.is_empty() {
            return pdfcraft_compare::counterparts(old, new, before, after);
        }
        (0..after).map(|p| (p < before).then_some(p)).collect()
    }

    fn text(&self, old_words: &[pdfcraft_compare::Word], new_words: &[pdfcraft_compare::Word]) -> Comparison {
        let mut c = pdfcraft_compare::compare(old_words, new_words);
        let new_pages = self.new.pages.len();
        for ch in &mut c.changes {
            // A deletion keeps the newer document's own anchor when it has one. Otherwise it goes
            // on the old page when the newer document has that page, or else on the newer
            // document's last page, at its top left.
            if ch.new.rects.is_empty() && ch.new.near.is_none() {
                let page = ch.old.page.min(new_pages.saturating_sub(1));
                ch.new.page = page;
                ch.new.near = if ch.old.page == page { ch.old.rects.first().copied() } else { None };
                if ch.new.near.is_none() {
                    ch.new.near = self.new.pages.get(page).map(|info| info.crop.map(f64::from));
                }
            }
            if ch.old.rects.is_empty() {
                ch.old.page = ch.new.page;
                if ch.old.near.is_none() {
                    ch.old.near = ch.new.rects.first().copied();
                }
            }
        }
        c
    }

    /// The visual compare of `pairs`, scoring each page's similarity only when `score` is set.
    fn visual(&self, pairs: &[Option<usize>], dpi: f32, score: bool, step: &mut dyn FnMut() -> bool) -> Vec<VisualPage> {
        let (mut ra, mut rb) = (self.old.renderer(), self.new.renderer());
        let scale = dpi.clamp(18.0, 150.0) / 72.0;
        let mut out = Vec::new();
        for ((page, info), old) in self.new.pages.iter().enumerate().zip(pairs) {
            if !self.pages.is_empty() && !self.pages.contains(&page) {
                continue;
            }
            if !step() {
                break;
            }
            let mut entry = VisualPage { page, old: *old, regions: Vec::new(), similarity: None };
            let Some(old) = *old else {
                out.push(entry);
                continue;
            };
            let req = |page| pdfcraft_render::RenderRequest { page, scale, ..Default::default() };
            let (x, y) = (ra.render(req(old)), rb.render(req(page)));
            if x.error.is_none() && y.error.is_none() {
                let (x, y) = ((&x.rgba[..], x.width, x.height), (&y.rgba[..], y.width, y.height));
                entry.similarity = if score { pdfcraft_compare::structural_similarity(x, y) } else { None };
                let s = y.1 as f32 / info.width.max(1e-3);
                for r in pdfcraft_compare::visual_regions(y, x, 24) {
                    let p = info.view_to_user(r[0] as f32 / s, r[1] as f32 / s);
                    let q = info.view_to_user(r[2] as f32 / s, r[3] as f32 / s);
                    entry.regions.push([p[0].min(q[0]) as f64, p[1].min(q[1]) as f64, p[0].max(q[0]) as f64, p[1].max(q[1]) as f64]);
                }
            }
            out.push(entry);
        }
        out
    }
}

impl Session {
    /// Compare files: the text differences from document `old` to document `new`. The result
    /// carries both documents' text, so both must allow copying it.
    pub fn compare(&self, old: DocId, new: DocId) -> Result<Comparison, EditError> {
        self.compare_pages(old, new, &[])
    }

    /// [`Session::compare`], restricted to the 0-based `pages` (every page when empty):
    /// words on other pages take no part in the diff.
    pub fn compare_pages(&self, old: DocId, new: DocId, pages: &[usize]) -> Result<Comparison, EditError> {
        {
            let job = self.compare_job(old, new, pages)?;
            let (before, after) = job.words(&mut || true);
            Ok(job.text(&before, &after))
        }
    }

    /// The comparison of `old` with `new` on the 0-based `pages` (every page when empty), to be run
    /// elsewhere. Its result carries both documents' text, so both must allow copying it.
    pub fn compare_job(&self, old: DocId, new: DocId, pages: &[usize]) -> Result<CompareJob, EditError> {
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        a.check_copying()?;
        b.check_copying()?;
        Ok(CompareJob { old: CompareSide::of(a), new: CompareSide::of(b), pages: pages.to_vec() })
    }

    /// Visual compare: regions where a page of `new` looks different from that page of `old`, found by its words
    /// (rendered at `dpi`), as (page, user-space box in `new`). Every shared page is
    /// compared when `pages` is empty, otherwise only the selected pages are rendered.
    pub fn compare_visual(&self, old: DocId, new: DocId, dpi: f32) -> Result<Vec<(usize, [f64; 4])>, EditError> {
        self.compare_visual_on_pages(old, new, dpi, &[])
    }

    /// [`Session::compare_visual`] of the 0-based `pages` only (every shared page when
    /// empty): pages not selected are skipped before any of them is rendered.
    pub fn compare_visual_on_pages(&self, old: DocId, new: DocId, dpi: f32, pages: &[usize]) -> Result<Vec<(usize, [f64; 4])>, EditError> {
        let pages = self.visual_pages(old, new, dpi, pages, false)?;
        Ok(pages.into_iter().flat_map(|p| p.regions.into_iter().map(move |r| (p.page, r))).collect())
    }

    /// [`Session::compare_visual_on_pages`] page by page, with each page's structural
    /// similarity: one entry for every selected page of `new`, in order.
    pub fn compare_visual_pages(&self, old: DocId, new: DocId, dpi: f32, pages: &[usize]) -> Result<Vec<VisualPage>, EditError> {
        self.visual_pages(old, new, dpi, pages, true)
    }

    /// The visual compare, scoring each page's similarity only when `score` is set.
    fn visual_pages(&self, old: DocId, new: DocId, dpi: f32, pages: &[usize], score: bool) -> Result<Vec<VisualPage>, EditError> {
        let a = self.get(old).ok_or(EditError::NoDocument)?;
        let b = self.get(new).ok_or(EditError::NoDocument)?;
        let job = CompareJob { old: CompareSide::of(a), new: CompareSide::of(b), pages: pages.to_vec() };
        let (before, after) = job.words(&mut || true);
        Ok(job.visual(&job.pairs(&before, &after), dpi, score, &mut || true))
    }

    /// The compare report as a new PDF (not opened).
    pub fn compare_report(&self, old: DocId, new: DocId) -> Result<Arc<Vec<u8>>, EditError> {
        self.compare_report_of(old, new, &[])
    }

    /// [`Session::compare_report`] of the changes on `pages` ([`Session::compare_pages`]).
    pub fn compare_report_of(&self, old: DocId, new: DocId, pages: &[usize]) -> Result<Arc<Vec<u8>>, EditError> {
        let c = self.compare_pages(old, new, pages)?;
        let name = |id| self.get(id).map(|d| d.name.clone()).unwrap_or_default();
        self.create_report("Compare Report", &pdfcraft_compare::report(&c, &name(old), &name(new)))
    }

    /// Mark the differences in `new` as comments: highlights over replaced and inserted text
    /// (blue, green) and a note where text was deleted (red), authored "Compare". One undoable
    /// step; returns how many comments were added.
    pub fn mark_differences(&mut self, old: DocId, new: DocId) -> Result<usize, EditError> {
        self.mark_differences_of(old, new, &[])
    }

    /// [`Session::mark_differences`] of the changes on `pages` ([`Session::compare_pages`]).
    pub fn mark_differences_of(&mut self, old: DocId, new: DocId, pages: &[usize]) -> Result<usize, EditError> {
        let c = self.compare_pages(old, new, pages)?;
        let old_words = {
            let a = self.get(old).ok_or(EditError::NoDocument)?;
            a.words_on_pages(pages)
        };
        let new_words = {
            let b = self.get(new).ok_or(EditError::NoDocument)?;
            b.words_on_pages(pages)
        };
        let new_page_crops: Vec<Option<[f64; 4]>> =
            self.get(new).map(|d| d.info.pages.iter().map(|info| Some(info.crop.map(f64::from))).collect()).unwrap_or_default();
        let new_pages = new_page_crops.len();
        // `compare` groups consecutive edits into one `Change`, and a change's new-side
        // words are a contiguous run of `new_words` with unchanged words between changes.
        // Track where the next run may start instead of counting only changed words, so
        // unchanged words before a change are not mistaken for its words.
        let mut new_search_from = 0usize;
        let mut old_search_from = 0usize;
        let mut edits = Vec::new();
        for ch in &c.changes {
            let color = colour(ch.kind);
            let contents = match ch.kind {
                Kind::Replaced => format!("Replaced: \"{}\" with \"{}\"", ch.old.text, ch.new.text),
                Kind::Inserted => format!("Inserted: \"{}\"", ch.new.text),
                Kind::Deleted => format!("Deleted: \"{}\"", ch.old.text),
            };
            // `compare` groups consecutive edits into one `Change`, and a change's new-side
            // words are a contiguous run of `new_words` with unchanged words between changes:
            // search on from the previous change's end first, then from the start.
            let new_slice = match find_run(&new_words, &ch.new.text, new_search_from, ch.new.page, &ch.new.rects, ch.new.near)
                .or_else(|| find_run(&new_words, &ch.new.text, 0, ch.new.page, &ch.new.rects, ch.new.near))
            {
                Some(start) => {
                    let count = ch.new.text.split_whitespace().count();
                    new_search_from = (start + count).min(new_words.len());
                    &new_words[start..start + count]
                }
                // The change's words aren't in the document as words (spacing, ligatures): the
                // rectangles the diff found are used as they are.
                None => &new_words[0..0],
            };

            let old_word_count = ch.old.text.split_whitespace().count();
            let mut old_slice = None;
            if old_word_count > 0 && old_word_count <= old_words.len() {
                let found = find_run(&old_words, &ch.old.text, old_search_from, ch.old.page, &ch.old.rects, ch.old.near)
                    .or_else(|| find_run(&old_words, &ch.old.text, 0, ch.old.page, &ch.old.rects, ch.old.near));
                if let Some(start) = found {
                    old_search_from = (start + old_word_count).min(old_words.len());
                    if ch.kind == Kind::Deleted {
                        old_slice = Some(&old_words[start..start + old_word_count]);
                    }
                }
            }

            if ch.kind == Kind::Deleted {
                if let Some(slice) = old_slice {
                    let mut pages_in_order: Vec<usize> = Vec::new();
                    for w in slice {
                        if !pages_in_order.contains(&w.page) {
                            pages_in_order.push(w.page);
                        }
                    }
                    for page in pages_in_order {
                        let first_rect = slice.iter().filter(|w| w.page == page).map(|w| w.rect).next();
                        let target_page = if page < new_pages { page } else { new_pages.saturating_sub(1) };
                        let near = if page == target_page { first_rect } else { None };
                        let near = near.or_else(|| new_page_crops.get(target_page).copied().flatten());
                        let Some(r) = near else { continue };
                        let shape = Shape::Note { at: [r[0], r[3]], icon: NoteIcon::Note };
                        let mut style = crate::Style::default_for(&shape);
                        style.color = color;
                        edits.push(Edit::AddAnnotation(NewAnnotation {
                            page: target_page,
                            shape,
                            style,
                            contents: contents.clone(),
                            author: "Compare".into(),
                        }));
                    }
                    continue;
                }

                let mut pages_in_order: Vec<usize> =
                    if ch.old.page <= ch.old.last_page { (ch.old.page..=ch.old.last_page).collect() } else { vec![ch.old.page] };
                pages_in_order.retain(|p| pages.is_empty() || pages.contains(p));
                pages_in_order.sort();
                pages_in_order.dedup();
                if pages_in_order.is_empty() {
                    pages_in_order.push(ch.old.page);
                }
                for page in pages_in_order {
                    let target_page = if page < new_pages { page } else { new_pages.saturating_sub(1) };
                    let first_rect = if page == target_page { new_words.iter().find(|w| w.page == target_page).map(|w| w.rect) } else { None };
                    let near = first_rect.or_else(|| new_page_crops.get(target_page).copied().flatten());
                    let Some(r) = near else { continue };
                    let shape = Shape::Note { at: [r[0], r[3]], icon: NoteIcon::Note };
                    let mut style = crate::Style::default_for(&shape);
                    style.color = color;
                    edits.push(Edit::AddAnnotation(NewAnnotation {
                        page: target_page,
                        shape,
                        style,
                        contents: contents.clone(),
                        author: "Compare".into(),
                    }));
                }
                continue;
            }
            if ch.new.rects.is_empty() {
                let Some(r) = ch.new.near else { continue };
                let shape = Shape::Note { at: [r[0], r[3]], icon: NoteIcon::Note };
                let mut style = crate::Style::default_for(&shape);
                style.color = color;
                edits.push(Edit::AddAnnotation(NewAnnotation { page: ch.new.page, shape, style, contents, author: "Compare".into() }));
                continue;
            }
            // A change can span several pages, and its rectangles keep their own pages. Re-derive
            // the rectangles from the change's words so later-page rectangles are not attached to
            // the first page or lost.
            let (rects, rect_pages) = rects_for_words(new_slice);
            let (rects, rect_pages) =
                if rects.is_empty() { (ch.new.rects.clone(), vec![ch.new.page; ch.new.rects.len()]) } else { (rects, rect_pages) };
            let mut pages_in_order: Vec<usize> = Vec::new();
            for page in &rect_pages {
                if !pages_in_order.contains(page) {
                    pages_in_order.push(*page);
                }
            }
            for page in pages_in_order {
                let rects: Vec<[f64; 4]> = rects.iter().zip(&rect_pages).filter(|(_, p)| **p == page).map(|(r, _)| *r).collect();
                let shape = Shape::TextMarkup {
                    kind: Markup::Highlight,
                    quads: rects.iter().map(|r| [r[0], r[3], r[2], r[3], r[0], r[1], r[2], r[1]]).collect(),
                };
                let mut style = crate::Style::default_for(&shape);
                style.color = color;
                edits.push(Edit::AddAnnotation(NewAnnotation { page, shape, style, contents: contents.clone(), author: "Compare".into() }));
            }
        }
        let n = edits.len();
        if n > 0 {
            self.apply(new, Edit::Batch { label: "Mark differences".into(), edits })?;
        }
        Ok(n)
    }
}

/// Export a PDF ▸ Word, Excel, PowerPoint, HTML or RTF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OfficeFormat {
    Docx,
    /// A sheet per page, its tables as cells.
    Xlsx,
    Pptx,
    Html,
    /// CSS-free HTML that preserves text and inline images but drops colours and layout styling.
    HtmlSimple,
    Rtf,
    Markdown,
}

impl OfficeFormat {
    pub fn extension(self) -> &'static str {
        match self {
            OfficeFormat::Docx => "docx",
            OfficeFormat::Xlsx => "xlsx",
            OfficeFormat::Pptx => "pptx",
            OfficeFormat::Html => "html",
            OfficeFormat::HtmlSimple => "html",
            OfficeFormat::Rtf => "rtf",
            OfficeFormat::Markdown => "md",
        }
    }

    pub fn from_extension(ext: &str) -> Option<OfficeFormat> {
        match ext.to_ascii_lowercase().as_str() {
            "docx" => Some(OfficeFormat::Docx),
            "xlsx" => Some(OfficeFormat::Xlsx),
            "pptx" => Some(OfficeFormat::Pptx),
            "html" | "htm" => Some(OfficeFormat::Html),
            "rtf" => Some(OfficeFormat::Rtf),
            "md" | "markdown" => Some(OfficeFormat::Markdown),
            _ => None,
        }
    }
}

/// A Word, Excel, PowerPoint, HTML, RTF or Markdown export ([`crate::Document::export_office_checked`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OfficeExport {
    /// The exported file.
    pub bytes: Vec<u8>,
    /// Pages (0-based) that draw forms nested deeper than [`MAX_FORM_DEPTH`] or more of them
    /// than [`MAX_FORM_VISITS`], or pictures past [`MAX_EXPORT_IMAGE_BYTES`] or past what one export
    /// may decode: export stops reading there to stay bounded on hostile files, so the text and images of those forms, or
    /// those pictures, are missing from `bytes`. RTF also lists the pages that lost a picture to
    /// its own limits (it repeats a picture's data at every placement) or one whose rotation it
    /// couldn't bake in; their other content is kept. A picture no format can encode (a JPX image,
    /// say) is left out of every format without being listed.
    pub truncated_pages: Vec<usize>,
    /// Scanned pages (0-based) whose text could not be read, so they are in the file as pictures or not at all, and why.
    pub unread_scans: Vec<usize>,
    /// Pages that were read and have no text, so they are exported as the pictures they are (0-based).
    pub textless_scans: Vec<usize>,
    pub unread_reason: Option<String>,
}

/// An image object prepared for Office export: its file extension and encoded bytes, or why it is
/// left out (`Err(true)`: past [`MAX_EXPORT_IMAGE_BYTES`], or what the export may decode;
/// `Err(false)`: it can't be encoded).
type PreparedImage = Result<(&'static str, Arc<[u8]>), bool>;

/// `r` (user space) on `info`'s page as it is displayed, in points, y up. Raw PDF coordinates include
/// CropBox offsets and precede /Rotate and /UserUnit.
fn visible_rect(info: &pdfcraft_render::PageInfo, r: [f64; 4]) -> [f64; 4] {
    let a = info.user_to_view(r[0] as f32, r[1] as f32);
    let b = info.user_to_view(r[2] as f32, r[3] as f32);
    [a[0].min(b[0]) as f64, (info.height - a[1].max(b[1])) as f64, a[0].max(b[0]) as f64, (info.height - a[1].min(b[1])) as f64]
}

/// The family a font's name says (`ABCDEF+Cambria-Bold` is Cambria's), empty when it says none.
fn family(base_font: &str) -> String {
    let own = pdfcraft_export::font_family(base_font).into_iter().next().unwrap_or_default();
    // The fonts of TeX, PostScript and Linux have twins as wide, or nearly, that office programs come with.
    const TWINS: [(&str, &[&str]); 5] = [
        ("Courier New", &["courier", "nimbusmon", "liberationmono", "cmtt", "lmmono", "sftt", "freemono"]),
        ("Arial", &["helvetica", "nimbussan", "liberationsans", "arial", "cmss", "lmsans", "sfss", "freesans"]),
        ("Times New Roman", &["times", "nimbusrom", "liberationserif", "cmr", "cmb", "cmti", "cmsl", "lmroman", "sfrm", "sfbx", "sfti", "freeserif"]),
        ("Calibri", &["carlito"]),
        ("Cambria", &["caladea"]),
    ];
    let plain: String = own.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
    let narrow = plain.contains("narrow") || plain.contains("condensed");
    let twin = TWINS.iter().find(|(_, names)| !narrow && names.iter().any(|name| plain.starts_with(name)));
    twin.map_or(own, |(name, _)| (*name).to_owned())
}

/// Displayed points per user-space unit on `info`'s page (`/UserUnit`), 1 when the page has no
/// usable size.
pub(crate) fn display_unit(info: &pdfcraft_render::PageInfo) -> f64 {
    let crop_width = f64::from(info.crop[2] - info.crop[0]);
    let display_width = f64::from(if info.rotation.is_multiple_of(180) { info.width } else { info.height });
    if crop_width > 0.0 && crop_width.is_finite() && display_width.is_finite() { display_width / crop_width } else { 1.0 }
}

/// Bold and italic as a font's name says them (`Arial-BoldItalicMT`).
pub(crate) fn weight_and_slant(base_font: &str) -> (bool, bool) {
    let f = base_font.to_ascii_lowercase();
    let has = |names: &[&str]| names.iter().any(|name| f.contains(name));
    // Computer Modern and the PostScript fonts of Linux have names of their own for them.
    let bold = has(&["bold", "black", "heavy", "cmbx", "sfbx", "-demi"]) || f.contains("-medi") && !f.contains("medium");
    (bold, has(&["italic", "oblique", "cmti", "cmsl", "sfti", "reguital", "mediital"]))
}

impl crate::Document {
    /// The pages as paragraphs and images (for Word, HTML and RTF export), including what
    /// form XObjects draw.
    pub fn export_pages(&self) -> Vec<pdfcraft_export::Page> {
        self.export_pages_checked(&[], true, MAX_EXPORT_IMAGE_BYTES).0
    }

    /// [`Self::export_pages`], and the pages whose forms were left partly unread or whose
    /// pictures went past `image_budget` bytes ([`OfficeExport::truncated_pages`]). Without
    /// `images` no picture is prepared.
    pub(crate) fn export_pages_checked(&self, chosen: &[usize], images: bool, image_budget: usize) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let Some(editor) = self.editor.as_ref() else { return (Vec::new(), Vec::new()) };
        self.export_pages_within(chosen, images, image_budget, &mut pdfcraft_cos::ImageBudget::new(&editor.cos))
    }

    /// The pages for a spreadsheet: their text as it stands on its rows, not yet put into paragraphs, which run
    /// over the columns of a table. Pictures are left out.
    fn sheet_pages(&self, chosen: &[usize]) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let mut truncated = Vec::new();
        let page = |(i, info): (usize, &pdfcraft_render::PageInfo)| {
            let (blocks, _, unread) = self.page_pieces(i, info);
            if unread {
                truncated.push(i);
            }
            let rules = self.editor.as_ref().and_then(|e| pdfcraft_edit::page_rules(&e.cos, i).ok()).unwrap_or_default();
            let rules = rules.into_iter().map(|r| visible_rect(info, r)).collect();
            pdfcraft_export::Page { width: info.width as f64, height: info.height as f64, blocks, images: Vec::new(), background: None, rules }
        };
        let pages = self.chosen_pages(chosen).into_iter().map(page).collect();
        (pages, truncated)
    }

    /// The text of a page as it stands on its rows, with the font family of each piece, and whether some was left unread.
    fn page_pieces(&self, page: usize, info: &pdfcraft_render::PageInfo) -> (Vec<pdfcraft_export::Block>, Vec<String>, bool) {
        let Some(cos) = self.editor.as_ref().map(|e| &e.cos) else { return Default::default() };
        let unit = display_unit(info);
        let (pieces, unread) = pdfcraft_edit::shown_pieces(cos, page).unwrap_or_default();
        let fonts = pieces.iter().map(|piece| family(&piece.base_font)).collect();
        let block = |piece: pdfcraft_edit::TextPiece| {
            let (bold, italic) = weight_and_slant(&piece.base_font);
            pdfcraft_export::Block {
                text: piece.text,
                rect: visible_rect(info, piece.rect),
                size: piece.size * unit,
                bold,
                italic: piece.italic || italic,
                color: piece.color,
                rotation: piece.rotation - f64::from(info.rotation),
                space_around: piece.space_around,
                paragraph: None,
                heading: piece.heading,
            }
        };
        (pieces.into_iter().map(block).collect(), fonts, unread)
    }

    /// What the pages show besides the paragraphs and pictures of `pages` ([`Self::export_pages`]).
    pub(crate) fn page_details(&self, chosen: &[usize], pages: &[pdfcraft_export::Page]) -> Vec<pdfcraft_export::Details> {
        let Some(cos) = self.editor.as_ref().map(|e| &e.cos) else { return Vec::new() };
        let details = |((i, info), page): ((usize, &pdfcraft_render::PageInfo), &pdfcraft_export::Page)| {
            let (pieces, piece_fonts, _) = self.page_pieces(i, info);
            // The blocks of `page` come from the same reading, those without text left out.
            let reading = pdfcraft_edit::shown_blocks_checked(cos, i).unwrap_or_default();
            let block_fonts: Vec<String> = reading.blocks.iter().filter(|b| !b.text.trim().is_empty()).map(|b| family(&b.base_font)).collect();
            let shades = pdfcraft_edit::page_shades(cos, i).unwrap_or_default();
            let seen = |all: Vec<pdfcraft_edit::Shade>| all.into_iter().map(|s| (visible_rect(info, s.rect), s.color)).collect();
            pdfcraft_export::Details {
                pieces,
                piece_fonts,
                block_fonts: if block_fonts.len() == page.blocks.len() { block_fonts } else { Vec::new() },
                areas: seen(shades.areas),
                lines: seen(shades.lines),
                links: self.web_links(i, info),
            }
        };
        self.chosen_pages(chosen).into_iter().zip(pages).map(details).collect()
    }

    /// The boxes of page `page`'s links to web and mail addresses, one for each line a link has, with the address.
    fn web_links(&self, page: usize, info: &pdfcraft_render::PageInfo) -> Vec<([f64; 4], String)> {
        let mut out = Vec::new();
        for link in self.info.links.iter().filter(|l| l.page == page) {
            let pdfcraft_render::LinkTarget::Uri(raw) = &link.target else { continue };
            let Ok(url) = crate::links::document_url(raw) else { continue };
            let edge = |q: &[f32; 8], first: usize, pick: fn(f32, f32) -> f32| {
                f64::from(q.iter().skip(first).step_by(2).copied().reduce(pick).unwrap_or_default())
            };
            let lines = link.quads.iter().map(|q| [edge(q, 0, f32::min), edge(q, 1, f32::min), edge(q, 0, f32::max), edge(q, 1, f32::max)]);
            let whole = link.quads.is_empty().then(|| link.rect.map(f64::from));
            out.extend(lines.chain(whole).map(|rect| (visible_rect(info, rect), url.clone())));
        }
        out
    }

    /// [`Self::export_pages_checked`], its pictures decoded within `image_work`, which is shared
    /// by the whole export: a picture past it is left out like one past `image_budget`.
    pub(crate) fn export_pages_within(
        &self,
        chosen: &[usize],
        images: bool,
        image_budget: usize,
        image_work: &mut pdfcraft_cos::ImageBudget,
    ) -> (Vec<pdfcraft_export::Page>, Vec<usize>) {
        let Some(cos) = self.editor.as_ref().map(|e| &e.cos) else { return (Vec::new(), Vec::new()) };
        let mut truncated = Vec::new();
        // Each image object is encoded once and shared by every place that draws it.
        let mut encoded: HashMap<ObjRef, PreparedImage> = HashMap::new();
        let mut masks = pdfcraft_create::Masks::default();
        let mut image_bytes = image_budget;
        let pages = self
            .chosen_pages(chosen)
            .into_iter()
            .map(|(i, info)| {
                let visible_rect = |r: [f64; 4]| visible_rect(info, r);
                let unit = display_unit(info);
                let reading = pdfcraft_edit::shown_blocks_checked(cos, i).unwrap_or_default();
                let forms_unread = reading.truncated;
                let blocks = reading
                    .blocks
                    .into_iter()
                    .zip(reading.paragraphs)
                    .zip(reading.headings)
                    .filter(|((b, _), _)| !b.text.trim().is_empty())
                    .map(|((b, paragraph), heading)| {
                        let (bold, italic) = weight_and_slant(&b.base_font);
                        // `text` is trimmed; the editor text keeps the source's own spaces.
                        let space_around = [b.editor_text.starts_with(char::is_whitespace), b.editor_text.ends_with(char::is_whitespace)];
                        pdfcraft_export::Block {
                            space_around,
                            paragraph,
                            heading,
                            text: b.text,
                            rect: visible_rect(b.rect),
                            size: b.size * unit,
                            bold,
                            // Or as reading tells it: by the face's name or italic angle, or letters its matrix leans.
                            italic: b.italic || italic,
                            color: b.color,
                            rotation: b.rotation - f64::from(info.rotation),
                        }
                    })
                    .collect();
                let mut placed = if images { pdfcraft_edit::shown_images(cos, i).unwrap_or_default() } else { Vec::new() };
                // The picture of a scan whose text was read says the same once more.
                let whole = |r: [f64; 4]| (r[2] - r[0]) * (r[3] - r[1]) >= f64::from(info.width * info.height) * 0.5;
                if placed.iter().any(|im| whole(visible_rect(im.rect))) && self.is_read_scan(i) {
                    placed.retain(|im| !whole(visible_rect(im.rect)));
                }
                let mut over_budget = false;
                let images = placed
                    .iter()
                    .filter_map(|im| {
                        let object = im.object?;
                        let prepared = encoded.entry(object).or_insert_with(|| {
                            let refused = image_work.refused();
                            let (ext, bytes) = pdfcraft_create::image_file_reusing(cos, object, &mut *image_work, &mut masks)
                                .map_err(|_| image_work.refused() > refused)?;
                            image_bytes = image_bytes.checked_sub(bytes.len()).ok_or(true)?;
                            Ok((if ext == "jpg" { "jpg" } else { "png" }, Arc::from(bytes)))
                        });
                        over_budget |= matches!(prepared, Err(true));
                        let (ext, bytes) = prepared.clone().ok()?;
                        Some(pdfcraft_export::Image {
                            ext,
                            bytes,
                            rect: visible_rect(im.rect),
                            size: [im.matrix[0].hypot(im.matrix[1]) * unit, im.matrix[2].hypot(im.matrix[3]) * unit],
                            rotation: im.matrix[1].atan2(im.matrix[0]).to_degrees() - f64::from(info.rotation),
                        })
                    })
                    .collect();
                if forms_unread || over_budget {
                    truncated.push(i);
                }
                // The page colour (Edit a PDF ▸ Background, a producer's page fill) for formats that keep one.
                let background = pdfcraft_edit::page_background(cos, i).ok().flatten();
                // The ruled lines tell a drawn table from text that merely lines up (#5149).
                let rules = pdfcraft_edit::page_rules(cos, i).unwrap_or_default().into_iter().map(visible_rect).collect();
                pdfcraft_export::Page { width: info.width as f64, height: info.height as f64, blocks, images, background, rules }
            })
            .collect();
        (pages, truncated)
    }

    /// The document as a Word, Excel, PowerPoint, HTML or RTF file.
    pub fn export_office(&self, format: OfficeFormat) -> Vec<u8> {
        self.export_office_checked(format).bytes
    }

    /// [`Self::export_office`], and the pages whose text it had to leave out
    /// ([`OfficeExport::truncated_pages`]).
    pub fn export_office_checked(&self, format: OfficeFormat) -> OfficeExport {
        self.export_office_with(&crate::office_export::OfficeOptions::new(format))
    }

    /// [`Self::export_office_checked`] of the pages `options` choose, with or without their pictures. Scans are not read
    /// here: [`crate::office_export::OfficeJob`] does it.
    pub fn export_office_with(&self, options: &crate::office_export::OfficeOptions) -> OfficeExport {
        let chosen = options.pages.as_slice();
        // Markdown and Excel leave pictures out.
        let (pages, mut truncated_pages) = match options.format {
            OfficeFormat::Xlsx => self.sheet_pages(chosen),
            format => self.export_pages_checked(chosen, options.pictures && format != OfficeFormat::Markdown, MAX_EXPORT_IMAGE_BYTES),
        };
        let title = self.info.title.clone().unwrap_or_else(|| self.name.trim_end_matches(".pdf").to_string());
        // Word and HTML name the document's language (`/Lang`), so spelling is checked in it.
        let language = self.initial_view().language;
        let bytes = match options.format {
            OfficeFormat::Docx => pdfcraft_export::docx_with_details(&pages, &self.page_details(chosen, &pages), &title, language.as_deref()),
            OfficeFormat::Xlsx => {
                let numbers: Vec<usize> = self.chosen_pages(chosen).iter().map(|(i, _)| i + 1).collect();
                pdfcraft_export::xlsx_numbered(&pages, &numbers)
            }
            OfficeFormat::Pptx => pdfcraft_export::pptx_with_details(&pages, &self.page_details(chosen, &pages), &title),
            OfficeFormat::Html | OfficeFormat::HtmlSimple => {
                let simple = options.format == OfficeFormat::HtmlSimple;
                pdfcraft_export::html_with_details(&pages, &self.page_details(chosen, &pages), &title, simple, language.as_deref()).into_bytes()
            }
            OfficeFormat::Rtf => {
                let (rtf, omitted) = pdfcraft_export::rtf_with_title_checked(&pages, &title);
                truncated_pages.extend(omitted);
                truncated_pages.sort_unstable();
                truncated_pages.dedup();
                rtf.into_bytes()
            }
            OfficeFormat::Markdown => pdfcraft_export::markdown_with_details(&pages, &self.page_details(chosen, &pages)).into_bytes(),
        };
        OfficeExport { bytes, truncated_pages, ..OfficeExport::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mark_differences_marks_each_occurrence() {
        let build = |second: &str| -> Vec<u8> {
            let first_text = "Rate 950";
            let second_text = second;
            let c1 = format!("BT /F1 12 Tf 100 700 Td ({first_text}) Tj ET");
            let c2 = format!("BT /F1 12 Tf 100 700 Td ({second_text}) Tj ET");
            let o1 = "<< /Type /Catalog /Pages 2 0 R >>".to_string();
            let o2 = "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string();
            let o3 = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>".to_string();
            let o4 = "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 5 0 R >> >> /Contents 7 0 R >>".to_string();
            let o5 = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string();
            let o6 = format!("<< /Length {} >>\nstream\n{}\nendstream", c1.len(), c1);
            let o7 = format!("<< /Length {} >>\nstream\n{}\nendstream", c2.len(), c2);
            let objects = [o1, o2, o3, o4, o5, o6, o7];
            let mut pdf = String::new();
            pdf.push_str("%PDF-1.4\n");
            let mut offsets = Vec::new();
            for obj in &objects {
                offsets.push(pdf.len());
                pdf.push_str(&format!("{} 0 obj\n{}\nendobj\n", offsets.len(), obj));
            }
            let xref = pdf.len();
            pdf.push_str("xref\n0 8\n0000000000 65535 f \n");
            for off in offsets {
                pdf.push_str(&format!("{:010} 00000 n \n", off));
            }
            pdf.push_str(&format!("trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n", xref));
            pdf.into_bytes()
        };

        let old_bytes = build("Rate 900");
        let new_bytes = build("Rate 950");

        let mut session = Session::new();
        let old = session.open("old.pdf", None, Arc::new(old_bytes), None).unwrap();
        let new = session.open("new.pdf", None, Arc::new(new_bytes), None).unwrap();

        let marked = session.mark_differences_of(old, new, &[]).unwrap();
        assert_eq!(marked, 1);

        let doc = session.get(new).unwrap();
        assert!((0..2).any(|i| doc.comment_props(1, i).is_some()));
        assert!((0..2).all(|i| doc.comment_props(0, i).is_none()));
    }
}
