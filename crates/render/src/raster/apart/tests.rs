use super::*;
/// Set in this test binary when it stands in for the helper: `draws`, `dies at once`, or the
/// number of a page that ends it.
const STAND_IN: &str = "PDFCRAFT_DRAW_STAND_IN";

/// Not a test of its own: the helper process of the tests below.
#[test]
fn stand_in_helper() {
    match std::env::var(STAND_IN).as_deref() {
        Err(_) => {}
        Ok("dies at once") => std::process::exit(3),
        Ok(_) => serve(std::io::stdin(), std::io::stdout(), |_| {}).unwrap(),
    }
}

/// Stands for a page that ends the process while it is drawn.
pub(super) fn end_on_some_page(request: RenderRequest) {
    if std::env::var(STAND_IN).ok().and_then(|p| p.parse().ok()) == Some(request.page) {
        std::process::abort();
    }
}

fn helpers(does: &'static str) -> Helpers {
    let helpers = Helpers::none();
    helpers.use_from_now(Arc::new(move || {
        let mut command = Command::new(std::env::current_exe()?);
        command.args(["--exact", "raster::apart::tests::stand_in_helper", "--nocapture"]).env(STAND_IN, does);
        Ok(command)
    }));
    helpers
}

/// Six pages, each with a bar of its own width and a word.
fn pdf() -> Arc<Vec<u8>> {
    let mut objects = vec!["<< /Type /Catalog /Pages 2 0 R >>".to_owned()];
    let kids: Vec<_> = (0..6).map(|n| format!("{} 0 R", 4 + 2 * n)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count 6 >>", kids.join(" ")));
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for n in 0..6 {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 100] /Resources << /Font << /F 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * n
        ));
        let content = format!("0 0 {} 40 re f BT /F 12 Tf 10 60 Td (Page{n}) Tj ET", 10 * (n + 1));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    let mut out = String::from("%PDF-1.7\n");
    for (i, object) in objects.iter().enumerate() {
        out += &format!("{} 0 obj\n{object}\nendobj\n", i + 1);
    }
    out += "trailer\n<< /Root 1 0 R >>\n%%EOF\n";
    Arc::new(out.into_bytes())
}

fn screen() -> RenderConfig {
    RenderConfig { password: Some("unused".into()), layers: Arc::new(vec![(90, 0, true)]), ..RenderConfig::default() }.on_screen()
}

fn request(page: usize, kind: RequestKind) -> RenderRequest {
    RenderRequest { page, kind, scale: 1.0, ..RenderRequest::default() }
}

#[test]
fn a_page_drawn_apart_is_the_one_drawn_here() {
    let (helpers, pdf) = (helpers("draws"), pdf());
    let mut here = PageRenderer::new(pdf.clone(), screen());
    let tile = Some(crate::Tile { x: 10, y: 20, w: 30, h: 40 });
    for page in 0..6 {
        let whole = request(page, RequestKind::Pixels);
        for request in [whole, RenderRequest { tile, scale: 2.0, ..whole }, request(page, RequestKind::Text)] {
            let (apart, here) = (helpers.draw(&pdf, &screen(), request).unwrap(), here.render(request));
            assert_eq!((apart.width, apart.height, &apart.error), (here.width, here.height, &None), "{request:?}");
            assert!(apart.rgba == here.rgba, "{request:?}");
            assert_eq!(apart.text, here.text);
            assert_eq!(apart.text.is_some_and(|t| !t.is_empty()), request.kind == RequestKind::Text);
        }
    }
    // One helper did it all, and still holds the document.
    let state = lock(&helpers.state);
    assert!(state.busy == 0 && state.idle.len() == 1 && state.idle[0].holds(&pdf, &screen()));
}

#[test]
fn another_document_or_setting_is_drawn_and_not_the_last_one() {
    let helpers = helpers("draws");
    let first = helpers.draw(&pdf(), &screen(), request(0, RequestKind::Pixels)).unwrap();
    let dark = RenderConfig { reading_colors: crate::ReadingColors::WHITE_ON_BLACK, ..screen() };
    assert!(helpers.draw(&pdf(), &dark, request(0, RequestKind::Pixels)).unwrap().rgba != first.rgba);
    let broken = helpers.draw(&Arc::new(b"no PDF".to_vec()), &screen(), request(0, RequestKind::Pixels)).unwrap();
    assert!(broken.error.is_some());
    assert_eq!(lock(&helpers.state).idle.len(), 1);
}

