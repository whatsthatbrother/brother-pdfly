//! Excel (.xlsx) through craft-xlsx: one sheet per page that has text. The page's tables keep their columns and
//! rows; the paragraphs around them stand in the first column, in reading order.

use std::collections::{HashMap, HashSet};

use craft_xlsx::{
    Alignment, Border, BorderEdge, BorderStyle, Cell as XCell, CellRef, CellStyle, CellValue, Color, ColorSource, Column, Document, Fill, Font,
    Pattern, PatternFill, Range, Row, SheetEntry, SheetKind, StringItem, Styles, VAlign, Visibility, Workbook, Worksheet, Xf,
};

use super::as_docx::rgb8;
use super::cell_value::Habits;
use super::layout::{Page, body_size, flowing_paragraphs, para_level, paragraph_rect, reading_order};
use super::sheet_tables::{SheetCell, SheetTable, find};

/// The most characters a cell holds. Longer text goes on in the cells below it, so none is lost.
const MAX_CELL: usize = 32_767;
/// The widest column, and the size the widths are counted at: a digit of the default font is 5.25 pt wide.
const MAX_WIDTH: f64 = 255.0;
const DIGIT: f64 = 5.25;
const FONT: &str = "Calibri";
const FONT_SIZE: f64 = 11.0;

/// How a cell looks: what its format is made from, and found again by.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
struct Look {
    bold: bool,
    italic: bool,
    color: [u8; 3],
    /// In half points, as a key has to be exact.
    size: u32,
    /// Top, left, bottom and right lines.
    edges: [bool; 4],
    table: bool,
    /// The number format's id.
    format: u32,
}

impl Look {
    fn new(bold: bool, italic: bool, color: [f64; 3], size: f64) -> Self {
        // Excel's sizes go from 1 to 409 points.
        let size = if size.is_finite() { size.clamp(1.0, 409.0) } else { FONT_SIZE };
        Self { bold, italic, color: rgb8(color), size: (size * 2.0).round() as u32, ..Self::default() }
    }

    fn font(self) -> Font {
        let [r, g, b] = self.color.map(u32::from);
        let color = (self.color != [0; 3]).then_some(Color { source: ColorSource::Rgb(0xFF00_0000 | r << 16 | g << 8 | b), tint: 0.0 });
        let on = |set: bool| set.then_some(true);
        Font {
            name: Some(FONT.into()),
            size: Some(f64::from(self.size) / 2.0),
            bold: on(self.bold),
            italic: on(self.italic),
            color,
            ..Font::default()
        }
    }

    fn border(self) -> Border {
        let [top, left, bottom, right] = self.edges.map(|on| on.then_some(BorderEdge { style: BorderStyle::Thin, color: None }));
        Border { top, left, bottom, right, ..Border::default() }
    }
}

/// The workbook while its sheets are filled: each text and each look is held once.
struct Book {
    strings: Vec<StringItem>,
    string_at: HashMap<String, u32>,
    styles: Styles,
    style_at: HashMap<Look, u32>,
    format_at: HashMap<String, u32>,
    habits: Habits,
}

impl Book {
    fn new() -> Self {
        let plain = Font { name: Some(FONT.into()), size: Some(FONT_SIZE), ..Font::default() };
        let fill = |pattern| Fill::Pattern(PatternFill { pattern: Some(pattern), ..PatternFill::default() });
        let styles = Styles {
            fonts: vec![plain],
            // Excel takes the first two for itself, whatever they say.
            fills: vec![fill(Pattern::None), fill(Pattern::Gray125)],
            borders: vec![Border::default()],
            cell_style_xfs: vec![Xf::default()],
            cell_xfs: vec![Xf { xf_id: Some(0), ..Xf::default() }],
            cell_styles: vec![CellStyle { name: "Normal".into(), builtin_id: Some(0), ..CellStyle::default() }],
            ..Styles::default()
        };
        Self {
            strings: Vec::new(),
            string_at: HashMap::new(),
            styles,
            style_at: HashMap::new(),
            format_at: HashMap::new(),
            habits: Habits::default(),
        }
    }

