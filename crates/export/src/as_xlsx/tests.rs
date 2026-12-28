use craft_xlsx::{Document as Book, Limits};

use super::*;
use crate::layout::Block;
use crate::tests::table_page;

fn read(bytes: &[u8]) -> Book {
    let book = Book::read(bytes, &Limits::default()).unwrap();
    assert!(book.warnings.is_empty(), "{:?}", book.warnings);
    book
}

/// A sheet's texts by cell, as `A1=text`.
fn texts(book: &Book, sheet: usize) -> Vec<String> {
    let rows = &book.worksheets[sheet].as_ref().unwrap().rows;
    let shown = |cell: &XCell| match cell.value.resolve(&book.shared_strings, false) {
        craft_xlsx::Value::Text(text) => Some(format!("{}={text}", cell.at.a1())),
        craft_xlsx::Value::Number(number) => Some(format!("{}={number}", cell.at.a1())),
        _ => None,
    };
    rows.iter().flat_map(|row| &row.cells).filter_map(shown).collect()
}

/// The lines around the cell at `at`: top, left, bottom, right.
fn edges(book: &Book, at: &str) -> [bool; 4] {
    let at = CellRef::parse(at).unwrap();
    let sheet = book.worksheets[0].as_ref().unwrap();
    let cell = sheet.rows.iter().flat_map(|row| &row.cells).find(|cell| cell.at == at).unwrap();
    let styles = book.styles.as_ref().unwrap();
    let border = &styles.borders[styles.cell_xfs[cell.style as usize].border_id as usize];
    [&border.top, &border.left, &border.bottom, &border.right].map(|edge| edge.is_some_and(|edge| edge.style == BorderStyle::Thin))
}

#[test]
fn a_table_keeps_its_rows_columns_and_spans_and_the_text_after_it_stands_apart() {
    let mut page = table_page();
    // The sum stands at the right of its column.
    page.blocks.push(Block { text: "37.5".into(), rect: [470.0, 530.0, 492.0, 542.0], ..page.blocks[0].clone() });
    let book = read(&xlsx(&[page]));
    let texts = texts(&book, 0);
    let cells = ["A1=Meter", "B1=Unit", "C1=Reading", "A2=A1", "B2=kWh", "C2=37414", "A3=A2", "B3=kW", "A4=Totals", "C4=37.5"];
    assert_eq!(texts[..10], cells);
    // One empty row, so Excel doesn't take the text for a row of the table.
    assert!(texts[10].starts_with("A6=Notes follow"), "{texts:?}");
    let part = &book.worksheets[0].as_ref().unwrap().part;
    assert_eq!(part.merges.iter().map(Range::a1).collect::<Vec<_>>(), ["A4:B4"]);
    // The columns start at 72, 232 and 392 pt and the table ends at 496: two alike, and a narrower one.
    let widths: Vec<f64> = part.columns.iter().filter_map(|column| column.width).collect();
    assert!(widths.len() == 3 && widths[0] == widths[1] && widths[1] > widths[2], "{widths:?}");
}

#[test]
fn only_the_lines_the_page_draws_are_drawn() {
    let mut page = table_page();
    assert_eq!(edges(&read(&xlsx(std::slice::from_ref(&page))), "A1"), [false; 4]);
    // Between the rows and the columns, over the first row and under the last; none left or right.
    page.rules = [636.0, 608.0, 578.0, 548.0, 524.0].map(|y| [60.0, y, 500.0, y + 0.5]).into();
    // The one between the first two columns ends over the last row, whose first cell covers both.
    page.rules.extend([(224.0, 548.0), (384.0, 520.0)].map(|(x, low)| [x, low, x + 0.5, 636.0]));
    let book = read(&xlsx(&[page]));
    assert_eq!(edges(&book, "A1"), [true, false, true, true]);
    assert_eq!(edges(&book, "B2"), [true; 4]);
    // A merged cell has its line at its right end, which is another cell's.
    assert_eq!((edges(&book, "A4"), edges(&book, "B4")), ([true, false, true, false], [true, false, true, true]));
}

