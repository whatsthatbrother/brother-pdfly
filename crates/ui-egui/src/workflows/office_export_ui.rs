//! Export a PDF ▸ Word, Excel, PowerPoint, HTML, RTF and Markdown: the options dialog and the export, which runs in the
//! background because scans among the pages are read first ([`pdfcraft_engine::office_export`]).

use std::path::PathBuf;
use std::sync::Arc;

use craft::host::{PickRequest, WriteIntent};
use craft::pages::PageRange;
use craft::pages::ui::{PageRangeChoices, PageRangeOptions};
use craft::ui::dialog::{DialogResult, dialog_id};
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use pdfcraft_engine::DocId;
use pdfcraft_engine::compare::{OfficeExport, OfficeFormat};
use pdfcraft_engine::ocr::{OcrSettings, OutputMode};
use pdfcraft_engine::office_export::{OfficeJob, OfficeOptions};

use super::job_count::JobCount;
use crate::PdfCraftApp;
use crate::notices::{self, ProgressKey, ProgressNotice};

const DIALOG_KEY: &str = "export.options";

/// The formats, in the order of the menu.
const FORMATS: [OfficeFormat; 6] =
    [OfficeFormat::Docx, OfficeFormat::Xlsx, OfficeFormat::Pptx, OfficeFormat::Html, OfficeFormat::Rtf, OfficeFormat::Markdown];

fn format_name(format: OfficeFormat) -> &'static str {
    match format {
        OfficeFormat::Docx => "Word (.docx)",
        OfficeFormat::Xlsx => "Excel (.xlsx)",
        OfficeFormat::Pptx => "PowerPoint (.pptx)",
        OfficeFormat::Html | OfficeFormat::HtmlSimple => "HTML (.html)",
        OfficeFormat::Rtf => "RTF (.rtf)",
        OfficeFormat::Markdown => "Markdown (.md)",
    }
}

/// The choices kept between exports. The pages are chosen anew each time, since they are one document's.
#[derive(Clone, Debug, PartialEq)]
pub struct OfficeExportDraft {
    pub format: OfficeFormat,
    pub pictures: bool,
    pub recognize: bool,
}

impl Default for OfficeExportDraft {
    fn default() -> Self {
        Self { format: OfficeFormat::Docx, pictures: true, recognize: true }
    }
}

impl OfficeExportDraft {
    pub fn to_pref(&self) -> serde_json::Value {
        serde_json::json!({ "format": self.format.extension(), "pictures": self.pictures, "recognize": self.recognize })
    }

    /// Restores from the preferences; unknown or malformed values keep the defaults.
    pub fn apply_pref(&mut self, v: &serde_json::Value) {
        self.format = v["format"].as_str().and_then(OfficeFormat::from_extension).unwrap_or(self.format);
        self.pictures = v["pictures"].as_bool().unwrap_or(self.pictures);
        self.recognize = v["recognize"].as_bool().unwrap_or(self.recognize);
    }
}

/// A running export: where it goes, and the count its job and the progress card share.
pub struct OfficeExportRun {
    pub progress: Arc<JobCount>,
    path: PathBuf,
    /// The scanned pages it reads first.
    scans: Vec<usize>,
}

/// The exports in the background, each answering with the file or why there is none.
pub(crate) type OfficeExportJobs = craft::host::queue::JobQueue<DocId, Result<OfficeExport, String>>;

fn build_dialog<'a>(_: &'a mut DialogFields, count: usize, current: usize, languages: &[(&'static str, &'static str)]) -> ParamDialog<'a> {
    let formats = FORMATS.iter().map(|f| (f.extension().to_string(), format_name(*f).into())).collect();
    let languages = languages.iter().map(|(code, name)| ((*code).to_string(), tl!(*name).into())).collect();
    let with_pictures: Vec<&str> = FORMATS.iter().filter(|f| **f != OfficeFormat::Xlsx).map(|f| f.extension()).collect();
    let params = vec![
        Param::new("format", tl!("Format"), ParamKind::choice(formats, None)),
        Param::section(tl!("Pages")),
        PageRangeOptions::param("pages", tl!("Pages"), count, current, PageRangeChoices::CurrentFromTo),
        Param::section(tl!("Content")),
        Param::new("pictures", tl!("Include pictures"), ParamKind::bool(true)).visible_when_in("format", with_pictures),
        Param::new("recognize", tl!("Recognize text on scanned pages"), ParamKind::bool(true))
            .tooltip(tl!("Reads scanned pages first, so they are exported as text and not as a picture. The PDF does not change.")),
        Param::new("language", tl!("Language of the scans"), ParamKind::choice(languages, None)).visible_when("recognize", true),
    ];
    ParamDialog::new(DIALOG_KEY, tl!("Export with Options"), params).ok_label(tl!("Export…").into())
}

