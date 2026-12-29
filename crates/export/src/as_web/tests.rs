use super::*;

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

fn page(blocks: Vec<Block>) -> (Page, Details) {
    let details = Details { pieces: blocks.clone(), ..Details::default() };
    (Page { width: 600.0, height: 800.0, blocks, ..Page::default() }, details)
}

fn both(p: &Page, d: &Details) -> (String, String) {
    let (pages, details) = (std::slice::from_ref(p), std::slice::from_ref(d));
    let html = html_with_details(pages, details, "T", false, None);
    let body = html.split_once("<body>\n").and_then(|(_, b)| b.split_once("</body>")).map(|(b, _)| b.to_owned()).unwrap();
    (body, markdown_with_details(pages, details))
}

/// A list inside a list, one that starts at its own number, and a number that starts a sentence.
#[test]
fn lists_are_lists() {
    let (p, d) = page(vec![
        row("• Meters", [50.0, 100.0], 700.0),
        row("- on the first floor", [70.0, 170.0], 680.0),
        row("- on the second", [70.0, 170.0], 660.0),
        row("• Lamps", [50.0, 100.0], 640.0),
        row("Then:", [50.0, 80.0], 600.0),
        row("3. Open the box", [50.0, 130.0], 560.0),
        row("4. Measure again", [50.0, 130.0], 540.0),
        row("Done.", [50.0, 80.0], 500.0),
        row("7. of May was free.", [50.0, 150.0], 460.0),
    ]);
    let (html, markdown) = both(&p, &d);
    assert_eq!(
        html,
        "<ul>\n<li>Meters<ul>\n<li>on the first floor</li>\n<li>on the second</li>\n</ul>\n</li>\n<li>Lamps</li>\n</ul>\n<p>Then:</p>\n<ol start=\"3\">\n<li>Open the box</li>\n<li>Measure again</li>\n</ol>\n<p>Done.</p>\n<p>7. of May was free.</p>\n"
    );
    assert_eq!(
        markdown,
        "- Meters\n  - on the first floor\n  - on the second\n- Lamps\n\nThen:\n\n3. Open the box\n4. Measure again\n\nDone.\n\n7\\. of May was free.\n"
    );
}

/// Only the words the link's box covers are linked, and what is special in an address does no harm.
#[test]
fn the_words_under_a_link_are_linked() {
    let (p, mut d) = page(vec![row("See the [manual] for more", [50.0, 300.0], 700.0), row("Write to us", [50.0, 160.0], 660.0)]);
    d.links = vec![
        ([128.0, 690.0, 212.0, 710.0], "https://example.com/a?b=1&c=(2)\"".into()),
        ([49.0, 650.0, 161.0, 670.0], "mailto:us@example.com".into()),
    ];
    let (html, markdown) = both(&p, &d);
    assert_eq!(
        html,
        "<p>See the <a href=\"https://example.com/a?b=1&amp;c=(2)&quot;\">[manual]</a> for more</p>\n<p><a href=\"mailto:us@example.com\">Write to us</a></p>\n"
    );
    assert_eq!(markdown, "See the [\\[manual\\]](<https://example.com/a?b=1&c=(2)\">) for more\n\n[Write to us](mailto:us@example.com)\n");
}

/// A cell over two rows, amounts to the right, a coloured heading: HTML has them all, Markdown an empty cell.
#[test]
fn a_table_keeps_its_cells() {
    let (mut p, mut d) = page(vec![
        row("Floor", [105.0, 140.0], 390.0),
        row("Work", [205.0, 240.0], 390.0),
        row("Sum", [370.0, 395.0], 390.0),
        row("First", [105.0, 140.0], 360.0),
        row("Cables", [205.0, 250.0], 370.0),
        row("35.00", [365.0, 395.0], 370.0),
        row("Lamps", [205.0, 250.0], 350.0),
        row("5.00", [371.0, 395.0], 350.0),
    ]);
    let level = [[100.0, 400.0, 400.0], [100.0, 380.0, 400.0], [200.0, 360.0, 400.0], [100.0, 340.0, 400.0]].map(|[a, y, b]| [a, y, b, y]);
    p.rules = [level.to_vec(), [100.0, 200.0, 300.0, 400.0].map(|x| [x, 340.0, x, 400.0]).to_vec()].concat();
    d.areas = vec![([100.0, 380.0, 400.0, 400.0], [0.0, 1.0, 0.0])];
    let (html, markdown) = both(&p, &d);
    assert!(html.contains("<td rowspan=\"2\">First</td><td>Cables</td><td style=\"text-align:right\">35.00</td></tr>\n<tr><td>Lamps</td>"), "{html}");
    assert!(html.contains("<td style=\"background:#00FF00\">Work</td>"), "{html}");
    assert_eq!(markdown, "| Floor | Work | Sum |\n| --- | --- | --- |\n| First | Cables | 35.00 |\n|  | Lamps | 5.00 |\n");
}

/// Two columns of text are read one after the other, and what stands under both after them.
#[test]
fn a_heading_under_two_columns_comes_after_both() {
    let long = "words of a column that fill its whole line up to the end";
    let mut lines = Vec::new();
    for (side, x) in [("left", 50.0), ("right", 320.0)] {
        let text = (0..6).map(|n| format!("{side} {n} {long}")).collect::<Vec<_>>();
        lines.extend(text.iter().enumerate().map(|(n, t)| row(t, [x, x + 230.0], 700.0 - 12.0 * n as f64)));
    }
    let paragraph = |side: &str, x: f64| Block {
        rect: [x, 634.0, x + 230.0, 706.0],
        ..row(&(0..6).map(|n| format!("{side} {n} {long}")).collect::<Vec<_>>().join(" "), [x, x + 230.0], 0.0)
    };
    let under = row("Costs", [50.0, 90.0], 615.0);
    let (mut p, mut d) = page(vec![paragraph("left", 50.0), under.clone(), paragraph("right", 320.0)]);
    lines.push(under);
    d.pieces = lines;
    p.width = 600.0;
    let (_, markdown) = both(&p, &d);
    let at = |text: &str| markdown.find(text).unwrap();
    assert!(at("left 5") < at("right 0") && at("right 5") < at("Costs"), "{markdown}");
}
