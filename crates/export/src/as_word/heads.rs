//! The running heads and page numbers of a document, which Word keeps apart from the text of its pages.

use std::collections::{HashMap, HashSet};

use craft_wordmodel::props::{Align, LineSpacing, TabAlign, TabStop};
use craft_wordmodel::{Block as Placed, CharProps, InlineObject, ParaProps, Paragraph, PartKind, SectionProps};

use super::{Builder, chr, push_text};
use crate::layout::{Block, Page};
use crate::page_parts::Details;
use crate::sheet_tables::rows_of;

/// The part of a page's height at its top and foot that they stand in.
const MARGIN: f64 = 0.12;

/// Which blocks of each page are its heads.
pub(super) struct Heads {
    pages: Vec<HashSet<usize>>,
    none: HashSet<usize>,
    /// How far the printed page numbers are from counting from one.
    offset: Option<i64>,
    count: usize,
    any: bool,
}

/// `text` with each number as `#`, and the numbers.
fn pattern(text: &str) -> (String, Vec<i64>) {
    let (mut out, mut numbers, mut digits) = (String::new(), Vec::new(), String::new());
    for c in text.trim().chars().chain(['\n']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out.push('#');
            numbers.push(std::mem::take(&mut digits).parse().unwrap_or(-1));
        }
        out.push(c);
    }
    (out, numbers)
}

/// What heads of one kind share: whether they are at the top, their text but for its numbers, and their height.
type Key = (bool, String, i64);

impl Heads {
    /// Text at the top or foot of a page that others have there too, but for its numbers, with none of the page's own
    /// text beyond it.
    pub(super) fn of(pages: &[Page]) -> Self {
        let mut on: HashMap<Key, Vec<usize>> = HashMap::new();
        let mut found: Vec<Vec<(usize, bool, Key)>> = Vec::with_capacity(pages.len());
        for (at, page) in pages.iter().enumerate() {
            let mut own = Vec::new();
            for (i, b) in page.blocks.iter().enumerate().filter(|(_, b)| b.rotation.abs() <= 0.1 && b.text.len() <= 400) {
                let top = b.rect[1] >= page.height * (1.0 - MARGIN);
                if top || b.rect[3] <= page.height * MARGIN {
                    let key = (top, pattern(&b.text).0, (b.rect[1] / 8.0).round() as i64);
                    let seen = on.entry(key.clone()).or_default();
                    if seen.last() != Some(&at) {
                        seen.push(at);
                    }
                    own.push((i, top, key));
                }
            }
            found.push(own);
        }
        let enough = |key: &Key| on.get(key).is_some_and(|on| on.len() >= 2 && on.len() * 10 >= pages.len() * 3);
        let mut out = Self { pages: Vec::with_capacity(pages.len()), none: HashSet::new(), offset: None, count: pages.len(), any: false };
        let mut offsets: HashMap<i64, usize> = HashMap::new();
        for (at, (page, own)) in pages.iter().zip(found).enumerate() {
            let heads: HashMap<usize, bool> = own.iter().filter(|(_, _, key)| enough(key)).map(|(i, top, _)| (*i, *top)).collect();
            let text = || page.blocks.iter().enumerate().filter(|(i, _)| !heads.contains_key(i)).map(|(_, b)| b);
            let (high, low) = text().fold((f64::MIN, f64::MAX), |(h, l), b| (h.max(b.rect[3]), l.min(b.rect[1])));
            let clear = |(i, top): (&usize, &bool)| {
                let b = page.blocks.get(*i)?;
                let gap = b.size * 0.4;
                (if *top { b.rect[1] >= high + gap } else { b.rect[3] <= low - gap }).then_some(*i)
            };
            let own: HashSet<usize> = heads.iter().filter_map(clear).collect();
            for number in own.iter().filter_map(|i| page.blocks.get(*i)).flat_map(|b| pattern(&b.text).1) {
                *offsets.entry(number - at as i64 - 1).or_default() += 1;
            }
            out.any |= !own.is_empty();
            out.pages.push(own);
        }
        out.offset = offsets.into_iter().filter(|(_, n)| *n >= 2).max_by_key(|(offset, n)| (*n, -offset.abs())).map(|(offset, _)| offset);
        out
    }

    pub(super) fn blocks(&self, page: usize) -> &HashSet<usize> {
        self.pages.get(page).unwrap_or(&self.none)
    }

