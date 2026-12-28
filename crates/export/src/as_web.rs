//! HTML and Markdown of pages whose text is known with its places ([`Details`]): the tables of the Excel and Word exports,
//! lists as lists, and links.

use std::collections::HashSet;

use craft_html::standalone::{self as html, esc, wrap_inline};
use craft_markdown::extracted::{TableCell, Writer};
use craft_wordmodel::props::Align;
use craft_wordmodel::section::NumFormat;

use crate::as_docx::{rgb8, room_for};
use crate::as_html::language_tag;
use crate::as_word::{Marker, marker_of};
use crate::grid_look::{GridLook, behind, cell_runs};
use crate::layout::{Block, Image, Page, Run, Table, body_size, reading_order};
use crate::page_parts::{Details, What, centre, holds, parts_of, take, union};
use crate::sheet_tables::SheetTable;

/// Stand around linked text until the shared Markdown writer has escaped it. No text has them: they are no characters.
const OPEN: char = '\u{FDD0}';
const CLOSE: char = '\u{FDD1}';

/// Marks whose left edges are this near, in points, are of one list; one further right is in a list of its own inside.
const SAME_LIST: f64 = 6.0;

/// Text in one look.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    text: String,
    bold: bool,
    italic: bool,
    color: [u8; 3],
    link: Option<String>,
}

impl Span {
    fn of(text: String, block: &Block) -> Self {
        let text = text.replace([OPEN, CLOSE], "");
        Self { text, bold: block.bold, italic: block.italic, color: rgb8(block.color), link: None }
    }
}

struct WebCell {
    row: usize,
    column: usize,
    /// How many rows and columns it covers.
    span: [usize; 2],
    spans: Vec<Span>,
    align: Option<Align>,
    fill: Option<[u8; 3]>,
}

struct WebTable {
    rows: usize,
    columns: usize,
    cells: Vec<WebCell>,
}

enum Web<'a> {
    Para { spans: Vec<Span>, level: u8 },
    Item { marker: Marker, x: f64, spans: Vec<Span> },
    Table(WebTable),
    Picture(&'a Image),
    PageBreak,
}

/// Linked text of a page: its words, where they stand and the address.
struct Anchor<'a> {
    text: String,
    at: [f64; 2],
    url: &'a str,
}

/// The linked words of `page`. A link covers a box of the page, so of a text that goes on beside it the words are taken
/// whose middle, their letters taken as equally wide, is in the box.
fn anchors(details: &Details) -> Vec<Anchor<'_>> {
    let mut budget = 2_000_000usize;
    let mut out = Vec::new();
    for (rect, url) in &details.links {
        for piece in &details.pieces {
            budget = budget.saturating_sub(1);
            if budget == 0 {
                return out;
            }
            let [_, y] = centre(piece.rect);
            if y < rect[1] || y > rect[3] || piece.rect[2] <= rect[0] || piece.rect[0] >= rect[2] {
                continue;
            }
            let letters = piece.text.chars().count().max(1) as f64;
            let wide = (piece.rect[2] - piece.rect[0]) / letters;
            let (mut from, mut at) = (None, 0usize);
            let mut end = 0;
            for word in piece.text.split_inclusive(' ') {
                let before = piece.text.get(..at).map_or(0, |t| t.chars().count()) as f64;
                let long = word.trim_end().chars().count() as f64;
                let middle = piece.rect[0] + (before + long / 2.0) * wide;
                if long > 0.0 && rect[0] <= middle && middle <= rect[2] {
                    from = from.or(Some(at));
                    end = at + word.trim_end().len();
                }
                at += word.len();
            }
            if let Some(text) = from.and_then(|from| piece.text.get(from..end)) {
                out.push(Anchor { text: text.to_owned(), at: centre(piece.rect), url });
            }
        }
    }
    out
}

