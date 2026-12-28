//! Excel (.xlsx) through craft-xlsx: one sheet per page that has text. The page's tables keep their columns and
//! rows; the paragraphs around them stand in the first column, in reading order.

use std::collections::HashMap;

use craft_xlsx::{
    Alignment, Border, BorderEdge, BorderStyle, Cell as XCell, CellRef, CellStyle, CellValue, Color, ColorSource, Column, Document, Fill, Font,
    Pattern, PatternFill, Range, Row, SheetEntry, SheetKind, StringItem, Styles, VAlign, Visibility, Workbook, Worksheet, Xf,
};

use super::as_docx::rgb8;
use super::layout::{Page, Run, body_size, flowing_paragraphs, para_level, paragraph_rect, reading_order};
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
        Self { strings: Vec::new(), string_at: HashMap::new(), styles, style_at: HashMap::new() }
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

    fn style(&mut self, look: Look) -> u32 {
        if let Some(at) = self.style_at.get(&look) {
            return *at;
        }
        let font_id = slot(&mut self.styles.fonts, look.font());
        let border_id = slot(&mut self.styles.borders, look.border());
        let alignment = look.table.then(|| Alignment { vertical: Some(VAlign::Top), wrap_text: true, ..Alignment::default() });
        let at = self.styles.cell_xfs.len() as u32;
        self.styles.cell_xfs.push(Xf { font_id, border_id, xf_id: Some(0), alignment, el: applied(), ..Xf::default() });
        self.style_at.insert(look, at);
        at
    }
}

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
    craft_xml::El::new("xf").with_attr("applyFont", 1).with_attr("applyBorder", 1).with_attr("applyAlignment", 1)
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

    fn paragraph(&mut self, book: &mut Book, runs: &[Run], heading: bool) {
        let Some(first) = runs.first().map(|run| run.block) else { return };
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        let look = Look::new(first.bold || heading, first.italic, first.color, first.size);
        self.lines(book, text.trim(), look);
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
        for cell in &table.cells {
            self.cell(book, table, (top, cell), &mut rows, &mut later);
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
    fn cell(&mut self, book: &mut Book, table: &SheetTable, (top, cell): (u32, &SheetCell), rows: &mut [Vec<XCell>], later: &mut Vec<String>) {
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
                let value = if first { book.text(text.first().copied().unwrap_or_default()) } else { CellValue::Empty };
                if value != CellValue::Empty || edges != [false; 4] {
                    let at = CellRef::new(top + (cell.row + down) as u32, (cell.column + across) as u32);
                    row.push(XCell { at, style: book.style(Look { edges, table: true, ..look }), value, ..XCell::default() });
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
enum Part<'a> {
    /// A paragraph, and whether it is a heading.
    Text(Vec<Run<'a>>, bool),
    Table(SheetTable),
}

/// An Excel workbook (.xlsx): a sheet for each of `pages` that has text, named after its number. Pictures and
/// drawings are left out. The blocks of a page do best as pieces of rows, since paragraphs may run over columns. A document without text gives one empty sheet, as a workbook has to have one.
pub fn xlsx(pages: &[Page]) -> Vec<u8> {
    let mut book = Book::new();
    let mut sheets: Vec<(usize, Sheet)> = Vec::with_capacity(pages.len().max(1));
    let body = body_size(pages);
    for (at, page) in pages.iter().enumerate() {
        let (tables, text) = find(page);
        let mut parts: Vec<([f64; 4], f64, Part)> = tables.into_iter().map(|table| (table.rect, body, Part::Table(table))).collect();
        for runs in flowing_paragraphs(&text, &[], body) {
            let Some(first) = runs.first().map(|run| run.block) else { continue };
            let right = runs.iter().map(|run| run.block.rect[2]).fold(first.rect[2], f64::max);
            let level = para_level(&runs, body);
            parts.push((paragraph_rect(&runs, right), first.size, Part::Text(runs, level > 0)));
        }
        let mut sheet = Sheet::default();
        for part in reading_order(page, parts) {
            match part {
                Part::Text(runs, heading) => sheet.paragraph(&mut book, &runs, heading),
                Part::Table(table) => sheet.table(&mut book, &table),
            }
        }
        sheets.push((at + 1, sheet));
    }
    if sheets.is_empty() {
        sheets.push((1, Sheet::default()));
    }
    let all_empty = sheets.iter().all(|(_, sheet)| sheet.rows.is_empty());
    sheets.retain(|(number, sheet)| !sheet.rows.is_empty() || (all_empty && *number == 1));
    let entry = |(at, (number, _)): (usize, &(usize, Sheet))| SheetEntry {
        name: format!("Page {number}"),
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
