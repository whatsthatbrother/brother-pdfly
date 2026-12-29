//! Export to Word, Excel, PowerPoint, HTML, RTF and Markdown as the person set it: which pages, with or without their
//! pictures, and scans read first, so that a page that is only a picture of text gives its text.
//!
//! Reading takes time, so the export is a job on a copy of the document, which stays as it is.

use std::sync::Arc;

use pdfcraft_render::PageInfo;

use crate::compare::{OfficeExport, OfficeFormat};
use crate::ocr::{EngineChoice, OcrSettings, Recognizers};
use crate::{DocId, Document, Session};

/// What to export, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct OfficeOptions {
    pub format: OfficeFormat,
    /// The pages (0-based), in the document's order; none means all.
    pub pages: Vec<usize>,
    /// Keep pictures, in the formats that hold them.
    pub pictures: bool,
    /// Read the text of scanned pages first.
    pub recognize: bool,
    pub ocr: OcrSettings,
}

impl OfficeOptions {
    /// The whole document with its pictures, its scans read in the language `ocr` names.
    pub fn new(format: OfficeFormat) -> Self {
        Self { format, pages: Vec::new(), pictures: true, recognize: true, ocr: OcrSettings::default() }
    }
}

/// An export that runs on its own, with what it needs of the document.
pub struct OfficeJob {
    name: String,
    bytes: Arc<Vec<u8>>,
    password: Option<String>,
    options: OfficeOptions,
    /// The scanned pages without text among those to export.
    scans: Vec<usize>,
}

impl Document {
    /// The pages of `chosen` (empty: all) with their numbers.
    pub(crate) fn chosen_pages(&self, chosen: &[usize]) -> Vec<(usize, &PageInfo)> {
        let wanted: std::collections::HashSet<usize> = chosen.iter().copied().collect();
        self.info.pages.iter().enumerate().filter(|(i, _)| wanted.is_empty() || wanted.contains(i)).collect()
    }

    /// Of `chosen` (empty: all), the pages that are pictures of a page and have no text a reader could take.
    pub fn unread_scans(&self, chosen: &[usize]) -> Vec<usize> {
        let Some(cos) = self.editor.as_ref().map(|e| &e.cos) else { return Vec::new() };
        let unread = |(page, info): &(usize, &PageInfo)| {
            crate::scan_fields::is_scan(self, *page, info)
                && pdfcraft_edit::shown_pieces(cos, *page).is_ok_and(|(pieces, _)| !pieces.iter().any(|p| p.text.chars().any(char::is_alphanumeric)))
        };
        self.chosen_pages(chosen).iter().filter(|page| unread(page)).map(|(page, _)| *page).collect()
    }

    /// Whether the text of a page is only what was recognized on its scan, which stands unseen over the picture.
    pub(crate) fn is_read_scan(&self, page: usize) -> bool {
        let Some(cos) = self.editor.as_ref().map(|e| &e.cos) else { return false };
        let (pieces, _) = pdfcraft_edit::shown_pieces(cos, page).unwrap_or_default();
        let count =
            |hidden: bool| pieces.iter().filter(|p| p.hidden == hidden).map(|p| p.text.chars().filter(|c| !c.is_whitespace()).count()).sum::<usize>();
        let (hidden, seen) = (count(true), count(false));
        hidden >= SCAN_TEXT && seen * 10 <= hidden
    }
}

/// A scan with fewer letters read than this keeps its picture, which shows more than they say: a photo, a drawing, a
/// page that could hardly be read.
const SCAN_TEXT: usize = 40;

impl Session {
    /// The export of document `id` as `options` say.
    pub fn office_job(&self, id: DocId, options: OfficeOptions) -> Option<OfficeJob> {
        let doc = self.get(id)?;
        let scans = if options.recognize { doc.unread_scans(&options.pages) } else { Vec::new() };
        Some(OfficeJob { name: doc.name.clone(), bytes: doc.bytes.clone(), password: doc.password.clone(), options, scans })
    }
}

impl OfficeJob {
    /// The pages that have to be read first (0-based).
    pub fn scans(&self) -> &[usize] {
        &self.scans
    }

