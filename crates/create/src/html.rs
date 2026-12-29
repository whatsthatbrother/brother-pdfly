//! A web page (HTML) read for its text: headings, paragraphs, lists, quotes, tables, links and emphasis, as the same
//! events a Markdown file gives, so both are set the same way. The page's own look (its style sheets) isn't
//! followed, nothing is fetched, scripts never run, and a picture's description stands in for it.

use craft_html::{Lexer, Options, Tag as Element, Token, unescape};
use pulldown_cmark::{Alignment, CowStr, Event, HeadingLevel, LinkType, Tag, TagEnd};

/// Elements left out with everything in them.
const DROPPED: [&str; 13] =
    ["script", "style", "template", "noscript", "svg", "math", "iframe", "object", "select", "textarea", "button", "audio", "video"];
/// The most columns a cell is taken to span.
const MAX_SPAN: usize = 50;

/// The page's text as bytes say it is written: the character set it declares, or `None` when it names none.
pub(crate) fn decoded(bytes: &[u8]) -> Option<String> {
    if encoding_rs::Encoding::for_bom(bytes).is_some() {
        return None;
    }
    let encoding = encoding_rs::Encoding::for_label(craft_html::declared_charset(bytes)?.as_bytes())?;
    Some(encoding.decode_without_bom_handling(bytes).0.into_owned())
}

/// What `html` says, and its `<title>`.
pub(crate) fn read(html: &str) -> (Vec<Event<'static>>, Option<String>) {
    let options = Options { drop: &DROPPED, raw_text: &["title"], ..Options::default() };
    let tokens: Vec<Token<'_>> = Lexer::with(html, options).collect();
    let mut reader = Reader { data_tables: data_tables(&tokens), ..Reader::default() };
    for token in &tokens {
        reader.take(token);
    }
    reader.close_heading();
    while !reader.tables.is_empty() {
        reader.end_table();
    }
    (reader.out, reader.title.map(|t| t.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|t| !t.is_empty()))
}

/// For each `<table>` in order, whether it is one of data: with no table inside it, as those that lay a page or an
/// email out have.
fn data_tables(tokens: &[Token<'_>]) -> Vec<bool> {
    let (mut tables, mut open): (Vec<bool>, Vec<usize>) = (Vec::new(), Vec::new());
    for token in tokens {
        match token {
            Token::Start(tag) if tag.name == "table" => {
                for outer in &open {
                    if let Some(data) = tables.get_mut(*outer) {
                        *data = false;
                    }
                }
                open.push(tables.len());
                tables.push(!matches!(tag.attr("role").as_deref(), Some("presentation" | "none")));
            }
            Token::End(name) if name == "table" => {
                open.pop();
            }
            _ => {}
        }
    }
    tables
}

/// A table being read: its place in [`data_tables`] said whether it is shown as one.
#[derive(Default)]
struct Table {
    shown: bool,
    row: bool,
    cell: bool,
    /// Empty cells after this one, for the columns it spans.
    span: usize,
}

#[derive(Default)]
struct Reader {
    out: Vec<Event<'static>>,
    title: Option<String>,
    in_title: bool,
    data_tables: Vec<bool>,
    next_table: usize,
    tables: Vec<Table>,
    heading: Option<HeadingLevel>,
    /// The cell being read is a heading's (`<th>`).
    head: bool,
    /// How deep in `<pre>` and in inline code.
    pre: usize,
    code: usize,
    /// The hidden element being skipped, and how many of its name are open.
    hidden: Option<(String, usize)>,
    /// White space waits for the next word, and is dropped at the start of a block.
    space: bool,
    started: bool,
    /// In a table's cell, the next word starts a new line.
    line: bool,
}

fn level(name: &str) -> Option<HeadingLevel> {
    Some(match name {
        "h1" => HeadingLevel::H1,
        "h2" => HeadingLevel::H2,
        "h3" => HeadingLevel::H3,
        "h4" => HeadingLevel::H4,
        "h5" => HeadingLevel::H5,
        "h6" => HeadingLevel::H6,
        _ => return None,
    })
}

/// Elements that start a line of their own.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "aside"
            | "address"
            | "figure"
            | "figcaption"
            | "dl"
            | "dt"
            | "dd"
            | "form"
            | "fieldset"
            | "legend"
            | "center"
            | "details"
            | "summary"
            | "body"
            | "caption"
            | "option"
    )
}

