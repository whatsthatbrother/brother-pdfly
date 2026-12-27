//! Organize ▸ Page transitions: how full screen goes from one page to the next, and whether it turns them by itself
//! (`Edit::SetTransition`, the `page_transition_set` tool).

use craft::pages::PageScope;
use craft::pages::ui::{PageRangeChoices, PageRangeOptions};
use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};
use pdfcraft_engine::{Edit, Transition, TransitionSpec};

use crate::PdfCraftApp;

pub(crate) const KEY: &str = "page.transitions";
const NONE: &str = "none";

/// The styles of ISO 32000-2, Table 164, in the words the dialog lists them by.
const EFFECTS: [(&str, &str); 13] = [
    (NONE, "None"),
    ("Fade", "Fade"),
    ("Dissolve", "Dissolve"),
    ("Wipe", "Wipe"),
    ("Push", "Push"),
    ("Cover", "Cover"),
    ("Uncover", "Uncover"),
    ("Split", "Split"),
    ("Blinds", "Blinds"),
    ("Box", "Box"),
    ("Glitter", "Glitter"),
    ("Fly", "Fly in"),
    ("R", "Replace, without an effect"),
];
const DIRECTIONS: [(&str, &str); 4] =
    [("0", "From left to right"), ("90", "From bottom to top"), ("180", "From right to left"), ("270", "From top to bottom")];
/// The effects each of the last three rows belongs to.
const DIRECTED: [&str; 6] = ["Wipe", "Push", "Cover", "Uncover", "Glitter", "Fly"];
const LINED: [&str; 2] = ["Split", "Blinds"];
const MOVED: [&str; 3] = ["Split", "Box", "Fly"];

fn options(list: &[(&str, &'static str)]) -> Vec<(String, craft::ui::runtime::env::Label)> {
    list.iter().map(|(id, label)| ((*id).to_string(), tl!(label).into())).collect()
}

fn params(count: usize, current: usize) -> Vec<Param> {
    let timed: Vec<&str> = EFFECTS.iter().map(|(id, _)| *id).filter(|id| !matches!(*id, NONE | "R")).collect();
    vec![
        Param::new("effect", tl!("Effect"), ParamKind::choice(options(&EFFECTS), Some(NONE.into()))),
        Param::new("seconds", tl!("Takes (seconds)"), ParamKind::number(Some(0.1), Some(30.0), 1.0, 0.1, 1)).enabled_when_in("effect", timed),
        Param::new("direction", tl!("Direction"), ParamKind::choice(options(&DIRECTIONS), Some("0".into()))).enabled_when_in("effect", DIRECTED),
        Param::new(
            "lines",
            tl!("Lines"),
            ParamKind::choice(options(&[("horizontal", "Horizontal"), ("vertical", "Vertical")]), Some("horizontal".into())),
        )
        .enabled_when_in("effect", LINED),
        Param::new("motion", tl!("Motion"), ParamKind::choice(options(&[("in", "Inward"), ("out", "Outward")]), Some("in".into())))
            .enabled_when_in("effect", MOVED),
        Param::new("auto", tl!("Turn the page by itself"), ParamKind::bool(false)),
        Param::new("after", tl!("After (seconds)"), ParamKind::number(Some(0.5), Some(3600.0), 5.0, 0.5, 1)).enabled_when_in("auto", [true]),
        PageRangeOptions::param("range", tl!("Pages"), count, current, PageRangeChoices::SelectedFromTo),
    ]
}

/// What the rows say. A choice whose row doesn't belong to the effect is left at the format's own.
fn spec_of(fields: &DialogFields) -> TransitionSpec {
    let transition = fields.text("effect").filter(|effect| *effect != NONE).map(|effect| {
        let mut to = Transition::new(effect);
        to.duration = fields.number("seconds").unwrap_or(1.0) as f32;
        if DIRECTED.contains(&effect) {
            to.direction = fields.text("direction").and_then(|d| d.parse().ok()).or(Some(0));
        }
        if LINED.contains(&effect) {
            to.horizontal = fields.text("lines") != Some("vertical");
        }
        if MOVED.contains(&effect) {
            to.inward = fields.text("motion") != Some("out");
        }
        to
    });
    let display = fields.bool("auto").unwrap_or(false).then(|| fields.number("after").unwrap_or(5.0) as f32);
    TransitionSpec { transition, display }
}

/// Opens the dialog with what the current page has, for the selected pages or all.
pub(crate) fn open(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let Some((i, id)) = app.active_ids() else { return };
    let (Some(view), Some(doc)) = (app.views.get(i), app.session.get(id)) else { return };
    let (count, current) = (doc.info.pages.len(), view.current());
    let scope = if view.selected.items.is_empty() { PageScope::All } else { PageScope::Selection };
    let mut fields = DialogFields::new();
    fields.set("range", PageRangeOptions::field_value(&craft::pages::PageRange { scope, ..Default::default() }));
    if let Some(now) = doc.info.transitions.iter().find(|t| t.page == current) {
        if let Some(style) = now.style {
            fields.set("effect", style.name().to_string());
            fields.set("seconds", f64::from(now.duration.clamp(0.1, 30.0)));
        }
        if let Some((id, _)) = now.direction.and_then(|d| DIRECTIONS.iter().find(|(id, _)| *id == d.to_string())) {
            fields.set("direction", (*id).to_string());
        }
        fields.set("lines", if now.horizontal { "horizontal" } else { "vertical" }.to_string());
        fields.set("motion", if now.inward { "in" } else { "out" }.to_string());
        fields.set("auto", now.display.is_some());
        if let Some(seconds) = now.display {
            fields.set("after", f64::from(seconds.clamp(0.5, 3600.0)));
        }
    }
    let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
        ParamDialog::new(KEY, tl!("Page Transitions"), params(count, current))
            .title_note(tl!("Seen in full screen (Ctrl+L)."))
            .values(Bind::bound(fields))
    });
    crate::dialogs::host::open(app, dialog);
}

/// The dialog was confirmed: one edit.
pub(crate) fn finish(ctx: &egui::Context, app: &mut PdfCraftApp, fields: &DialogFields) {
    let Some(range) = PageRangeOptions::value(fields, "range") else { return };
    let Some((i, id)) = app.active_ids() else { return };
    let (Some(view), Some(count)) = (app.views.get(i), app.session.get(id).map(|d| d.info.pages.len())) else { return };
    let pages = range.pages(count, view.current(), &view.target_pages());
    if pages.is_empty() {
        return app.notify_tr("Choose at least one page.");
    }
    app.apply_edit(ctx, Edit::SetTransition { pages, spec: spec_of(fields) });
}
