//! Damage and mistakes other readers draw through, in our copies of the shared reader (`vendor/README.md`).

use std::sync::Arc;
use std::time::{Duration, Instant};

use pdfcraft_cos::{Document, ObjRef, Object, SaveOptions};
use pdfcraft_render::{PageRenderer, RenderConfig, RenderRequest};

/// A file with `objects` as objects 1, 2, …; `glued` leaves no space between an object and the next.
fn pdf(objects: &[Vec<u8>], glued: bool) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(body);
        out.extend_from_slice(if glued { b"\nendobj" } else { b"\nendobj\n" });
    }
    let xref = out.len() + 1;
    out.extend(format!("\nxref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    // A glued file's table is damaged too, or nothing would look at the headers.
    offsets.iter().for_each(|at| out.extend(format!("{:010} 00000 n \n", at + if glued { 3 } else { 0 }).bytes()));
    out.extend(format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).bytes());
    out
}

fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< {entries} /Length {} >>\nstream\n", data.len()).into_bytes();
    out.extend(data);
    out.extend_from_slice(b"\nendstream");
    out
}

/// A page showing `content` with `font` as /F (object 5), and `more` as the objects after it.
fn page(content: &str, font: &str, more: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
    let mut objects = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 100] >>".to_vec(),
        b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /Font << /F 5 0 R >> >> >>".to_vec(),
        stream("", content.as_bytes()),
        font.as_bytes().to_vec(),
    ];
    objects.extend(more);
    objects
}

fn drawn(bytes: Vec<u8>) -> Vec<u8> {
    let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig::default());
    let image = renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
    assert!(image.error.is_none(), "{:?}", image.error);
    image.rgba.to_vec()
}

/// The columns from the first dark one to the last, and how many of them are dark.
fn ink(rgba: &[u8]) -> (usize, usize) {
    let dark: Vec<usize> = (0..300).filter(|x| (0..100).any(|y| rgba[(y * 300 + x) * 4] < 128)).collect();
    (dark.last().map_or(0, |last| last + 1 - dark[0]), dark.len())
}

/// #7082: `endobj4 0 obj`, in a file whose table has to be rebuilt.
#[test]
fn an_object_glued_to_the_one_before_is_found() {
    let objects = page("BT /F 24 Tf 20 40 Td (HELLO) Tj ET", "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", Vec::new());
    let glued = pdf(&objects, true);
    let doc = Document::open(Arc::new(glued.clone())).unwrap();
    assert!((1..=5).all(|n| !matches!(*doc.get(ObjRef::new(n, 0)), Object::Null)));
    let whole = drawn(pdf(&objects, false));
    assert!(ink(&whole).1 > 20 && drawn(glued) == whole);
}

