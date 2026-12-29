//! Sending a form where its button or script asks (ISO 32000-2 §12.7.6.2). The reader is asked every time, and shown the
//! address and what goes there; what was shown is what is sent. A form sent by email is a draft in the email app, with the
//! data in a file for the reader to attach, since an address can't carry one.

use craft::behavior::IconId;
use craft::host::{PickRequest, WriteIntent};
use craft::theme::variant::Tone;
use craft::ui::dialog::{DialogId, DialogResult, PromptChoice, StandardPrompt};
use pdfcraft_engine::{DocId, Edit, PreparedForm, Submission, SubmitFormat};

use crate::canvas::HeldChain;
use crate::{LinkOrigin, PdfCraftApp};

/// The most entries the question lists; the file it can save has them all.
const MAX_LISTED: usize = 200;
/// The most characters of an entry, and of a server's answer, that are shown.
const MAX_VALUE: usize = 120;
const MAX_ANSWER: usize = 1500;

/// A form waiting for the reader's yes, or on its way.
pub(crate) struct WaitingForm {
    doc: DocId,
    form: PreparedForm,
    after: AfterSending,
}

/// What the document wants done once the form is sent. Not before, and not when it isn't: a reset would take the entries of
/// a form nobody received.
#[derive(Default)]
pub(crate) struct AfterSending {
    /// The fields a script resets after `submitForm` (none named: every one).
    pub(crate) reset: Option<Vec<String>>,
    /// The button's further actions.
    pub(crate) chain: Option<HeldChain>,
}

/// The forms being sent: one at a time.
pub(crate) struct Submits {
    /// The question, and the form it is about.
    asked: Option<(DialogId, WaitingForm)>,
    /// The form that goes with the email the reader is asked about (`pending_link`).
    pub(crate) mail: Option<PreparedForm>,
    #[cfg(not(target_arch = "wasm32"))]
    sending: Option<WaitingForm>,
    #[cfg(not(target_arch = "wasm32"))]
    jobs: crate::Queue<(), Result<Answer, String>>,
}

impl Submits {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new(jobs: crate::Queue<(), Result<Answer, String>>) -> Self {
        Self { asked: None, mail: None, sending: None, jobs }
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn new() -> Self {
        Self { asked: None, mail: None }
    }

    /// The reader is being asked.
    pub(crate) fn asking(&self) -> bool {
        self.asked.is_some()
    }

    fn busy(&self) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        if self.sending.is_some() {
            return true;
        }
        self.asked.is_some()
    }
}

/// What a server said to a form.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    /// Where it points instead, for a redirect.
    pub(crate) location: Option<String>,
    pub(crate) mime: String,
    pub(crate) body: Vec<u8>,
}

fn host_of(url: &str) -> String {
    pdfcraft_engine::links::display_host(url).map(|h| h.ascii).unwrap_or_default()
}

/// `text` cut to `max` characters.
fn cut(text: &str, max: usize) -> String {
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}…", text.get(..at).unwrap_or_default()),
        None => text.to_owned(),
    }
}

impl PdfCraftApp {
    /// A document asks to send its form. Shows the question, or says why the form can't be sent. `after` is dropped when
    /// it isn't.
    pub(crate) fn request_submit(&mut self, ctx: &egui::Context, id: DocId, action: &Submission, origin: LinkOrigin, after: AfterSending) {
        if self.safe_view_refuses(id) || self.pending_link.is_some() || self.submits.asking() {
            return;
        }
        if !self.web_links {
            self.notify(tl!("Web and email links in documents are turned off in Preferences."));
            return;
        }
        if self.submits.busy() {
            self.notify_tr("A form is still being sent. Try again when it is done.");
            return;
        }
        if !self.commit_typing_in(ctx, id) {
            return;
        }
        let form = match self.session.prepare_form(id, action) {
            Ok(form) => form,
            Err(e) => return self.notify_error(e),
        };
        if Self::is_mail(&form.url) {
            return self.request_mail_submit(ctx, form, origin, after);
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (origin, after);
            self.notify_fmt("Forms are sent by the desktop app only. This one goes to {host}.", &[("host", &host_of(&form.url))]);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let prompt = submit_prompt(&form, origin);
            let dialog = self.dialogs.open(prompt);
            self.submits.asked = Some((dialog, WaitingForm { doc: id, form, after }));
        }
    }

