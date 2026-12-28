use super::*;
use crate::as_word::{Meta, word_doc};
use craft_wordmodel::Document;

const SIZE: [f64; 2] = [600.0, 800.0];

/// A row of text of size 10 from `x0` to `x1`, whose middle is `y`.
fn row(text: &str, x: [f64; 2], y: f64) -> Block {
    Block {
        text: text.into(),
        rect: [x[0], y - 6.0, x[1], y + 6.0],
        size: 10.0,
        bold: false,
        italic: false,
        color: [0.0; 3],
        rotation: 0.0,
        space_around: [false; 2],
        paragraph: None,
        heading: None,
    }
}

/// A page of paragraphs, each given by its rows.
fn page(paragraphs: &[Vec<Block>]) -> (Page, Details) {
    let whole = |rows: &Vec<Block>| {
        let text = rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
        Block { text, rect: rows.iter().map(|r| r.rect).reduce(union).unwrap(), ..rows[0].clone() }
    };
    let page = Page { width: SIZE[0], height: SIZE[1], blocks: paragraphs.iter().map(whole).collect(), ..Page::default() };
    (page, Details { pieces: paragraphs.concat(), ..Details::default() })
}

fn write(pages: Vec<(Page, Details)>) -> Document {
    let (pages, details): (Vec<Page>, Vec<Details>) = pages.into_iter().unzip();
    word_doc(&pages, &details, &Meta { title: "", language: None, font: "Arial" })
}

fn paragraphs(doc: &Document) -> Vec<&Paragraph> {
    doc.body.iter().filter_map(|b| if let Placed::Para(p) = &**b { Some(p) } else { None }).filter(|p| !p.plain_text().trim().is_empty()).collect()
}

fn tables(doc: &Document) -> Vec<&craft_wordmodel::Table> {
    doc.body.iter().filter_map(|b| if let Placed::Table(t) = &**b { Some(t) } else { None }).collect()
}

/// Rows that fill a column from `x0` to `x1`, `n` of them from `y` down.
fn filled(x: [f64; 2], y: f64, n: usize) -> Vec<Block> {
    (0..n).map(|i| row("words that fill the row from one side to the other", x, y - 13.0 * i as f64)).collect()
}

#[test]
fn a_paragraph_stands_as_its_rows_do() {
    let mut straight = filled([60.0, 540.0], 700.0, 4);
    straight[3].rect[2] = 200.0;
    let mut indented = filled([90.0, 538.0], 600.0, 3);
    indented[0].rect[0] = 120.0;
    indented[1].rect[2] = 520.0;
    let doc =
        write(vec![page(&[vec![row("In the middle", [260.0, 340.0], 740.0)], straight, indented, vec![row("At the right", [460.0, 540.0], 500.0)]])]);
    let all = paragraphs(&doc);
    assert_eq!(all.iter().map(|p| p.props.align).collect::<Vec<_>>(), [Some(Align::Center), Some(Align::Justify), None, Some(Align::Right)]);
    assert_eq!((all[2].props.indent_left, all[2].props.indent_first), (Some(30.0), Some(30.0)));
    let sec = &doc.last_section;
    assert!((sec.margin_left - 60.0).abs() < 1.0 && (sec.margin_right - 60.0).abs() < 2.0, "{sec:?}");
}

/// Two columns are a section of two columns, between sections of one.
#[test]
fn columns_are_a_section_of_their_own() {
    let doc = write(vec![page(&[
        filled([60.0, 540.0], 740.0, 3),
        filled([60.0, 290.0], 660.0, 12),
        filled([310.0, 540.0], 660.0, 12),
        filled([60.0, 540.0], 400.0, 3),
    ])]);
    let sections: Vec<&SectionProps> = doc.body.iter().filter_map(|b| if let Placed::Para(p) = &**b { p.section.as_deref() } else { None }).collect();
    assert_eq!(sections.iter().map(|s| s.columns.count).collect::<Vec<_>>(), [1, 2]);
    assert_eq!((sections[1].start, doc.last_section.start, doc.last_section.columns.count), (SectionStart::Continuous, SectionStart::Continuous, 1));
}

/// A line the page ends early ends there in Word too, as an address does; one that is full goes on.
#[test]
fn a_row_ends_where_the_page_ends_it() {
    let address =
        ["Example Ltd", "Main Street 1", "10000 Prishtina"].iter().zip([740.0, 727.0, 714.0]).map(|(t, y)| row(t, [60.0, 140.0], y)).collect();
    let doc = write(vec![page(&[address, filled([60.0, 540.0], 600.0, 3)])]);
    assert_eq!(paragraphs(&doc)[0].plain_text(), "Example Ltd\nMain Street 1\n10000 Prishtina");
    assert!(!paragraphs(&doc)[1].plain_text().contains('\n'));
}

#[test]
fn a_lists_numbers_are_words_own_and_one_number_alone_is_text() {
    let item = |text: &str, y: f64| vec![row(text, [60.0, 300.0], y)];
    let doc = write(vec![page(&[
        item("4. Turn the power off", 700.0),
        item("5. Open the box", 686.0),
        item("7. Not the next", 640.0),
        item("• A dot", 600.0),
    ])]);
    let all = paragraphs(&doc);
    assert_eq!(all.iter().map(|p| p.plain_text()).collect::<Vec<_>>(), ["Turn the power off", "Open the box", "7. Not the next", "A dot"]);
    let nums: Vec<Option<u32>> = all.iter().map(|p| p.props.numbering.map(|n| n.num)).collect();
    assert!(nums[0].is_some() && nums[0] == nums[1] && nums[2].is_none() && nums[3].is_some() && nums[3] != nums[0], "{nums:?}");
    assert_eq!(doc.numbering.level(nums[0].unwrap(), 0).unwrap().start, 4);
}

