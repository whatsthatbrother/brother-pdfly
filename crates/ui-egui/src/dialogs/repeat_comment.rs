//! Repeat on Other Pages: copies the selected comments, at their own places, onto the pages a range names. A
//! redaction area marked once is marked on every page (#3257).

use craft::pages::PageRange;
use craft::pages::ui::range::{PageRangeChoices, PageRangeOptions};
use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, ParamDialog};
use pdfcraft_engine::Edit;

use crate::PdfCraftApp;

pub(crate) const KEY: &str = "comment.repeat";
/// The comments as copied when the dialog opened, and the page they are on; neither has a row.
const COPIED: &str = "copied";
const FROM: &str = "from";

/// Opens the dialog for the comments selected in tab `i`, over All pages.
pub(crate) fn open(app: &mut PdfCraftApp, ctx: &egui::Context, i: usize) {
    let Some(view) = app.views.get(i) else { return };
    let (id, current, selected) = (view.id, view.current(), view.session.comments.selection());
    let Some(&(from, _)) = selected.first() else { return };
    let Some(count) = app.session.get(id).map(|d| d.info.pages.len()) else { return };
    let copied = match app.session.export_comments(id, &selected) {
        Ok(xfdf) => xfdf,
        Err(e) => return app.notify_error(e.to_string()),
    };
    let mut fields = DialogFields::new();
    fields.set("pages", PageRangeOptions::field_value(&PageRange::default()));
    fields.set(COPIED, copied);
    fields.set(FROM, from.to_string());
    let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
        let rows = vec![PageRangeOptions::param("pages", "", count, current, PageRangeChoices::FromTo)];
        ParamDialog::new(KEY, tl!("Repeat on Other Pages"), rows)
            .title_note(tl!("Copy the selected comments to the same place on:"))
            .values(Bind::bound(fields))
    });
    crate::dialogs::host::open(app, dialog);
}

/// The dialog was confirmed with `fields`: one edit, to undo in one step.
pub(crate) fn finish(ctx: &egui::Context, app: &mut PdfCraftApp, fields: &DialogFields) {
    let (Some(xfdf), Some(from)) = (fields.text(COPIED).map(str::to_owned), fields.text(FROM).and_then(|p| p.parse::<usize>().ok())) else {
        return;
    };
    let Some(range) = PageRangeOptions::value(fields, "pages") else { return };
    let Some((i, id)) = app.active_ids() else { return };
    let Some(count) = app.session.get(id).map(|d| d.info.pages.len()) else { return };
    let current = app.views.get(i).map_or(0, |v| v.current());
    let edits: Vec<Edit> = range
        .pages(count, current, &[])
        .into_iter()
        .filter(|page| *page != from)
        .map(|page| Edit::PasteComments { xfdf: xfdf.clone(), page, offset: None })
        .collect();
    if edits.is_empty() {
        return app.notify_tr("The comments are already on the only page chosen.");
    }
    app.apply_edit(ctx, Edit::Batch { label: "Repeat on other pages".into(), edits });
}