#[test]
fn a_page_that_ends_the_helper_is_named_and_the_others_are_drawn() {
    let (helpers, pdf) = (helpers("3"), pdf());
    let drawn: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..6)
            .map(|page| {
                let (helpers, pdf) = (&helpers, &pdf);
                scope.spawn(move || helpers.draw(pdf, &screen(), request(page, RequestKind::Pixels)).unwrap().error)
            })
            .collect();
        threads.into_iter().map(|thread| thread.join().unwrap().is_none()).collect()
    });
    assert_eq!(drawn, [true, true, true, false, true, true]);
    // It isn't tried again at another size.
    assert!(lock(&helpers.state).refuses(&pdf, About::from(&Question::Draw(RenderRequest { scale: 2.0, ..request(3, RequestKind::Pixels) }))));
    assert!(!lock(&helpers.state).refuses(&pdf, About::Pixels(2)));
    assert_eq!(lock(&helpers.state).busy, 0);
}

/// The system may end a helper while it waits, or while it draws a page that did nothing wrong.
#[test]
fn a_helper_that_was_ended_by_something_else_is_replaced() {
    let (helpers, pdf) = (helpers("draws"), pdf());
    for _ in 0..3 {
        assert!(helpers.draw(&pdf, &screen(), request(1, RequestKind::Pixels)).unwrap().error.is_none());
        lock(&helpers.state).idle[0].child.kill().unwrap();
    }
}

#[test]
fn a_program_that_is_no_helper_leaves_the_pages_to_this_one() {
    let helpers = helpers("dies at once");
    for _ in 0..2 {
        assert!(helpers.draw(&pdf(), &screen(), request(0, RequestKind::Pixels)).is_none());
    }
}

/// What the app reads comes from a program that met a hostile file: it is refused, not believed.
#[test]
fn a_page_with_more_or_fewer_pixels_than_it_says_is_refused() {
    let words = |same: usize| -> Vec<u32> { (0..64).map(|n| if n < same { 7 } else { n as u32 }).collect() };
    for same in [0, 20, 64] {
        let page = RenderedPage { width: 8, height: 8, rgba: Pixels::from(words(same)), error: None, ..stopped(request(0, RequestKind::Pixels)) };
        let mut sent = Vec::new();
        wire::write_answer(&mut sent, &Answer::Drawn(Box::new(page))).unwrap();
        let read = |bytes: &[u8]| match wire::read_answer(&mut &bytes[..]) {
            Ok(Answer::Drawn(page)) => Some(page.rgba),
            _ => None,
        };
        assert_eq!(read(&sent), Some(Pixels::from(words(same))));
        assert_eq!(read(&sent[..sent.len() - 1]), None);
        // The page says it is one row lower than what follows.
        let height = sent.windows(8).position(|w| w == [8, 0, 0, 0, 8, 0, 0, 0]).unwrap() + 4;
        sent[height] = 7;
        assert_eq!(read(&sent), None, "{same}");
    }
}

/// What export, statistics and the folder search ask is answered as it is here.
#[test]
fn page_counts_filtered_text_and_drawings_are_the_ones_read_here() {
    let (helpers, pdf) = (helpers("draws"), pdf());
    let mut here = PageRenderer::new(pdf.clone(), screen());
    assert_eq!(helpers.pages(&pdf, &screen()).unwrap(), Ok(6));
    assert_eq!(helpers.svg(&pdf, &screen(), 2).unwrap(), here.svg(2));
    let filter = TextFilter { painted: true, mcids: [(crate::text::MarkScope::Form(4), 7)].into(), ..TextFilter::default() };
    assert_eq!(helpers.text(&pdf, &screen(), 1, &filter).unwrap(), here.filtered_text(1, filter));
    // Why a file can't be read comes back too.
    let (broken, broken_here) = (Arc::new(b"no PDF".to_vec()), PageRenderer::new(Arc::new(b"no PDF".to_vec()), screen()));
    assert_eq!(helpers.pages(&broken, &screen()).unwrap(), broken_here.pages());
    assert!(broken_here.pages().is_err());
}