/// Elements with no end tag, which can't hide anything after them.
fn is_void(name: &str) -> bool {
    matches!(name, "br" | "hr" | "img" | "input" | "meta" | "link" | "wbr" | "source" | "col" | "area" | "base" | "embed" | "track" | "param")
}

fn is_hidden(tag: &Element<'_>) -> bool {
    tag.has("hidden")
        || tag.attr("style").is_some_and(|s| {
            let s: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
            s.contains("display:none") || s.contains("visibility:hidden")
        })
}

impl Reader {
    fn in_cell(&self) -> bool {
        self.tables.last().is_some_and(|t| t.shown && t.cell)
    }

    /// A block starts or ends here: what was read so far is a paragraph of its own, or in a table's cell a line.
    fn paragraph(&mut self) {
        if self.in_cell() {
            self.line |= self.started;
        } else {
            self.close_heading();
            self.out.push(Event::End(TagEnd::Paragraph));
        }
        self.started = false;
        self.space = false;
    }

    fn close_heading(&mut self) {
        if let Some(level) = self.heading.take() {
            self.out.push(Event::End(TagEnd::Heading(level)));
        }
    }

    fn inline(&mut self, event: Event<'static>) {
        self.settle_space();
        self.out.push(event);
    }

    fn settle_space(&mut self) {
        if std::mem::take(&mut self.line) {
            self.out.push(Event::HardBreak);
        }
        if std::mem::take(&mut self.space) && self.started {
            self.out.push(Event::Text(CowStr::from(" ")));
        }
    }

    fn text(&mut self, text: &str) {
        let text = unescape(text);
        if self.in_title {
            self.title.get_or_insert_default().push_str(&text);
            return;
        }
        if self.pre > 0 {
            self.out.push(Event::Text(text.into()));
            return;
        }
        // White space the page collapses; a no-break space is kept, as a space.
        for (i, word) in text.split([' ', '\t', '\n', '\r', '\u{c}']).enumerate() {
            self.space |= i > 0;
            if word.is_empty() {
                continue;
            }
            self.settle_space();
            self.started = true;
            let word = word.replace('\u{a0}', " ");
            self.out.push(if self.code > 0 { Event::Code(word.into()) } else { Event::Text(word.into()) });
        }
    }

    fn take(&mut self, token: &Token<'_>) {
        if let Some((name, open)) = &mut self.hidden {
            match token {
                Token::Start(tag) if tag.name == name.as_str() && !tag.self_close => *open += 1,
                Token::End(ended) if ended == name.as_str() => *open -= 1,
                _ => {}
            }
            if *open == 0 {
                self.hidden = None;
            }
            return;
        }
        match token {
            Token::Text(text) => self.text(text),
            Token::Start(tag) => {
                let name = tag.name.to_string();
                if is_hidden(tag) {
                    if !is_void(&name) && !tag.self_close {
                        self.hidden = Some((name, 1));
                    }
                } else {
                    self.start(&name, tag);
                }
            }
            Token::End(name) => self.end(name),
        }
    }

