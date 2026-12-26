//! The document's text read from its tags, in their order: what a screen reader says (#8007).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use pdfcraft_model::Page;

use crate::alt;

/// Entries of the structure tree read, and the levels followed, in one document.
const MAX_VISITS: usize = 1_000_000;
const MAX_DEPTH: usize = 512;
/// Bytes of text gathered. Many tags may name one large string.
const MAX_TEXT: usize = 256 << 20;

/// [`tagged_text`]'s answer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaggedText {
    pub text: String,
    /// Marked content that a tag names but that can't be found, and annotations, which hold no text.
    pub unread: usize,
    /// The tree or its text was too large to read whole.
    pub cut: bool,
}

/// What is left to do, last first.
enum Step {
    Item {
        item: Arc<Object>,
        page: Option<ObjRef>,
        depth: usize,
    },
    /// The end of a tag that began at `start` of the text.
    Close {
        start: usize,
        alt: Option<String>,
        block: bool,
        cell: bool,
    },
}

struct Reader<'a> {
    doc: &'a Document,
    role_map: Dict,
    pages: &'a [Page],
    page_index: HashMap<ObjRef, usize>,
    /// What each mark of a page's content, or of a form on it, shows: read once.
    texts: HashMap<(usize, Option<ObjRef>), HashMap<i64, String>>,
    streams: HashMap<usize, HashSet<ObjRef>>,
    out: TaggedText,
    /// The page the text last came from.
    last_page: Option<usize>,
    /// Table cells open around what is read.
    cells: usize,
    /// Whether a line end, or in a cell a space, is due before the next text.
    due: Option<char>,
}

/// The text of every tag in tag order. `None` when the document has no tags.
///
/// `/ActualText` stands for what its tag holds, and `/Alt` for a figure, formula or form field, and for a
/// tag that shows no text. Paragraphs, headings, list items and rows start lines; the cells of a row are
/// separated by tabs. Artifacts and content in no tag are left out.
pub fn tagged_text(doc: &Document) -> Option<TaggedText> {
    let root = alt::tree_root(doc)?;
    let pages = pdfcraft_model::pages(doc);
    let mut reader = Reader {
        doc,
        role_map: root.get(b"RoleMap").map(|o| doc.resolve(o)).as_deref().and_then(Object::as_dict).cloned().unwrap_or_default(),
        page_index: pages.iter().enumerate().map(|(i, p)| (p.obj, i)).collect(),
        pages: &pages,
        texts: HashMap::new(),
        streams: HashMap::new(),
        out: TaggedText::default(),
        last_page: None,
        cells: 0,
        due: None,
    };
    if let Some(kids) = root.get(b"K") {
        reader.read(kids);
    }
    let mut out = reader.out;
    out.text.truncate(out.text.trim_end().len());
    if !out.text.is_empty() {
        out.text.push('\n');
    }
    Some(out)
}

/// Whether a tag of the standard type `kind` starts and ends a line.
fn is_block(kind: &[u8]) -> bool {
    let heading = kind.strip_prefix(b"H").is_some_and(|n| n.iter().all(u8::is_ascii_digit));
    heading
        || matches!(
            kind,
            b"Document"
                | b"DocumentFragment"
                | b"Part"
                | b"Art"
                | b"Sect"
                | b"Div"
                | b"Aside"
                | b"BlockQuote"
                | b"Caption"
                | b"TOC"
                | b"TOCI"
                | b"Index"
                | b"P"
                | b"Title"
                | b"L"
                | b"LI"
                | b"Table"
                | b"THead"
                | b"TBody"
                | b"TFoot"
                | b"TR"
                | b"FENote"
                | b"Figure"
        )
}

