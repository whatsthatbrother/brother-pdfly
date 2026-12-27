use super::PdfCraftApp;

use craft::ui::runtime::frame::FrameInput;
use craft::ui::runtime::windows::{WindowHit, WindowHost};
use craft::ui::shell::embed;
use craft::window::Button;

/// Windows takes the pointer over the Maximize button for its own (snap layouts) and reports that it left the window.
/// That report, late, took the button's highlight and tooltip away as soon as they came: where the pointer is still on
/// the button (`on_button`, asked only then), it has not left.
fn keep_on_maximize(events: &mut [egui::Event], on_button: impl Fn() -> Option<egui::Pos2>) {
    for event in events.iter_mut().filter(|event| matches!(event, egui::Event::PointerGone)) {
        if let Some(at) = on_button() {
            *event = egui::Event::PointerMoved(at);
        }
    }
}

impl PdfCraftApp {
    /// The app's part of [`eframe::App::raw_input_hook`], before egui reads the frame's input:
    /// the runtime hands over what it gathered since the last frame (the commands fired) and takes this frame's root values,
    /// command states and host. eframe calls the hook once per frame, before the first pass, so
    /// a second pass of the same frame runs on what this call set and fires nothing twice.
    pub(super) fn prepare_raw_input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        // The find bar's field takes the first Escape to clear itself, and the runtime drops the event before
        // the bar is drawn. Note it here, ahead of both, so the bar can close in the same press (#9254).
        let escape = raw.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Escape, pressed: true, .. }));
        crate::canvas::note_escape(ctx, escape);
        // The toolkit gives the undecorated window its caption back whenever it changes the window's flags (maximize,
        // restore, ...): take it off again before the frame is laid out.
        #[cfg(target_os = "windows")]
        if let Some(window_frame) = self.window_frame.as_mut() {
            window_frame();
        }
        keep_on_maximize(&mut raw.events, || self.pointer_on_maximize(ctx));
        // Preferences and the control channel only change `title_bar_choice`; the window follows on the
        // next frame. Asking the policy again when nothing changed would re-read the platform each frame.
        if self.applied_title_bar != Some(self.title_bar_choice) {
            self.applied_title_bar = Some(self.title_bar_choice);
            self.set_title_bar_choice(ctx, self.title_bar_choice);
        }
        let line = self.scroll_speed.wheel_line();
        if let Some(view) = self.active.and_then(|i| self.views.get_mut(i)) {
            crate::forms_ui::editor::take_wheel(&mut view.session.forms, ctx, line, raw);
            view.caret_keys(ctx, &mut raw.events);
        }
        self.control_before_input(ctx);
        let typing_refused = std::mem::take(&mut self.typing_refused);
        embed::before_input(ctx, |output| {
            for fired in &output.fired {
                // A key pressed with typing the field refused (⌘S right after Enter) goes with the refusal.
                if typing_refused && fired.source == craft::ui::runtime::commands::FireSource::Key {
                    continue;
                }
                self.run_fired(ctx, fired);
            }
            for declined in &output.declined {
                self.run_declined(declined);
            }
            self.sync_host_locale();
            let commands = crate::commands::catalog::command_input(self, ctx);
            FrameInput::new(self.root_env(ctx)).commands(commands).host(self.host.clone())
        });
        self.last_frame_active = self.active_ids().map(|(_, id)| id);
        self.last_shown = self.last_frame_active.or(self.last_shown);
    }

    /// The pointer's place in the window when it is on the Maximize button.
    fn pointer_on_maximize(&self, ctx: &egui::Context) -> Option<egui::Pos2> {
        let [x, y] = self.window_pointer.as_ref()?()?;
        let scale = ctx.pixels_per_point().max(f32::EPSILON);
        let at = egui::pos2(x as f32 / scale, y as f32 / scale);
        let hit = WindowHost::of(ctx).caption_regions(egui::ViewportId::ROOT)?.hit(at);
        (hit == Some(WindowHit::Caption(Button::Maximize))).then_some(at)
    }

    fn sync_host_locale(&mut self) {
        let Some(catalogs) = self.host.i18n() else { return };
        let language = crate::i18n::Lang::from_pref(&self.language);
        let date_language = self.session.date_language().unwrap_or(language.code());
        if self.host_date_language.as_deref() != Some(date_language) {
            catalogs.set_dates(craft_i18n::DateFormat::new(&craft_i18n::Region::from_tag(date_language)));
            self.host_date_language = Some(date_language.to_string());
        }
        let lang = catalogs.from_code(language.code()).unwrap_or(craft_i18n::Lang::EN);
        if self.host.lang() != lang {
            self.host = std::sync::Arc::new(self.host.with_lang(lang));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::keep_on_maximize;
    use egui::{Event, pos2};

    #[test]
    fn a_pointer_on_the_maximize_button_has_not_left_the_window() {
        let gone = || vec![Event::PointerMoved(pos2(5.0, 5.0)), Event::PointerGone];
        let at = pos2(90.0, 10.0);
        let mut events = gone();
        keep_on_maximize(&mut events, || Some(at));
        assert_eq!(events, [Event::PointerMoved(pos2(5.0, 5.0)), Event::PointerMoved(at)]);
        let mut events = gone();
        keep_on_maximize(&mut events, || None);
        assert_eq!(events, gone(), "it left");
    }
}