/// `spans` with the linked words among them. The anchors stand in `rect` and come in reading order.
fn linked(spans: Vec<Span>, rect: [f64; 4], anchors: &[Anchor]) -> Vec<Span> {
    let text: String = spans.iter().map(|s| s.text.as_str()).collect();
    let mut found: Vec<(std::ops::Range<usize>, &str)> = Vec::new();
    let mut from = 0;
    for anchor in anchors.iter().filter(|a| holds(rect, a.at, 1.0)) {
        // A word cut at the line's end is whole in the paragraph.
        let words = anchor.text.trim_end_matches('-');
        let Some(at) = text.get(from..).and_then(|t| t.find(words)).filter(|_| !words.is_empty()) else { continue };
        let range = from + at..from + at + words.len();
        from = range.end;
        match found.last_mut() {
            Some((last, url)) if *url == anchor.url && text.get(last.end..range.start).is_some_and(|t| t.trim().is_empty()) => last.end = range.end,
            _ => found.push((range, anchor.url)),
        }
    }
    if found.is_empty() {
        return spans;
    }
    let mut out = Vec::new();
    let mut start = 0;
    for span in spans {
        let end = start + span.text.len();
        let mut at = start;
        let mut push = |from: usize, to: usize, link: Option<&str>| {
            if let Some(text) = text.get(from..to).filter(|t| !t.is_empty()) {
                out.push(Span { text: text.to_owned(), link: link.map(str::to_owned), ..span.clone() });
            }
        };
        for (range, url) in found.iter().filter(|(r, _)| r.start < end && r.end > start) {
            push(at, range.start.max(at), None);
            push(range.start.max(at), range.end.min(end), Some(url));
            at = range.end.min(end);
        }
        push(at, end, None);
        start = end;
    }
    out
}

fn spans_of(runs: &[Run]) -> Vec<Span> {
    runs.iter().map(|run| Span::of(run.text.clone(), run.block)).collect()
}

/// `spans` without their first `cut` characters.
fn without_mark(spans: Vec<Span>, mut cut: usize) -> Vec<Span> {
    let mut out = Vec::with_capacity(spans.len());
    for mut span in spans {
        let long = span.text.chars().count();
        if cut >= long {
            cut -= long;
            continue;
        }
        span.text = span.text.chars().skip(cut).collect();
        cut = 0;
        out.push(span);
    }
    out
}

fn grid(table: &SheetTable, page: &Page, details: &Details, anchors: &[Anchor]) -> WebTable {
    let look = GridLook::of(table, details);
    let cells = table.cells.iter().enumerate().map(|(at, cell)| {
        let room = look.room(table, cell.column, cell.span[1].max(1));
        let runs = cell_runs(details, cell, room);
        let pieces = || runs.iter().filter_map(|(_, i)| details.pieces.get(*i));
        let spans = runs.iter().filter_map(|(text, i)| Some(Span::of(text.clone(), details.pieces.get(*i)?))).collect();
        let rect = pieces().map(|b| b.rect).reduce(union);
        WebCell {
            row: cell.row,
            column: cell.column,
            span: cell.span,
            spans: rect.map_or(Vec::new(), |rect| linked(spans, rect, anchors)),
            align: look.align.get(at).copied().flatten(),
            fill: rect.and_then(|rect| behind(page, details, rect)),
        }
    });
    WebTable { rows: table.rows, columns: table.columns.len(), cells: cells.collect() }
}

/// A table found by the paragraphs alone.
fn plain(table: &Table) -> WebTable {
    let mut cells = Vec::new();
    for (row, own) in table.rows.iter().enumerate() {
        let mut column = 0;
        for cell in own {
            let span = Span { text: cell.text.clone(), bold: cell.bold, italic: cell.italic, color: rgb8(cell.color), link: None };
            cells.push(WebCell { row, column, span: [1, cell.span.max(1)], spans: vec![span], align: None, fill: None });
            column += cell.span.max(1);
        }
    }
    WebTable { rows: table.rows.len(), columns: table.cols.len(), cells }
}

/// The pages in reading order.
fn read<'a>(pages: &'a [Page], details: &[Details]) -> Vec<Web<'a>> {
    let body = body_size(pages);
    let none = Details::default();
    let mut out = Vec::new();
    for (at, page) in pages.iter().enumerate() {
        if at > 0 {
            out.push(Web::PageBreak);
        }
        let details = details.get(at).unwrap_or(&none);
        let anchors = anchors(details);
        let mut taken = take(page, details, &HashSet::new());
        let grids = std::mem::take(&mut taken.grids);
        let mut parts = Vec::new();
        for part in parts_of(page, details, &taken, grids, body, true) {
            let rect = part.rect;
            let (high, web) = match part.what {
                What::Picture(im) => ((rect[3] - rect[1]).max(body), Web::Picture(im)),
                What::Grid(table) => (body, Web::Table(grid(&table, page, details, &anchors))),
                What::Table(table) => (body, Web::Table(plain(&table))),
                What::Text { runs, level } => {
                    let size = runs.first().map_or(body, |r| r.block.size);
                    (size, Web::Para { spans: linked(spans_of(&runs), rect, &anchors), level })
                }
            };
            parts.push((rect, high, (rect[0], web)));
        }
        let from = out.len();
        let mut lefts = Vec::new();
        for (left, web) in reading_order(page, parts) {
            lefts.push(left);
            out.push(web);
        }
        list_items(out.get_mut(from..).unwrap_or_default(), &lefts);
    }
    out
}