    /// The exported file. `recognizers` is asked for only when there are scans to read; where it has none, or the
    /// file allows no change, they are exported as they are and listed in [`OfficeExport::unread_scans`]. `progress` is
    /// told how many of the scans are read, and stops the export with an error when it says `false`.
    pub fn run(
        self,
        recognizers: impl Fn(&OcrSettings) -> Result<Recognizers, String>,
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<OfficeExport, String> {
        let mut session = Session::new();
        // Nothing the document's scripts would do on opening belongs in an export.
        session.set_javascript(false);
        let id = session.open(self.name, None, self.bytes, self.password.as_deref()).map_err(|e| e.to_string())?;
        let (mut why, mut unread, mut textless) = (None, Vec::new(), Vec::new());
        if !self.scans.is_empty() {
            let mut going = true;
            let read = read(&mut session, id, &self.scans, &self.options.ocr, recognizers, &mut |done, total| {
                going = going && progress(done, total);
                going
            });
            match read {
                Ok(pages) => {
                    let (skipped, none): (Vec<_>, Vec<_>) = pages.into_iter().partition(|(_, reason)| reason.is_some());
                    why = skipped.first().and_then(|(_, reason)| reason.clone());
                    unread = skipped.into_iter().map(|(page, _)| page).collect();
                    textless = none.into_iter().map(|(page, _)| page).collect();
                }
                Err(reason) => (why, unread) = (Some(reason), self.scans),
            }
            if !going {
                return Err("the export was cancelled".into());
            }
        }
        let doc = session.get(id).ok_or("the document could not be read")?;
        let mut out = doc.export_office_with(&self.options);
        out.textless_scans = textless;
        out.unread_scans = unread;
        out.unread_reason = why;
        Ok(out)
    }
}

/// Reads the text of `scans` into document `id`. The answer is the pages without any, with why for one that was
/// not read.
fn read(
    session: &mut Session,
    id: DocId,
    scans: &[usize],
    settings: &OcrSettings,
    recognizers: impl Fn(&OcrSettings) -> Result<Recognizers, String>,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> Result<Vec<(usize, Option<String>)>, String> {
    if let Some(why) = session.get(id).and_then(|d| d.read_only_reason.clone()) {
        return Err(why);
    }
    let job = session.ocr_job(id, scans, settings.clone()).ok_or("the document could not be read")?;
    // Tesseract reads where it is installed and the app's own models are not.
    let other = OcrSettings { engine: EngineChoice::Tesseract, ..settings.clone() };
    let recognizers = match recognizers(settings) {
        Err(why) if settings.engine == EngineChoice::Ocrs && settings.model.is_none() => recognizers(&other).map_err(|_| why)?,
        found => found?,
    };
    let mut found = job.run(&recognizers, progress);
    for page in &mut found {
        crate::ocr::even::even_out(&mut page.words);
    }
    session.apply_ocr(id, &found).map_err(|e| e.to_string())?;
    let without = |page: &usize| {
        let found = found.iter().find(|f| f.page == *page);
        let text = found.is_some_and(|f| f.words.iter().any(|w| w.text.chars().any(char::is_alphanumeric)));
        (!text).then(|| (*page, found.and_then(|f| f.skipped.clone())))
    };
    Ok(scans.iter().filter_map(without).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pdfcraft_ocr::{Line, OcrError, OcrImage, RecognizeOptions, Word};

    /// Reads every page as the same lines, whatever it shows; one that isn't square as a few letters.
    struct Reader;

    impl pdfcraft_ocr::Recognizer for Reader {
        fn id(&self) -> &'static str {
            "reader"
        }
        fn available(&self) -> bool {
            true
        }
        fn languages(&self) -> Vec<(String, String)> {
            vec![("en".into(), "English".into())]
        }
        fn recognize(&self, image: &OcrImage, _options: &RecognizeOptions) -> Result<Vec<Line>, OcrError> {
            let (w, h) = (image.width() as f32, image.height() as f32);
            let word = |text: &str, from: f32| Word::new(text, [w * from, h * 0.2, w * (from + 0.18), h * 0.24], "reader").with_confidence(95.0);
            let mut out = vec![Line { words: vec![word("Scanned", 0.1), word("words", 0.31)] }];
            if image.width() == image.height() {
                let more = |n: usize| {
                    let y = h * (0.3 + 0.1 * n as f32);
                    Word::new("understanding", [w * 0.1, y, w * 0.4, y + h * 0.04], "reader").with_confidence(95.0)
                };
                out.extend((0..4).map(|n| Line { words: vec![more(n)] }));
            }
            Ok(out)
        }
    }

    fn reader(_: &OcrSettings) -> Result<Recognizers, String> {
        Ok(Recognizers { primary: Arc::new(Reader), secondary: None })
    }

    /// Two pages: one of text, one a picture of a page.
    fn session() -> (Session, DocId) {
        scan_of(300)
    }

    fn scan_of(height: u32) -> (Session, DocId) {
        let pdf = pdfcraft_testkit::Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>")
            .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>")
            .stream("", b"BT /F1 12 Tf 20 200 Td (Typed words) Tj ET")
            .obj(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 {height}] /Contents 6 0 R /Resources << /XObject << /Im 7 0 R >> >> >>"))
            .stream("", format!("q 300 0 0 {height} 0 0 cm /Im Do Q").as_bytes())
            .stream("/Type /XObject /Subtype /Image /Width 2 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray ", [255, 200, 200, 255])
            .build();
        let mut s = Session::new();
        let id = s.open("scan.pdf", None, Arc::new(pdf), None).unwrap();
        (s, id)
    }

    fn text(export: &OfficeExport) -> String {
        String::from_utf8(export.bytes.clone()).unwrap()
    }

    /// The text of a scan is read before it is exported, its picture goes, and the document stays as it was.
    #[test]
    fn a_scan_is_read_on_its_way_out() {
        let (s, id) = session();
        let before = s.get(id).unwrap().bytes.clone();
        let job = s.office_job(id, OfficeOptions::new(OfficeFormat::HtmlSimple)).unwrap();
        assert_eq!(job.scans(), [1]);
        let mut seen = Vec::new();
        let export = job
            .run(reader, |done, total| {
                seen.push((done, total));
                true
            })
            .unwrap();
        let html = text(&export);
        assert!(html.contains("Typed words") && html.contains("Scanned words") && !html.contains("<img"), "{html}");
        assert!(export.unread_scans.is_empty() && seen.iter().all(|(_, total)| *total == 1), "{seen:?}");
        assert!(Arc::ptr_eq(&before, &s.get(id).unwrap().bytes));
    }

    /// Two words don't stand for a whole picture.
    #[test]
    fn a_scan_with_hardly_any_text_keeps_its_picture() {
        let (s, id) = scan_of(400);
        let export = s.office_job(id, OfficeOptions::new(OfficeFormat::HtmlSimple)).unwrap().run(reader, |_, _| true).unwrap();
        assert!(text(&export).contains("Scanned words") && text(&export).contains("<img"), "{}", text(&export));
    }

    /// Without an engine, or when it isn't wanted, the scan stays a picture, and the first is said.
    #[test]
    fn a_scan_nobody_reads_stays_a_picture() {
        let (s, id) = session();
        let job = s.office_job(id, OfficeOptions::new(OfficeFormat::HtmlSimple)).unwrap();
        let export = job.run(|_| Err("no engine".into()), |_, _| true).unwrap();
        assert!(text(&export).contains("<img"));
        assert_eq!((export.unread_scans, export.unread_reason.as_deref()), (vec![1], Some("no engine")));
        let options = OfficeOptions { recognize: false, pictures: false, ..OfficeOptions::new(OfficeFormat::HtmlSimple) };
        let export = s.office_job(id, options).unwrap().run(|_| Err("asked for".into()), |_, _| true).unwrap();
        assert!(export.unread_scans.is_empty() && !text(&export).contains("<img"));
        let job = s.office_job(id, OfficeOptions::new(OfficeFormat::HtmlSimple)).unwrap();
        assert!(job.run(reader, |_, _| false).unwrap_err().contains("cancelled"));
    }

    #[test]
    fn only_the_chosen_pages_are_exported() {
        let (s, id) = session();
        let options = OfficeOptions { pages: vec![0], ..OfficeOptions::new(OfficeFormat::Markdown) };
        let job = s.office_job(id, options).unwrap();
        assert!(job.scans().is_empty());
        assert_eq!(text(&job.run(reader, |_, _| true).unwrap()).trim(), "Typed words");
    }

    /// Web and mail addresses go along with their words; a script or a file on this computer does not.
    #[test]
    fn links_to_the_web_are_exported() {
        let link = |rect: &str, action: &str| format!("<< /Type /Annot /Subtype /Link /Rect [{rect}] /A << {action} >> >>");
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R /Annots [{} {} {}] /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
            link("18 195 100 215", "/S /URI /URI (https://example.com/a)"),
            link("18 145 100 165", "/S /JavaScript /JS (x = 1;)"),
            link("18 95 100 115", "/S /URI /URI (file:///etc/passwd)"),
        );
        let pdf = pdfcraft_testkit::Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj(&page)
            .stream("", b"BT /F1 12 Tf 20 200 Td (Our site) Tj 0 -50 Td (A script) Tj 0 -50 Td (A file) Tj ET")
            .build();
        let mut s = Session::new();
        let id = s.open("links.pdf", None, Arc::new(pdf), None).unwrap();
        let run = |format| text(&s.office_job(id, OfficeOptions::new(format)).unwrap().run(reader, |_, _| true).unwrap());
        assert_eq!(run(OfficeFormat::Markdown), "[Our site](https://example.com/a)\n\nA script\n\nA file\n");
        let html = run(OfficeFormat::Html);
        assert!(html.contains("<a href=\"https://example.com/a\">Our site</a>") && html.matches("href").count() == 1, "{html}");
    }
}