/// #6401: an update that lists object 3 under generation 0 again, while the page tree goes on naming the
/// generation 1 it had. The page was read as null, and a full save lost it.
#[test]
fn a_page_put_back_to_an_earlier_generation_is_kept() {
    let mut file =
        b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n2 0 obj\n<< /Type /Pages /Kids [3 1 R] /Count 1 >>\nendobj\n".to_vec();
    let (first, second) = (9, file.windows(7).position(|w| w == b"2 0 obj").unwrap());
    let old = file.len();
    file.extend_from_slice(b"3 1 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 100] >>\nendobj\n");
    let base = file.len();
    file.extend(format!("xref\n0 4\n0000000000 65535 f \n{first:010} 00000 n \n{second:010} 00000 n \n{old:010} 00001 n \ntrailer << /Size 4 /Root 1 0 R >>\nstartxref\n{base}\n%%EOF\n").bytes());
    // Without the update it reads as any other file.
    assert_eq!(Document::open(Arc::new(file.clone())).unwrap().accepted_generations(3), [1]);
    let new = file.len();
    file.extend_from_slice(b"3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 100] /Contents 4 0 R >>\nendobj\n");
    let content = file.len();
    file.extend_from_slice(b"4 0 obj\n<< /Length 18 >>\nstream\n20 20 200 50 re f\n\nendstream\nendobj\n");
    let update = file.len();
    file.extend(
        format!(
            "xref\n3 2\n{new:010} 00000 n \n{content:010} 00000 n \ntrailer << /Size 5 /Root 1 0 R /Prev {base} >>\nstartxref\n{update}\n%%EOF\n"
        )
        .bytes(),
    );

    let mut doc = Document::open(Arc::new(file.clone())).unwrap();
    assert_eq!(doc.accepted_generations(3), [0, 1]);
    assert_eq!(doc.accepted_generations(2), [0]);
    assert!(doc.get(ObjRef::new(3, 1)).as_dict().is_some_and(|d| d.contains(b"Contents")), "the page as it is now");
    assert!(matches!(*doc.get(ObjRef::new(3, 2)), Object::Null), "no other generation");
    assert!(doc.repair_log().iter().any(|l| l.contains("object 3")), "{:?}", doc.repair_log());
    assert!(ink(&drawn(file)).1 > 150, "the renderer draws the same page");

    // An edit keeps it reachable, and so does a full save.
    doc.update_dict(ObjRef::new(3, 1), |d| d.set(b"Rotate".to_vec(), Object::Int(0))).unwrap();
    for generation in [0, 1] {
        assert!(doc.get(ObjRef::new(3, generation)).as_dict().is_some_and(|d| d.contains(b"Rotate")), "{generation}");
    }
    let saved = pdfcraft_cos::write_full(&doc, &SaveOptions::default()).unwrap();
    assert!(ink(&drawn(saved)).1 > 150);
    // Deleting the page deletes it by either name.
    doc.free(ObjRef::new(3, 1));
    assert!((0..3).all(|generation| matches!(*doc.get(ObjRef::new(3, generation)), Object::Null)));
}

/// #7385: a glyph that shows itself twice was drawn 2^16 times.
#[test]
fn a_type3_glyph_is_not_drawn_inside_itself() {
    let font = "<< /Type /Font /Subtype /Type3 /FontBBox [0 0 1 1] /FontMatrix [1 0 0 1 0 0] /FirstChar 97 /LastChar 98 /Widths [1 1] \
                /Encoding << /Differences [97 /a /b] >> /CharProcs << /a 6 0 R /b 7 0 R >> >>";
    let shows = |s: &str| format!("1 0 d0 0 0 .4 .4 re f BT /F .5 Tf .5 0 Td {s} ET");
    let itself =
        page("BT /F 80 Tf 20 10 Td (a) Tj ET", font, vec![stream("", shows("(a) Tj (a) Tj").as_bytes()), stream("", b"1 0 d0 0 0 .4 .4 re f")]);
    let start = Instant::now();
    let twice = ink(&drawn(pdf(&itself, false)));
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
    // Another glyph of the font still draws inside it.
    let other = page("BT /F 80 Tf 20 10 Td (a) Tj ET", font, vec![stream("", shows("(b) Tj").as_bytes()), stream("", b"1 0 d0 0 0 .4 .4 re f")]);
    let other = ink(&drawn(pdf(&other, false)));
    assert!(twice.1 > 0 && other.1 > twice.1, "{twice:?} {other:?}");
}

/// Adobe's Type 1 encryption (Type 1 Font Format, chapter 7), after four filler bytes.
fn encrypted(data: &[u8], key: u16) -> Vec<u8> {
    let mut r = key;
    [0u8; 4]
        .iter()
        .chain(data)
        .map(|plain| {
            let cipher = plain ^ r.to_be_bytes()[0];
            r = u16::from(cipher).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719);
            cipher
        })
        .collect()
}