/// Makes list items of the paragraphs that start with a bullet, or with a number or dash another one goes on from.
fn list_items(web: &mut [Web], lefts: &[f64]) {
    let mut marked: Vec<(usize, Marker, usize, f64)> = Vec::new();
    for (at, (item, left)) in web.iter().zip(lefts).enumerate() {
        let Web::Para { spans, level: 0 } = item else { continue };
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        if let Some((marker, cut)) = marker_of(&text) {
            marked.push((at, marker, cut, *left));
        }
    }
    let goes_with = |a: &(usize, Marker, usize, f64), b: &(usize, Marker, usize, f64)| {
        a.1.kind() == b.1.kind() && (a.3 - b.3).abs() <= SAME_LIST && (matches!(a.1, Marker::Dash(_)) || a.1.value().abs_diff(b.1.value()) == 1)
    };
    for (n, own) in marked.iter().enumerate() {
        let near = n.saturating_sub(20)..(n + 21).min(marked.len());
        let other = near.filter(|m| *m != n).filter_map(|m| marked.get(m)).any(|other| goes_with(own, other));
        if !matches!(own.1, Marker::Bullet(_)) && !other {
            continue;
        }
        if let Some(slot) = web.get_mut(own.0)
            && let Web::Para { spans, .. } = slot
        {
            *slot = Web::Item { marker: own.1, x: own.3, spans: without_mark(std::mem::take(spans), own.2) };
        }
    }
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// The spans as HTML, and the colour of the first, which what is around them has.
fn inline(spans: &[Span], bold: bool, simple: bool) -> (String, [u8; 3]) {
    let base = spans.iter().find(|s| !s.text.trim().is_empty()).map_or([0; 3], |s| s.color);
    let mut out = String::new();
    for span in spans {
        let text = esc(&span.text).replace('\n', "<br>");
        if text.trim().is_empty() {
            out.push_str(&text);
            continue;
        }
        let mut own = wrap_inline(text, span.bold && bold, span.italic);
        if !simple && span.color != base {
            own = format!("<span style=\"color:{}\">{own}</span>", hex(span.color));
        }
        match &span.link {
            Some(url) => out.push_str(&format!("<a href=\"{}\">{own}</a>", esc(url))),
            None => out.push_str(&own),
        }
    }
    (out, base)
}

fn style(rules: &[(&str, String)]) -> String {
    let rules: Vec<String> = rules.iter().filter(|(_, value)| !value.is_empty()).map(|(name, value)| format!("{name}:{value}")).collect();
    if rules.is_empty() { String::new() } else { format!(" style=\"{}\"", rules.join(";")) }
}

fn color(rgb: [u8; 3], simple: bool) -> String {
    if simple || rgb == [0; 3] { String::new() } else { hex(rgb) }
}

fn table_html(table: &WebTable, simple: bool) -> String {
    let mut out = String::from("<table>\n");
    let mut covered = vec![0usize; table.columns.max(1)];
    for row in 0..table.rows {
        out.push_str("<tr>");
        let mut own: Vec<&WebCell> = table.cells.iter().filter(|c| c.row == row).collect();
        own.sort_by_key(|c| c.column);
        let mut own = own.into_iter().peekable();
        let mut column = 0;
        while column < covered.len() {
            let Some(cell) = own.next_if(|c| c.column <= column) else {
                // Covered by a cell of a row above, or empty.
                if covered.get(column).is_some_and(|until| *until <= row) {
                    out.push_str("<td></td>");
                }
                column += 1;
                continue;
            };
            let [down, across] = [cell.span[0].max(1), cell.span[1].max(1)];
            let (body, base) = inline(&cell.spans, true, simple);
            let mut tag = String::from("<td");
            if across > 1 {
                tag.push_str(&format!(" colspan=\"{across}\""));
            }
            if down > 1 {
                tag.push_str(&format!(" rowspan=\"{down}\""));
            }
            let align = match cell.align {
                Some(Align::Right) if !simple => "right",
                Some(Align::Center) if !simple => "center",
                _ => "",
            };
            let fill = cell.fill.filter(|_| !simple).map_or(String::new(), hex);
            out.push_str(&format!(
                "{tag}{}>{body}</td>",
                style(&[("color", color(base, simple)), ("text-align", align.into()), ("background", fill)])
            ));
            covered.iter_mut().skip(column).take(across).for_each(|until| *until = row + down);
            column += across;
        }
        out.push_str("</tr>\n");
    }
    out.push_str("</table>\n");
    out
}

struct List {
    x: f64,
    kind: String,
    value: u32,
    tag: &'static str,
}

/// Opens the item's list, or goes on with it, and the item.
fn open_item(out: &mut String, lists: &mut Vec<List>, marker: &Marker, x: f64) {
    let outer = lists.iter().take_while(|list| list.x < x - SAME_LIST).count();
    let (kind, value) = (marker.kind(), marker.value());
    let numbered = matches!(marker, Marker::Number { .. });
    let goes_on = lists.get(outer).is_some_and(|list| list.kind == kind && (!numbered || value == list.value + 1));
    close_lists(out, lists, if goes_on { outer + 1 } else { outer });
    if let Some(list) = lists.last_mut().filter(|_| goes_on) {
        list.value = value;
        out.push_str("</li>\n<li");
        return;
    }
    let tag = if numbered { "ol" } else { "ul" };
    let how = match marker {
        Marker::Number { format: NumFormat::LowerLetter, .. } => " type=\"a\"",
        Marker::Number { format: NumFormat::UpperLetter, .. } => " type=\"A\"",
        _ => "",
    };
    let start = if numbered && value > 1 { format!(" start=\"{value}\"") } else { String::new() };
    out.push_str(&format!("<{tag}{how}{start}>\n<li"));
    lists.push(List { x, kind, value, tag });
}

/// Closes all but the first `keep` lists.
fn close_lists(out: &mut String, lists: &mut Vec<List>, keep: usize) {
    while lists.len() > keep {
        if let Some(list) = lists.pop() {
            out.push_str(&format!("</li>\n</{}>\n", list.tag));
        }
    }
}

/// One HTML file, [`crate::html_with_language`] with what `details` tell; `simple` leaves colours and styles out.
pub fn html_with_details(pages: &[Page], details: &[Details], title: &str, simple: bool, language: Option<&str>) -> String {
    let shell = html::render(&[], title, simple, language_tag(language));
    let (head, foot) = shell.split_at(shell.rfind("</body>").unwrap_or(shell.len()));
    let mut out = head.to_owned();
    let mut lists: Vec<List> = Vec::new();
    let mut embedded: Vec<(String, &Image)> = Vec::new();
    for item in read(pages, details) {
        if let Web::Item { marker, x, spans } = &item {
            open_item(&mut out, &mut lists, marker, *x);
            let (body, base) = inline(spans, true, simple);
            out.push_str(&format!("{}>{body}", style(&[("color", color(base, simple))])));
            continue;
        }
        close_lists(&mut out, &mut lists, 0);
        match item {
            Web::Para { spans, level } => {
                let (body, base) = inline(&spans, level == 0, simple);
                if !body.trim().is_empty() {
                    let tag = if level == 0 { "p".to_owned() } else { format!("h{}", level.min(6)) };
                    out.push_str(&format!("<{tag}{}>{body}</{tag}>\n", style(&[("color", color(base, simple))])));
                }
            }
            Web::Table(table) => out.push_str(&table_html(&table, simple)),
            // HTML embeds each placement in full, so repeated pictures also consume the budget.
            Web::Picture(im) if room_for(&embedded, im) => {
                let mime = if im.ext == "jpg" { "image/jpeg" } else { "image/png" };
                out.push_str(&format!("<p><img alt=\"\" src=\"data:{mime};base64,{}\"></p>\n", html::base64(&im.bytes)));
                embedded.push((String::new(), im));
            }
            Web::Picture(_) | Web::Item { .. } => {}
            Web::PageBreak => out.push_str("<hr>\n"),
        }
    }
    close_lists(&mut out, &mut lists, 0);
    out.push_str(foot);
    out
}

/// The text of a table's cell, in one look.
struct MarkCell {
    text: String,
    bold: bool,
    italic: bool,
    span: usize,
}

impl TableCell for MarkCell {
    fn text(&self) -> &str {
        &self.text
    }
    fn bold(&self) -> bool {
        self.bold
    }
    fn italic(&self) -> bool {
        self.italic
    }
    fn span(&self) -> usize {
        self.span
    }
}

/// `text` with the marks around it if it is linked; the address waits in `urls`.
fn marked(span: &Span, urls: &mut Vec<String>) -> String {
    let text = span.text.replace('\n', " ");
    let Some(url) = span.link.as_ref().filter(|_| !text.trim().is_empty()) else { return text };
    urls.push(url.clone());
    let inner = text.trim();
    let lead = text.len() - text.trim_start().len();
    let (before, rest) = text.split_at(lead);
    format!("{before}{OPEN}{inner}{CLOSE}{}", rest.get(inner.len()..).unwrap_or_default())
}

/// What `write` writes, on its own, with its links in place of their marks.
fn block(urls: Vec<String>, write: impl FnOnce(&mut Writer)) -> String {
    let mut writer = Writer::new();
    write(&mut writer);
    let text = writer.finish();
    let mut out = String::with_capacity(text.len());
    let mut urls = urls.into_iter();
    for c in text.trim_end().chars() {
        match c {
            OPEN => out.push('['),
            CLOSE => {
                // In angle brackets an address may hold anything but them and line ends.
                let url = urls.next().unwrap_or_default().replace('<', "%3C").replace('>', "%3E").replace(['\n', '\r'], "");
                let bare = !url.contains([' ', '(', ')', '\\', '|', '*', '_']);
                out.push_str(&if bare { format!("]({url})") } else { format!("](<{}>)", url.replace('|', "%7C")) });
            }
            c => out.push(c),
        }
    }
    out
}

fn para_markdown(spans: &[Span], level: u8) -> String {
    let mut urls = Vec::new();
    // Heading weight comes from the heading marker, as in the HTML export.
    let runs: Vec<(String, bool, bool)> = spans.iter().map(|s| (marked(s, &mut urls), s.bold && level == 0, s.italic)).collect();
    block(urls, |w| w.paragraph(&runs.iter().map(|(text, bold, italic)| (text.as_str(), *bold, *italic)).collect::<Vec<_>>(), level))
}

fn table_markdown(table: &WebTable) -> String {
    let mut urls = Vec::new();
    let mut rows = Vec::with_capacity(table.rows);
    for row in 0..table.rows {
        let mut own: Vec<&WebCell> = table.cells.iter().filter(|c| c.row == row).collect();
        own.sort_by_key(|c| c.column);
        let mut out: Vec<MarkCell> = Vec::new();
        let mut column = 0;
        for cell in own {
            // Markdown has no cells over several rows: under one there are empty cells.
            let empty = || MarkCell { text: String::new(), bold: false, italic: false, span: 1 };
            out.extend((column..cell.column).map(|_| empty()));
            let seen = || cell.spans.iter().filter(|s| !s.text.trim().is_empty());
            let text = cell.spans.iter().map(|s| marked(s, &mut urls)).collect();
            let span = cell.span[1].max(1);
            out.push(MarkCell {
                text,
                bold: seen().all(|s| s.bold) && seen().count() > 0,
                italic: seen().all(|s| s.italic) && seen().count() > 0,
                span,
            });
            column = cell.column + span;
        }
        rows.push(out);
    }
    block(urls, |w| w.table(&rows))
}

/// Markdown, [`crate::markdown`] with what `details` tell. Pictures are left out.
pub fn markdown_with_details(pages: &[Page], details: &[Details]) -> String {
    let mut out = String::new();
    // How far the text of each open list stands in.
    let mut lists: Vec<(f64, usize, String)> = Vec::new();
    for item in read(pages, details) {
        let (text, together) = match item {
            Web::Item { marker, x, spans } => {
                // The items of a list, and of one inside it, follow each other without an empty line.
                let goes_on = lists.iter().any(|(left, _, kind)| (left - x).abs() <= SAME_LIST && *kind == marker.kind());
                lists.retain(|(left, ..)| *left < x - SAME_LIST);
                let inside = !lists.is_empty();
                let stands = lists.last().map_or(0, |(_, stands, _)| *stands);
                let mark = match &marker {
                    // Letters are no numbers to Markdown.
                    Marker::Number { value, format: NumFormat::Decimal, sign } => format!("{value}{sign} "),
                    Marker::Number { value, sign, .. } => {
                        format!(
                            "- {}{} ",
                            char::from_u32(u32::from('a') + value.saturating_sub(1)).unwrap_or('a'),
                            if *sign == ')' { "\\)" } else { "." }
                        )
                    }
                    _ => "- ".to_owned(),
                };
                let wide = if mark.starts_with('-') { 2 } else { mark.len() };
                lists.push((x, stands + wide, marker.kind()));
                (format!("{}{mark}{}", " ".repeat(stands), para_markdown(&spans, 0)), goes_on || inside)
            }
            other => {
                lists.clear();
                let text = match other {
                    Web::Para { spans, level } => para_markdown(&spans, level),
                    Web::Table(table) => table_markdown(&table),
                    Web::PageBreak => "---".to_owned(),
                    Web::Picture(_) | Web::Item { .. } => String::new(),
                };
                (text, false)
            }
        };
        if text.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push_str(if together { "\n" } else { "\n\n" });
        }
        out.push_str(&text);
    }
    out.push('\n');
    out
}

#[cfg(test)]
mod tests;
