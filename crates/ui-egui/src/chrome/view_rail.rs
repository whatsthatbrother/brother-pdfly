//! The view controls (page box, page stepping, history, zoom, fit, rotation, page display) of the active document, in
//! the status bar or in a bar above the document.

use craft::behavior::kurbo::Size;
use craft::behavior::{DockSide, IconId};
use craft::pages::PageDisplay;
use craft::theme::TypeRole;
use craft::ui::buttons::{IconButton, ToggleButton};
use craft::ui::contract::{Bind, Gap, PopupKind, Props as _, Scroll, Show as _, ShowContainer as _, Trigger};
use craft::ui::display::Text;
use craft::ui::layout_components::Stack;
use craft::ui::menu::{Menu, MenuItem};
use craft::ui::runtime::{env::Env, focus};
use craft::ui::text::{TextField, ZoomField, ZoomScale};
use egui::Ui;

use crate::PdfCraftApp;

/// The widest the page box grows for a long page label.
const MAX_PAGE_BOX: f32 = 112.0;

/// Shows the controls in the status bar, unless they sit in the bar above the document (#5240), and the side panel's
/// switch after them.
pub(crate) fn show(app: &mut PdfCraftApp, ui: &mut Ui) {
    if !app.rail_controls_top {
        controls(app, ui, false);
    }
    let icon = if app.rail_side == DockSide::End { "panel_right" } else { "panel_left" };
    ToggleButton::command("view.side_panel").icon(IconId::new(icon)).icon_only().show(ui);
}

/// Shows the same controls in a row, for the bar above the document.
pub(crate) fn show_top(app: &mut PdfCraftApp, ui: &mut Ui) {
    controls(app, ui, true);
}