    fn text(&mut self, text: &str) -> CellValue {
        if text.is_empty() {
            return CellValue::Empty;
        }
        let next = self.strings.len() as u32;
        let at = *self.string_at.entry(text.to_owned()).or_insert(next);
        if at == next {
            self.strings.push(StringItem::plain(text));
        }
        CellValue::Shared(at)
    }

    /// `text` as the value it is, and the format that shows it; `None` when it is but text.
    fn value(&mut self, text: &str) -> Option<(CellValue, u32)> {
        let value = self.habits.value(text)?;
        let next = OWN_FORMATS + self.format_at.len() as u32;
        let format = match value.format.as_str() {
            "General" => 0,
            code => *self.format_at.entry(code.to_owned()).or_insert_with(|| {
                self.styles.num_fmts.push((next, code.to_owned()));
                next
            }),
        };
        Some((CellValue::Number(value.number), format))
    }

    fn style(&mut self, look: Look) -> u32 {
        if let Some(at) = self.style_at.get(&look) {
            return *at;
        }
        let font_id = slot(&mut self.styles.fonts, look.font());
        let border_id = slot(&mut self.styles.borders, look.border());
        let alignment = look.table.then(|| Alignment { vertical: Some(VAlign::Top), wrap_text: true, ..Alignment::default() });
        let at = self.styles.cell_xfs.len() as u32;
        self.styles.cell_xfs.push(Xf { num_fmt_id: look.format, font_id, border_id, xf_id: Some(0), alignment, el: applied(), ..Xf::default() });
        self.style_at.insert(look, at);
        at
    }
}

/// The first id a number format of the file's own can have.
const OWN_FORMATS: u32 = 164;

/// Where `value` is in `list`, put there if it wasn't.
fn slot<T: PartialEq>(list: &mut Vec<T>, value: T) -> u32 {
    let at = list.iter().position(|v| *v == value).unwrap_or_else(|| {
        list.push(value);
        list.len() - 1
    });
    at as u32
}

/// The flags that make a reader take the font, the lines and the alignment from the cell's format.
fn applied() -> craft_xml::El {
    craft_xml::El::new("xf").with_attr("applyNumberFormat", 1).with_attr("applyFont", 1).with_attr("applyBorder", 1).with_attr("applyAlignment", 1)
}

/// `text` in pieces a cell can hold.
fn pieces(text: &str) -> Vec<&str> {
    let mut rest = text;
    let mut out = Vec::new();
    // Counted in UTF-16 units, as Excel does.
    while let Some((end, _)) = rest
        .char_indices()
        .scan(0, |n, (i, c)| {
            *n += c.len_utf16();
            Some((i, *n))
        })
        .find(|(_, n)| *n > MAX_CELL)
    {
        let (now, later) = rest.split_at(end);
        out.push(now);
        rest = later;
    }
    out.push(rest);
    out
}

/// One page's sheet while it is filled.
#[derive(Default)]
struct Sheet {
    rows: Vec<Row>,
    /// The row the next item starts at.
    next: u32,
    widths: Vec<f64>,
    merges: Vec<Range>,
}

impl Sheet {
    fn row(&mut self, cells: Vec<XCell>) {
        if self.next < craft_xlsx::MAX_ROWS {
            self.rows.push(Row { index: self.next, cells, ..Row::default() });
            self.next += 1;
        }
    }

    /// `text` in the first column, over as many rows as it needs.
    fn lines(&mut self, book: &mut Book, text: &str, look: Look) {
        for piece in pieces(text).into_iter().filter(|piece| !piece.is_empty()) {
            let cell = XCell { at: CellRef::new(self.next, 0), style: book.style(look), value: book.text(piece), ..XCell::default() };
            self.row(vec![cell]);
        }
    }