/// A Type 1 font, made here, whose only glyph `box` is a square 400 units wide on an advance of 1000.
fn type1() -> Vec<u8> {
    // 0 1000 hsbw, 100 0 rmoveto, 400 hlineto, 400 vlineto, -400 hlineto, closepath, endchar.
    let glyph = [139, 250, 124, 13, 239, 139, 21, 248, 36, 6, 248, 36, 7, 252, 36, 6, 9, 14];
    let notdef = [139, 250, 124, 13, 14];
    let mut private = b"dup /Private 8 dict dup begin\n/RD {string currentfile exch readstring pop} executeonly def\n/ND {def} executeonly def\n/NP {put} executeonly def\n/BlueValues [] def\n/password 5839 def\n/Subrs 0 array\n/CharStrings 2 dict dup begin\n".to_vec();
    for (name, program) in [(".notdef", &notdef[..]), ("box", &glyph[..])] {
        let program = encrypted(program, 4330);
        private.extend(format!("/{name} {} RD ", program.len()).bytes());
        private.extend(program);
        private.extend_from_slice(b" ND\n");
    }
    private.extend_from_slice(b"end\nend\nreadonly put\nnoaccess put\ndup /FontName get exch definefont pop\nmark currentfile closefile\n");
    let clear = b"%!PS-AdobeFont-1.0: Box 1\n12 dict begin\n/FontName /Box def\n/PaintType 0 def\n/FontType 1 def\n/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n/Encoding 256 array\n0 1 255 {1 index exch /.notdef put} for\ndup 65 /box put\nreadonly def\n/FontBBox {0 0 1000 1000} readonly def\ncurrentdict end\ncurrentfile eexec\n";
    let mut out = Vec::new();
    for (kind, data) in [(1u8, clear.to_vec()), (2, encrypted(&private, 55665)), (1, [vec![b'0'; 512], b"\ncleartomark\n".to_vec()].concat())] {
        out.extend_from_slice(&[0x80, kind]);
        out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
        out.extend(data);
    }
    out.extend_from_slice(&[0x80, 3]);
    out
}

fn boxes(file_key: &str, subtype: &str, widths: &str) -> (usize, usize) {
    let font = format!("<< /Type /Font /Subtype /Type1 /BaseFont /ABCDEF+Box {widths} /FontDescriptor 6 0 R >>");
    let descriptor = format!(
        "<< /Type /FontDescriptor /FontName /ABCDEF+Box /Flags 4 /FontBBox [0 0 1000 1000] /ItalicAngle 0 /Ascent 1000 /Descent 0 /CapHeight 700 /StemV 80 /{file_key} 7 0 R >>"
    );
    ink(&drawn(pdf(&page("BT /F 50 Tf 20 20 Td (AAA) Tj ET", &font, vec![descriptor.into_bytes(), stream(subtype, &type1())]), false)))
}

/// #6990: a Type 1 program in a `/FontFile3` that says it is bare CFF, as Calamus writes it.
#[test]
fn a_type1_font_labelled_as_cff_is_drawn_from_its_program() {
    let widths = "/FirstChar 65 /LastChar 65 /Widths [1000]";
    let right = boxes("FontFile", "", widths);
    assert!((118..=122).contains(&right.0) && (58..=66).contains(&right.1), "three squares of 20, 50 apart: {right:?}");
    assert_eq!(boxes("FontFile3", "/Subtype /Type1C", widths), right);
}

/// Without `/Widths` the letters take the font's own advances; they were drawn on one spot. The same goes for
/// letters the standard faces lack, which are drawn from another.
#[test]
fn letters_without_widths_are_set_side_by_side() {
    assert_eq!(boxes("FontFile", "", ""), boxes("FontFile", "", "/FirstChar 65 /LastChar 65 /Widths [1000]"));
    let cyrillic = "<< /Type /Font /Subtype /Type1 /BaseFont /Unknown /Encoding << /Differences [65 /afii10065 /afii10074] >> >>";
    let shown = |text: &str| ink(&drawn(pdf(&page(&format!("BT /F 40 Tf 20 20 Td ({text}) Tj ET"), cyrillic, Vec::new()), false))).0;
    assert!(shown("AAAA") > shown("A") * 3, "{} {}", shown("AAAA"), shown("A"));
}

