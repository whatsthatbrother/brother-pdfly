//! Word, Excel, PowerPoint and OpenDocument files given to Insert pages, Combine files and Create ▸ Multiple files:
//! LibreOffice makes a PDF of each in the background, as for File ▸ Open, and then the files are used as PDFs.

use std::sync::Arc;

use super::job_count::JobCount;
use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};

/// Each file's PDF, or why there is none, in the order given.
pub(crate) type Converted = Vec<Result<Arc<Vec<u8>>, String>>;

/// What is done with the PDFs once they are all made.
type Then = Box<dyn FnOnce(&mut PdfCraftApp, &egui::Context, Converted)>;

/// The conversions in the background, by their number.
pub(crate) type OfficeImports = craft::host::queue::JobQueue<u64, Converted>;

/// What makes a PDF of a file, given its name and bytes: LibreOffice, unless a test stands in for it.
pub(crate) type Converter = fn(&str, &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, pdfcraft_engine::EditError>;

/// One set of files being converted.
pub(crate) struct OfficeImport {
    id: u64,
    names: Vec<String>,
    progress: Arc<JobCount>,
    then: Then,
}

/// A file picked or dropped: its name and bytes, or its name and why it couldn't be read.
pub(crate) type ReadFile = Result<(String, Vec<u8>), (String, String)>;

/// Where a file comes from once the Office documents are PDFs.
enum Place {
    AsItIs(ReadFile),
    Converted(String),
}

/// Whether a file named `name` is one LibreOffice converts, going by its extension.
pub(crate) fn office_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| pdfcraft_engine::OFFICE_EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub(crate) fn is_office(name: &str, bytes: &[u8]) -> bool {
    pdfcraft_engine::source_kind(name, bytes) == Some(pdfcraft_engine::SourceKind::Office)
}

/// The engine names the file in what it says, which the notice and the list already do.
fn without_name(name: &str, why: String) -> String {
    why.strip_prefix(&format!("{name}: ")).map(str::to_owned).unwrap_or(why)
}

impl PdfCraftApp {
    /// Makes PDFs of `files` in the background, then calls `then` with them.
    pub(crate) fn convert_office(
        &mut self,
        files: Vec<(String, Arc<Vec<u8>>)>,
        then: impl FnOnce(&mut PdfCraftApp, &egui::Context, Converted) + 'static,
    ) {
        let id = self.office_imports_made;
        self.office_imports_made = id.wrapping_add(1);
        let progress = Arc::new(JobCount::default());
        progress.set(0, files.len());
        let names = files.iter().map(|(name, _)| name.clone()).collect();
        self.office_importing.push(OfficeImport { id, names, progress: progress.clone(), then: Box::new(then) });
        let (wake, convert) = (self.wake.clone(), self.office_converter);
        self.office_imports.submit(id, Default::default(), move |_| {
            let total = files.len();
            let mut made = Vec::with_capacity(total);
            for (done, (name, bytes)) in files.into_iter().enumerate() {
                progress.set(done, total);
                wake.wake();
                if progress.cancelled() {
                    break;
                }
                let pdf = pdfcraft_engine::guard(|| convert(&name, &bytes));
                made.push(match pdf {
                    Ok(Ok(pdf)) => Ok(pdf),
                    Ok(Err(pdfcraft_engine::EditError::Source(why))) => Err(without_name(&name, why)),
                    Ok(Err(why)) => Err(without_name(&name, why.to_string())),
                    Err(why) => Err(why),
                });
            }
            made
        });
        self.post_office_import_progress();
    }

    /// `files` with the Office documents among them made into PDFs, given to `then`: at once where there are none.
    /// One that can't be converted is left out and named, with why.
    pub(crate) fn with_office_converted(
        &mut self,
        ctx: &egui::Context,
        files: Vec<ReadFile>,
        then: impl FnOnce(&mut PdfCraftApp, &egui::Context, Vec<ReadFile>) + 'static,
    ) {
        let office = |file: &ReadFile| matches!(file, Ok((name, bytes)) if is_office(name, bytes));
        if !files.iter().any(office) {
            return then(self, ctx, files);
        }
        let mut offices = Vec::new();
        let mut places = Vec::with_capacity(files.len());
        for file in files {
            places.push(match file {
                Ok((name, bytes)) if is_office(&name, &bytes) => {
                    offices.push((name.clone(), Arc::new(bytes)));
                    Place::Converted(name)
                }
                file => Place::AsItIs(file),
            });
        }
        self.convert_office(offices, move |app, ctx, made| {
            let mut made = made.into_iter();
            let mut refused = Vec::new();
            let mut files = Vec::with_capacity(places.len());
            for place in places {
                match place {
                    Place::AsItIs(file) => files.push(file),
                    Place::Converted(name) => match made.next() {
                        Some(Ok(pdf)) => files.push(Ok((name, Arc::unwrap_or_clone(pdf)))),
                        Some(Err(why)) => refused.push(format!("{name} ({why})")),
                        None => {}
                    },
                }
            }
            if !refused.is_empty() {
                app.notify(crate::i18n::fmt(tl!("Left out: {names}"), &[("names", &refused.join("; "))]));
            }
            if !files.is_empty() {
                then(app, ctx, files);
            }
        });
    }

    /// Stops the conversions: none of their files is used.
    pub fn cancel_office_imports(&mut self) {
        for import in self.office_importing.drain(..) {
            import.progress.cancel();
        }
        notices::end_progress(self, ProgressKey::OfficeImport);
        self.notify_tr("The files were not converted: it was cancelled");
    }

    fn post_office_import_progress(&mut self) {
        let Some(import) = self.office_importing.first() else { return };
        let (done, total) = import.progress.read();
        let name = import.names.get(done).or(import.names.last()).cloned().unwrap_or_default();
        let label = crate::i18n::fmt(tl!("Making a PDF of {name}…"), &[("name", &name)]);
        let fraction = done as f32 / total.max(1) as f32;
        notices::set_progress(self, ProgressKey::OfficeImport, ProgressNotice { label, fraction, cancellable: true });
    }

    /// Shows progress, and uses the files whose PDFs are made.
    pub(crate) fn poll_office_imports(&mut self, ctx: &egui::Context) {
        // Without lanes the owner runs the job, one per pass.
        #[cfg(target_arch = "wasm32")]
        self.office_imports.run_inline(1);
        while let Some(finished) = self.office_imports.try_recv() {
            // A cancelled one is no longer listed.
            let Some(at) = self.office_importing.iter().position(|import| import.id == finished.key) else { continue };
            let import = self.office_importing.remove(at);
            if self.office_importing.is_empty() {
                notices::end_progress(self, ProgressKey::OfficeImport);
            } else {
                self.post_office_import_progress();
            }
            (import.then)(self, ctx, finished.result);
        }
        if self.office_importing.first().is_some_and(|import| import.progress.take_change().is_some()) {
            self.post_office_import_progress();
        }
    }
}

#[cfg(test)]
#[cfg(not(target_arch = "wasm32"))]
mod tests {
    use super::*;
    use crate::FilePurpose;
    use craft::host::{AppInfo, Host, ManualJobs};
    use pdfcraft_engine::EditError;

    /// Stands in for LibreOffice: a page with the file's name, or an error for one called "bad".
    fn converter(name: &str, _: &Arc<Vec<u8>>) -> Result<Arc<Vec<u8>>, EditError> {
        if name.starts_with("bad") {
            return Err(EditError::Source(format!("{name}: it is damaged")));
        }
        pdfcraft_engine::Session::new().create_from_text(name, &format!("made of {name}"))
    }

    fn app() -> (PdfCraftApp, Arc<ManualJobs>, egui::Context) {
        let jobs = Arc::new(ManualJobs::new());
        let info = AppInfo { id: "test", name: "Test", version: "1" };
        let mut app = PdfCraftApp::for_unit_tests_on(Arc::new(Host::builder(info).jobs(jobs.clone()).build()));
        app.office_converter = converter;
        (app, jobs, egui::Context::default())
    }

    fn word(name: &str) -> (String, Vec<u8>) {
        (name.into(), b"PK\x03\x04 a document".to_vec())
    }

    fn finish(app: &mut PdfCraftApp, jobs: &ManualJobs, ctx: &egui::Context) {
        while jobs.run_all() > 0 {}
        app.poll_office_imports(ctx);
        assert!(app.office_importing.is_empty());
    }

    fn open(app: &mut PdfCraftApp) {
        let pdf = app.session.create_from_text("open", "the open document").unwrap();
        app.open_created("open.pdf", pdf, "made");
    }

    #[test]
    fn pages_of_a_word_file_are_inserted_in_their_place_among_the_others() {
        let (mut app, jobs, ctx) = app();
        open(&mut app);
        app.use_files(&ctx, FilePurpose::InsertPages, vec![("a.txt".into(), b"first".to_vec()), word("letter.docx"), word("bad.xlsx")]);
        let id = app.active_ids().unwrap().1;
        assert_eq!(app.session.get(id).unwrap().info.pages.len(), 1, "nothing goes in before all of it is ready");
        finish(&mut app, &jobs, &ctx);
        assert_eq!(app.session.get(id).unwrap().info.pages.len(), 3, "the damaged one is left out");
    }

    /// The document was edited while the file was converted, so the place chosen may be another one now.
    #[test]
    fn an_edited_document_gets_no_pages() {
        let (mut app, jobs, ctx) = app();
        open(&mut app);
        app.use_files(&ctx, FilePurpose::InsertPages, vec![word("letter.docx")]);
        assert!(app.apply_edit(&ctx, pdfcraft_engine::Edit::RotatePages { pages: vec![0], degrees: 90 }));
        finish(&mut app, &jobs, &ctx);
        let id = app.active_ids().unwrap().1;
        assert_eq!(app.session.get(id).unwrap().info.pages.len(), 1);
    }

    #[test]
    fn combine_lists_word_files_in_order_and_says_why_one_cannot_be_read() {
        let (mut app, jobs, ctx) = app();
        let twice = [word("letter.docx"), word("bad.pptx"), ("a.txt".into(), b"text".to_vec()), word("letter.docx")];
        app.use_files(&ctx, FilePurpose::Combine, twice.to_vec());
        assert!(app.combine_draft.is_empty() && app.combine_tab.open);
        finish(&mut app, &jobs, &ctx);
        let listed: Vec<(&str, usize)> = app.combine_draft.iter().map(|f| (f.name.as_str(), f.pages)).collect();
        assert_eq!(listed, [("letter.docx", 1), ("bad.pptx", 0), ("a.txt", 1), ("letter.docx", 1)]);
        assert!(app.combine_draft[1].problem.as_deref().is_some_and(|why| why.contains("damaged") && !why.contains("bad.pptx")));
        assert_eq!(&*app.combine_tab.duplicate_warnings(&app.combine_draft), &[true, false, false, true], "the same file added twice");
    }

    #[test]
    fn a_cancelled_conversion_changes_nothing() {
        let (mut app, jobs, ctx) = app();
        app.use_files(&ctx, FilePurpose::CreateMultiple, vec![word("one.docx"), word("two.odt")]);
        app.cancel_office_imports();
        finish(&mut app, &jobs, &ctx);
        assert!(app.views.is_empty());
        app.use_files(&ctx, FilePurpose::CreateMultiple, vec![word("one.docx"), word("two.odt")]);
        finish(&mut app, &jobs, &ctx);
        assert_eq!(app.session.get(app.active_ids().unwrap().1).unwrap().info.pages.len(), 2);
    }
}