    /// A form asks to be sent by email (#7693): offer the draft its address describes, with the same checks and question as
    /// any address from a document, and the data as a file to attach. What follows runs now, but for a reset: the entries
    /// aren't sent yet.
    fn request_mail_submit(&mut self, ctx: &egui::Context, form: PreparedForm, origin: LinkOrigin, after: AfterSending) {
        self.request_document_url(&form.url.clone(), origin);
        if self.pending_link.as_ref().is_some_and(|asked| Self::is_mail(&asked.url)) {
            self.submits.mail = Some(form);
            self.notify_tr("The form is sent by email. Brother Pdfly can't attach its data to the message: save the data and attach it yourself.");
        }
        if let Some(mut chain) = after.chain {
            chain.drop_resets();
            crate::canvas::run_held_chain(self, ctx, chain);
        }
    }

    /// Saves what `form` sends as a file, then runs `then` once it is written.
    pub(crate) fn save_form_data(&mut self, id: Option<DocId>, form: PreparedForm, then: impl FnOnce(&mut Self) + 'static) {
        let name = id.and_then(|id| self.session.get(id)).map(|d| d.name.clone()).unwrap_or_default();
        let stem = name.strip_suffix(".pdf").or_else(|| name.strip_suffix(".PDF")).unwrap_or(&name);
        let stem = if stem.is_empty() { "form" } else { stem };
        let request = PickRequest::save("export.data")
            .title(tl!("Save form data"))
            .file_name(format!("{stem}.{}", form.extension))
            .filter(tl!(form.format.label()), &[form.extension]);
        self.pick_file(request, None, move |app, _, picked| {
            let Some(path) = picked.first_path() else { return };
            match app.host.files().write(&path, form.data(), WriteIntent::SaveAs) {
                Ok(_) => {
                    app.notify_fmt("Exported to {path}", &[("path", &path.display().to_string())]);
                    then(app);
                }
                Err(e) => app.notify_fmt("Couldn't write {name}: {e}", &[("name", &path.display().to_string()), ("e", &e.to_string())]),
            }
        });
    }

