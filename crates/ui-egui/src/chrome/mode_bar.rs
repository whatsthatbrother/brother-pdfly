//! The two rows under the title bar: the menus with the command search and the document buttons, then the mode strip.

use std::borrow::Cow;

use craft::behavior::{DisplayOrder, IconId, ItemSource, SelectionChange};
use craft::keymap::CommandRef;
use craft::theme::variant::Tone;
use craft::theme::{TypeRole, Variant};
use craft::ui::bars::{Bar, BarKind};
use craft::ui::buttons::{Button, CommandSearch, IconButton};
use craft::ui::contract::{Bind, CollectionEvent, Pad, Props as _, RowAlign, Show as _, ShowCollection as _, ShowContainer as _};
use craft::ui::display::Text;
use craft::ui::layout_components::Row;
use craft::ui::menu::{HelpEntry, SearchIndex, SearchWords, Synonyms};
use craft::ui::patterns::panels::CommandPalette;
use craft::ui::runtime::env::Env;
use craft::ui::tabs::{Tab, TabKind, TabStrip};

use pdfcraft_engine::catalog::{Availability, TOOL_GROUPS};

use crate::{Mode, PdfCraftApp};

/// The modes the strip offers, grouped the way people work through a PDF: comment, organize, edit,
/// fill and sign, secure, convert. Read is a View command (Read mode), not a tab.
const MODES: [(Mode, &str); 7] = [
    (Mode::AllTools, "All tools"),
    (Mode::Comment, "Comments"),
    (Mode::Organize, "Organize"),
    (Mode::Edit, "Edit"),
    (Mode::Sign, "Fill & Sign"),
    (Mode::Protect, "Protect"),
    (Mode::Convert, "Convert"),
];

/// The mode labels, keyed by position.
struct ModeTabs;

impl DisplayOrder<usize> for ModeTabs {
    fn len(&self) -> usize {
        MODES.len()
    }

    fn key(&self, at: usize) -> usize {
        at
    }

    fn index_of(&self, key: &usize) -> Option<usize> {
        (*key < MODES.len()).then_some(*key)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        MODES.get(at).map(|(_, label)| Cow::Borrowed(tl!(*label)))
    }
}

impl ItemSource<usize> for ModeTabs {}

/// The room the menu titles take, and Properties, Save and Print at the end of the row.
const MENUS: f32 = 335.0;
const DOCUMENT_BUTTONS: f32 = 160.0;
/// The room the seven modes take with the note after them. In a narrower window the modes need the note's room.
const MODES_AND_NOTE: f32 = 740.0;

/// The second row: the menus, the command search in the middle, and the document buttons at the end;
/// then the command palette over the window while it is open.
pub(super) fn show_menus(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let hidden = app.hidden_interface();
    let menus = app.native_menu.is_none() && !hidden.menubar;
    // What the menus leave of the row.
    let room = ui.available_width() - if menus { MENUS } else { 0.0 };
    // Production replaces the search field with its icon when the field cannot keep its minimum width.
    let compact_search = room < 140.0 + DOCUMENT_BUTTONS;
    // Below room for the search icon and the three document buttons, the buttons give way (their commands
    // stay in the menus and on their shortcuts) so the search never lands on the menus.
    let document_buttons = room >= 40.0 + DOCUMENT_BUTTONS;
    Bar::new(tl!("Menus"), BarKind::Tool)
        .compact()
        .align(RowAlign::Center)
        .leading(|ui, _| {
            if menus {
                // The bar insets its controls by the control pad. Give the menu titles the same inset.
                Row::new().pad(Pad::Control).show(ui, |ui, _| app.menu_bar_ui(ui));
            }
        })
        .trailing(|ui, _| {
            if hidden.toolbar || !document_buttons {
                return;
            }
            IconButton::command(IconId::new("info"), "file.properties").show(ui);
            Button::command("file.save").variant(Variant::GHOST).show(ui);
            Button::command("print.dialog").variant(Variant::GHOST).show(ui);
        })
        .show(ui, |ui, _| {
            if hidden.toolbar {
                return;
            }
            if compact_search {
                IconButton::command(IconId::new("search"), "view.palette").label(tl!("Find tools and commands")).show(ui);
            } else {
                CommandSearch::new("view.palette", tl!("Find tools and commands")).show(ui);
            }
        });
    if app.palette_open {
        let ctx = ui.ctx().clone();
        let entries = palette_entries(app, &ctx);
        let env = Env::of(ui);
        let view = env.view();
        let index = SearchIndex::new(&view, &entries, &Synonyms::of(&view.words::<SearchWords>()));
        CommandPalette::new(tl!("Find tools and commands"), &entries, &index, Bind::bound(&mut app.palette_open)).show(ui);
    }
}

/// The third row: the mode strip, and at its end a note that the app works offline.
pub(super) fn show_modes(app: &mut PdfCraftApp, ui: &mut egui::Ui) {
    let hidden = app.hidden_interface();
    if hidden.toolbar {
        return;
    }
    // A tab shows its tools panel. With the panel closed, no tab is selected, so the
    // framework can select the same workspace again by pointer, keyboard, or accessibility.
    // The page grid counts as Organize pages, however it was opened (tool, thumbnails, command).
    let current = if crate::panels::organize_panel::showing(app) { Mode::Organize } else { app.mode };
    let shown = MODES.iter().position(|(mode, _)| app.left_open() && *mode == current);
    let note = ui.available_width() >= MODES_AND_NOTE;
    Bar::new(tl!("Modes"), BarKind::Tool)
        .compact()
        .trailing(|ui, _| {
            if !note {
                return;
            }
            // Nothing in the app reports to anyone: no account, no telemetry, and documents stay on this computer.
            Text::new(format!("● {}", tl!("Works offline · no telemetry"))).role(TypeRole::Caption).tone(Tone::Good).show(ui);
        })
        .show(ui, |ui, _| {
            // The bar lays its parts out along an unbounded row, so the strip takes its natural length (16.3).
            let strip = TabStrip::new(tl!("Modes")).kind(TabKind::Filled).natural_height(true);
            let strip = match shown {
                Some(at) => strip.shown(at),
                None => strip,
            };
            let out = strip.show_items(ui, &ModeTabs, &mut |key, _| Tab::new(tl!(MODES[*key % MODES.len()].1)).text_role(TypeRole::Label));
            for event in out.response.events {
                if let CollectionEvent::Selection { change: SelectionChange::Set(keys), .. } = event
                    && let Some((mode, _)) = keys.last().and_then(|at| MODES.get(*at))
                {
                    app.switch_mode(ui.ctx(), *mode, true);
                }
            }
        });
}

/// What the palette searches: the menus' commands, each ready tool group, and the catalogue items
/// that are not commands of their own.
fn palette_entries(app: &PdfCraftApp, ctx: &egui::Context) -> Vec<HelpEntry> {
    let mut entries = app.menu_bar(ctx).help_entries(crate::menus::shell_target(ctx), &crate::menus::layout_options());
    for group in TOOL_GROUPS {
        if group.availability == Availability::Ready {
            let select = CommandRef::with_params("tool.group", serde_json::json!({ "group": group.id }));
            entries.push(HelpEntry::new(select, tl!(group.label)).with_path([tl!("Tool")]));
        }
        for section in group.sections {
            for item in section.items {
                if item.availability == Availability::Ready && pdfcraft_engine::commands::command(item.command).is_none() {
                    entries.push(HelpEntry::new(item.command, tl!(item.label)).with_path([tl!(group.label)]));
                }
            }
        }
    }
    entries
}