/// What every page has at its top and foot is Word's head and foot, its page number counted by Word.
#[test]
fn running_heads_leave_the_text() {
    let one = |n: usize| {
        page(&[
            vec![row("Yearly report", [60.0, 160.0], 770.0)],
            filled([60.0, 540.0], 700.0, 5),
            vec![row(&format!("Page {n} of 2"), [270.0, 330.0], 30.0)],
        ])
    };
    let doc = write(vec![one(1), one(2)]);
    assert!(paragraphs(&doc).iter().all(|p| p.plain_text().starts_with("words")));
    let foot = &doc.parts[&doc.last_section.footers.default.unwrap()];
    let Placed::Para(p) = &*foot.blocks[0] else { panic!("a paragraph") };
    let fields: Vec<&str> =
        p.objects_with_offsets().filter_map(|(_, o)| if let InlineObject::Field { instr, .. } = o { Some(instr.as_str()) } else { None }).collect();
    assert_eq!((fields, p.props.align), (vec!["PAGE", "NUMPAGES"], Some(Align::Center)));
    // One page alone has no running heads.
    assert!(write(vec![one(1)]).last_section.footers.default.is_none());
}

#[test]
fn a_note_goes_with_the_number_that_points_to_it() {
    let (mut p, mut d) = page(&[filled([60.0, 540.0], 700.0, 1), vec![row("1 What the note says", [60.0, 300.0], 60.0)]]);
    let mark = Block { text: "1".into(), rect: [540.0, 701.0, 543.0, 708.0], size: 6.0, ..p.blocks[0].clone() };
    p.blocks[1].size = 8.0;
    d.pieces[1].size = 8.0;
    p.blocks.insert(1, mark.clone());
    d.pieces.insert(1, mark);
    let doc = write(vec![(p, d)]);
    let text = paragraphs(&doc)[0];
    let note = text.objects_with_offsets().find_map(|(_, o)| if let InlineObject::NoteRef { id, .. } = o { Some(*id) } else { None }).unwrap();
    let Placed::Para(note) = &*doc.parts[&note].blocks[0] else { panic!("a paragraph") };
    assert_eq!(note.plain_text(), "What the note says");
    assert_eq!(paragraphs(&doc).len(), 1);
}

/// A table keeps its lines with their colour, what is painted behind its cells, and how their text stands.
#[test]
fn a_table_keeps_its_lines_and_colours() {
    let cell = |text: &str, x: [f64; 2], y: f64| vec![row(text, x, y)];
    let (mut p, mut d) = page(&[
        cell("Work", [65.0, 90.0], 690.0),
        cell("Sum", [270.0, 295.0], 690.0),
        cell("Cables", [65.0, 100.0], 670.0),
        cell("35.00", [268.0, 295.0], 670.0),
        cell("Lamps", [65.0, 95.0], 650.0),
        cell("5.00", [273.0, 295.0], 650.0),
        filled([60.0, 540.0], 600.0, 3),
    ]);
    let level = [700.0, 680.0, 660.0, 640.0].map(|y| [60.0, y, 300.0, y]);
    let upright = [60.0, 180.0, 300.0].map(|x| [x, 640.0, x, 700.0]);
    p.rules = [level.to_vec(), upright.to_vec()].concat();
    d.lines = p.rules.iter().map(|r| (*r, [0.0, 0.0, 1.0])).collect();
    d.areas = vec![([60.0, 680.0, 300.0, 700.0], [1.0, 0.0, 0.0])];
    let doc = write(vec![(p, d)]);
    let table = tables(&doc)[0];
    let shades: Vec<Option<Rgb>> = table.rows.iter().map(|r| r.cells[0].props.shading).collect();
    assert_eq!(shades, [Some(Rgb(255, 0, 0)), None, None]);
    let edge = table.rows[1].cells[1].props.borders.as_ref().unwrap().right.as_ref().unwrap();
    assert_eq!((edge.style, edge.color), (BorderStyle::Single, Some(Rgb(0, 0, 255))));
    let align = |r: usize, c: usize| if let Placed::Para(p) = &*table.rows[r].cells[c].blocks[0] { p.props.align } else { None };
    assert_eq!((align(1, 0), align(1, 1)), (None, Some(Align::Right)));
}

/// A picture with text beside it stays there, and the text runs around it.
#[test]
fn text_runs_around_a_picture_beside_it() {
    let (mut p, d) = page(&[filled([60.0, 540.0], 740.0, 3), filled([60.0, 380.0], 660.0, 6), filled([60.0, 540.0], 500.0, 3)]);
    p.images.push(Image { ext: "png", bytes: vec![1, 2, 3].into(), rect: [400.0, 580.0, 540.0, 670.0], size: [140.0, 90.0], rotation: 0.0 });
    let doc = write(vec![(p, d)]);
    let (_, picture) = paragraphs(&doc)[1].objects_with_offsets().next().unwrap();
    let InlineObject::Image { float, .. } = picture else { panic!("a picture") };
    assert_eq!((float.wrap, float.x, float.y), (craft_wordmodel::para::Wrap::Square, 400.0, 130.0));
}