/// #7790: images decode out of one memory allowance. A small file can declare one that takes more than all of
/// it: that image is left out and reported, and the rest of the page draws.
#[test]
fn an_image_larger_than_the_memory_allowance_is_left_out() {
    let inks: String = (0..32).map(|i| format!("/I{i} ")).collect();
    let image =
        format!("/Type /XObject /Subtype /Image /Width 12000 /Height 12000 /BitsPerComponent 8 /ColorSpace [/DeviceN [{inks}] /DeviceGray 7 0 R]");
    let mut objects = page("0 0 50 50 re f q 100 0 0 100 100 0 cm /Im Do Q", "<< >>", vec![stream(&image, b"\0")]);
    objects[2] = b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 6 0 R >> >> >>".to_vec();
    objects.push(stream(&format!("/FunctionType 4 /Domain [{}] /Range [0 1]", "0 1 ".repeat(32)), format!("{{ {} }}", "pop ".repeat(31)).as_bytes()));
    let mut renderer = PageRenderer::new(Arc::new(pdf(&objects, false)), RenderConfig::default());
    let start = Instant::now();
    let drawn = renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
    assert!(drawn.error.is_none() && drawn.warnings.contains(&pdfcraft_render::RenderWarning::ContentTruncated), "{:?}", drawn.warnings);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(ink(&drawn.rgba).1, 50, "the square beside it is drawn");
}

/// #7790, #4071: pictures count by their bytes, not their pixels. A plan of 311 million pixels of one bit is
/// 39 MB, and draws.
#[test]
fn a_very_large_scan_of_one_bit_is_drawn() {
    let (width, height) = (21_600, 14_400);
    // Black on the left half.
    let row = [vec![0u8; width / 16], vec![0xFF; width / 16]].concat();
    let mut packed = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    for _ in 0..height {
        std::io::Write::write_all(&mut packed, &row).unwrap();
    }
    let image =
        format!("/Type /XObject /Subtype /Image /Width {width} /Height {height} /BitsPerComponent 1 /ColorSpace /DeviceGray /Filter /FlateDecode");
    let mut objects = page("q 300 0 0 100 0 0 cm /Im Do Q", "<< >>", vec![stream(&image, &packed.finish().unwrap())]);
    objects[2] = b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 6 0 R >> >> >>".to_vec();
    assert_eq!(ink(&drawn(pdf(&objects, false))), (150, 150));
}

/// #7790: a JPEG 2000 picture whose decoder would hold more than the allowance is refused by its header, before
/// any of it is decoded.
#[test]
fn a_jpeg_2000_picture_too_large_to_work_on_is_left_out() {
    let mut codestream = vec![0xff, 0x4f, 0xff, 0x51, 0, 50, 0, 0];
    for value in [15_000_u32, 15_000, 0, 0, 15_000, 15_000, 0, 0] {
        codestream.extend_from_slice(&value.to_be_bytes());
    }
    codestream.extend_from_slice(&[0, 4]);
    codestream.extend_from_slice(&[7, 1, 1].repeat(4));
    codestream.extend_from_slice(&[0xff, 0x52, 0, 12, 0, 0, 0, 1, 0, 0, 4, 4, 0, 1, 0xff, 0x5c, 0, 4, 0x40, 0x40]);
    codestream.extend_from_slice(&[0xff, 0x90, 0, 10, 0, 0, 0, 0, 0, 18, 0, 1, 0xff, 0x93, 0, 0, 0, 0, 0xff, 0xd9]);
    let image = "/Type /XObject /Subtype /Image /Width 15000 /Height 15000 /ColorSpace /DeviceCMYK /Filter /JPXDecode";
    let mut objects = page("0 0 50 50 re f q 100 0 0 100 100 0 cm /Im Do Q", "<< >>", vec![stream(image, &codestream)]);
    objects[2] = b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 6 0 R >> >> >>".to_vec();
    let mut renderer = PageRenderer::new(Arc::new(pdf(&objects, false)), RenderConfig::default());
    let start = Instant::now();
    let drawn = renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
    assert!(drawn.warnings.contains(&pdfcraft_render::RenderWarning::ContentTruncated), "{:?}", drawn.warnings);
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(ink(&drawn.rgba).1, 50, "the square beside it is drawn");
}

