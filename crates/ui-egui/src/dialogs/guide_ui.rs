//! New Guide: a guide at a distance typed in, on the current page. The rulers bring one out by a drag.

use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{DialogFields, HostedParamDialog, Param, ParamDialog, ParamKind};

use super::page_scale_ui::number_units;
use crate::PdfCraftApp;
use crate::canvas::guides::Guide;
use crate::pageboxes::unit_id;

pub(crate) const KEY: &str = "view.guide";

/// Opens the dialog for the current page.
pub(crate) fn open(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let directions = vec![
        ("vertical".to_string(), tl!("Vertical, from the left edge").into()),
        ("horizontal".to_string(), tl!("Horizontal, from the top edge").into()),
    ];
    let mut fields = DialogFields::new();
    // The unit has no row: it is the one Preferences shows lengths in.
    fields.set("unit", unit_id(app.units).to_string());
    let distance = format!("{} ({})", tl!("Distance"), app.units.label());
    let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
        let rows = vec![
            Param::new("direction", tl!("Direction"), ParamKind::choice(directions.clone(), Some("vertical".into()))),
            Param::number_in_units("at", distance.clone(), 72.0, 1.0, 3, "unit", number_units()).bounds(Some(0.0), None),
        ];
        ParamDialog::new(KEY, tl!("New Guide"), rows).values(Bind::bound(fields))
    });
    crate::dialogs::host::open(app, dialog);
}

/// The dialog was confirmed: the guide, unless it would lie off the page.
pub(crate) fn finish(app: &mut PdfCraftApp, fields: &DialogFields) {
    let vertical = fields.text("direction") != Some("horizontal");
    let Some(at) = fields.number("at") else { return };
    let Some((i, _)) = app.active_ids() else { return };
    let Some(view) = app.views.get_mut(i) else { return };
    let page = view.current();
    let (w, h) = view.page_size(page).unwrap_or_default();
    if at > f64::from(if vertical { w } else { h }) {
        return app.notify_tr("The page isn't that large, so there is no guide.");
    }
    view.session.guides.list.push(Guide { page, vertical, at });
}