#[test]
fn pages_are_sheets_and_those_without_text_are_left_out() {
    let pages = [table_page(), Page::default(), table_page()];
    let names = |pages: &[Page]| read(&xlsx(pages)).workbook.sheets.into_iter().map(|sheet| sheet.name).collect::<Vec<_>>();
    assert_eq!(names(&pages), ["Page 1", "Page 3"]);
    // A workbook has at least one sheet.
    assert_eq!(names(&pages[1..2]), ["Page 1"]);
    assert_eq!(names(&[]), ["Page 1"]);
}

/// A text that looks like a formula is text, and one longer than a cell holds goes on below.
#[test]
fn text_is_never_a_formula_and_none_of_it_is_lost() {
    let line =
        |text: String, y: f64| Block { text, rect: [72.0, y, 500.0, y + 12.0], bold: true, color: [1.0, 0.0, 0.0], ..table_page().blocks[0].clone() };
    let long = "\u{1F600}a".repeat(20_000);
    let page = Page { blocks: vec![line("=1+1".into(), 700.0), line(long.clone(), 600.0)], ..table_page() };
    let book = read(&xlsx(&[page]));
    let sheet = book.worksheets[0].as_ref().unwrap();
    assert!(sheet.rows.iter().flat_map(|row| &row.cells).all(|cell| cell.formula.is_none()));
    let texts = texts(&book, 0);
    assert_eq!(texts[0], "A1==1+1");
    let parts: Vec<&str> = texts[1..].iter().filter_map(|text| text.split_once('=')).map(|(_, text)| text).collect();
    assert_eq!(parts.concat(), long);
    assert!(parts.len() > 1 && parts.iter().all(|part| part.encode_utf16().count() <= MAX_CELL));
    let styles = book.styles.as_ref().unwrap();
    let font = &styles.fonts[styles.cell_xfs[sheet.rows[0].cells[0].style as usize].font_id as usize];
    assert_eq!((font.bold, font.color.map(|color| color.source)), (Some(true), Some(ColorSource::Rgb(0xFFFF_0000))));
}

fn piece(text: &str, x: [f64; 2], y: f64) -> Block {
    Block { text: text.into(), rect: [x[0], y, x[1], y + 12.0], ..table_page().blocks[0].clone() }
}

fn page_of(blocks: Vec<Block>, rules: Vec<[f64; 4]>) -> Page {
    Page { blocks, rules, ..table_page() }
}

/// Numbers set to the right and headings set in the middle share no left edge.
#[test]
fn a_column_is_known_by_the_gaps_beside_it_and_not_by_its_left_edge() {
    let rows = [("Cable", [110.0, 140.0], "2"), ("Switch", [96.0, 140.0], "149.90"), ("Rack", [120.0, 140.0], "8")];
    let mut blocks = vec![piece("Item", [30.0, 60.0], 700.0), piece("Price", [100.0, 130.0], 700.0), piece("Count", [160.0, 190.0], 700.0)];
    for (at, (name, price, count)) in rows.into_iter().enumerate() {
        let y = 684.0 - 16.0 * at as f64;
        blocks.extend([piece(name, [30.0, 70.0], y), piece("1", price, y), piece(count, [190.0 - 5.0 * count.len() as f64, 190.0], y)]);
    }
    let cells = texts(&read(&xlsx(&[page_of(blocks, Vec::new())])), 0);
    let heads = ["A1=Item", "B1=Price", "C1=Count"];
    assert_eq!(cells, [heads, ["A2=Cable", "B2=1", "C2=2"], ["A3=Switch", "B3=1", "C3=149.9"], ["A4=Rack", "B4=1", "C4=8"]].concat());
}

/// A cell's text that wraps stays one cell, and rows with no line between them stay rows.
#[test]
fn between_two_lines_there_is_one_row_of_wrapped_text_or_several_rows() {
    let row = |name: &str, value: &str, y: f64| [piece(name, [30.0, 150.0], y), piece(value, [170.0, 190.0], y)];
    let wrapped =
        [row("Name", "Sum", 700.0).to_vec(), row("Setting up the whole", "35", 660.0).to_vec(), vec![piece("site", [30.0, 60.0], 647.0)]].concat();
    let listed = [row("Name", "Sum", 700.0), row("Cable", "35", 660.0), row("Rack", "40", 646.0)].concat();
    let rules =
        [vec![[20.0, 640.0, 200.0, 640.0], [20.0, 680.0, 200.0, 680.0], [20.0, 720.0, 200.0, 720.0]], vec![[160.0, 640.0, 160.0, 720.0]]].concat();
    let cells = |blocks| texts(&read(&xlsx(&[page_of(blocks, rules.clone())])), 0);
    assert_eq!(cells(wrapped), ["A1=Name", "B1=Sum", "A2=Setting up the whole site", "B2=35"]);
    assert_eq!(cells(listed), ["A1=Name", "B1=Sum", "A2=Cable", "B2=35", "A3=Rack", "B3=40"]);
}