    fn start(&mut self, name: &str, tag: &Element<'_>) {
        if let Some(level) = level(name).filter(|_| !self.in_cell()) {
            self.paragraph();
            self.heading = Some(level);
            return;
        }
        match name {
            "title" => self.in_title = self.title.is_none(),
            "b" | "strong" => self.inline(Event::Start(Tag::Strong)),
            "i" | "em" | "cite" | "var" | "dfn" => self.inline(Event::Start(Tag::Emphasis)),
            "s" | "strike" | "del" => self.inline(Event::Start(Tag::Strikethrough)),
            "code" | "kbd" | "samp" | "tt" => self.code += 1,
            "a" => {
                let to = tag.attr("href").unwrap_or_default();
                self.inline(Event::Start(Tag::Link {
                    link_type: LinkType::Inline,
                    dest_url: to.trim().to_string().into(),
                    title: "".into(),
                    id: "".into(),
                }));
            }
            "br" => {
                self.space = false;
                self.out.push(if self.pre > 0 { Event::Text("\n".into()) } else { Event::HardBreak });
            }
            "img" => {
                let alt = tag.attr("alt").unwrap_or_default();
                if !alt.trim().is_empty() {
                    self.text(&craft_html::escape(&format!("[Picture: {}]", alt.trim())));
                }
            }
            "table" => self.start_table(),
            "tr" => self.start_row(),
            "td" | "th" => self.start_cell(name == "th", tag),
            _ if self.in_cell() => {
                if is_block(name) || matches!(name, "li" | "blockquote" | "pre" | "hr") || level(name).is_some() {
                    self.paragraph();
                }
                if name == "li" {
                    self.text("\u{2022} ");
                }
            }
            "ul" | "menu" => {
                self.paragraph();
                self.out.push(Event::Start(Tag::List(None)));
            }
            "ol" => {
                self.paragraph();
                let first = tag.attr("start").and_then(|n| n.trim().parse().ok()).unwrap_or(1);
                self.out.push(Event::Start(Tag::List(Some(first))));
            }
            "li" => {
                self.paragraph();
                self.out.push(Event::Start(Tag::Item));
            }
            "input" if tag.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("checkbox")) => {
                self.out.push(Event::TaskListMarker(tag.has("checked")));
            }
            "blockquote" => {
                self.paragraph();
                self.out.push(Event::Start(Tag::BlockQuote(None)));
            }
            "pre" => {
                self.paragraph();
                if self.pre == 0 {
                    self.out.push(Event::Start(Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Indented)));
                }
                self.pre += 1;
            }
            "hr" => {
                self.paragraph();
                self.out.push(Event::Rule);
            }
            _ if is_block(name) => self.paragraph(),
            _ => {}
        }
    }

    fn end(&mut self, name: &str) {
        if level(name).is_some() {
            return self.paragraph();
        }
        match name {
            "title" => self.in_title = false,
            "b" | "strong" => self.out.push(Event::End(TagEnd::Strong)),
            "i" | "em" | "cite" | "var" | "dfn" => self.out.push(Event::End(TagEnd::Emphasis)),
            "s" | "strike" | "del" => self.out.push(Event::End(TagEnd::Strikethrough)),
            "code" | "kbd" | "samp" | "tt" => self.code = self.code.saturating_sub(1),
            "a" => self.out.push(Event::End(TagEnd::Link)),
            "table" => self.end_table(),
            "tr" => self.end_row(),
            "td" | "th" => self.end_cell(),
            _ if self.in_cell() => {
                if is_block(name) || matches!(name, "ul" | "ol" | "blockquote" | "pre") {
                    self.paragraph();
                }
            }
            "ul" | "menu" | "ol" => {
                self.paragraph();
                self.out.push(Event::End(TagEnd::List(name == "ol")));
            }
            "li" => self.paragraph(),
            "blockquote" => {
                self.paragraph();
                self.out.push(Event::End(TagEnd::BlockQuote(None)));
            }
            "pre" if self.pre > 0 => {
                self.pre -= 1;
                if self.pre == 0 {
                    self.out.push(Event::End(TagEnd::CodeBlock));
                }
            }
            _ if is_block(name) => self.paragraph(),
            _ => {}
        }
    }

    fn start_table(&mut self) {
        self.paragraph();
        let shown = self.data_tables.get(self.next_table).copied().unwrap_or(false);
        self.next_table += 1;
        self.tables.push(Table { shown, ..Table::default() });
        if shown {
            self.out.push(Event::Start(Tag::Table(Vec::<Alignment>::new())));
        }
    }

    fn start_row(&mut self) {
        self.end_row();
        if let Some(table) = self.tables.last_mut().filter(|t| t.shown) {
            table.row = true;
            self.out.push(Event::Start(Tag::TableRow));
        }
    }

    fn start_cell(&mut self, head: bool, tag: &Element<'_>) {
        self.end_cell();
        let Some(table) = self.tables.last_mut() else { return };
        if !table.shown {
            return self.paragraph();
        }
        if !std::mem::replace(&mut table.row, true) {
            self.out.push(Event::Start(Tag::TableRow));
        }
        self.line = false;
        table.cell = true;
        table.span = tag.attr("colspan").and_then(|n| n.trim().parse::<usize>().ok()).unwrap_or(1).clamp(1, MAX_SPAN) - 1;
        self.started = false;
        self.space = false;
        if head {
            self.out.push(Event::Start(Tag::Strong));
        }
        self.head = head;
    }

    fn end_cell(&mut self) {
        let Some(table) = self.tables.last_mut() else { return };
        if !table.shown {
            return self.paragraph();
        }
        if !std::mem::take(&mut table.cell) {
            return;
        }
        if std::mem::take(&mut self.head) {
            self.out.push(Event::End(TagEnd::Strong));
        }
        for _ in 0..=std::mem::take(&mut table.span) {
            self.out.push(Event::End(TagEnd::TableCell));
        }
        self.started = false;
        self.space = false;
    }

    fn end_row(&mut self) {
        self.end_cell();
        if let Some(table) = self.tables.last_mut() {
            table.row = false;
        }
    }

    fn end_table(&mut self) {
        self.end_row();
        if self.tables.pop().is_some_and(|t| t.shown) {
            self.out.push(Event::End(TagEnd::Table));
        }
        self.started = false;
    }
}