    /// Gives `sec` the heads of the page being written.
    pub(super) fn put(&self, b: &mut Builder, page: &Page, details: &Details, sec: &mut SectionProps) {
        if !self.any {
            return;
        }
        let at = b.page;
        if at == 0 {
            sec.page_num_start = self.offset.filter(|o| *o != 0).and_then(|o| u32::try_from(o + 1).ok());
        }
        let own = self.blocks(at);
        for top in [true, false] {
            let ids: Vec<usize> =
                own.iter().copied().filter(|i| page.blocks.get(*i).is_some_and(|b| (b.rect[1] >= page.height / 2.0) == top)).collect();
            let edges = ids.iter().filter_map(|i| page.blocks.get(*i)).fold([f64::MAX, f64::MIN], |e, b| [e[0].min(b.rect[1]), e[1].max(b.rect[3])]);
            if !ids.is_empty() {
                let away = if top { page.height - edges[1] } else { edges[0] };
                *(if top { &mut sec.header } else { &mut sec.footer }) = away.max(0.0) as f32;
                // The page's text ends above its foot.
                if !top {
                    sec.margin_bottom = sec.margin_bottom.max(edges[1] as f32 + 2.0);
                }
            }
            let frame = [f64::from(sec.margin_left), page.width - f64::from(sec.margin_right)];
            let rows: Vec<Paragraph> = rows_of(&page.blocks, ids).iter().map(|row| self.row(at, page, details, row, frame)).collect();
            let blocks: Vec<Placed> = rows.into_iter().map(Placed::Para).collect();
            // Without one, Word would repeat the heads of the page before.
            let key = format!("{top}{blocks:?}");
            let id = match b.heads.get(&key) {
                Some(id) => *id,
                None => {
                    let kind = if top { PartKind::Header } else { PartKind::Footer };
                    let id = b.doc.add_part(kind, blocks.into_iter().map(std::sync::Arc::new).collect());
                    b.heads.insert(key, id);
                    id
                }
            };
            *(if top { &mut sec.headers.default } else { &mut sec.footers.default }) = Some(id);
        }
    }

    /// One row of a head: its texts at the left, in the middle and at the right, by tab stops.
    fn row(&self, at: usize, page: &Page, details: &Details, row: &[usize], frame: [f64; 2]) -> Paragraph {
        let mut p = Paragraph::new();
        p.props =
            ParaProps { space_before: Some(0.0), space_after: Some(0.0), line_spacing: Some(LineSpacing::Multiple(1.0)), ..ParaProps::default() };
        let own: Vec<(usize, &Block)> = row.iter().filter_map(|i| Some((*i, page.blocks.get(*i)?))).collect();
        let place = |b: &Block| {
            let (a, z) = (b.rect[0] - frame[0], frame[1] - b.rect[2]);
            if (a - z).abs() <= 6.0 && a > 12.0 {
                TabAlign::Center
            } else if z <= 6.0 && a > 12.0 {
                TabAlign::Right
            } else {
                TabAlign::Left
            }
        };
        let mut stops = Vec::new();
        for (n, (i, b)) in own.iter().enumerate() {
            let mut props = chr(b.size, b.bold, b.italic, b.color);
            props.font = details.block_fonts.get(*i).filter(|f| !f.is_empty()).cloned();
            let align = place(b);
            let next_to = n.checked_sub(1).and_then(|n| own.get(n)).filter(|(_, before)| b.rect[0] - before.rect[2] <= b.size * 0.6);
            if own.len() == 1 {
                p.props.align = match align {
                    TabAlign::Center => Some(Align::Center),
                    TabAlign::Right => Some(Align::Right),
                    _ => None,
                };
                p.props.indent_left = (align == TabAlign::Left).then_some((b.rect[0] - frame[0]) as f32).filter(|x| *x > 2.5);
            } else if next_to.is_some() {
                push_text(&mut p, " ", props.clone());
            } else if n > 0 || b.rect[0] > frame[0] + 6.0 {
                let pos = match align {
                    TabAlign::Center => (frame[1] - frame[0]) / 2.0,
                    TabAlign::Right => frame[1] - frame[0],
                    _ => b.rect[0] - frame[0],
                };
                stops.push(TabStop { pos: pos as f32, align, leader: Default::default() });
                push_text(&mut p, "\t", props.clone());
            }
            self.text(&mut p, at, &b.text, &props);
        }
        p.props.tabs = (!stops.is_empty()).then_some(stops);
        p
    }

    /// `text`, its page number and the count of the pages kept up by Word.
    fn text(&self, p: &mut Paragraph, at: usize, text: &str, props: &CharProps) {
        let number = self.offset.map(|o| at as i64 + 1 + o);
        let mut counted = false;
        for part in text.trim().split_inclusive(|c: char| !c.is_ascii_digit()) {
            let digits = part.trim_end_matches(|c: char| !c.is_ascii_digit());
            let rest = part.get(digits.len()..).unwrap_or_default();
            let value: Option<i64> = digits.parse().ok();
            let instr = if value.is_some() && value == number && !counted {
                counted = true;
                Some("PAGE")
            } else if counted && value == Some(self.count as i64) {
                Some("NUMPAGES")
            } else {
                None
            };
            match instr {
                Some(instr) => {
                    let field = InlineObject::Field {
                        instr: instr.into(),
                        result: digits.into(),
                        locked: false,
                        dirty: false,
                        code: false,
                        form: String::new(),
                    };
                    p.push_object(field, props);
                }
                None => push_text(p, digits, props.clone()),
            }
            push_text(p, rest, props.clone());
        }
    }
}