/// Two columns of an article are read one after the other, and one beside a figure's words isn't mixed with them.
#[test]
fn an_article_in_two_columns_is_no_table() {
    for figure in ["words of a sentence that goes on", "Guard"] {
        let line = |x: f64, y: f64| piece(if x < 300.0 { "words of a sentence that goes on" } else { figure }, [x, x + 250.0], y);
        let blocks = (0..6).flat_map(|at| [40.0, 310.0].map(|x| line(x, 700.0 - 13.0 * f64::from(at)))).collect();
        let cells = texts(&read(&xlsx(&[page_of(blocks, Vec::new())])), 0);
        assert!(cells.iter().all(|cell| cell.starts_with('A')), "{cells:?}");
    }
}

/// Texts that nearly touch are two cells when every row has them apart there, and none when a space is written.
#[test]
fn texts_that_nearly_touch_are_cut_where_every_row_has_them_apart() {
    let rows = |space: bool| {
        let row = |at: u8| {
            let y = 700.0 - 16.0 * f64::from(at);
            let mut date = piece("2026-12-01", [30.0, 90.0], y);
            date.space_around[1] = space;
            [date, piece("Person", [93.0, 130.0], y), piece("12", [180.0, 192.0], y)]
        };
        texts(&read(&xlsx(&[page_of((0..4).flat_map(row).collect(), Vec::new())])), 0)
    };
    assert_eq!(rows(false)[..3], ["A1=46357", "B1=Person", "C1=12"]);
    // A heading that has them further apart shows the columns, and the rows under it are cut all the same.
    let mut blocks: Vec<Block> =
        (0..4).flat_map(|at| [[30.0, 90.0], [93.0, 130.0]].map(|x| piece("text", x, 700.0 - 16.0 * f64::from(at)))).collect();
    blocks.extend([piece("Date", [30.0, 50.0], 716.0), piece("Name", [93.0, 120.0], 716.0)]);
    blocks.extend((0..5).map(|at| piece("8", [180.0, 186.0], 716.0 - 16.0 * f64::from(at))));
    // A long number that nearly touches the one before it is still in its own column.
    blocks.extend([piece("Oil", [93.0, 110.0], 636.0), piece("8", [180.0, 186.0], 636.0), piece("9", [220.0, 226.0], 636.0)]);
    blocks.extend([piece("Tar", [93.0, 110.0], 620.0), piece("8", [180.0, 186.0], 620.0), piece("1112.5", [189.0, 226.0], 620.0)]);
    let cells = texts(&read(&xlsx(&[page_of(blocks, Vec::new())])), 0);
    assert_eq!(cells[cells.len() - 3..], ["B7=Tar", "C7=8", "D7=1112.5"]);
    assert_eq!(cells[..6], ["A1=Date", "B1=Name", "C1=8", "A2=text", "B2=text", "C2=8"]);
    assert_eq!(rows(true)[..2], ["A1=2026-12-01 Person", "B1=12"]);
}

