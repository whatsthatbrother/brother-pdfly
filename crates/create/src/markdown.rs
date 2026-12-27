//! A Markdown file, or the text of a web page (`html.rs`), as a PDF: headings (which become bookmarks), paragraphs with bold, italic, code and links, lists
//! with check boxes, quotes, code blocks, rules and tables. Read with `pulldown-cmark` (CommonMark, and the tables,
//! strike-through and task lists of GitHub's). Pictures aren't read from the disk or the web: their description stands
//! in for them.

use pdfcraft_cos::{Dict, Document, ObjRef, Object, PdfString};
use pdfcraft_fonts::pdf::Metrics;
use pdfcraft_fonts::{EmbeddedFace, Std14, fits_win_ansi, literal, win_ansi};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::{CreateError, Pages, set_title};

/// The most text read: more than a long book.
const MAX_TEXT: usize = 8 << 20;
/// The deepest nesting of lists and quotes that still moves in.
const MAX_DEPTH: usize = 8;
const MARGIN: f64 = 64.0;
/// Body text.
const SIZE: f64 = 10.5;
const LINE: f64 = 1.45;
const INK: [f64; 3] = [0.1, 0.1, 0.12];
const LINK: [f64; 3] = [0.05, 0.3, 0.75];
const SOFT: [f64; 3] = [0.4, 0.4, 0.44];

/// How a run of text looks.
#[derive(Clone, Debug, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    struck: bool,
    link: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct Run {
    text: String,
    style: Style,
}

/// A line of inline text; a hard break inside is a run of `"\n"`.
type Inline = Vec<Run>;

#[derive(Clone, Debug, PartialEq)]
enum Block {
    Heading(usize, Inline),
    Text(Inline),
    Code(String),
    Rule,
    Table { align: Vec<Alignment>, rows: Vec<Vec<Inline>> },
}

/// A block with what stands to its left.
#[derive(Clone, Debug, PartialEq)]
struct Placed {
    block: Block,
    /// How far lists and quotes move it in.
    lists: usize,
    quotes: usize,
    /// The bullet, number or check box, on an item's first block.
    marker: Option<String>,
    /// Directly under the item before: less space over it.
    tight: bool,
}

/// `text` (Markdown) laid out on pages of `page` size. Letters no font here can draw are refused with the first one
/// named; other signs such as emoji are written as their code point. Returns how many were.
pub fn from_markdown(title: &str, text: &str, page: (f64, f64)) -> Result<(Document, usize), CreateError> {
    if text.len() > MAX_TEXT {
        return Err(CreateError::Invalid("the Markdown file is too large".into()));
    }
    let faces = Faces::of(text);
    let (text, written_out) = faces.drawable(text)?;
    set(title, faces, &read_markdown(&text), page).map(|doc| (doc, written_out))
}

/// The text of a web page (`bytes` of HTML) laid out as [`from_markdown`] does it: headings, paragraphs, lists, tables
/// and links, without the page's own look, its pictures or its scripts. Nothing is fetched.
pub fn from_html(title: &str, bytes: &[u8], page: (f64, f64)) -> Result<(Document, usize), CreateError> {
    if bytes.len() > MAX_TEXT {
        return Err(CreateError::Invalid("the web page is too large".into()));
    }
    let html = crate::html::decoded(bytes).unwrap_or_else(|| crate::decode_text(bytes));
    let (mut events, own_title) = crate::html::read(&html);
    let all: String = events.iter().map(|e| if let Event::Text(t) | Event::Code(t) = e { t.as_ref() } else { "" }).collect();
    let (faces, mut written_out) = (Faces::of(&all), 0usize);
    for event in &mut events {
        if let Event::Text(text) | Event::Code(text) = event {
            let (drawn, written) = faces.drawable(text)?;
            written_out = written_out.saturating_add(written);
            *text = drawn.into();
        }
    }
    let blocks = read(events.into_iter());
    if blocks.is_empty() {
        return Err(CreateError::Invalid("the web page has no text of its own; it may be filled in by scripts, which don't run here".into()));
    }
    set(own_title.as_deref().unwrap_or(title), faces, &blocks, page).map(|doc| (doc, written_out))
}

/// `blocks` on pages of `page` size, titled by their first main heading, or `title`.
fn set(title: &str, faces: Faces, blocks: &[Placed], page: (f64, f64)) -> Result<Document, CreateError> {
    let mut doc = Document::new_empty();
    let fonts = Fonts::new(&mut doc, faces)?;
    let mut flow = Flow::new(&fonts, page);
    for placed in blocks {
        flow.block(placed);
    }
    let heading = blocks.iter().find_map(|b| match &b.block {
        Block::Heading(1, inline) => Some(plain(inline)),
        _ => None,
    });
    flow.finish(&mut doc)?;
    set_title(&mut doc, heading.as_deref().filter(|h| !h.trim().is_empty()).unwrap_or(title));
    Ok(doc)
}

fn plain(inline: &Inline) -> String {
    inline.iter().map(|run| if run.text == "\n" { " " } else { run.text.as_str() }).collect()
}

// ── reading ─────────────────────────────────────────────────────────────────────────────────