/// What a finished export says: where it went, and what is not in it.
fn summary(path: &std::path::Path, export: &OfficeExport, scans: &[usize]) -> String {
    let path = path.display().to_string();
    let mut said = if export.truncated_pages.is_empty() {
        crate::i18n::fmt(tl!("Exported to {path}"), &[("path", &path)])
    } else {
        let pages = pdfcraft_engine::page_runs(&export.truncated_pages);
        crate::i18n::fmt(
            tl!("Exported to {path}, without some of the content of page {pages}: it is nested too deep, or its pictures are too large."),
            &[("path", &path), ("pages", &pages)],
        )
    };
    let read = scans.len().saturating_sub(export.unread_scans.len() + export.textless_scans.len());
    if read > 0 {
        said.push('\n');
        said.push_str(&crate::i18n::trn(
            crate::i18n::current(),
            read as u64,
            "The text of {n} scanned page was recognized; check it for mistakes. Pictures on it may be missing.",
            "The text of {n} scanned pages was recognized; check it for mistakes. Pictures on them may be missing.",
        ));
    }
    if !export.textless_scans.is_empty() {
        said.push('\n');
        said.push_str(&crate::i18n::fmt(
            tl!("No text was found on scanned page {pages}."),
            &[("pages", &pdfcraft_engine::page_runs(&export.textless_scans))],
        ));
    }
    if !export.unread_scans.is_empty() {
        said.push('\n');
        // The reason is the engine's own sentence, in English.
        said.push_str(&crate::i18n::fmt(
            tl!("The text of scanned page {pages} could not be read, so it is missing: {why}"),
            &[("pages", &pdfcraft_engine::page_runs(&export.unread_scans)), ("why", export.unread_reason.as_deref().unwrap_or_default())],
        ));
    }
    said
}

impl PdfCraftApp {
    /// File ▸ Export ▸ Export with options.
    pub fn open_export_options(&mut self, ctx: &egui::Context) {
        let Some((vi, id)) = self.active_ids() else { return };
        if !self.may_copy(id) {
            return;
        }
        let count = self.session.get(id).map_or(1, |d| d.info.pages.len().max(1));
        let current = self.views.get(vi).map_or(0, |v| v.current());
        let draft = &self.office_export_draft;
        let languages = pdfcraft_engine::ocr::document_languages(self.ocr_draft.engine);
        let fields = DialogFields::from_pairs([
            ("format", draft.format.extension().into()),
            ("pages", PageRangeOptions::field_value(&PageRange::default())),
            ("pictures", draft.pictures.into()),
            ("recognize", draft.recognize.into()),
            ("language", self.ocr_draft.language.clone().into()),
        ]);
        self.dialogs.open(HostedParamDialog::new(ctx, DIALOG_KEY, fields, move |fields| build_dialog(fields, count, current, &languages)));
    }

    /// Once per frame: takes the dialog's answer, remembers it and asks where to.
    pub(crate) fn export_options_pass(&mut self, ctx: &egui::Context) {
        let Some(DialogResult::Ok(answer)) = self.dialogs.take_by_id::<HostedParamDialog>(dialog_id(DIALOG_KEY)) else { return };
        let fields = &answer.fields;
        let draft = &mut self.office_export_draft;
        draft.format = fields.text("format").and_then(OfficeFormat::from_extension).unwrap_or(draft.format);
        draft.pictures = fields.bool("pictures").unwrap_or(draft.pictures);
        draft.recognize = fields.bool("recognize").unwrap_or(draft.recognize);
        let format = draft.format;
        if let Some(language) = fields.text("language").filter(|l| !l.is_empty()) {
            self.ocr_draft.language = language.to_string();
        }
        let Some((vi, id)) = self.active_ids() else { return };
        let count = self.session.get(id).map_or(0, |d| d.info.pages.len());
        let current = self.views.get(vi).map_or(0, |v| v.current());
        let pages = PageRangeOptions::value(fields, "pages").unwrap_or_default().pages(count, current, &[]);
        // The engine reads an empty list as every page.
        if pages.is_empty() {
            self.notify_tr("There are no pages in that range");
            return;
        }
        self.export_office_pages(ctx, format, pages);
    }

    /// Export a PDF ▸ Word, Excel, PowerPoint, HTML, RTF or Markdown, all pages: ask where, then write.
    pub fn export_office_dialog(&mut self, ctx: &egui::Context, format: OfficeFormat) {
        self.export_office_pages(ctx, format, Vec::new());
    }