/// A page of very many texts and lines, each beside or over the next, is still written, with every text in it.
#[test]
fn a_page_of_very_many_texts_and_lines_is_written_whole() {
    let n = 20_000;
    let side = |at: usize| piece("x", [at as f64 * 6.0, at as f64 * 6.0 + 5.0], 700.0 - 14.0 * (at % 3) as f64);
    let down = |at: usize| piece("x", [30.0 + 40.0 * (at % 2) as f64, 40.0 + 40.0 * (at % 2) as f64], 600.0 - 14.0 * (at / 2) as f64);
    let rule = |at: usize| if at.is_multiple_of(2) { [20.0, -(at as f64), 90.0, -(at as f64)] } else { [55.0, -(at as f64) - 1.0, 55.0, 1.0] };
    let count = |blocks: Vec<Block>, rules: Vec<[f64; 4]>| texts(&read(&xlsx(&[page_of(blocks, rules)])), 0).join(" ").matches('x').count();
    assert_eq!(count((0..n).map(side).collect(), Vec::new()), n);
    let frame = [[20.0, -1e6, 20.0, 1e3], [55.0, -1e6, 55.0, 1e3], [20.0, 700.0, 90.0, 700.0]];
    assert_eq!(count((0..n).map(down).collect(), frame.into()), n);
    assert_eq!(count((0..n).map(down).collect(), (0..n).map(rule).collect()), n);
}

/// The format of the cell at `at`.
fn format(book: &Book, at: &str) -> String {
    let at = CellRef::parse(at).unwrap();
    let cell = book.worksheets[0].as_ref().unwrap().rows.iter().flat_map(|row| &row.cells).find(|cell| cell.at == at).unwrap();
    let styles = book.styles.as_ref().unwrap();
    let id = styles.cell_xfs[cell.style as usize].num_fmt_id;
    styles.num_fmts.iter().find(|f| f.0 == id).map_or_else(|| id.to_string(), |f| f.1.clone())
}

#[test]
fn amounts_and_days_are_values_and_a_column_of_codes_is_text() {
    let row = |cells: [&str; 4], y: f64| {
        cells.into_iter().zip([30.0, 130.0, 230.0, 330.0]).map(move |(text, x)| piece(text, [x, x + 50.0], y)).collect::<Vec<_>>()
    };
    let rows = [["Code", "Day", "Sum", "Share"], ["0071", "24.12.2026", "1.250,50", "5%"], ["1200", "25.12.2026", "1.250", "10%"]];
    let blocks = rows.into_iter().zip([700.0, 684.0, 668.0]).flat_map(|(cells, y)| row(cells, y)).collect();
    let book = read(&xlsx(&[page_of(blocks, Vec::new())]));
    assert_eq!(texts(&book, 0)[4..], ["A2=0071", "B2=46380", "C2=1250.5", "D2=0.05", "A3=1200", "B3=46381", "C3=1250", "D3=0.1"]);
    assert_eq!(["B2", "C2", "C3", "D2"].map(|at| format(&book, at)), ["dd\\.mm\\.yyyy", "#,##0.00", "#,##0", "0%"]);
}

/// A table over two pages is one, its heading said once, and the page numbers between the two stand after it.
#[test]
fn a_table_that_goes_on_over_the_next_page_stays_one() {
    let page = |first: u8, top: f64, foot: &str| {
        let row = |cells: [String; 3], y: f64| {
            cells.into_iter().zip([30.0, 230.0, 430.0]).map(move |(text, x)| piece(&text, [x, x + 60.0], y)).collect::<Vec<_>>()
        };
        let mut blocks = row(["Item", "Count", "Place"].map(String::from), top);
        blocks.extend((0..38).flat_map(|at| row([format!("Part {}", first + at), "7".into(), "Shelf".into()], top - 16.0 * f64::from(at + 1))));
        blocks.push(piece(foot, [300.0, 320.0], 20.0));
        page_of(blocks, Vec::new())
    };
    let book = read(&xlsx(&[page(0, 700.0, "1"), page(38, 700.0, "2")]));
    assert_eq!(book.workbook.sheets.len(), 1);
    assert_eq!(book.workbook.sheets[0].name, "Pages 1-2");
    let cells = texts(&book, 0);
    assert_eq!(cells.iter().filter(|cell| cell.ends_with("=Item")).count(), 1);
    assert!(cells.contains(&"A39=Part 37".into()) && cells.contains(&"A40=Part 38".into()), "{cells:?}");
    assert_eq!(cells[cells.len() - 2..], ["A79=1", "A80=2"]);
    // One that starts in the middle of the next page is another table.
    let book = read(&xlsx(&[page(0, 700.0, "1"), page(38, 500.0, "2")]));
    assert_eq!(book.workbook.sheets.len(), 2);
}