/// What the reader is in the middle of.
#[derive(Default)]
struct Reader {
    out: Vec<Placed>,
    inline: Inline,
    bold: usize,
    italic: usize,
    struck: usize,
    links: Vec<String>,
    /// The lists around, each with the number its next item gets.
    lists: Vec<Option<u64>>,
    quotes: usize,
    marker: Option<String>,
    /// The item being read has no block yet.
    fresh_item: bool,
    code: Option<String>,
    table: Option<(Vec<Alignment>, Vec<Vec<Inline>>)>,
}

fn read_markdown(text: &str) -> Vec<Placed> {
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    read(Parser::new_ext(text, options))
}

fn read<'a>(events: impl Iterator<Item = Event<'a>>) -> Vec<Placed> {
    let mut reader = Reader::default();
    for event in events {
        reader.take(event);
    }
    reader.flush();
    reader.out
}

impl Reader {
    fn style(&self) -> Style {
        Style { bold: self.bold > 0, italic: self.italic > 0, code: false, struck: self.struck > 0, link: self.links.last().cloned() }
    }

    fn push(&mut self, text: &str) {
        let style = self.style();
        self.run(text, style);
    }

    fn run(&mut self, text: &str, style: Style) {
        match self.inline.last_mut() {
            Some(last) if last.style == style && last.text != "\n" && text != "\n" => last.text.push_str(text),
            _ => self.inline.push(Run { text: text.into(), style }),
        }
    }

    fn place(&mut self, block: Block) {
        let tight = std::mem::take(&mut self.fresh_item) && self.out.last().is_some_and(|b| b.lists > 0);
        let marker = self.marker.take();
        self.out.push(Placed { block, lists: self.lists.len().min(MAX_DEPTH), quotes: self.quotes.min(MAX_DEPTH), marker, tight });
    }

    /// The text of a tight list's item, which no paragraph encloses.
    fn flush(&mut self) {
        let inline = std::mem::take(&mut self.inline);
        if inline.iter().any(|run| !run.text.trim().is_empty()) || (self.marker.is_some() && self.fresh_item) {
            self.place(Block::Text(inline));
        }
    }

    fn take(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => match &mut self.code {
                Some(code) => code.push_str(&text),
                None => self.push(&text),
            },
            Event::Code(text) => {
                let style = Style { code: true, ..self.style() };
                self.run(&text, style);
            }
            Event::SoftBreak => self.push(" "),
            Event::HardBreak => self.push("\n"),
            Event::Rule => {
                self.flush();
                self.place(Block::Rule);
            }
            Event::TaskListMarker(done) => self.marker = Some(if done { "[x]" } else { "[ ]" }.into()),
            // `<br>` breaks the line; other HTML is left out, its text stays.
            Event::InlineHtml(html) | Event::Html(html) if html.trim_start().get(..3).is_some_and(|t| t.eq_ignore_ascii_case("<br")) => {
                self.push("\n")
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Strong => self.bold += 1,
            Tag::Emphasis => self.italic += 1,
            Tag::Strikethrough => self.struck += 1,
            Tag::Link { dest_url, .. } => self.links.push(dest_url.into_string()),
            Tag::Image { .. } => self.push("[Picture: "),
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes += 1;
            }
            Tag::List(first) => {
                self.flush();
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush();
                self.fresh_item = true;
                self.marker = Some(match self.lists.last_mut() {
                    Some(Some(n)) => {
                        let marker = format!("{n}.");
                        *n = n.saturating_add(1);
                        marker
                    }
                    _ => "\u{2022}".into(),
                });
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                self.code = Some(String::new());
                let _: CodeBlockKind<'_> = kind;
            }
            Tag::Heading { .. } | Tag::Paragraph => self.flush(),
            Tag::Table(align) => {
                self.flush();
                self.table = Some((align, Vec::new()));
            }
            Tag::TableHead | Tag::TableRow => {
                if let Some((_, rows)) = &mut self.table {
                    rows.push(Vec::new());
                }
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Strong => self.bold = self.bold.saturating_sub(1),
            TagEnd::Emphasis => self.italic = self.italic.saturating_sub(1),
            TagEnd::Strikethrough => self.struck = self.struck.saturating_sub(1),
            TagEnd::Link => {
                self.links.pop();
            }
            TagEnd::Image => self.push("]"),
            TagEnd::Paragraph | TagEnd::Item => self.flush(),
            TagEnd::Heading(level) => {
                let inline = std::mem::take(&mut self.inline);
                self.place(Block::Heading(level_of(level), inline));
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::CodeBlock => {
                if let Some(code) = self.code.take() {
                    self.place(Block::Code(code));
                }
            }
            TagEnd::TableCell => {
                let cell = std::mem::take(&mut self.inline);
                if let Some(row) = self.table.as_mut().and_then(|(_, rows)| rows.last_mut()) {
                    row.push(cell);
                }
            }
            TagEnd::Table => {
                if let Some((align, rows)) = self.table.take() {
                    self.place(Block::Table { align, rows });
                }
            }
            _ => {}
        }
    }
}

fn level_of(level: HeadingLevel) -> usize {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

// ── fonts ───────────────────────────────────────────────────────────────────────────────────

/// Helvetica and Courier, which every reader has, or Inter embedded for text they can't draw.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Faces {
    Standard,
    Inter,
}

fn inter(bold: bool) -> Option<&'static EmbeddedFace> {
    pdfcraft_fonts::document_latin_fonts(bold).into_iter().next()
}