/// #7790: the reader for damaged files reads an object once, however many numbers the table gives it.
#[test]
fn an_object_listed_under_many_numbers_is_read_once() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static ARRAYS: AtomicUsize = AtomicUsize::new(0);
    let mut bytes = pdf(&page("0 0 50 50 re f", "<< >>", vec![format!("[{}]", "7 ".repeat(1000)).into_bytes()]), false);
    let at = bytes.windows(7).position(|w| w == b"6 0 obj").unwrap();
    // Numbers 7 to 206 all lead to object 6.
    let text = String::from_utf8(bytes).unwrap();
    let listed = format!("{at:010} 00000 n \n").repeat(200);
    bytes = text.replace("xref\n0 7\n", "xref\n0 207\n").replace("trailer << /Size 7", &format!("{listed}trailer << /Size 207")).into_bytes();
    let count = |_: (u32, u16), object: &mut lopdf::Object| {
        ARRAYS.fetch_add(usize::from(object.as_array().is_ok_and(|a| a.len() == 1000)), Ordering::Relaxed);
        Some(((0, 0), object.clone()))
    };
    let doc = lopdf::Document::load_mem_with_options(&bytes, lopdf::LoadOptions::with_filter(count)).unwrap();
    assert_eq!(ARRAYS.load(Ordering::Relaxed), 1);
    assert!(doc.objects.contains_key(&(6, 0)));
}

/// #7790: a picture's samples are converted a part at a time, and come out as whole: rows of 4 and 12 bits, of two
/// inks, longer than a part, and data that ends inside a row.
#[test]
fn samples_are_the_same_wherever_a_part_ends() {
    let shades = |bits: usize, space: &str, inks: usize, cut: usize| {
        let (width, height) = (30_001usize, 5);
        let mut data = Vec::new();
        for _ in 0..height {
            let row: Vec<bool> = (0..width * inks).flat_map(|i| (0..bits).map(move |_| i / inks >= width / 2)).collect();
            data.extend(row.chunks(8).map(|bits| bits.iter().enumerate().fold(0u8, |byte, (i, on)| byte | u8::from(*on) << (7 - i))));
        }
        data.truncate(data.len() - cut);
        let image = format!("/Type /XObject /Subtype /Image /Width {width} /Height {height} /BitsPerComponent {bits} /ColorSpace {space}");
        let mut objects = page("q 300 0 0 100 0 0 cm /Im Do Q", "<< >>", vec![stream(&image, &data)]);
        objects[2] = b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /Im 6 0 R >> >> >>".to_vec();
        objects.push(stream("/FunctionType 4 /Domain [0 1 0 1] /Range [0 1]", b"{ pop }"));
        let rgba = drawn(pdf(&objects, false));
        (0..100).map(|y| (rgba[(y * 300 + 20) * 4], rgba[(y * 300 + 280) * 4])).collect::<Vec<_>>()
    };
    let two = "[/DeviceN [/A /B] /DeviceGray 7 0 R]";
    for (bits, space, inks) in [(4, "/DeviceGray", 1), (12, "/DeviceGray", 1), (4, "/DeviceRGB", 3), (12, two, 2), (8, two, 2), (16, "/DeviceRGB", 3)]
    {
        assert_eq!(shades(bits, space, inks, 0), vec![(0, 255); 100], "{bits} bits of {space}");
        // The last row is cut short: its left half is there.
        let cut = shades(bits, space, inks, 100);
        assert!(cut.iter().all(|(left, _)| *left == 0) && cut[..70].iter().all(|(_, right)| *right == 255), "{bits} bits of {space}: {cut:?}");
    }
}

