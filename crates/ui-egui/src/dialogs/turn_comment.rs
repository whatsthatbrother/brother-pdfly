//! Rotate: turns the selected signatures, drawings and picture stamps by the angle typed (#6030).

use craft::ui::contract::Bind;
use craft::ui::patterns::form_dialogs::{DialogFields, FieldValue, HostedParamDialog, Param, ParamDialog, ParamKind};
use craft::ui::value_drag::SliderScale;
use pdfcraft_engine::Edit;

use crate::PdfCraftApp;

pub(crate) const KEY: &str = "comment.rotate";

/// Opens the dialog over the comments selected in the document shown.
pub(crate) fn open(app: &mut PdfCraftApp, ctx: &egui::Context) {
    let mut fields = DialogFields::new();
    fields.set("angle", FieldValue::Number(90.0));
    let dialog = HostedParamDialog::new(ctx, KEY, fields, move |fields| {
        let angle = Param::new("angle", tl!("Clockwise, in degrees"), ParamKind::range(-180.0, 180.0, 90.0, SliderScale::Linear)).decimals(1);
        ParamDialog::new(KEY, tl!("Rotate"), vec![angle]).values(Bind::bound(fields)).ok_label(tl!("Rotate").into())
    });
    crate::dialogs::host::open(app, dialog);
}

/// The dialog was confirmed with `fields`: one edit, to undo in one step.
pub(crate) fn finish(ctx: &egui::Context, app: &mut PdfCraftApp, fields: &DialogFields) {
    let Some(angle) = fields.number("angle").filter(|a| a.is_finite() && a.abs() > 0.05) else { return };
    let Some((i, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let selected = app.views.get(i).map(|v| v.session.comments.selection()).unwrap_or_default();
    let mut edits: Vec<Edit> = selected
        .into_iter()
        .filter(|(page, index)| doc.can_turn_comment(*page, *index))
        .map(|(page, index)| Edit::TurnAnnotation { page, index, degrees: -angle })
        .collect();
    let edit = if edits.len() > 1 { Some(Edit::Batch { label: "Rotate comment".into(), edits }) } else { edits.pop() };
    if let Some(edit) = edit {
        app.apply_edit(ctx, edit);
    }
}