impl Faces {
    fn of(text: &str) -> Self {
        // A sign such as an emoji alone doesn't bring another font in.
        if text.chars().all(|c| c.is_control() || !c.is_alphabetic() || fits_win_ansi(c.encode_utf8(&mut [0; 4]))) {
            Self::Standard
        } else {
            Self::Inter
        }
    }

    fn draws(self, c: char) -> bool {
        let mut buf = [0; 4];
        let s: &str = c.encode_utf8(&mut buf);
        match self {
            Self::Standard => fits_win_ansi(s),
            Self::Inter => [false, true].into_iter().all(|bold| inter(bold).is_some_and(|f| pdfcraft_fonts::embedding::covers(f.bytes, s))),
        }
    }

    /// `text` as it can be drawn, and how many signs were written as their code point.
    fn drawable(self, text: &str) -> Result<(String, usize), CreateError> {
        let mut out = String::with_capacity(text.len());
        let mut written = 0usize;
        for c in text.chars() {
            match c {
                '\n' | '\r' | '\t' => out.push(c),
                // Joiners and variation selectors belong to the sign before them.
                '\u{200b}'..='\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{ad}' => {}
                c if c.is_control() => {}
                c if self.draws(c) => out.push(c),
                '\u{2010}' | '\u{2011}' | '\u{2212}' => out.push('-'),
                '\u{2190}' => out.push_str("<-"),
                '\u{2192}' => out.push_str("->"),
                c if c.is_alphabetic() => {
                    return Err(CreateError::Invalid(format!(
                        "the letter \"{c}\" (U+{:04X}) can't be set from Markdown or HTML: Latin, Greek and Cyrillic are; save the text as .txt to convert it",
                        u32::from(c)
                    )));
                }
                c => {
                    written = written.saturating_add(1);
                    out.push_str(&format!("(U+{:04X})", u32::from(c)));
                }
            }
        }
        Ok((out, written))
    }
}

/// Which font a run is set in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Face {
    bold: bool,
    italic: bool,
    code: bool,
}

struct Fonts {
    resources: Dict,
    /// Inter Regular and SemiBold, when the standard fonts don't do.
    inter: Option<[Metrics; 2]>,
}

impl Fonts {
    fn new(doc: &mut Document, faces: Faces) -> Result<Self, CreateError> {
        let mut resources = Dict::new();
        for (name, base) in
            [("H0", "Helvetica"), ("H1", "Helvetica-Bold"), ("H2", "Helvetica-Oblique"), ("H3", "Helvetica-BoldOblique"), ("C", "Courier")]
        {
            let mut font = Dict::new();
            font.set(b"Type".to_vec(), Object::name("Font"));
            font.set(b"Subtype".to_vec(), Object::name("Type1"));
            font.set(b"BaseFont".to_vec(), Object::name(base));
            font.set(b"Encoding".to_vec(), Object::name("WinAnsiEncoding"));
            resources.set(name.as_bytes().to_vec(), Object::Ref(doc.add(font)));
        }
        if faces == Faces::Standard {
            return Ok(Self { resources, inter: None });
        }
        let mut embed = |bold: bool, name: &str| -> Result<Metrics, CreateError> {
            let missing = || CreateError::Invalid("this build has no bundled Latin, Greek and Cyrillic face".into());
            let face = inter(bold).ok_or_else(missing)?;
            let mut added = Dict::new();
            let key = pdfcraft_fonts::embedding::embed(doc, &mut added, face.bytes, face.family).map_err(CreateError::Invalid)?;
            let font: ObjRef = added.reference(key.as_bytes()).ok_or_else(missing)?;
            resources.set(name.as_bytes().to_vec(), Object::Ref(font));
            let dict = doc.dict(&Object::Ref(font)).ok_or_else(missing)?;
            Ok(Metrics::from_dict(doc, &dict))
        };
        let inter = [embed(false, "I0")?, embed(true, "I1")?];
        Ok(Self { resources, inter: Some(inter) })
    }

    fn standard(face: Face) -> (&'static str, Std14) {
        match face {
            Face { code: true, .. } => ("C", Std14::Courier),
            Face { bold: true, italic: true, .. } => ("H3", Std14::HelveticaBoldOblique),
            Face { bold: true, .. } => ("H1", Std14::HelveticaBold),
            Face { italic: true, .. } => ("H2", Std14::HelveticaOblique),
            Face { .. } => ("H0", Std14::Helvetica),
        }
    }

    /// Inter's face for `text`, when it is what `text` is set in: code the standard Courier draws stays in Courier.
    fn embedded(&self, face: Face, text: &str) -> Option<(&'static str, &Metrics)> {
        let [regular, bold] = self.inter.as_ref()?;
        if face.code && fits_win_ansi(text) {
            return None;
        }
        Some(if face.bold { ("I1", bold) } else { ("I0", regular) })
    }

