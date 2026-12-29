//! A page as a slide that looks like it: each paragraph a text box where it stands, its tables, its pictures, and the
//! coloured boxes and lines behind them.

use craft_pptx::table::{Cell, Table as DmlTable};
use craft_pptx::text::{Align, BodyProps, Bullet, ParaProps, Paragraph, Run as DmlRun, RunKind, Spacing, TextBody};
use craft_pptx::{Background, ColorBase, ColorRef, Fill, Geom, Line, MediaId, Rgba, Shape, ShapeId, ShapeKind, Slide, Xfrm, style::PictureFill};
use craft_wordmodel::props::{Align as WordAlign, VertAlign};

use super::{Media, dml_run};
use crate::as_docx::rgb8;
use crate::as_word::{Marker, marker_of, raised, stand};
use crate::grid_look::{GridLook, behind, cell_runs, line_color};
use crate::layout::{Block, Page, Run, body_size, reading_order, runs_right_to_left};
use crate::page_parts::{Details, Part, Row, What, breaks, centre, letters, parts_of, take, union};
use crate::sheet_tables::SheetTable;

/// The most coloured boxes, and the most lines, of a slide.
const MAX_SHADES: usize = 400;
/// The most paragraphs a slide is laid out from.
const MAX_BLOCKS: usize = 2000;

/// Where a page lands on the slide: its size there, and the corner it starts at.
#[derive(Clone, Copy)]
struct Fit {
    scale: f64,
    left: f64,
    top: f64,
    height: f64,
}

impl Fit {
    fn of(page: &Page, slide: [f64; 2]) -> Self {
        let sound = |v: f64| if v.is_finite() { v.clamp(1.0, 20_000.0) } else { 612.0 };
        let (w, h) = (sound(page.width), sound(page.height));
        let scale = (slide[0] / w).min(slide[1] / h);
        Self { scale, left: (slide[0] - w * scale) / 2.0, top: (slide[1] - h * scale) / 2.0, height: h }
    }

    fn place(self, rect: [f64; 4]) -> Xfrm {
        let sound = |v: f64| if v.is_finite() { v.clamp(-20_000.0, 20_000.0) } else { 0.0 };
        let r = rect.map(sound);
        Xfrm {
            x: self.left + r[0] * self.scale,
            y: self.top + (self.height - r[3]) * self.scale,
            w: ((r[2] - r[0]) * self.scale).max(0.0),
            h: ((r[3] - r[1]) * self.scale).max(0.0),
            ..Xfrm::default()
        }
    }
}

fn solid([r, g, b]: [u8; 3]) -> Fill {
    Fill::Solid { color: ColorRef { base: ColorBase::Rgb { rgb: Rgba::rgb(r, g, b) }, mods: Vec::new() } }
}

struct Writer<'m, 'a, 'd> {
    media: &'m mut Media<'a>,
    page: &'a Page,
    details: &'d Details,
    fonts: std::collections::HashMap<*const Block, &'d str>,
    fit: Fit,
    shapes: Vec<Shape>,
}

/// Text that stands together: paragraphs under each other from the same edge.
struct TextBox {
    rect: [f64; 4],
    size: f64,
    /// Its one row is not to wrap: another font may be a little wider.
    one_row: bool,
    rotation: f64,
    paragraphs: Vec<Paragraph>,
}

