//! Measure ▸ Count: a click puts a dot on a thing, such as a light of a plan, and the panel says how many there
//! are of each name (#2631).

use craft::theme::variant::Tone;
use craft::ui::{
    contract::{Bind, Props as _, Show as _, ShowContainer as _},
    form::Field,
    notices::Notice,
    text::TextField,
};
use pdfcraft_engine::{CountMark, Document, Edit, Style};

use crate::measure_ui::MeasureView;

/// Half the width of a dot, in points as displayed.
const RADIUS: f64 = 5.0;

/// The dot a click at `at` (user space) of `page` puts there, under the name the panel holds.
pub(crate) fn mark(state: &MeasureView, doc: &Document, page: usize, at: [f64; 2], author: &str, style: &Style) -> Edit {
    let radius = RADIUS / doc.page_user_unit(page);
    Edit::AddCountMark(CountMark { page, at, radius, label: state.label.clone(), color: style.color, author: author.to_owned() })
}

/// The name to count under, and what is counted so far.
pub(crate) fn panel(ui: &mut egui::Ui, state: &mut MeasureView, doc: &Document) {
    Field::new(tl!("What to count")).id_salt("count-label").show(ui, |ui, _| {
        TextField::new(tl!("What to count"), Bind::bound(&mut state.label)).show(ui);
    });
    let generation = doc.edit_generation();
    if state.counted.as_ref().is_none_or(|(g, _)| *g != generation) {
        state.counted = Some((generation, doc.counted()));
    }
    let counted = state.counted.as_ref().map(|(_, c)| c.as_slice()).unwrap_or_default();
    if counted.is_empty() {
        Notice::new(Tone::Info, tl!("Click each thing to count it. Undo takes the last one back.")).show(ui);
        return;
    }
    for c in counted {
        let name = if c.label.is_empty() { tl!("Unnamed").to_string() } else { c.label.clone() };
        let pages = c
            .pages
            .iter()
            .map(|(page, n)| crate::i18n::fmt(tl!("Page {page}: {n}"), &[("page", &page.saturating_add(1).to_string()), ("n", &n.to_string())]))
            .collect::<Vec<_>>();
        let total = crate::i18n::fmt(tl!("{name}: {n}"), &[("name", &name), ("n", &c.total.to_string())]);
        // One page says nothing the total doesn't.
        Notice::new(Tone::Neutral, total).lines(if pages.len() > 1 { pages } else { Vec::new() }).show(ui);
    }
}