fn controls(app: &mut PdfCraftApp, ui: &mut Ui, top: bool) {
    let Some((index, id)) = app.active_ids() else { return };
    let Some(doc) = app.session.get(id) else { return };
    let page_count = doc.info.pages.len();
    let labels: Vec<String> = doc.info.pages.iter().map(|p| p.label.clone()).collect();
    let rail_on_right = app.rail_side == DockSide::End;
    let Some(view) = app.views.get_mut(index) else { return };
    let current = view.current();
    // Without a current page there is nothing to view or zoom.
    let Some(page) = doc.info.pages.get(current) else { return };
    let page_size = Size::new(f64::from(page.width.max(1.0)), f64::from(page.height.max(1.0)));

    if top {
        // Keep the way back in the visible start of the row even at a narrow window width.
        let icon = if rail_on_right { "panel_right" } else { "panel_left" };
        IconButton::command(IconId::new(icon), "view.rail.in_rail").show(ui);
    }

    let field_size = {
        let env = Env::of(ui);
        // The box fits the document's longest page label ("Cover", "xviii"), so every label shows whole and the row
        // stays still from page to page; four digits always fit.
        let longest = labels.iter().max_by_key(|label| label.len()).cloned().unwrap_or_default();
        let body = egui::TextStyle::Body.resolve(ui.style());
        let label = ui.fonts_mut(|fonts| fonts.layout_no_wrap(longest, body, egui::Color32::PLACEHOLDER).size().x);
        let least = env.tokens.size.rail.button;
        let height = if top { env.tokens.size.control.md } else { env.tokens.size.control.sm };
        egui::vec2((label + 20.0).clamp(least, MAX_PAGE_BOX.max(least)), height)
    };
    // Taken once, in the pass that shows the field, also while the field is not focused.
    let reselect = std::mem::take(&mut view.page_input_reselect);
    let input_id = view.page_input_id();
    let (field_rect, _) = ui.allocate_exact_size(field_size, egui::Sense::hover());
    let focus_page = ui.ctx().data_mut(|data| data.remove_temp::<bool>(input_id.with("rail-placement-focus"))).unwrap_or_default();
    let page_field =
        TextField::new("Current page", Bind::bound(&mut view.page_input)).id(input_id).centred().select_on_focus().select_all(reselect).submits();
    let page_field = if focus_page { page_field.request_focus(focus::FocusRequest::Take) } else { page_field };
    let edit = page_field.show_at(ui, field_rect);
    if !edit.events.is_empty() {
        view.page_input_draft = true;
    }
    if edit.submitted {
        let typed = view.page_input.clone();
        if !view.go_to_typed(&typed, &labels) && !typed.trim().is_empty() {
            app.posted_notices.push(craft::ui::notices::PostedNotice::new(tl!("No page matches what you typed")));
        }
        view.page_input_draft = false;
    }
    if edit.escaped {
        view.page_input_draft = false;
    }
    // Navigation updates the box, never text being typed into it: the field keeps the focus after Enter, and its
    // focus is on its text part, which counts as the field.
    if !(view.page_input_draft && focus::is_focused(ui.ctx(), edit.response.id)) {
        view.page_input_draft = false;
        view.page_input = view.current_page_label(labels.get(view.current()).map(String::as_str));
    }

    let label = labels.get(current).map_or("", String::as_str);
    // Out of range (an empty document) reads "Page 0 of 0", never past the end.
    let shown = if current < page_count { current + 1 } else { page_count };
    let of = crate::i18n::fmt(crate::i18n::t("Page {p} of {n}"), &[("p", &shown.to_string()), ("n", &page_count.to_string())]);
    let position = super::page_position(current, page_count, label);
    Text::new(position).role(TypeRole::Caption).tooltip(of).show(ui);

    IconButton::command(IconId::new("chevron_left"), "view.previous_view").show(ui);
    IconButton::command(IconId::new("chevron_right"), "view.next_view").show(ui);
    IconButton::command(IconId::new("chevron_up"), "view.previous_page").show(ui);
    IconButton::command(IconId::new("chevron_down"), "view.next_page").show(ui);

    // The percent suffix and three digits need more than an icon button's width.
    let zoom_size = egui::vec2(Env::of(ui).tokens.size.rail.button * 1.75, field_size.y);
    let (zoom_rect, _) = ui.allocate_exact_size(zoom_size, egui::Sense::hover());
    let field = ZoomField::new("Zoom", view.canvas_view(), page_size).scale(ZoomScale::Points).show_at(ui, zoom_rect);
    if let Some(edited) = field.view.committed() {
        view.apply_canvas_view(edited);
    }

    IconButton::command(IconId::new("zoom_in"), "view.zoom.in").show(ui);
    IconButton::command(IconId::new("zoom_out"), "view.zoom.out").show(ui);
    ToggleButton::command("view.full_screen").icon(IconId::new("monitor")).icon_only().show(ui);
    IconButton::command(IconId::new("maximize_2"), "view.fit_toggle").label(crate::commands::control_label("view.fit_toggle")).show(ui);
    IconButton::command(IconId::new("rotate_cw"), "view.rotate.cw").show(ui);

    // The rows' marks come from the commands' checked state (the catalog), not from here.
    let display_icon = if view.view.display == PageDisplay::Single { "file-text" } else { "columns-2" };
    let display = IconButton::new(IconId::new(display_icon)).label("Page display").popup(PopupKind::Menu).show(ui);
    Menu::new("Page display").opened_by(&display.response, Trigger::Press).show(ui, |ui, _| {
        for command in [
            "view.layout.single",
            "view.layout.two_up",
            "view.continuous",
            "view.page_gaps",
            "view.layout.cover",
            "view.fit_width_scrolling",
            "view.fit_one_page",
            "view.zoom.actual_size",
            "view.zoom.page_level",
            "view.fit_visible",
            "view.read_mode",
            "view.full_screen",
        ] {
            MenuItem::command(command).show(ui);
        }
        let side = if rail_on_right { "view.rail.left" } else { "view.rail.right" };
        MenuItem::command(side).show(ui);
        if !top {
            MenuItem::command("view.rail.top").show(ui);
        }
    });
}