    fn table(&mut self, book: &mut Book, table: &SheetTable) {
        // An empty row before and after it: a table that touches other cells is one with them for Excel, which
        // sorts and filters them together.
        if self.rows.last().is_some_and(|row| row.index + 1 == self.next) {
            self.next += 1;
        }
        let ends = table.columns.iter().skip(1).copied().chain([table.rect[2]]);
        for (at, (left, right)) in table.columns.iter().zip(ends).enumerate() {
            let width = ((right - left) / DIGIT + 1.0).clamp(1.0, MAX_WIDTH);
            match self.widths.get_mut(at) {
                Some(w) => *w = w.max(width),
                None => self.widths.push(width),
            }
        }
        let top = self.next;
        let mut rows: Vec<Vec<XCell>> = vec![Vec::new(); table.rows];
        let mut later = Vec::new();
        // Where one number starts with a zero, the column holds codes.
        let is_code = |text: &str| text.len() > 1 && text.starts_with('0') && text.bytes().all(|b| b.is_ascii_digit());
        let codes: HashSet<usize> =
            table.cells.iter().filter(|c| c.block.as_ref().is_some_and(|b| is_code(b.text.trim()))).map(|c| c.column).collect();
        for cell in &table.cells {
            let plain = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
            let value = cell.block.as_ref().filter(|b| !(codes.contains(&cell.column) && plain(b.text.trim()))).and_then(|b| book.value(&b.text));
            self.cell(book, table, (top, cell, value), &mut rows, &mut later);
        }
        for mut cells in rows {
            cells.sort_by_key(|cell| cell.at.col);
            // Text over the end of its cell may meet the next one's; the first keeps the place.
            cells.dedup_by_key(|cell| cell.at.col);
            self.row(cells);
        }
        for text in later {
            self.lines(book, &text, Look::new(false, false, [0.0; 3], FONT_SIZE));
        }
        self.next += 1;
    }

    /// Puts `cell` of a table whose first row is `top` into its `rows`, and what it cannot hold into `later`.
    fn cell(
        &mut self,
        book: &mut Book,
        table: &SheetTable,
        (top, cell, number): (u32, &SheetCell, Option<(CellValue, u32)>),
        rows: &mut [Vec<XCell>],
        later: &mut Vec<String>,
    ) {
        let deep = cell.span[0].clamp(1, table.rows.saturating_sub(cell.row).max(1));
        let wide = cell.span[1].clamp(1, table.columns.len().saturating_sub(cell.column).max(1));
        let look = cell.block.as_ref().map_or_else(|| Look::new(false, false, [0.0; 3], FONT_SIZE), |b| Look::new(b.bold, b.italic, b.color, b.size));
        let text = cell.block.as_ref().map(|b| pieces(&b.text)).unwrap_or_default();
        later.extend(text.iter().skip(1).map(|piece| (*piece).to_owned()));
        for (down, row) in rows.iter_mut().skip(cell.row).take(deep).enumerate() {
            for across in 0..wide {
                // Every place a cell covers has the lines on its side, or a reader draws only the first one's.
                let [above, before, below, after] = cell.edges;
                let edges = [above && down == 0, before && across == 0, below && down + 1 == deep, after && across + 1 == wide];
                let first = down == 0 && across == 0;
                let value = match &number {
                    _ if !first => CellValue::Empty,
                    Some((value, _)) => value.clone(),
                    None => book.text(text.first().copied().unwrap_or_default()),
                };
                if value != CellValue::Empty || edges != [false; 4] {
                    let at = CellRef::new(top + (cell.row + down) as u32, (cell.column + across) as u32);
                    row.push(XCell {
                        at,
                        style: book.style(Look { edges, table: true, format: number.as_ref().map_or(0, |n| n.1), ..look }),
                        value,
                        ..XCell::default()
                    });
                }
            }
        }
        if deep > 1 || wide > 1 {
            let at = |row: usize, column: usize| CellRef::new(top + row as u32, column as u32);
            self.merges.push(Range::new(at(cell.row, cell.column), at(cell.row + deep - 1, cell.column + wide - 1)));
        }
    }

    fn finish(self) -> Worksheet {
        let mut sheet = Worksheet { rows: self.rows, ..Worksheet::default() };
        sheet.part.merges = self.merges;
        let column = |(at, width): (usize, f64)| Column {
            first: at as u32,
            last: at as u32,
            width: Some((width * 100.0).round() / 100.0),
            custom_width: true,
            ..Column::default()
        };
        sheet.part.columns = self.widths.into_iter().enumerate().map(column).collect();
        sheet
    }
}