impl Writer<'_, '_, '_> {
    fn add(&mut self, name: &str, xfrm: Xfrm, shape: Shape) {
        // The first id is the slide's own.
        let id = self.shapes.len() as u32 + 2;
        self.shapes.push(Shape { id: ShapeId(id), name: format!("{name} {id}"), xfrm: Some(xfrm), ..shape });
    }

    /// What is painted behind the text: `skip` are the tables, whose cells have their own.
    fn shades(&mut self, skip: &[[f64; 4]]) {
        let free = |rect: [f64; 4]| !skip.iter().any(|t| crate::page_parts::holds(*t, centre(rect), 2.0));
        let own = self.page.background.map(rgb8);
        let box_of = || Geom::Preset { name: "rect".into(), adj: Vec::new() };
        let whole = (self.page.width * self.page.height).max(1.0);
        for (rect, color) in self.details.areas.iter().filter(|(rect, _)| free(*rect)).take(MAX_SHADES) {
            let covers = (rect[2] - rect[0]) * (rect[3] - rect[1]) >= whole * 0.98;
            if covers && Some(rgb8(*color)) == own.or(Some([255; 3])) {
                continue;
            }
            self.add(
                "Box",
                self.fit.place(*rect),
                Shape { kind: ShapeKind::Shape, geom: box_of(), fill: Some(solid(rgb8(*color))), ..Shape::default() },
            );
        }
        for (rect, color) in self.details.lines.iter().filter(|(rect, _)| free(*rect)).take(MAX_SHADES) {
            // A line is a box as thin as it is drawn.
            let thick = |a: f64, b: f64| if b - a < 0.75 { [(a + b) / 2.0 - 0.375, (a + b) / 2.0 + 0.375] } else { [a, b] };
            let (x, y) = (thick(rect[0], rect[2]), thick(rect[1], rect[3]));
            let shape = Shape { kind: ShapeKind::Shape, geom: box_of(), fill: Some(solid(rgb8(*color))), ..Shape::default() };
            self.add("Line", self.fit.place([x[0], y[0], x[1], y[1]]), shape);
        }
    }

    fn run(&self, text: &str, b: &Block, font: Option<&str>, by: Option<&Block>) -> DmlRun {
        let mut run = dml_run(text, b.size * self.fit.scale, b.bold, b.italic, b.color);
        run.props.font = font.filter(|f| !f.is_empty()).map(str::to_owned);
        if let Some((side, size)) = by.and_then(|by| raised(b, by)) {
            run.props.size = Some(f64::from(size) * self.fit.scale);
            run.props.baseline = Some(if side == VertAlign::Superscript { 0.3 } else { -0.25 });
        }
        run
    }

    /// `text` as runs, its line ends as breaks.
    fn push(out: &mut Vec<DmlRun>, run: DmlRun) {
        for (n, line) in run.text.split('\n').enumerate() {
            if n > 0 {
                out.push(DmlRun { text: "\n".into(), props: run.props.clone(), kind: RunKind::Break });
            }
            if !line.is_empty() {
                out.push(DmlRun { text: line.to_owned(), ..run.clone() });
            }
        }
    }

    fn paragraph(&self, runs: &[Run<'_>], rows: &[Row], gap: Option<f64>, left: f64) -> Paragraph {
        let text: String = runs.iter().map(|r| r.text.as_str()).collect();
        let first = runs.first().map(|r| r.block);
        let size = first.map_or(12.0, |b| b.size).max(1.0);
        let around = rows.iter().map(|r| r.rect).reduce(union).unwrap_or_default();
        let rtl = runs_right_to_left([text.as_str()]);
        // Alone, a text says how it stands by where it is on the page.
        let alone = [0.0, self.page.width];
        let set = stand(rows, if rows.len() > 1 { [around[0], around[2]] } else { alone });
        let mut props = ParaProps { rtl: rtl.then_some(true), ..ParaProps::default() };
        props.align = match set.align {
            Some(WordAlign::Center) => Some(Align::Center),
            Some(WordAlign::Right) => Some(Align::Right),
            Some(WordAlign::Justify) => Some(Align::Justify),
            _ => rtl.then_some(Align::Right),
        };
        let mut cut = 0;
        let bullet = marker_of(&text).filter(|(marker, _)| matches!(marker, Marker::Bullet(_)) && !rtl);
        if let (Some((Marker::Bullet(c), chars)), Some(row)) = (bullet, rows.first()) {
            let c = if matches!(c, '\u{F0B7}' | '\u{F0A7}') { '•' } else { c };
            let start = rows.get(1).map(|r| r.rect[0]).filter(|x| *x > row.rect[0] + 2.0);
            let start = start.or(runs.get(1).map(|r| r.block.rect[0])).unwrap_or(row.rect[0] + size * 1.4);
            let hang = (start - row.rect[0]).clamp(4.0, 90.0) * self.fit.scale;
            cut = chars;
            props.bullet = Some(Bullet::Char { char: c.to_string() });
            props.margin_left = Some((row.rect[0] - left).max(0.0) * self.fit.scale + hang);
            props.indent = Some(-hang);
        } else if props.align.is_none() {
            let margin = rows.get(1).or(rows.first()).map_or(0.0, |r| r.rect[0] - left).max(0.0);
            props.margin_left = Some(margin * self.fit.scale).filter(|m| *m > 1.0);
            props.indent = Some(set.first * self.fit.scale).filter(|m| m.abs() > 1.0 && rows.len() > 1);
        }
        if let (Some(a), Some(b)) = (rows.first(), rows.last().filter(|_| rows.len() > 1)) {
            let pitch = (centre(a.rect)[1] - centre(b.rect)[1]) / (rows.len() - 1) as f64;
            props.line_spacing = Some(pitch).filter(|p| (size * 0.8..size * 4.0).contains(p)).map(|p| Spacing::Pts(p * self.fit.scale));
        }
        props.space_before = gap.map(|gap| Spacing::Pts(gap.max(0.0) * self.fit.scale));
        // The lines the page ends early.
        let mut ends = Vec::new();
        if rows.iter().map(|r| r.letters).sum::<usize>() == letters(&text) {
            let mut seen = 0;
            for pair in rows.windows(2) {
                let [row, next] = pair else { continue };
                seen += row.letters;
                if breaks(row, next, around[2] - around[0], size) {
                    ends.push(seen);
                }
            }
        }
        let mut out = Vec::new();
        let (mut seen, mut ends) = (0, ends.into_iter().peekable());
        for (at, run) in runs.iter().enumerate() {
            let mut own = String::with_capacity(run.text.len());
            for c in run.text.chars() {
                let space = c.is_whitespace();
                if ends.peek().is_some_and(|end| *end <= seen) && !space {
                    ends.next();
                    own.truncate(own.trim_end().len());
                    own.push('\n');
                }
                seen += usize::from(!space);
                if cut > 0 {
                    cut -= 1;
                } else {
                    own.push(c);
                }
            }
            let font = self.fonts.get(&std::ptr::from_ref(run.block)).copied();
            let by = at.checked_sub(1).and_then(|i| runs.get(i)).map(|r| r.block);
            Self::push(&mut out, self.run(&own, run.block, font, by));
        }
        Paragraph { runs: out, props, ..Paragraph::default() }
    }

    fn text(&mut self, texts: Vec<Part<'_, '_>>) {
        let mut boxes: Vec<TextBox> = Vec::new();
        for part in texts {
            let What::Text { runs, .. } = &part.what else { continue };
            let Some(first) = runs.first().map(|r| r.block) else { continue };
            let turned = first.rotation.abs() > 0.1;
            let above = boxes.last().filter(|b| !turned && b.rotation == 0.0).and_then(|last| {
                let gap = last.rect[1] - part.rect[3];
                let near = (-2.0..=first.size).contains(&gap) && (last.size - first.size).abs() <= first.size * 0.15;
                let in_line = (part.rect[0] - last.rect[0]).abs() <= 1.5 || part.rect[0] > last.rect[0] && marker_of(&first.text).is_some();
                (near && in_line && part.rect[0] - last.rect[0] < 40.0).then_some((gap, last.rect[0]))
            });
            let paragraph = self.paragraph(runs, &part.rows, above.map(|a| a.0), above.map_or(part.rect[0], |a| a.1));
            match boxes.last_mut().filter(|_| above.is_some()) {
                Some(last) => {
                    last.rect = union(last.rect, part.rect);
                    last.one_row = false;
                    last.paragraphs.push(paragraph);
                }
                None => boxes.push(TextBox {
                    rect: part.rect,
                    size: first.size,
                    one_row: part.rows.len() < 2,
                    rotation: if turned { first.rotation } else { 0.0 },
                    paragraphs: vec![paragraph],
                }),
            }
        }
        // The largest text of the slide's upper half is its title.
        let half = self.page.height / 2.0;
        let title = boxes.iter().filter(|b| b.rect[1] > half && b.rotation == 0.0).map(|b| b.size).fold(0.0, f64::max);
        let mut titled = false;
        for b in boxes {
            let name = if !titled && b.size >= title && b.rect[1] > half { "Title" } else { "Text" };
            titled |= name == "Title";
            let mut xfrm = if b.rotation == 0.0 { self.fit.place(b.rect) } else { self.turned(&b) };
            if !b.one_row {
                // Room for a font a little wider.
                xfrm.w += 3.0 + xfrm.w * 0.01;
            }
            let body = BodyProps {
                inset_l: Some(0.0),
                inset_t: Some(0.0),
                inset_r: Some(0.0),
                inset_b: Some(0.0),
                wrap: Some(!b.one_row),
                ..BodyProps::default()
            };
            let shape = Shape {
                kind: ShapeKind::Shape,
                geom: Geom::Preset { name: "rect".into(), adj: Vec::new() },
                fill: Some(Fill::None),
                text_box: true,
                text: Some(TextBody { body, paragraphs: b.paragraphs, ..TextBody::default() }),
                ..Shape::default()
            };
            self.add(name, xfrm, shape);
        }
    }

    /// The box of turned text before it was turned, and the angle.
    fn turned(&self, b: &TextBox) -> Xfrm {
        let around = self.fit.place(b.rect);
        let angle = if b.rotation.is_finite() { (-b.rotation).rem_euclid(360.0) } else { 0.0 };
        let (sin, cos) = angle.to_radians().sin_cos();
        let h = (b.size * self.fit.scale * 1.2).max(1.0);
        let w = if cos.abs() >= sin.abs() { (around.w - h * sin.abs()) / cos.abs() } else { (around.h - h * cos.abs()) / sin.abs() };
        let w = w.clamp(1.0, 20_000.0);
        Xfrm { x: around.x + (around.w - w) / 2.0, y: around.y + (around.h - h) / 2.0, w, h, rot: angle, ..Xfrm::default() }
    }

    fn table(&mut self, grid: &SheetTable) {
        let look = GridLook::of(grid, self.details);
        let scale = self.fit.scale;
        let count = grid.columns.len();
        let cols: Vec<f64> = look.bounds.windows(2).map(|w| ((w.last().unwrap_or(&0.0) - w.first().unwrap_or(&0.0)) * scale).max(4.0)).collect();
        let color = line_color(self.details, grid.rect).unwrap_or([0; 3]);
        let line = |on: bool| {
            let fill = if on { solid(color) } else { Fill::None };
            Some(Line { width: Some(if on { 0.75 } else { 0.0 }), fill: Some(fill), ..Line::default() })
        };
        let none = || [line(false), line(false), line(false), line(false)];
        let plain = || Cell { borders: none(), margins: Some([0.0; 4]), ..Cell::default() };
        let mut cells: Vec<Vec<Cell>> = (0..grid.rows).map(|_| (0..count).map(|_| plain()).collect()).collect();
        for (cell, align) in grid.cells.iter().zip(&look.align) {
            let deep = cell.span[0].clamp(1, grid.rows.saturating_sub(cell.row).max(1));
            let wide = cell.span[1].clamp(1, count.saturating_sub(cell.column).max(1));
            let fill = cell.block.as_ref().and_then(|b| behind(self.page, self.details, b.rect)).map(solid);
            for (down, row) in cells.iter_mut().skip(cell.row).take(deep).enumerate() {
                for (across, place) in row.iter_mut().skip(cell.column).take(wide).enumerate() {
                    let [top, left, bottom, right] = cell.edges;
                    place.borders = [line(left), line(right), line(top), line(bottom)];
                    place.fill.clone_from(&fill);
                    (place.v_merge, place.h_merge) = (down > 0, across > 0);
                }
            }
            let Some(place) = cells.get_mut(cell.row).and_then(|row| row.get_mut(cell.column)) else { continue };
            (place.row_span, place.grid_span) = (deep as u32, wide as u32);
            let mut runs = Vec::new();
            for (text, i) in cell_runs(self.details, cell, look.room(grid, cell.column, wide)) {
                if let Some(b) = self.details.pieces.get(i) {
                    Self::push(&mut runs, self.run(&text, b, self.details.piece_fonts.get(i).map(String::as_str), None));
                }
            }
            let align = align.and_then(|a| match a {
                WordAlign::Center => Some(Align::Center),
                WordAlign::Right => Some(Align::Right),
                _ => None,
            });
            let paragraph = Paragraph { runs, props: ParaProps { align, ..ParaProps::default() }, ..Paragraph::default() };
            place.text = TextBody { paragraphs: vec![paragraph], ..TextBody::default() };
            let side = if look.ruled { 3.0 * scale } else { 0.0 };
            place.margins = Some([side, 1.0, side, 1.0]);
        }
        // An empty cell has the colour the others of its row share.
        for row in &mut cells {
            let mut own = row.iter().filter(|c| c.text.paragraphs.iter().any(|p| !p.runs.is_empty())).map(|c| c.fill.clone());
            if let Some(Some(shared)) = own.next()
                && own.all(|fill| fill.as_ref() == Some(&shared))
            {
                row.iter_mut().filter(|c| c.fill.is_none()).for_each(|c| c.fill = Some(shared.clone()));
            }
        }
        // As far apart as the page has the rows; the last one as high as its text.
        let last =
            grid.cells.iter().filter(|c| c.row + 1 == grid.rows).filter_map(|c| c.block.as_ref()).map(|b| b.rect[3] - b.rect[1]).fold(10.0, f64::max);
        let height = |row: usize| {
            let pitch = look.tops.get(row).copied().flatten().zip(look.tops.get(row + 1).copied().flatten()).map(|(a, b)| a - b);
            pitch.filter(|h| (4.0..400.0).contains(h)).unwrap_or(last + 2.0) * scale
        };
        let rows: Vec<craft_pptx::table::Row> =
            cells.into_iter().enumerate().map(|(at, cells)| craft_pptx::table::Row { height: height(at), cells }).collect();
        let mut xfrm = self.fit.place(grid.rect);
        xfrm.w = cols.iter().sum();
        xfrm.h = rows.iter().map(|r| r.height).sum();
        let table = DmlTable { cols, rows, style: "none".into(), first_row: false, band_row: false, ..DmlTable::default() };
        self.add("Table", xfrm, Shape { kind: ShapeKind::Table(table), ..Shape::default() });
    }
}