    fn width(&self, face: Face, text: &str, size: f64) -> f64 {
        match self.embedded(face, text) {
            Some((_, m)) => m.encode(text).map_or(0.0, |codes| m.codes(&codes).iter().map(|(code, _)| m.width(*code)).sum::<f64>() * size),
            None => Self::standard(face).1.text_width(text, size),
        }
    }

    /// The operators that show `text` with its baseline at `(x, y)`.
    fn show(&self, out: &mut Vec<u8>, face: Face, text: &str, size: f64, (x, y): (f64, f64), colour: [f64; 3]) {
        let [r, g, b] = colour;
        let (name, slant, shown) = match self.embedded(face, text) {
            Some((name, m)) => {
                let mut hex = vec![b'<'];
                for byte in m.encode(text).unwrap_or_default() {
                    hex.extend_from_slice(format!("{byte:02X}").as_bytes());
                }
                hex.push(b'>');
                // Inter has no italic here: the upright one leans.
                (name, if face.italic { 0.2 } else { 0.0 }, hex)
            }
            None => (Self::standard(face).0, 0.0, literal(&win_ansi(text))),
        };
        out.extend_from_slice(format!("BT /{name} {size:.2} Tf {r:.3} {g:.3} {b:.3} rg 1 0 {slant} 1 {x:.2} {y:.2} Tm ").as_bytes());
        out.extend(shown);
        out.extend_from_slice(b" Tj ET\n");
    }
}

// ── laying out ──────────────────────────────────────────────────────────────────────────────

/// A piece of a line: text of one look.
#[derive(Clone, Debug)]
struct Piece {
    text: String,
    style: Style,
    width: f64,
}

#[derive(Clone, Debug, Default)]
struct Line {
    pieces: Vec<Piece>,
    width: f64,
}

struct Sheet {
    content: Vec<u8>,
    /// Links: the rectangle and where they lead.
    links: Vec<([f64; 4], String)>,
}

struct Bookmark {
    level: usize,
    text: String,
    page: usize,
    top: f64,
}

/// Lines going down the pages.
struct Flow<'a> {
    fonts: &'a Fonts,
    page: (f64, f64),
    sheets: Vec<Sheet>,
    /// The top of what comes next.
    y: f64,
    bookmarks: Vec<Bookmark>,
}

fn face_of(style: &Style, heading: bool) -> Face {
    Face { bold: style.bold || heading, italic: style.italic, code: style.code }
}

impl<'a> Flow<'a> {
    fn new(fonts: &'a Fonts, page: (f64, f64)) -> Self {
        let mut flow = Self { fonts, page, sheets: Vec::new(), y: 0.0, bookmarks: Vec::new() };
        flow.next_sheet();
        flow
    }

    fn next_sheet(&mut self) {
        self.sheets.push(Sheet { content: Vec::new(), links: Vec::new() });
        self.y = self.page.1 - MARGIN;
    }

    fn at_top(&self) -> bool {
        self.y >= self.page.1 - MARGIN - 0.01
    }

    /// Starts the next page unless `height` more fits on this one.
    fn room(&mut self, height: f64) {
        if self.y - height < MARGIN && !self.at_top() {
            self.next_sheet();
        }
    }

    fn space(&mut self, height: f64) {
        if !self.at_top() {
            self.y -= height;
        }
    }