/// What a sheet holds, from the top.
enum Part {
    /// A paragraph and its look, and whether it stands in the page's margin, as a running head does.
    Text(String, Look, bool),
    Table(SheetTable),
}

/// The part of a page's height at its top and foot that running heads and page numbers stand in.
const MARGIN: f64 = 0.12;
/// How near the foot of its page a table ends, and the top of the next one goes on, as parts of the page's height.
const NEAR_EDGE: f64 = 0.35;
/// The most rows at the top of a table that may be repeated on its next page.
const MAX_HEAD: usize = 3;

/// A page's tables and paragraphs in reading order.
fn parts_of(page: &Page, body: f64) -> Vec<Part> {
    let (tables, text) = find(page);
    let mut parts: Vec<([f64; 4], f64, Part)> = tables.into_iter().map(|table| (table.rect, body, Part::Table(table))).collect();
    for runs in flowing_paragraphs(&text, &[], body) {
        let Some(first) = runs.first().map(|run| run.block) else { continue };
        let right = runs.iter().map(|run| run.block.rect[2]).fold(first.rect[2], f64::max);
        let heading = para_level(&runs, body) > 0;
        let rect = paragraph_rect(&runs, right);
        let look = Look::new(first.bold || heading, first.italic, first.color, first.size);
        let margin = rect[3] <= page.height * MARGIN || rect[1] >= page.height * (1.0 - MARGIN);
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        parts.push((rect, first.size, Part::Text(text.trim().to_owned(), look, margin)));
    }
    reading_order(page, parts)
}

/// Where in `parts` the table is that has only running heads after it (or before it, from the other end).
fn at_edge<'a>(mut parts: impl Iterator<Item = (usize, &'a Part)>) -> Option<(usize, &'a SheetTable)> {
    parts.find(|(_, part)| !matches!(part, Part::Text(_, _, true))).and_then(|(at, part)| match part {
        Part::Table(table) => Some((at, table)),
        Part::Text(..) => None,
    })
}

/// The text of a table's `row`, by column.
fn row_text(table: &SheetTable, row: usize) -> Vec<(usize, &str)> {
    let mut out: Vec<(usize, &str)> =
        table.cells.iter().filter(|c| c.row == row).filter_map(|c| Some((c.column, c.block.as_ref()?.text.as_str()))).collect();
    out.sort_unstable();
    out
}

/// Whether two tables have the same columns: each stands over its like, and over no other.
fn same_columns(above: &SheetTable, below: &SheetTable) -> bool {
    let spans = |table: &SheetTable| -> Vec<[f64; 2]> { table.columns.iter().zip(&table.ends).map(|(a, b)| [*a, *b]).collect() };
    let (a, b) = (spans(above), spans(below));
    let over = |a: &[f64; 2], b: &[f64; 2]| a[1].min(b[1]) - a[0].max(b[0]) > 1.0;
    let next = |a: &[[f64; 2]], b: &[[f64; 2]]| a.iter().zip(b.iter().skip(1)).any(|(a, b)| over(a, b));
    a.len() == b.len() && a.iter().zip(&b).all(|(a, b)| over(a, b)) && !next(&a, &b) && !next(&b, &a)
}

/// Puts the table at the top of `next` on the end of the one at the foot of `parts`, when it is the same one going on.
/// The rows of its heading that are said again are left out. What stands in the margins between the two comes after it.
fn go_on(parts: &mut Vec<Part>, page: &Page, next: Vec<Part>, next_page: &Page) -> Result<(), Vec<Part>> {
    let found = at_edge(parts.iter().enumerate().rev()).zip(at_edge(next.iter().enumerate()));
    let Some(((last, above), (first, below))) = found else { return Err(next) };
    let columns = same_columns(above, below);
    let edges = above.rect[1] <= page.height * NEAR_EDGE && below.rect[3] >= next_page.height * (1.0 - NEAR_EDGE);
    if !columns || !edges || (page.width - next_page.width).abs() > 1.0 {
        return Err(next);
    }
    let whole = |row: usize| !below.cells.iter().any(|c| c.row < row && c.row + c.span[0] > row);
    let same = |row: &usize| {
        *row < above.rows && *row + 1 < below.rows && !row_text(below, *row).is_empty() && row_text(above, *row) == row_text(below, *row)
    };
    let mut again = (0..MAX_HEAD).take_while(same).count();
    while !whole(again) {
        again -= 1;
    }
    let tail = parts.split_off(last + 1);
    let mut heads = tail;
    for (at, part) in next.into_iter().enumerate() {
        match (part, parts.get_mut(last)) {
            (Part::Table(table), Some(Part::Table(above))) if at == first => {
                let from = above.rows;
                above.rows += table.rows - again;
                above.cells.extend(table.cells.into_iter().filter(|c| c.row >= again).map(|c| SheetCell { row: from + c.row - again, ..c }));
                // It ends where this one does, for the page after.
                above.rect = [above.rect[0].min(table.rect[0]), table.rect[1], above.rect[2].max(table.rect[2]), above.rect[3]];
                parts.append(&mut heads);
            }
            (part, _) if at < first => heads.push(part),
            (part, _) => parts.push(part),
        }
    }
    Ok(())
}