/// `page` as a slide of `size`, or `None` for one with too much on it to be laid out.
pub(super) fn slide<'a>(page: &'a Page, details: &Details, size: [f64; 2], media: &mut Media<'a>) -> Option<Slide> {
    if details.pieces.is_empty() && !page.blocks.is_empty() || page.blocks.len() > MAX_BLOCKS {
        return None;
    }
    let mut taken = take(page, details, &std::collections::HashSet::new());
    let grids = std::mem::take(&mut taken.grids);
    let fonts = taken.blocks.iter().map(std::ptr::from_ref).zip(taken.fonts.iter().map(String::as_str)).collect();
    let body = body_size(std::slice::from_ref(page));
    let parts = parts_of(page, details, &taken, grids, body, false);
    let mut w = Writer { media, page, details, fonts, fit: Fit::of(page, size), shapes: Vec::new() };
    let tables: Vec<[f64; 4]> = parts.iter().filter(|p| matches!(p.what, What::Grid(_))).map(|p| p.rect).collect();
    w.shades(&tables);
    let mut texts = Vec::new();
    for part in parts {
        match part.what {
            What::Picture(im) => {
                let Some(id) = w.media.id(im) else { continue };
                let (width, height) = (im.size[0].clamp(1.0, 20_000.0), im.size[1].clamp(1.0, 20_000.0));
                let [x, y] = centre(im.rect);
                let mut xfrm = w.fit.place([x - width / 2.0, y - height / 2.0, x + width / 2.0, y + height / 2.0]);
                xfrm.rot = if im.rotation.is_finite() { (-im.rotation).rem_euclid(360.0) } else { 0.0 };
                let kind = ShapeKind::Picture { fill: PictureFill { media: MediaId(id), ..PictureFill::default() } };
                w.add("Picture", xfrm, Shape { kind, geom: Geom::Preset { name: "rect".into(), adj: Vec::new() }, ..Shape::default() });
            }
            What::Grid(grid) => w.table(&grid),
            What::Table(_) => {}
            What::Text { .. } => texts.push((part.rect, body, part)),
        }
    }
    w.text(reading_order(page, texts));
    let background = page.background.map(rgb8).filter(|c| *c != [255; 3]).map(|c| Background::Fill { fill: solid(c) });
    Some(Slide { shapes: w.shapes, background, ..Slide::default() })
}

#[cfg(test)]
mod tests;