    fn export_office_pages(&mut self, ctx: &egui::Context, format: OfficeFormat, pages: Vec<usize>) {
        let Some((_, id)) = self.active_ids() else { return };
        if self.office_export_run.is_some() {
            self.notify_tr("An export is already running");
            return;
        }
        // What's typed in a form field or open text box is part of the document (#166).
        if !self.commit_typing_in(ctx, id) || !self.may_copy(id) {
            return;
        }
        let ocr = OcrSettings { output_mode: OutputMode::Searchable, skip_text_pages: false, ..self.ocr_draft.settings() };
        let draft = &self.office_export_draft;
        let options = OfficeOptions { format, pages, pictures: draft.pictures, recognize: draft.recognize, ocr };
        let Some(job) = self.session.office_job(id, options) else { return };
        let Some(doc) = self.session.get(id) else { return };
        let stem = doc.name.trim_end_matches(".pdf").trim_end_matches(".PDF").to_string();
        let ext = format.extension();
        let doc_path = doc.path.as_deref().map(PathBuf::from);
        let fallback = self.host.files().last_folder("export.office");
        let mut request =
            PickRequest::save("export.office").title(tl!("Export")).filter(ext.to_uppercase(), &[ext]).file_name(format!("{stem}.{ext}"));
        if let Some(folder) = crate::export_ui::export_start_folder(doc_path.as_deref(), &self.export_folders, fallback.as_deref()) {
            request = request.directory(folder);
        }
        self.pick_file(request, None, move |app, _, picked| {
            let Some(path) = picked.first_path() else { return };
            if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                app.remember_export_folder_of(id, doc_path, dir.to_path_buf());
            }
            app.start_office_export(id, job, path);
        });
    }

    fn start_office_export(&mut self, id: DocId, job: OfficeJob, path: PathBuf) {
        // A second picker can have been answered meanwhile.
        if self.office_export_run.is_some() {
            self.notify_tr("An export is already running");
            return;
        }
        let progress = Arc::new(JobCount::default());
        let scans = job.scans().to_vec();
        progress.set(0, scans.len());
        let (count, wake) = (progress.clone(), self.wake.clone());
        self.office_exports.submit(id, Default::default(), move |_| {
            pdfcraft_engine::guard(|| {
                job.run(pdfcraft_engine::ocr::recognizers, |done, total| {
                    count.set(done, total);
                    wake.wake();
                    !count.cancelled()
                })
            })
            .unwrap_or_else(Err)
        });
        self.office_export_run = Some(OfficeExportRun { progress, path, scans });
        self.post_office_export_progress();
    }

    /// Stops the running export; no file is written.
    pub fn cancel_office_export(&mut self) {
        let Some(run) = &self.office_export_run else { return };
        run.progress.cancel();
        self.post_office_export_progress();
    }

    fn post_office_export_progress(&mut self) {
        let Some(run) = &self.office_export_run else { return };
        let (done, total) = run.progress.read();
        let cancelling = run.progress.cancelled();
        let label = if cancelling {
            tl!("Cancelling…").to_string()
        } else if done < total {
            crate::i18n::fmt(tl!("Recognizing text… page {d} of {t}"), &[("d", &(done + 1).to_string()), ("t", &total.to_string())])
        } else {
            tl!("Writing the file…").to_string()
        };
        // Reading the scans is the long part of the work.
        let fraction = done as f32 / (total + 1) as f32;
        // Only the reading of scans can be stopped.
        notices::set_progress(self, ProgressKey::OfficeExport, ProgressNotice { label, fraction, cancellable: !cancelling && done < total });
    }

    /// Shows progress, and writes the file once it is made.
    pub(crate) fn poll_office_export(&mut self) {
        // Without lanes the owner runs the job, one per pass.
        #[cfg(target_arch = "wasm32")]
        self.office_exports.run_inline(1);
        let Some(run) = self.office_export_run.as_ref() else { return };
        let progress = run.progress.clone();
        let Some(finished) = self.office_exports.try_recv() else {
            if progress.take_change().is_some() {
                self.post_office_export_progress();
            }
            return;
        };
        notices::end_progress(self, ProgressKey::OfficeExport);
        let Some(run) = self.office_export_run.take() else { return };
        match finished.result {
            Ok(_) | Err(_) if progress.cancelled() => self.notify_tr("The export was cancelled"),
            Ok(export) => match self.host.files().write(&run.path, &export.bytes, WriteIntent::SaveAs) {
                Ok(_) => self.notify(summary(&run.path, &export, &run.scans)),
                Err(e) => self.notify_fmt("Couldn't write {name}: {e}", &[("name", &run.path.display().to_string()), ("e", &e.to_string())]),
            },
            Err(why) => self.notify_fmt("Export failed: {e}", &[("e", &why)]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page nobody could read is said, and so is that recognized text needs a look.
    #[test]
    fn the_summary_says_what_was_read_and_what_is_missing() {
        let path = std::path::Path::new("out.docx");
        let plain = summary(path, &OfficeExport::default(), &[]);
        assert!(plain.contains("out.docx") && plain.lines().count() == 1, "{plain}");
        let export = OfficeExport { unread_scans: vec![4], unread_reason: Some("no engine".into()), ..OfficeExport::default() };
        let said = summary(path, &export, &[1, 4]);
        let photo = OfficeExport { textless_scans: vec![2], ..OfficeExport::default() };
        let of_photo = summary(path, &photo, &[2]);
        assert!(of_photo.contains("No text was found on scanned page 3") && !of_photo.contains("recognized"), "{of_photo}");
        assert!(said.contains("1 scanned page") && said.contains("page 5") && said.contains("no engine"), "{said}");
    }

    #[test]
    fn the_choices_are_kept_and_broken_ones_ignored() {
        let kept = OfficeExportDraft { format: OfficeFormat::Rtf, pictures: false, recognize: false };
        let mut read = OfficeExportDraft::default();
        read.apply_pref(&kept.to_pref());
        assert_eq!(read, kept);
        read.apply_pref(&serde_json::json!({ "format": "exe", "pictures": 3 }));
        assert_eq!(read, kept);
    }
}