/// An Excel workbook (.xlsx): a sheet for each of `pages` that has text, named after its number. A table that goes on
/// over the next page stays one, on one sheet with the rest of those pages. Pictures and drawings are left out. The
/// blocks of a page do best as pieces of rows, since paragraphs may run over columns. A document without text gives
/// one empty sheet, as a workbook has to have one.
pub fn xlsx(pages: &[Page]) -> Vec<u8> {
    xlsx_numbered(pages, &[])
}

/// [`xlsx`] of pages that are only some of a document's, with their `numbers` in it for the names of the sheets.
pub fn xlsx_numbered(pages: &[Page], numbers: &[usize]) -> Vec<u8> {
    let number = |at: usize| numbers.get(at).copied().unwrap_or(at + 1);
    let body = body_size(pages);
    // Each with its first and last page.
    let mut groups: Vec<(usize, usize, Vec<Part>)> = Vec::with_capacity(pages.len().max(1));
    for (at, page) in pages.iter().enumerate() {
        let mut parts = parts_of(page, body);
        if let Some((_, last, before)) = groups.last_mut()
            && let Some(above) = pages.get(*last)
        {
            match go_on(before, above, parts, page) {
                Ok(()) => {
                    *last = at;
                    continue;
                }
                Err(own) => parts = own,
            }
        }
        groups.push((at, at, parts));
    }
    let tables = groups.iter().flat_map(|(_, _, parts)| parts).filter_map(|part| if let Part::Table(table) = part { Some(table) } else { None });
    let mut book = Book::new();
    book.habits = Habits::of(tables.flat_map(|table| &table.cells).filter_map(|cell| Some(cell.block.as_ref()?.text.as_str())));
    let mut sheets: Vec<(String, Sheet)> = Vec::with_capacity(groups.len().max(1));
    for (first, last, parts) in groups {
        let mut sheet = Sheet::default();
        for part in parts {
            match part {
                Part::Text(text, look, _) => sheet.lines(&mut book, &text, look),
                Part::Table(table) => sheet.table(&mut book, &table),
            }
        }
        let name = if first == last { format!("Page {}", number(first)) } else { format!("Pages {}-{}", number(first), number(last)) };
        if !sheet.rows.is_empty() {
            sheets.push((name, sheet));
        }
    }
    if sheets.is_empty() {
        sheets.push(("Page 1".into(), Sheet::default()));
    }
    let entry = |(at, (name, _)): (usize, &(String, Sheet))| SheetEntry {
        name: name.clone(),
        sheet_id: at as u32 + 1,
        visibility: Visibility::Visible,
        rel_id: String::new(),
        kind: SheetKind::Worksheet,
        part: None,
    };
    let workbook = Workbook { sheets: sheets.iter().enumerate().map(entry).collect(), ..Workbook::default() };
    let worksheets = sheets.into_iter().map(|(_, sheet)| Some(sheet.finish())).collect();
    let document = Document { workbook, worksheets, shared_strings: book.strings, styles: Some(book.styles), ..Document::default() };
    // Refused only when sheets and worksheets don't match, which they do here.
    document.write().unwrap_or_default()
}

#[cfg(test)]
mod tests;
