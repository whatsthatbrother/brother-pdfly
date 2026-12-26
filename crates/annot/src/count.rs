//! Counting things on a page, such as the lights of a plan: a dot for each, and how many there are (#2631).

use std::collections::BTreeMap;

use pdfcraft_cos::Document;

use crate::AnnotError;
use crate::create::add_annotation;
use crate::info::{props, set_info, summaries};
use crate::types::{Meta, NewAnnotation, Rgb, Shape, Style};

/// The `/Subj` that makes an oval a counted thing. Other viewers show it as the comment's kind.
const SUBJECT: &str = "Count";

/// A dot on one thing.
#[derive(Clone, Debug, PartialEq)]
pub struct CountMark {
    /// 0-based page index.
    pub page: usize,
    /// Its middle, in user space.
    pub at: [f64; 2],
    /// Half its width, in the page's units.
    pub radius: f64,
    /// What is counted; things of one name are counted together.
    pub label: String,
    pub color: Rgb,
    pub author: String,
}

/// How many dots there are under one name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counted {
    pub label: String,
    pub total: usize,
    /// The 0-based pages they are on, and how many on each.
    pub pages: BTreeMap<usize, usize>,
}

/// Puts a dot on a thing, as a comment that moves, changes and goes like any other.
pub fn add_count_mark(doc: &mut Document, mark: &CountMark, meta: &Meta) -> Result<(), AnnotError> {
    let ([x, y], r) = (mark.at, mark.radius);
    let new = NewAnnotation {
        page: mark.page,
        shape: Shape::Oval { rect: [x - r, y - r, x + r, y + r] },
        style: Style { color: mark.color, fill: Some(mark.color), fill_opacity: Some(0.5), width: r / 4.0, ..Style::default() },
        contents: mark.label.trim().to_owned(),
        author: mark.author.clone(),
    };
    let index = add_annotation(doc, &new, meta)?;
    set_info(doc, mark.page, index, None, Some(SUBJECT), None, meta)
}

/// Every name dots were put under, in the order of the alphabet, with how many it has. A reply to a dot is no dot.
pub fn counted(doc: &Document) -> Vec<Counted> {
    let mut found: BTreeMap<String, BTreeMap<usize, usize>> = BTreeMap::new();
    for s in summaries(doc) {
        let is_mark = s.subtype == "Circle" && s.in_reply_to.is_none() && props(doc, s.page, s.index).is_some_and(|p| p.subject == SUBJECT);
        if is_mark {
            *found.entry(s.contents.unwrap_or_default().trim().to_owned()).or_default().entry(s.page).or_default() += 1;
        }
    }
    found.into_iter().map(|(label, pages)| Counted { label, total: pages.values().sum(), pages }).collect()
}
