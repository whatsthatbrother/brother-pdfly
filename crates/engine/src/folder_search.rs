//! Edit ▸ Search in a folder: a phrase in the text of every PDF of a folder, one file at a time.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use pdfcraft_render::{PageRenderer, PageText, RenderConfig, text::TextFilter};

use crate::guard;

/// The most files one search looks at, and how deep it goes into folders.
pub const MAX_SEARCHED_FILES: usize = 5_000;
const MAX_DEPTH: usize = 16;
/// The largest file it opens.
const MAX_FILE: u64 = 512 * 1024 * 1024;
/// The most matches it keeps of one file; the rest are counted.
const MAX_HITS: usize = 200;
/// Characters shown on each side of a match.
const CONTEXT: usize = 36;

/// What is searched for, by the find bar's rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FolderQuery {
    pub text: String,
    pub case_sensitive: bool,
    pub whole_words: bool,
}

/// One match, with the text around it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderHit {
    /// 0-based.
    pub page: usize,
    pub before: String,
    pub found: String,
    pub after: String,
}

/// What one file has.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileHits {
    pub hits: Vec<FolderHit>,
    /// How many matches there are, also those not kept in `hits`.
    pub count: usize,
    /// Pages whose text couldn't be read.
    pub failed_pages: usize,
}

/// The PDFs in `dir` and, with `inside`, in the folders in it, in natural order, without following links; and whether
/// there are more than are listed.
pub fn pdfs_in(dir: &Path, inside: bool) -> (Vec<PathBuf>, bool) {
    let mut found = Vec::new();
    let mut folders = vec![(dir.to_path_buf(), 0_usize)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            let path = entry.path();
            if kind.is_dir() {
                if inside && depth < MAX_DEPTH && !entry.file_name().to_string_lossy().starts_with('.') {
                    folders.push((path, depth + 1));
                }
            } else if kind.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")) {
                if found.len() >= MAX_SEARCHED_FILES {
                    return (sorted(found), true);
                }
                found.push(path);
            }
        }
    }
    (sorted(found), false)
}

fn sorted(mut files: Vec<PathBuf>) -> Vec<PathBuf> {
    files.sort_by(|a, b| craft_docpath::names::natural_cmp(&a.to_string_lossy(), &b.to_string_lossy()));
    files
}

/// The matches of `query` in the PDF at `path`. `stop` is asked before every page; a search it stops answers with what
/// it has. A file that can't be read, or needs a password, says why.
pub fn search_file(path: &Path, query: &FolderQuery, stop: &dyn Fn() -> bool) -> Result<FileHits, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err("the file is larger than 512 MB".into());
    }
    let bytes = Arc::new(std::fs::read(path).map_err(|e| e.to_string())?);
    search_pdf(bytes, query, stop)
}

/// [`search_file`] for a file's bytes.
pub fn search_pdf(bytes: Arc<Vec<u8>>, query: &FolderQuery, stop: &dyn Fn() -> bool) -> Result<FileHits, String> {
    if query.text.trim().is_empty() {
        return Err("type what to search for".into());
    }
    guard(|| {
        if matches!(pdfcraft_cos::Document::open_with_password(bytes.clone(), None), Err(pdfcraft_cos::CosError::NeedsPassword)) {
            return Err("the file needs a password".to_owned());
        }
        let mut renderer = PageRenderer::new(bytes, RenderConfig::default());
        let pages = renderer.page_count();
        if pages == 0 {
            return Err("the file can't be read as a PDF".to_owned());
        }
        let mut out = FileHits::default();
        for page in 0..pages {
            if stop() {
                break;
            }
            let Ok(text) = renderer.filtered_text(page, TextFilter::default()) else {
                out.failed_pages += 1;
                continue;
            };
            for range in text.find_opts(&query.text, query.case_sensitive, query.whole_words) {
                out.count += 1;
                if out.hits.len() < MAX_HITS {
                    out.hits.push(hit(&text, page, range));
                }
            }
        }
        Ok(out)
    })?
}

fn hit(text: &PageText, page: usize, range: std::ops::Range<usize>) -> FolderHit {
    let n = text.glyphs.len();
    let flat = |r: std::ops::Range<usize>| text.text_of(r.start.min(n)..r.end.min(n)).split_whitespace().collect::<Vec<_>>().join(" ");
    FolderHit {
        page,
        before: flat(range.start.saturating_sub(CONTEXT)..range.start),
        found: flat(range.clone()),
        after: flat(range.end..range.end.saturating_add(CONTEXT)),
    }
}