/// Chinese and Korean fonts the file leaves out are drawn with the bundled faces where no installed face may
/// stand in, as in an export: the text left the page blank (#5329, #5113).
#[test]
fn chinese_and_korean_text_without_its_font_is_drawn_in_an_export() {
    // Without craft-fonts there is no face to draw it with.
    if pdfcraft_fonts::document_chinese_font().is_none() || pdfcraft_fonts::document_korean_font().is_none() {
        return;
    }
    for (name, encoding, ordering, codes) in [
        ("STSong-Light", "GBK-EUC-H", "GB1", "D6D0B9FA"),
        ("MSung-Light", "ETen-B5-H", "CNS1", "A4A4B0EA"),
        ("HYSMyeongJo-Medium", "KSCms-UHC-H", "Korea1", "C7D1B1B9"),
    ] {
        let font = format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /{encoding} /DescendantFonts [6 0 R] >>");
        let descendant = format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering ({ordering}) /Supplement 2 >> /DW 1000 >>"
        );
        let bytes = pdf(&page(&format!("BT /F 40 Tf 20 40 Td <{codes}> Tj ET"), &font, vec![descendant.into_bytes()]), false);
        let mut renderer = PageRenderer::new(Arc::new(bytes), RenderConfig { system_fonts: false, ..Default::default() });
        let image = renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
        let (wide, _) = ink(&image.rgba);
        assert!((60..=82).contains(&wide), "{ordering}: two characters, {wide} px");
    }
}

/// Forms drawn inside one another past what is followed are left out, and the page says so (#3119).
#[test]
fn content_nested_too_deep_is_reported() {
    let nested = |depth: usize| {
        let mut objects = page("/X Do", "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", Vec::new());
        objects[2] = b"<< /Type /Page /Parent 2 0 R /Contents 4 0 R /Resources << /XObject << /X 6 0 R >> >> >>".to_vec();
        for i in 0..depth {
            let resources = format!("/Type /XObject /Subtype /Form /BBox [0 0 300 100] /Resources << /XObject << /X {} 0 R >> >>", i + 7);
            objects.push(stream(&resources, if i + 1 < depth { b"/X Do" } else { b"20 20 200 50 re f" }));
        }
        let mut renderer = PageRenderer::new(Arc::new(pdf(&objects, false)), RenderConfig::default());
        let image = renderer.render(RenderRequest { page: 0, scale: 1.0, ..Default::default() });
        (ink(&image.rgba).1 > 0, image.warnings.len())
    };
    assert_eq!(nested(10), (true, 0));
    let (drawn, warnings) = nested(80);
    assert!(!drawn && warnings > 0, "left out: {}, warnings: {warnings}", !drawn);
}

/// #3414: an update whose table is wrong about most of its objects. Each was searched for by reading the whole
/// file again, which froze the window for minutes.
#[test]
fn a_table_wrong_about_thousands_of_objects_does_not_read_the_file_for_each() {
    let mut objects = page("0 0 300 100 re f", "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", Vec::new());
    objects.extend((0..20_000).map(|n| format!("<< /N {n} /Rest [{}] >>", "0 ".repeat(100)).into_bytes()));
    let mut file = pdf(&objects, false);
    let table = file.len();
    let mut rows = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    // Every offset lands inside another object.
    (0..objects.len()).for_each(|n| rows.push_str(&format!("{:010} 00000 n \n", 40 + n * 200)));
    file.extend(rows.bytes());
    file.extend(format!("trailer << /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", objects.len() + 1).bytes());
    let start = Instant::now();
    let doc = Document::open(Arc::new(file.clone())).unwrap();
    let last = u32::try_from(objects.len()).unwrap();
    assert!(doc.scan_objects().all(|(at, object)| at.num <= 5 || object.as_dict().is_some_and(|d| d.int(b"N") == Some(i64::from(at.num) - 6))));
    assert!(matches!(&*doc.get(ObjRef::new(last, 0)), Object::Dict(_)));
    assert!(ink(&drawn(file)).1 > 200);
    // Minutes before, in a debug build; seconds at most now.
    assert!(start.elapsed() < Duration::from_secs(30), "{:?}", start.elapsed());
}
