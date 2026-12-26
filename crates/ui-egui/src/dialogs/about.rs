//! Help ▸ About: what Brother Pdfly is, who made it, its version, and where it lives on the web.

use craft::behavior::IconId;
use craft::theme::Variant;
use craft::ui::buttons::Button;
use craft::ui::contract::{Bind, Gap, Props as _, Show as _, ShowContainer as _};
use craft::ui::dialog::{DialogId, DialogResult, DialogStack, StackDialog, dialog_id};
use craft::ui::display::{PictureSize, Shade, Text};
use craft::ui::layout_components::{Row, Stack};
use craft::ui::list::ThumbSize;
use craft::ui::patterns::form_dialogs::FormDialog;
use craft::ui::sections::{DialogRole, FooterButton};
use craft::ui::style::TypeRole;

use crate::PdfCraftApp;

/// The licences of the open-source parts, in our repository. Installed copies carry them as files too.
const LICENCES: &str = "https://github.com/whatsthatbrother/brother-pdfly/blob/main/THIRD_PARTY_NOTICES.md";

/// What the user asked for in the About window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Open(&'static str),
    CopyVersion,
}

/// The About window, owned by the dialog host.
pub(crate) struct AboutDialog {
    id: DialogId,
    version: String,
    /// The links and the button activated in the last pass, for [`PdfCraftApp::about_pass`].
    ask: Option<Ask>,
}

/// The rows of web addresses: each one's label, icon and address.
fn links() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    pdfcraft_engine::links::LINKS.iter().map(|l| (l.label, l.icon, l.url)).chain([("Open-source licences", "file-text", LICENCES)])
}

impl StackDialog for AboutDialog {
    type Result = ();

    fn id(&self) -> DialogId {
        self.id
    }

    fn show(&mut self, ui: &mut egui::Ui, _: &DialogStack) -> Option<DialogResult<()>> {
        let AboutDialog { version, ask, .. } = self;
        let close = FooterButton::new(tl!("Close").to_string(), DialogRole::Cancel);
        let title = crate::i18n::fmt(tl!("About {name}"), &[("name", pdfcraft_brand::NAME)]);
        let mut nothing = ();
        let form = FormDialog::new(title, Bind::bound(&mut nothing)).shaped(|d| d.buttons([close]));
        let out = form.show(ui, |ui, _, ()| {
            Row::new().gap(Gap::Section).show(ui, |ui, _| {
                crate::brand::mark(ui, PictureSize::Thumb(ThumbSize::Large));
                Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                    Text::new(pdfcraft_brand::NAME).role(TypeRole::Heading).show(ui);
                    Text::new(crate::i18n::fmt(tl!("Version {version}"), &[("version", version.as_str())])).show(ui);
                    Text::new(pdfcraft_brand::SUITE).role(TypeRole::Caption).shade(Shade::Muted).show(ui);
                });
            });
            Text::new(tl!(pdfcraft_brand::TAGLINE).to_string()).show(ui);
            Text::new(crate::i18n::fmt(tl!("Created by {name}. Free and open source."), &[("name", pdfcraft_brand::AUTHOR)])).show(ui);
            Stack::new().gap(Gap::Tight).show(ui, |ui, _| {
                for (label, icon, url) in links() {
                    if Button::new(tl!(label).to_string()).variant(Variant::GHOST).icon(IconId::new(icon)).show(ui).response.clicked() {
                        *ask = Some(Ask::Open(url));
                    }
                }
                let copy = Button::new(tl!("Copy version info").to_string()).variant(Variant::GHOST).icon(IconId::new("copy"));
                if copy.show(ui).response.clicked() {
                    *ask = Some(Ask::CopyVersion);
                }
            });
            true
        });
        out.closed.map(|_| DialogResult::Cancel)
    }
}

impl PdfCraftApp {
    /// Opens the About window (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self) {
        let version = pdfcraft_engine::build_info::version_reported(self.build_version.as_deref()).to_string();
        crate::dialogs::host::open(self, AboutDialog { id: dialog_id("about"), version, ask: None });
    }

    /// Does what the user asked for in the About window: opens a link the way the `help.*` commands do, or copies.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        match self.dialogs.get_mut::<AboutDialog>().and_then(|dialog| dialog.ask.take()) {
            Some(Ask::Open(url)) => self.open_url(url),
            Some(Ask::CopyVersion) => self.copy_about_text(),
            None => {}
        }
    }

    /// Puts the version, build, machine and renderer on the clipboard and says so.
    fn copy_about_text(&mut self) {
        let text = pdfcraft_engine::build_info::about_text_here(
            self.build_version.as_deref(),
            self.build_commit.as_deref(),
            self.build_date.as_deref(),
            self.renderer.as_deref(),
        );
        self.cancel_text_copies();
        if self.put_text(&text) {
            self.notify_tr("Copied the version info");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use craft::host::queue::{JobQueue, Priority, QueueOptions};
    use craft::host::{ManualJobs, Wake};
    use craft::platform::clipboard::{Clipboard, EventClipboard};

    use super::PdfCraftApp;

    #[test]
    fn about_copy_keeps_the_report_when_an_older_document_copy_finishes() {
        for finished in [false, true] {
            let recorded = Arc::new(Mutex::new(Vec::new()));
            let writes = recorded.clone();
            let mut app = PdfCraftApp::for_unit_tests();
            app.clipboard = Clipboard::new(EventClipboard::new(
                || 0,
                move |flavors| {
                    writes.lock().unwrap().push(flavors[0].data.clone());
                    Ok(0)
                },
            ));
            app.create_blank();
            app.text_copies = JobQueue::new(Arc::new(ManualJobs::new()), Wake::none(), QueueOptions::default());
            let id = app.views[0].id;
            app.text_copies.submit(id, Priority::BACKGROUND, |_| crate::state::CopyStep::Done("Older document text".into()));
            if finished {
                assert!(app.text_copies.finish(std::time::Duration::from_secs(1)));
            }
            app.copy_about_text();
            assert!(app.text_copies.finish(std::time::Duration::from_secs(1)));
            app.drain_text_copies(&egui::Context::default());
            let writes = recorded.lock().unwrap();
            assert_eq!(writes.len(), 1);
            assert!(std::str::from_utf8(&writes[0]).unwrap().starts_with(&format!("{} ", pdfcraft_brand::NAME)));
        }
    }
}