    /// Takes the reader's answer to the question, and the server's to the form.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_submit(&mut self, ctx: &egui::Context) {
        if let Some((dialog, _)) = self.submits.asked
            && let Some(result) = self.dialogs.take_by_id::<StandardPrompt>(dialog)
            && let Some((_, waiting)) = self.submits.asked.take()
        {
            let choice = match result {
                DialogResult::Ok(answer) => answer.choice,
                _ => PromptChoice::Cancel,
            };
            match choice {
                PromptChoice::Proceed => self.send_form(waiting),
                PromptChoice::Alternate => self.save_form_data(Some(waiting.doc), waiting.form, |_| {}),
                _ => {}
            }
        }
        if let Some(done) = self.submits.jobs.try_recv()
            && let Some(sent) = self.submits.sending.take()
        {
            self.form_answered(ctx, sent, done.result);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn send_form(&mut self, waiting: WaitingForm) {
        // The document may have been closed under the question by an agent.
        if self.session.get(waiting.doc).is_none() {
            return;
        }
        self.notify_fmt("Sending the form to {host}…", &[("host", &host_of(&waiting.form.url))]);
        let form = waiting.form.clone();
        self.submits.sending = Some(waiting);
        self.submits.jobs.submit((), craft::host::queue::Priority::VISIBLE, move |_| crate::submit_form::send(&form));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn form_answered(&mut self, ctx: &egui::Context, sent: WaitingForm, answer: Result<Answer, String>) {
        let host = host_of(&sent.form.url);
        let answer = match answer {
            Ok(answer) => answer,
            Err(e) => return self.notify_fmt("The form may not have reached {host}: {e}", &[("host", &host), ("e", &e)]),
        };
        match answer.status {
            200..=299 => {
                self.notify_fmt("The form was sent to {host}.", &[("host", &host)]);
                let said = answer_text(&answer);
                if !said.is_empty() {
                    let title = crate::i18n::fmt(tl!("Answer from {host}"), &[("host", &host)]);
                    let lines: Vec<craft::ui::runtime::env::Label> = cut(&said, MAX_ANSWER).lines().map(|l| l.to_owned().into()).collect();
                    let prompt = StandardPrompt::custom(tl!("The form was sent. The server answered:"))
                        .title(title)
                        .button(PromptChoice::Proceed, tl!("OK"))
                        .lines(lines)
                        .instance("submit-answer");
                    self.dialogs.open(prompt);
                }
                self.after_sending(ctx, sent);
            }
            // The usual answer to a web form: a page to go to next. Nothing more is fetched, so whether the form was
            // taken is the page's to say.
            300..=399 => {
                let to = answer.location.map(|to| cut(&to, MAX_VALUE)).unwrap_or_default();
                self.notify_fmt(
                    "{host} answered the form by pointing to another address, which Brother Pdfly didn't open: {to}. Check there that the form arrived.",
                    &[("host", &host), ("to", &to)],
                );
            }
            status => self.notify_fmt("{host} refused the form (error {status}).", &[("host", &host), ("status", &status.to_string())]),
        }
    }

    /// Runs what the document wanted done after its form was sent.
    #[cfg(not(target_arch = "wasm32"))]
    fn after_sending(&mut self, ctx: &egui::Context, sent: WaitingForm) {
        if let Some(names) = sent.after.reset
            && let Some(index) = self.views.iter().position(|v| v.id == sent.doc)
            && let Some(view) = self.views.get_mut(index)
        {
            view.session.pending_edit = Some(Edit::ResetForm { names: (!names.is_empty()).then_some(names) });
            let _ = self.apply_queued_edit(ctx, index);
        }
        if let Some(chain) = sent.after.chain {
            crate::canvas::run_held_chain(self, ctx, chain);
        }
    }
}

/// What the server's page or message says, for the kinds of answer that are text.
#[cfg(not(target_arch = "wasm32"))]
fn answer_text(answer: &Answer) -> String {
    match answer.mime.as_str() {
        "text/html" | "application/xhtml+xml" => pdfcraft_engine::html_text(&answer.body),
        "text/plain" => String::from_utf8_lossy(&answer.body).trim().to_owned(),
        _ => String::new(),
    }
}

/// "Send this form?", with where it goes and what goes there. Cancel is the default.
#[cfg(not(target_arch = "wasm32"))]
fn submit_prompt(form: &PreparedForm, origin: LinkOrigin) -> StandardPrompt {
    let mut prompt = StandardPrompt::custom(crate::i18n::fmt(
        tl!("{who} in this document wants to send your entries to this address:"),
        &[("who", tl!(origin.noun()))],
    ))
    .title(tl!("Send this form?"))
    .icon(IconId::new("open"))
    .button(PromptChoice::Proceed, tl!("Send"))
    .button(PromptChoice::Alternate, tl!("Save as file…"))
    .button(PromptChoice::Cancel, tl!("Cancel"))
    .default_choice(PromptChoice::Cancel)
    .instance("submit");
    if let Some(host) = pdfcraft_engine::links::display_host(&form.url) {
        prompt = prompt.paragraph(host.ascii);
        if host.mixed_scripts {
            prompt =
                prompt.tone(Tone::Bad, tl!("This web address mixes letters from different alphabets, a common way to imitate another site's name."));
        } else if form.url.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("http:")) {
            prompt = prompt.tone(Tone::Warn, tl!("The connection isn't encrypted: others on the way there can read what you send."));
        } else if host.international {
            prompt = prompt.tone(Tone::Warn, tl!("This web address uses letters from another alphabet, which can look like familiar ones."));
        }
    }
    let mut what = match form.format {
        SubmitFormat::Pdf => tl!("The whole document is sent, with everything in it.").to_owned(),
        format => crate::i18n::fmt(tl!("Fields sent: {n}, as {format}."), &[("n", &form.entries.len().to_string()), ("format", tl!(format.label()))]),
    };
    if form.comments {
        what.push(' ');
        what.push_str(tl!("The document's comments go along."));
    }
    let mut lines: Vec<String> = vec![form.address().to_owned(), what];
    let shown = form.entries.iter().take(MAX_LISTED);
    let mut entries: Vec<String> = shown.map(|(name, value)| format!("{name}: {}", cut(&value.replace(['\r', '\n'], " "), MAX_VALUE))).collect();
    if form.entries.len() > MAX_LISTED {
        entries.push(crate::i18n::fmt(tl!("… and {n} more"), &[("n", &(form.entries.len() - MAX_LISTED).to_string())]));
    }
    // A few are seen at once; many would push the buttons off the window.
    if entries.len() > 8 {
        prompt = prompt.details(tl!("Your entries"), entries.join("\n"));
    } else {
        lines.extend(entries);
    }
    prompt
        .lines(lines.into_iter().map(Into::into).collect::<Vec<craft::ui::runtime::env::Label>>())
        .note(tl!("Only send it if you trust this document and this address. What is sent can't be taken back."))
}