    fn draw(&mut self, ops: &[u8]) {
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.content.extend_from_slice(ops);
        }
    }

    fn rect(&mut self, [x, y, w, h]: [f64; 4], [r, g, b]: [f64; 3]) {
        self.draw(format!("{r:.3} {g:.3} {b:.3} rg {x:.2} {y:.2} {w:.2} {h:.2} re f\n").as_bytes());
    }

    fn rule(&mut self, x0: f64, x1: f64, y: f64, grey: f64) {
        self.draw(format!("{grey} G 0.5 w {x0:.2} {y:.2} m {x1:.2} {y:.2} l S\n").as_bytes());
    }

    /// `inline` broken into lines at most `width` wide. A word wider than a line breaks where it must.
    fn wrap(&self, inline: &Inline, size: f64, width: f64, heading: bool) -> Vec<Line> {
        let mut lines = vec![Line::default()];
        for run in inline {
            if run.text == "\n" {
                lines.push(Line::default());
                continue;
            }
            let face = face_of(&run.style, heading);
            for word in run.text.split_inclusive(' ') {
                let mut rest = word;
                while !rest.is_empty() {
                    let line_width = lines.last().map_or(0.0, |l| l.width);
                    let w = self.fonts.width(face, rest, size);
                    // The space that ends a line may stand past it.
                    let needed = self.fonts.width(face, rest.trim_end(), size);
                    if line_width + needed <= width {
                        push_piece(&mut lines, rest, &run.style, w);
                        break;
                    }
                    if line_width > 0.0 {
                        lines.push(Line::default());
                        continue;
                    }
                    let cut = self.fitting(face, rest, size, width);
                    let (head, tail) = rest.split_at(cut);
                    push_piece(&mut lines, head, &run.style, self.fonts.width(face, head, size));
                    lines.push(Line::default());
                    rest = tail;
                }
            }
        }
        lines
    }

    /// How many bytes of `text` fit in `width`: at least one letter.
    fn fitting(&self, face: Face, text: &str, size: f64, width: f64) -> usize {
        let mut end = text.chars().next().map_or(text.len(), char::len_utf8);
        let mut taken = 0.0;
        for (at, c) in text.char_indices() {
            taken += self.fonts.width(face, c.encode_utf8(&mut [0; 4]), size);
            if taken > width && at > 0 {
                break;
            }
            end = at + c.len_utf8();
        }
        end
    }

    /// Draws `line` with its left end at `x` and its baseline at `y`.
    fn line(&mut self, line: &Line, x: f64, y: f64, size: f64, heading: bool, ink: [f64; 3]) {
        let mut x = x;
        let mut ops = Vec::new();
        let mut links = Vec::new();
        for piece in &line.pieces {
            let shown = piece.text.trim_end_matches(' ');
            let face = face_of(&piece.style, heading);
            let w = self.fonts.width(face, shown, size);
            if piece.style.code && !shown.is_empty() {
                ops.extend_from_slice(
                    format!("0.93 0.93 0.94 rg {:.2} {:.2} {:.2} {:.2} re f\n", x - 1.0, y - size * 0.25, w + 2.0, size * 1.15).as_bytes(),
                );
            }
            let colour = if piece.style.link.is_some() { LINK } else { ink };
            let [r, g, b] = colour;
            if !shown.is_empty() {
                self.fonts.show(&mut ops, face, shown, size, (x, y), colour);
            }
            let mut stroke = |at: f64| {
                ops.extend_from_slice(format!("{r:.3} {g:.3} {b:.3} RG 0.5 w {x:.2} {at:.2} m {:.2} {at:.2} l S\n", x + w).as_bytes());
            };
            if piece.style.struck {
                stroke(y + size * 0.28);
            }
            if let Some(to) = &piece.style.link {
                stroke(y - size * 0.12);
                links.push(([x, y - size * 0.25, x + w, y + size * 0.9], to.clone()));
            }
            x += piece.width;
        }
        self.draw(&ops);
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.links.extend(links);
        }
    }

    fn block(&mut self, placed: &Placed) {
        let left = MARGIN + 18.0 * placed.lists as f64 + 14.0 * placed.quotes as f64;
        let width = (self.page.0 - MARGIN - left).max(72.0);
        self.space(match (&placed.block, placed.tight) {
            (Block::Heading(1 | 2, _), _) => 16.0,
            (Block::Heading(..), _) => 12.0,
            (_, true) => 2.0,
            _ => 7.0,
        });
        match &placed.block {
            Block::Heading(level, inline) => self.heading(*level, inline, left, width),
            Block::Text(inline) => {
                let ink = if placed.quotes > 0 { SOFT } else { INK };
                let lines = self.wrap(inline, SIZE, width, false);
                for (n, line) in lines.iter().enumerate() {
                    let y = self.next_line(SIZE * LINE, SIZE, placed.quotes);
                    if let (0, Some(marker)) = (n, &placed.marker) {
                        self.marker(marker, left, y);
                    }
                    self.line(line, left, y, SIZE, false, ink);
                }
            }
            Block::Code(code) => self.code(code, left, width),
            Block::Rule => {
                self.room(8.0);
                self.y -= 4.0;
                self.rule(left, left + width, self.y, 0.75);
                self.y -= 4.0;
            }
            Block::Table { align, rows } => self.table(align, rows, left, width),
        }
    }

    /// Moves down a line of `height`, on the next page when this one is full, and draws the bars of the quotes around it.
    /// Returns its baseline.
    fn next_line(&mut self, height: f64, size: f64, quotes: usize) -> f64 {
        self.room(height);
        self.y -= height;
        for q in 0..quotes {
            self.rect([MARGIN + 14.0 * q as f64, self.y, 2.0, height], [0.8, 0.8, 0.83]);
        }
        self.y + (height - size) * 0.5 + size * 0.2
    }

    fn marker(&mut self, marker: &str, left: f64, y: f64) {
        let mut ops = Vec::new();
        if let "[ ]" | "[x]" = marker {
            let x = left - 13.0;
            ops.extend_from_slice(format!("0.3 G 0.8 w {x:.2} {:.2} 7.5 7.5 re S\n", y - 0.5).as_bytes());
            if marker == "[x]" {
                ops.extend_from_slice(
                    format!("0.1 G 1.2 w {:.2} {:.2} m {:.2} {:.2} l {:.2} {:.2} l S\n", x + 1.6, y + 3.0, x + 3.2, y + 1.4, x + 6.2, y + 5.6)
                        .as_bytes(),
                );
            }
        } else {
            let face = Face { bold: false, italic: false, code: false };
            let w = self.fonts.width(face, marker, SIZE);
            self.fonts.show(&mut ops, face, marker, SIZE, (left - 5.0 - w, y), INK);
        }
        self.draw(&ops);
    }

    fn heading(&mut self, level: usize, inline: &Inline, left: f64, width: f64) {
        let size = [22.0, 17.0, 14.0, 12.0, 11.0, 10.5].get(level.saturating_sub(1)).copied().unwrap_or(SIZE);
        let lines = self.wrap(inline, size, width, true);
        // Not the last thing on a page: two lines of what follows stay with it.
        self.room(lines.len() as f64 * size * 1.25 + 2.0 * SIZE * LINE + 8.0);
        self.bookmarks.push(Bookmark { level, text: plain(inline), page: self.sheets.len().saturating_sub(1), top: self.y });
        for line in &lines {
            let y = self.next_line(size * 1.25, size, 0);
            self.line(line, left, y, size, true, INK);
        }
        if level <= 2 {
            self.y -= 3.0;
            self.rule(left, left + width, self.y, 0.85);
        }
    }

    fn code(&mut self, code: &str, left: f64, width: f64) {
        let size = 9.0;
        let style = Style { code: true, ..Style::default() };
        let height = size * 1.35;
        let grey = [0.955, 0.955, 0.96];
        let lines: Vec<&str> = code.trim_end_matches('\n').split('\n').collect();
        for (n, text) in lines.iter().enumerate() {
            let text = text.trim_end_matches('\r').replace('\t', "    ");
            let mut rest = text.as_str();
            loop {
                let cut = if rest.is_empty() { 0 } else { self.fitting(face_of(&style, false), rest, size, width - 12.0) };
                let (head, tail) = rest.split_at(cut);
                self.room(height);
                let pad = if n == 0 || self.at_top() { 4.0 } else { 0.0 };
                self.y -= height + pad;
                self.rect([left, self.y, width, height + pad + 0.3], grey);
                let mut ops = Vec::new();
                if !head.trim().is_empty() {
                    self.fonts.show(&mut ops, face_of(&style, false), head, size, (left + 6.0, self.y + size * 0.35), INK);
                }
                self.draw(&ops);
                rest = tail;
                if rest.is_empty() {
                    break;
                }
            }
        }
        self.y -= 4.0;
        self.rect([left, self.y, width, 4.3], grey);
    }

    fn table(&mut self, align: &[Alignment], rows: &[Vec<Inline>], left: f64, width: f64) {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0).min(64);
        if columns == 0 {
            return;
        }
        let pad = 5.0;
        let widths = self.column_widths(rows, columns, width, pad);
        let size = SIZE - 1.0;
        let height = size * 1.4;
        let total: f64 = widths.iter().sum();
        for (n, row) in rows.iter().enumerate() {
            let heading = n == 0;
            let cells: Vec<Vec<Line>> = row.iter().zip(&widths).map(|(cell, w)| self.wrap(cell, size, (w - 2.0 * pad).max(8.0), heading)).collect();
            let deep = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
            // A row stays whole unless it is longer than a page; a heading row stays with the one under it.
            let whole = deep as f64 * height + 6.0 + if heading { height + 6.0 } else { 0.0 };
            if whole < self.page.1 - 2.0 * MARGIN {
                self.room(whole);
            }
            for k in 0..deep {
                let above = if k == 0 { 3.0 } else { 0.0 };
                let below = if k + 1 == deep { 3.0 } else { 0.0 };
                self.room(height + above + below);
                self.y -= height + above + below;
                if heading {
                    self.rect([left, self.y, total, height + above + below + 0.3], [0.94, 0.94, 0.95]);
                }
                let mut x = left;
                for (c, w) in widths.iter().enumerate() {
                    if let Some(line) = cells.get(c).and_then(|lines| lines.get(k)) {
                        let spare = (w - 2.0 * pad - line.width).max(0.0);
                        let shift = match align.get(c) {
                            Some(Alignment::Right) => spare,
                            Some(Alignment::Center) => spare * 0.5,
                            _ => 0.0,
                        };
                        self.line(line, x + pad + shift, self.y + below + size * 0.35, size, heading, INK);
                    }
                    x += w;
                }
            }
            self.rule(left, left + total, self.y, 0.8);
        }
    }

    /// The columns' widths: as wide as their text when all of it fits; otherwise the narrow ones keep theirs and the wide
    /// ones share what is left.
    fn column_widths(&self, rows: &[Vec<Inline>], columns: usize, width: f64, pad: f64) -> Vec<f64> {
        let size = SIZE - 1.0;
        let mut wanted = vec![24.0f64; columns];
        for (n, row) in rows.iter().enumerate() {
            for (cell, want) in row.iter().zip(&mut wanted) {
                let w: f64 = cell.iter().map(|run| self.fonts.width(face_of(&run.style, n == 0), &run.text, size)).sum();
                *want = want.max(w + 2.0 * pad + 1.0);
            }
        }
        if wanted.iter().sum::<f64>() <= width {
            return wanted;
        }
        // Raise a common limit until the columns, each at most that wide, fill the width.
        let mut order = wanted.clone();
        order.sort_by(f64::total_cmp);
        let (mut left, mut limit) = (width, width);
        for (n, w) in order.iter().enumerate() {
            let share = left / (columns - n) as f64;
            if *w > share {
                limit = share;
                break;
            }
            left -= w;
        }
        wanted.iter().map(|w| w.min(limit)).collect()
    }

    fn finish(self, doc: &mut Document) -> Result<(), CreateError> {
        let (w, h) = self.page;
        let mut tree = Pages::of(doc)?;
        for sheet in &self.sheets {
            let mut resources = Dict::new();
            resources.set(b"Font".to_vec(), Object::Dict(self.fonts.resources.clone()));
            tree.add(doc, w, h, resources, Some(sheet.content.clone()));
        }
        let pages: Vec<ObjRef> = tree.kids.iter().filter_map(Object::as_ref).collect();
        tree.finish(doc)?;
        let failed = |e: pdfcraft_cos::CosError| CreateError::Invalid(e.to_string());
        for (sheet, page) in self.sheets.iter().zip(&pages) {
            let links: Vec<Object> =
                sheet.links.iter().filter_map(|(rect, to)| self.link(*rect, to, &pages)).map(|link| Object::Ref(doc.add(link))).collect();
            if !links.is_empty() {
                doc.update_dict(*page, |d| d.set(b"Annots".to_vec(), Object::Array(links))).map_err(failed)?;
            }
        }
        self.outline(doc, &pages).map_err(failed)
    }

    /// The link annotation to `to`: a web or email address, or a heading of this document (`#its-name`). A path to
    /// another file leads nowhere from a PDF that is moved, so it is left as text.
    fn link(&self, rect: [f64; 4], to: &str, pages: &[ObjRef]) -> Option<Dict> {
        let mut link = Dict::new();
        link.set(b"Type".to_vec(), Object::name("Annot"));
        link.set(b"Subtype".to_vec(), Object::name("Link"));
        link.set(b"Rect".to_vec(), Object::Array(rect.map(Object::Real).to_vec()));
        link.set(b"Border".to_vec(), Object::Array(vec![0.into(), 0.into(), 0.into()]));
        link.set(b"F".to_vec(), Object::Int(4));
        if let Some(name) = to.strip_prefix('#') {
            let target = self.bookmarks.iter().find(|b| slug(&b.text) == name.to_lowercase())?;
            link.set(b"Dest".to_vec(), destination(target, pages)?);
            return Some(link);
        }
        let scheme = to.split_once(':').map(|(scheme, _)| scheme.to_ascii_lowercase())?;
        if !matches!(scheme.as_str(), "http" | "https" | "mailto") {
            return None;
        }
        let mut action = Dict::new();
        action.set(b"S".to_vec(), Object::name("URI"));
        action.set(b"URI".to_vec(), PdfString::literal(to.as_bytes()));
        link.set(b"A".to_vec(), Object::Dict(action));
        Some(link)
    }

    /// Bookmarks from the headings, nested by their level.
    fn outline(&self, doc: &mut Document, pages: &[ObjRef]) -> Result<(), pdfcraft_cos::CosError> {
        let Some(catalog) = doc.root().filter(|_| !self.bookmarks.is_empty()) else { return Ok(()) };
        let root = doc.add(Dict::new());
        let items: Vec<ObjRef> = self.bookmarks.iter().map(|_| doc.add(Dict::new())).collect();
        // Each heading's parent: the nearest one before it of a higher level.
        let mut parents: Vec<Option<usize>> = Vec::with_capacity(items.len());
        for (n, b) in self.bookmarks.iter().enumerate() {
            parents.push(self.bookmarks.iter().take(n).rposition(|before| before.level < b.level));
        }
        let children = |of: Option<usize>| -> Vec<ObjRef> { items.iter().zip(&parents).filter(|(_, p)| **p == of).map(|(item, _)| *item).collect() };
        let family = |d: &mut Dict, kids: &[ObjRef], open: bool| {
            if let (Some(first), Some(last)) = (kids.first(), kids.last()) {
                d.set(b"First".to_vec(), Object::Ref(*first));
                d.set(b"Last".to_vec(), Object::Ref(*last));
                let count = i64::try_from(kids.len()).unwrap_or(0);
                d.set(b"Count".to_vec(), Object::Int(if open { count } else { -count }));
            }
        };
        for (n, (b, item)) in self.bookmarks.iter().zip(&items).enumerate() {
            let parent = parents.get(n).copied().flatten();
            let siblings = children(parent);
            let at = siblings.iter().position(|s| s == item).unwrap_or(0);
            let mut d = Dict::new();
            d.set(b"Title".to_vec(), PdfString::text(&b.text));
            d.set(b"Parent".to_vec(), Object::Ref(parent.and_then(|p| items.get(p)).copied().unwrap_or(root)));
            if let Some(dest) = destination(b, pages) {
                d.set(b"Dest".to_vec(), dest);
            }
            if let Some(before) = at.checked_sub(1).and_then(|k| siblings.get(k)) {
                d.set(b"Prev".to_vec(), Object::Ref(*before));
            }
            if let Some(after) = siblings.get(at + 1) {
                d.set(b"Next".to_vec(), Object::Ref(*after));
            }
            family(&mut d, &children(Some(n)), false);
            doc.set(*item, d);
        }
        let mut top = Dict::new();
        top.set(b"Type".to_vec(), Object::name("Outlines"));
        family(&mut top, &children(None), true);
        doc.set(root, top);
        doc.update_dict(catalog, |d| d.set(b"Outlines".to_vec(), Object::Ref(root)))
    }
}