impl Reader<'_> {
    fn name(&self, d: &Dict, key: &[u8]) -> Option<Vec<u8>> {
        d.get(key).map(|o| self.doc.resolve(o)).as_deref().and_then(Object::as_name).map(<[u8]>::to_vec)
    }

    fn string(&self, d: &Dict, key: &[u8]) -> Option<String> {
        d.get(key).map(|o| self.doc.resolve(o)).as_deref().and_then(Object::as_string).map(PdfString::to_text)
    }

    fn read(&mut self, kids: &Object) {
        let mut seen = HashSet::new();
        let mut visits = MAX_VISITS;
        let mut stack = vec![Step::Item { item: Arc::new(kids.clone()), page: None, depth: 0 }];
        while let Some(step) = stack.pop() {
            let (item, page, depth) = match step {
                Step::Item { item, page, depth } => (item, page, depth),
                Step::Close { start, alt, block, cell } => {
                    if let Some(alt) = alt.filter(|_| self.out.text.len() == start) {
                        self.say(&alt);
                    }
                    self.cells -= usize::from(cell);
                    if block {
                        self.due_break();
                    }
                    continue;
                }
            };
            visits -= 1;
            if visits == 0 || depth > MAX_DEPTH || self.out.text.len() > MAX_TEXT {
                self.out.cut = true;
                return;
            }
            match &*item {
                Object::Ref(r) if seen.insert(*r) => stack.push(Step::Item { item: self.doc.get(*r), page, depth: depth + 1 }),
                Object::Array(items) => {
                    if items.len() > visits {
                        self.out.cut = true;
                        return;
                    }
                    stack.extend(items.iter().rev().map(|i| Step::Item { item: Arc::new(i.clone()), page, depth: depth + 1 }));
                }
                Object::Int(mcid) => self.mark(page, None, *mcid),
                Object::Dict(d) => match self.name(d, b"Type").as_deref() {
                    Some(b"MCR") => match d.get(b"MCID").map(|m| self.doc.resolve(m)).and_then(|m| m.as_int()) {
                        Some(mcid) => self.mark(alt::mcr_page(d, page), alt::mcr_stm(d), mcid),
                        None => self.out.unread += 1,
                    },
                    Some(b"OBJR") => self.out.unread += 1,
                    _ => self.tag(d, page, depth, &mut stack),
                },
                _ => {}
            }
        }
    }

    /// Starts a tag: its line, its own words where it states them, else its kids.
    fn tag(&mut self, d: &Dict, page: Option<ObjRef>, depth: usize, stack: &mut Vec<Step>) {
        let Some(kind) = self.name(d, b"S") else { return };
        let kind = alt::standard(self.doc, &self.role_map, &kind);
        let page = match d.get(b"Pg") {
            Some(Object::Ref(r)) => Some(*r),
            _ => page,
        };
        let cell = matches!(&kind[..], b"TD" | b"TH");
        let block = is_block(&kind);
        if cell {
            self.start_cell();
        } else if block {
            self.due_break();
        } else if &kind[..] == b"LBody" {
            self.due.get_or_insert(' ');
        }
        self.cells += usize::from(cell);
        let start = self.out.text.len();
        let alt = self.string(d, b"Alt").filter(|t| !t.trim().is_empty());
        let says = match self.string(d, b"ActualText") {
            Some(text) => Some(text),
            None => alt.clone().filter(|_| matches!(&kind[..], b"Figure" | b"Formula" | b"Form")),
        };
        if let Some(text) = says {
            self.say(&text);
            stack.push(Step::Close { start: usize::MAX, alt: None, block, cell });
            return;
        }
        stack.push(Step::Close { start, alt, block, cell });
        if let Some(kids) = d.get(b"K") {
            stack.push(Step::Item { item: Arc::new(kids.clone()), page, depth: depth + 1 });
        }
    }

    /// The next text starts a line, or in a cell, which stays on its row's line, a word.
    fn due_break(&mut self) {
        if self.cells == 0 {
            self.due = Some('\n');
        } else {
            self.due.get_or_insert(' ');
        }
    }

    fn start_cell(&mut self) {
        // The row's first cell follows the line end the row asked for.
        if self.cells == 0 && self.due != Some('\n') && !self.out.text.is_empty() {
            self.out.text.push('\t');
            self.due = None;
        }
    }

    fn say(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let ends = self.out.text.chars().next_back();
        match self.due.take() {
            Some('\n') if !self.out.text.is_empty() => {
                self.out.text.truncate(self.out.text.trim_end_matches([' ', '\n']).len());
                self.out.text.push('\n');
            }
            Some(' ') if ends.is_some_and(|c| !c.is_whitespace()) => self.out.text.push(' '),
            _ => {}
        }
        if self.cells > 0 {
            // A row is one line, and its tabs separate cells.
            self.out.text.extend(text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }));
        } else {
            self.out.text.push_str(text);
        }
    }

    /// What the mark `mcid` shows on `page`, or in the form `stm` names.
    fn mark(&mut self, page: Option<ObjRef>, stm: Option<ObjRef>, mcid: i64) {
        let doc = self.doc;
        let index = page.and_then(|p| self.page_index.get(&p).copied());
        let dict = index.and_then(|i| self.pages.get(i)).map(|p| &p.dict);
        let form = match (stm, index) {
            _ if alt::stm_unreadable(stm) => {
                self.out.unread += 1;
                return;
            }
            (Some(_), Some(i)) => alt::content_stream(stm, self.streams.entry(i).or_insert_with(|| alt::page_streams(doc, dict))),
            (stm, _) => stm,
        };
        let known = match form {
            Some(f) => alt::is_form(doc, f, self.pages),
            None => index.is_some(),
        };
        if !known {
            self.out.unread += 1;
            return;
        }
        let texts = self.texts.entry((index.unwrap_or(usize::MAX), form)).or_insert_with(|| match form {
            Some(f) => crate::headings::form_mcid_texts(doc, f, dict),
            None => dict.map(|d| crate::headings::mcid_texts(doc, d)).unwrap_or_default(),
        });
        let Some(text) = texts.get(&mcid).cloned() else { return };
        // A paragraph that goes on over the page goes on with a new word.
        if self.last_page != index && self.due.is_none() {
            self.due = Some(' ');
        }
        self.last_page = index;
        self.say(&text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PDF of `objs` numbered from 1, the first the catalog.
    fn document(objs: &[&str]) -> Document {
        let mut out = b"%PDF-1.7\n".to_vec();
        let mut at = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            at.push(out.len());
            out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
        for o in at {
            out.extend(format!("{o:010} 00000 n \n").bytes());
        }
        out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).bytes());
        Document::open(Arc::new(out)).unwrap()
    }

    fn page(marks: &[&str], tags: &str) -> Document {
        let content: String =
            marks.iter().enumerate().map(|(i, t)| format!("/P << /MCID {i} >> BDC BT /F1 10 Tf 20 {} Td ({t}) Tj ET EMC\n", 280 - 20 * i)).collect();
        document(&[
            "<< /Type /Catalog /Pages 2 0 R /MarkInfo << /Marked true >> /StructTreeRoot 6 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
            &format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>",
            &format!("<< /Type /StructTreeRoot /RoleMap << /Headline /H1 >> /K << /S /Document /Pg 3 0 R /K [{tags}] >> >>"),
        ])
    }

    #[test]
    fn text_follows_the_tags_not_the_page() {
        let doc = page(
            &["second", "Title", "ignored", "name", "age", "Ada", "36", "one", "item"],
            "<< /S /Headline /K 1 >> << /S /P /K [0 << /S /Span /ActualText (half) /K 2 >>] >> \
             << /S /Table /K [<< /S /TR /K [<< /S /TH /K 3 >> << /S /TH /K 4 >>] >> << /S /TR /K [<< /S /TD /K << /S /P /K 5 >> >> << /S /TD /K 6 >>] >>] >> \
             << /S /L /K << /S /LI /K [<< /S /Lbl /K 7 >> << /S /LBody /K 8 >>] >> >> << /S /Figure /Alt (A red kite) >>",
        );
        let got = tagged_text(&doc).unwrap();
        assert_eq!(got.text, "Title\nsecondhalf\nname\tage\nAda\t36\none item\nA red kite\n");
        assert_eq!((got.unread, got.cut), (0, false));
    }

    /// A row's box covers its cells and nothing else of the table (#7070).
    #[test]
    fn a_tags_box_covers_what_the_tags_in_it_hold() {
        let content =
            "/P << /MCID 0 >> BDC 10 200 50 20 re f EMC /P << /MCID 1 >> BDC 100 210 40 30 re f EMC /P << /MCID 2 >> BDC 10 10 20 20 re f EMC";
        let doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 5 0 R >>",
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 300] /Contents 4 0 R >>",
            &format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
            "<< /Type /StructTreeRoot /K 6 0 R >>",
            "<< /S /Table /P 5 0 R /Pg 3 0 R /K [7 0 R << /S /TR /K 2 >>] >>",
            "<< /S /TR /P 6 0 R /K [<< /S /TD /K 0 >> << /S /TD /K 1 >>] >>",
            "<< /S /TR /P 6 0 R /K 9 >>",
        ]);
        assert_eq!(crate::tag_boxes(&doc, ObjRef::new(7, 0)), [(0, [10.0, 200.0, 140.0, 240.0])]);
        assert_eq!(crate::tag_boxes(&doc, ObjRef::new(6, 0)), [(0, [10.0, 10.0, 140.0, 240.0])]);
        assert_eq!(crate::tag_boxes(&doc, ObjRef::new(8, 0)), [], "a mark that isn't on the page");
    }

    #[test]
    fn a_document_without_tags_has_no_tagged_text_and_loops_end() {
        assert_eq!(tagged_text(&document(&["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [] /Count 0 >>"])), None);
        let doc = document(&[
            "<< /Type /Catalog /Pages 2 0 R /StructTreeRoot 3 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
            "<< /Type /StructTreeRoot /K 4 0 R >>",
            "<< /S /P /Alt (once) /K [4 0 R 4 0 R 7 << /Type /OBJR /Obj 2 0 R >>] >>",
        ]);
        assert_eq!(tagged_text(&doc).unwrap(), TaggedText { text: "once\n".into(), unread: 2, cut: false });
    }
}
