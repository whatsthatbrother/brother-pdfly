use super::*;
use crate::layout::Image;

fn row(text: &str, x: [f64; 2], y: f64, size: f64) -> Block {
    Block {
        text: text.into(),
        rect: [x[0], y - size * 0.6, x[1], y + size * 0.6],
        size,
        bold: false,
        italic: false,
        color: [0.0; 3],
        rotation: 0.0,
        space_around: [false; 2],
        paragraph: None,
        heading: None,
    }
}

fn page(blocks: Vec<Block>) -> (Page, Details) {
    let details = Details { pieces: blocks.clone(), ..Details::default() };
    (Page { width: 960.0, height: 540.0, blocks, ..Page::default() }, details)
}

fn texts(slide: &Slide) -> Vec<String> {
    slide
        .shapes
        .iter()
        .filter_map(|s| {
            Some(s.text.as_ref()?.paragraphs.iter().map(|p| p.runs.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join("|"))
        })
        .collect()
}

/// Each text stands where the page has it, those of a list in one box; a page of half the size is drawn twice as large.
#[test]
fn texts_and_pictures_stand_where_the_page_has_them() {
    let (mut p, d) = page(vec![
        row("The heading", [380.0, 580.0], 500.0, 40.0),
        row("• One", [60.0, 200.0], 400.0, 20.0),
        row("• Two", [60.0, 200.0], 372.0, 20.0),
        row("Far below", [60.0, 200.0], 100.0, 20.0),
    ]);
    p.images.push(Image { ext: "png", bytes: vec![1].into(), rect: [700.0, 100.0, 900.0, 200.0], size: [200.0, 100.0], rotation: 0.0 });
    let slide = slide(&p, &d, [1920.0, 1080.0], &mut Media::default()).unwrap();
    assert_eq!(texts(&slide), ["The heading", "One|Two", "Far below"]);
    let of = |name: &str| slide.shapes.iter().find(|s| s.name.starts_with(name)).unwrap();
    let at = |s: &Shape| s.xfrm.map(|x| (x.x, x.y, x.w)).unwrap();
    assert_eq!(at(of("Picture")), (1400.0, 680.0, 400.0));
    let title = of("Title");
    let paragraph = &title.text.as_ref().unwrap().paragraphs[0];
    assert_eq!((at(title).0, paragraph.props.align, paragraph.runs[0].props.size), (760.0, Some(Align::Center), Some(80.0)));
}

/// What is painted behind the text is there, and white text keeps what it is read against.
#[test]
fn a_slide_keeps_its_colours_and_its_table() {
    let mut blocks = Vec::new();
    for (n, (a, b)) in [("Work", "Sum"), ("Cables", "35.00"), ("Lamps", "5.00")].into_iter().enumerate() {
        let y = 390.0 - 20.0 * n as f64;
        blocks.extend([row(a, [105.0, 160.0], y, 10.0), row(b, [395.0 - 6.0 * b.len() as f64, 395.0], y, 10.0)]);
    }
    let (mut p, mut d) = page(blocks);
    p.rules =
        [[400.0, 380.0, 360.0, 340.0].map(|y| [100.0, y, 400.0, y]).to_vec(), [100.0, 250.0, 400.0].map(|x| [x, 340.0, x, 400.0]).to_vec()].concat();
    d.areas = vec![([100.0, 380.0, 400.0, 400.0], [0.0, 0.0, 1.0]), ([500.0, 100.0, 700.0, 300.0], [1.0, 0.0, 0.0])];
    let slide = slide(&p, &d, [960.0, 540.0], &mut Media::default()).unwrap();
    let boxes: Vec<&Shape> = slide.shapes.iter().filter(|s| s.name.starts_with("Box")).collect();
    assert_eq!(boxes.len(), 1);
    assert_eq!(boxes[0].fill, Some(solid([255, 0, 0])));
    let ShapeKind::Table(table) = &slide.shapes.iter().find(|s| s.name.starts_with("Table")).unwrap().kind else { panic!("a table") };
    assert_eq!(table.rows.iter().map(|r| r.cells[1].fill.clone()).collect::<Vec<_>>(), [Some(solid([0, 0, 255])), None, None]);
    assert_eq!(table.rows[1].cells[1].text.paragraphs[0].props.align, Some(Align::Right));
}