/// What a short web page says, as plain text: a line for each paragraph, heading, list item and table row.
pub fn html_text(bytes: &[u8]) -> String {
    let html = decoded(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned());
    let mut out = String::new();
    for event in read(&html).0 {
        match event {
            Event::Text(text) | Event::Code(text) => out.push_str(&text),
            Event::SoftBreak | Event::End(TagEnd::TableCell) => out.push(' '),
            Event::HardBreak | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::TableRow | TagEnd::TableHead) => {
                out.push('\n')
            }
            _ => {}
        }
    }
    let lines: Vec<String> = out.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use pulldown_cmark::Event;

    use super::read;

    /// The words a page gives, a line for each block.
    fn text(html: &str) -> String {
        let mut out = String::new();
        for event in read(html).0 {
            match event {
                Event::Text(t) | Event::Code(t) => out.push_str(&t),
                Event::HardBreak | Event::Start(pulldown_cmark::Tag::Table(_) | pulldown_cmark::Tag::TableRow | pulldown_cmark::Tag::Item) => {
                    out.push('\n')
                }
                Event::End(pulldown_cmark::TagEnd::Paragraph | pulldown_cmark::TagEnd::Heading(_)) => out.push('\n'),
                Event::End(pulldown_cmark::TagEnd::TableCell) => out.push('|'),
                _ => {}
            }
        }
        out.lines().filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
    }

    /// White space collapses as in a browser, also between emphasis and its neighbours, and references are decoded.
    #[test]
    fn a_page_reads_as_a_browser_shows_it() {
        let page = "<!doctype html><head><title> My \n page </title><style>p{color:red}</style></head>\n<body>\n <h1>One  <em>two</em> three</h1>\n\
                    <p>Caf&eacute;\n  &amp; <b>bar</b> <i>baz</i>, end<br>next\n<p>Unclosed<script>if (a < b) alert('<p>no</p>')</script> too</body>";
        assert_eq!(text(page), "One two three\nCafé & bar baz, end\nnext\nUnclosed too");
        assert_eq!(read(page).1.as_deref(), Some("My page"));
    }

    /// What a page hides stays out, however deep, and what follows it is read.
    #[test]
    fn hidden_parts_are_left_out() {
        let page = "<p>a<span style='display : none'>x<span>y</span>z</span>b</p><div hidden><p>no<img alt=no></div><p>c<img alt='a cat' hidden></p>";
        assert_eq!(text(page), "ab\nc");
    }

    /// A table of data keeps its rows and columns; the tables that lay a page out, tables around tables, are read as text.
    #[test]
    fn data_tables_are_tables_and_layout_tables_are_not() {
        let data = "<table><tr><th colspan=2>Head<tr><td>1<p>2</p><td>3</table>";
        assert_eq!(text(data), "Head||\n1\n2|3|");
        let layout = format!("<table><tr><td>Hello</td><td>{data}</td></tr></table><p>After");
        assert_eq!(text(&layout), "Hello\nHead||\n1\n2|3|\nAfter");
    }

    /// Broken markup ends in some text, never in a panic or a table left open.
    #[test]
    fn broken_markup_is_read_to_its_end() {
        for page in [
            "</p></ul></table></td>",
            "<table><td>a<table><tr></b></i>",
            "<pre><pre>a</pre>",
            "<li><li><h1><h2></h1>",
            "<p",
            "<div hidden>a",
            "<ol start=-5><li>a",
        ] {
            let _ = text(page);
            let _ = crate::from_html("t", page.as_bytes(), crate::LETTER);
        }
        let deep = "<ul><li>".repeat(3_000) + "x";
        assert!(crate::from_html("t", deep.as_bytes(), crate::LETTER).is_ok());
    }

    /// A page that declares its character set is read in it.
    #[test]
    fn the_declared_character_set_is_used() {
        let page = [b"<meta charset=windows-1250><p>" as &[u8], &[0x9A, 0xE8]].concat();
        assert_eq!(text(&super::decoded(&page).unwrap()), "šč");
    }
}