fn push_piece(lines: &mut [Line], text: &str, style: &Style, width: f64) {
    let Some(line) = lines.last_mut() else { return };
    line.width += width;
    match line.pieces.last_mut() {
        Some(last) if last.style == *style => {
            last.text.push_str(text);
            last.width += width;
        }
        _ => line.pieces.push(Piece { text: text.into(), style: style.clone(), width }),
    }
}

fn destination(b: &Bookmark, pages: &[ObjRef]) -> Option<Object> {
    let page = pages.get(b.page)?;
    Some(Object::Array(vec![Object::Ref(*page), Object::name("XYZ"), Object::Null, Object::Real(b.top + 4.0), Object::Null]))
}

/// A heading's name in a link, as GitHub makes it: small letters, dashes for spaces, no other signs.
fn slug(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| if c == ' ' { Some('-') } else { Some(c).filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(text: &str) -> Vec<Placed> {
        read_markdown(text)
    }

    #[test]
    fn a_file_is_read_into_its_blocks() {
        let read = blocks(
            "# One *two*\n\nText with **bold** and [a link](https://example.org).\n\n1. first\n2. second\n   - inner\n- [x] done\n\n> quoted\n\n```\nlet a = 1;\n\nb\n```\n\n| A | B |\n|---|--:|\n| 1 | 2 |\n\n---\n",
        );
        assert!(matches!(&read[0].block, Block::Heading(1, inline) if plain(inline) == "One two" && inline[1].style.italic));
        let Block::Text(inline) = &read[1].block else { panic!("{read:?}") };
        assert!(inline.iter().any(|r| r.text == "bold" && r.style.bold));
        assert!(inline.iter().any(|r| r.text == "a link" && r.style.link.as_deref() == Some("https://example.org")));
        let markers: Vec<Option<&str>> = read.iter().map(|b| b.marker.as_deref()).collect();
        assert_eq!(&markers[2..6], [Some("1."), Some("2."), Some("\u{2022}"), Some("[x]")]);
        assert!(read[4].lists > read[3].lists);
        assert!(read.iter().any(|b| b.quotes == 1 && matches!(b.block, Block::Text(_))));
        assert!(read.iter().any(|b| b.block == Block::Code("let a = 1;\n\nb\n".into())));
        assert!(read.iter().any(|b| matches!(&b.block, Block::Table { rows, .. } if rows.len() == 2 && rows[1].len() == 2)));
        assert_eq!(read.last().unwrap().block, Block::Rule);
    }

    #[test]
    fn nothing_runs_past_the_margins() {
        let mut doc = Document::new_empty();
        let fonts = Fonts::new(&mut doc, Faces::Standard).unwrap();
        let flow = Flow::new(&fonts, crate::LETTER);
        let long = format!("short words then {} and more words after it", "unbroken".repeat(40));
        for heading in [false, true] {
            let runs = vec![Run { text: long.clone(), style: Style::default() }];
            let lines = flow.wrap(&runs, SIZE, 200.0, heading);
            let text: String = lines.iter().flat_map(|l| &l.pieces).map(|p| p.text.as_str()).collect();
            assert_eq!(text, long, "nothing is lost");
            for line in &lines {
                let shown: String = line.pieces.iter().map(|p| p.text.as_str()).collect();
                let face = Face { bold: heading, italic: false, code: false };
                assert!(fonts.width(face, shown.trim_end(), SIZE) <= 200.01, "{shown:?}");
            }
        }
        let cell = |s: &str| vec![Run { text: s.into(), style: Style::default() }];
        let rows = vec![vec![cell("no"), cell(&"wide ".repeat(80)), cell(&"wider ".repeat(90))]];
        let widths = flow.column_widths(&rows, 3, 400.0, 5.0);
        assert!((widths.iter().sum::<f64>() - 400.0).abs() < 0.1, "{widths:?}");
        assert!(widths[0] < 40.0, "the narrow column keeps its own width: {widths:?}");
    }

    #[test]
    fn letters_that_cannot_be_drawn_are_refused_and_signs_are_written_out() {
        assert!(matches!(from_markdown("t", "Hello 世界", crate::LETTER), Err(CreateError::Invalid(m)) if m.contains("U+4E16")));
        assert_eq!(from_markdown("t", "Done \u{2705} now \u{2192} next, përshëndetje", crate::LETTER).unwrap().1, 1);
        // Greek and Cyrillic bring the embedded face in.
        assert_eq!(from_markdown("t", "# Привет\n\nΚαλημέρα *κόσμε*", crate::LETTER).unwrap().1, 0);
    }

    #[test]
    fn strange_files_are_laid_out_without_harm() {
        for text in [
            "",
            "\n\n",
            "#",
            "|\n|-|\n",
            "> > > > > > > > > > > > deep",
            "- - - - - - - - - - - - a",
            "```",
            "[](#)",
            "[x](#x)\n# x",
            "![a](b)",
            "<br><br>",
            "&#0;&#xD800;",
        ] {
            assert!(from_markdown("t", text, crate::LETTER).is_ok(), "{text:?}");
        }
        assert!(from_markdown("t", &"* a\n".repeat(5_000), crate::LETTER).is_ok());
        assert!(from_markdown("t", &format!("|{}\n|{}\n", "a|".repeat(500), "-|".repeat(500)), crate::LETTER).is_ok());
    }
}
