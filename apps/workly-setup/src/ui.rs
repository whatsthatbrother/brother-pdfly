//! The Setup window: a title bar of its own, the step strip, and the three screens.
//!
//! Setup is a small app of its own, apart from the suite's framework, so it carries its palette here: the suite's
//! warm paper look (paper, ink, the four app colours), with text at 4.5:1 or more on the surfaces it sits on.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use egui::{Align, Color32, CornerRadius, FontFamily, FontId, Layout, Margin, RichText, Sense, Stroke, StrokeKind, Vec2, vec2};

use crate::install::{self, App, Event, Plan, Scope};
use crate::text::{Lang, Words};

const PAPER: Color32 = Color32::from_rgb(0xfa, 0xf9, 0xf6);
const SURFACE: Color32 = Color32::WHITE;
const SOFT: Color32 = Color32::from_rgb(0xf5, 0xf4, 0xef);
const INK: Color32 = Color32::from_rgb(0x11, 0x13, 0x18);
const MUTED: Color32 = Color32::from_rgb(0x5b, 0x61, 0x6e);
const FAINT: Color32 = Color32::from_rgb(0x6b, 0x72, 0x80);
const LINE: Color32 = Color32::from_rgb(0xe6, 0xe5, 0xe1);
const LINE_STRONG: Color32 = Color32::from_rgb(0xd5, 0xd4, 0xcf);
const BLUE: Color32 = Color32::from_rgb(0x25, 0x63, 0xeb);
const BLUE_DEEP: Color32 = Color32::from_rgb(0x1d, 0x4e, 0xd8);
const BLUE_SOFT: Color32 = Color32::from_rgb(0xdb, 0xea, 0xfe);
const GREEN: Color32 = Color32::from_rgb(0x04, 0x78, 0x57);
const GREEN_SOFT: Color32 = Color32::from_rgb(0xd1, 0xfa, 0xe5);
const RED: Color32 = Color32::from_rgb(0xb9, 0x1c, 0x1c);
const ORANGE_SOFT: Color32 = Color32::from_rgb(0xff, 0xed, 0xd5);
const ORANGE_DEEP: Color32 = Color32::from_rgb(0x9a, 0x34, 0x12);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Choose,
    Installing,
    Done,
}

/// One app's line on the install screen.
#[derive(Clone, PartialEq)]
enum AppState {
    Waiting,
    Downloading(u64, Option<u64>),
    Checking,
    Installing,
    Installed(Option<PathBuf>),
}

pub struct Setup {
    lang: Lang,
    step: Step,
    apps: Vec<App>,
    chosen: Vec<bool>,
    scope: Scope,
    folder: PathBuf,
    folder_changed: bool,
    desktop: bool,
    default_pdf: bool,
    /// The apps being installed, in order, with where each one is.
    run: Vec<(usize, AppState)>,
    events: Option<Receiver<Event>>,
    started: f64,
    failure: Option<(String, PathBuf)>,
    restart: bool,
    launched: Vec<usize>,
    /// `--preview`: the screens without installing, for the setup's own screenshots; says so on screen.
    preview: bool,
}

impl Setup {
    pub fn new(ctx: &egui::Context, preview: bool) -> Self {
        fonts(ctx);
        let apps = install::apps();
        let chosen = apps.iter().map(|a| a.package.is_some()).collect();
        Self {
            lang: Lang::of_system(),
            step: Step::Choose,
            apps,
            chosen,
            scope: Scope::User,
            folder: install::default_folder(Scope::User),
            folder_changed: false,
            desktop: true,
            default_pdf: true,
            run: Vec::new(),
            events: None,
            started: 0.0,
            failure: None,
            restart: false,
            launched: Vec::new(),
            preview,
        }
    }

    fn words(&self) -> &'static Words {
        Words::of(self.lang)
    }

    fn chosen_apps(&self) -> Vec<usize> {
        (0..self.apps.len()).filter(|i| self.chosen[*i] && self.apps[*i].package.is_some()).collect()
    }

    fn start(&mut self, ctx: &egui::Context) {
        let chosen = self.chosen_apps();
        self.run = chosen.iter().map(|i| (*i, AppState::Waiting)).collect();
        self.failure = None;
        self.restart = false;
        self.launched.clear();
        self.started = ctx.input(|i| i.time);
        self.step = Step::Installing;
        if self.preview {
            return;
        }
        let plan = Plan {
            apps: chosen.iter().map(|i| self.apps[*i].id).collect(),
            scope: self.scope,
            folder: self.folder.clone(),
            desktop_shortcut: self.desktop,
        };
        let (tx, rx) = channel();
        self.events = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || install::run(&plan, &tx, &move || ctx.request_repaint()));
    }

    /// Takes what the install thread reported.
    fn drain(&mut self) {
        let Some(rx) = &self.events else { return };
        while let Ok(event) = rx.try_recv() {
            match event {
                Event::Downloading { index, done, total } => set(&mut self.run, index, AppState::Downloading(done, total)),
                Event::Checking { index } => set(&mut self.run, index, AppState::Checking),
                Event::Installing { index } => set(&mut self.run, index, AppState::Installing),
                Event::Installed { index, exe } => set(&mut self.run, index, AppState::Installed(exe)),
                Event::Failed { index, reason, log } => {
                    let name = self.run.get(index).map_or("", |(app, _)| self.apps[*app].name);
                    self.failure = Some((self.words().reason(name, &reason), log));
                }
                Event::Finished { restart } => {
                    self.restart = restart;
                    self.step = Step::Done;
                }
            }
        }
    }

    /// The preview's made-up progress: each app takes two seconds.
    fn preview_tick(&mut self, now: f64) {
        let elapsed = now - self.started;
        let n = self.run.len().max(1) as f64;
        for (at, (_, state)) in self.run.iter_mut().enumerate() {
            let start = at as f64 * 2.0;
            *state = if elapsed >= start + 2.0 {
                AppState::Installed(None)
            } else if elapsed >= start + 1.0 {
                AppState::Installing
            } else if elapsed >= start {
                AppState::Downloading(((elapsed - start) * 40e6) as u64, Some(40_000_000))
            } else {
                AppState::Waiting
            };
        }
        if elapsed >= n * 2.0 + 0.5 {
            self.step = Step::Done;
        }
    }

    /// How far the whole install is, from 0 to 1.
    fn progress(&self) -> f32 {
        if self.run.is_empty() {
            return 0.0;
        }
        let share: f32 = self
            .run
            .iter()
            .map(|(_, s)| match s {
                AppState::Waiting => 0.0,
                AppState::Downloading(done, Some(total)) if *total > 0 => 0.5 * (*done as f32 / *total as f32).min(1.0),
                AppState::Downloading(..) => 0.1,
                AppState::Checking => 0.5,
                AppState::Installing => 0.7,
                AppState::Installed(_) => 1.0,
            })
            .sum();
        share / self.run.len() as f32
    }
}

fn set(run: &mut [(usize, AppState)], index: usize, state: AppState) {
    if let Some((_, s)) = run.get_mut(index) {
        *s = state;
    }
}

/// Inter, the suite's interface face, for every text.
fn fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let faces: [(&str, &'static [u8]); 3] = [
        ("inter", include_bytes!("../../../assets/fonts/Inter-Regular.ttf")),
        ("inter-medium", include_bytes!("../../../assets/fonts/Inter-Medium.ttf")),
        ("inter-semibold", include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf")),
    ];
    for (name, bytes) in faces {
        fonts.font_data.insert(name.to_owned(), std::sync::Arc::new(egui::FontData::from_static(bytes)));
    }
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".to_owned());
    for name in ["inter-medium", "inter-semibold"] {
        fonts.families.insert(FontFamily::Name(name.into()), vec![name.to_owned(), "inter".to_owned()]);
    }
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        style.visuals = egui::Visuals::light();
        style.visuals.panel_fill = SURFACE;
        style.visuals.window_fill = SURFACE;
        style.visuals.override_text_color = Some(INK);
        style.visuals.selection.bg_fill = BLUE_SOFT;
        style.visuals.selection.stroke = Stroke::new(1.0, BLUE_DEEP);
        style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, LINE_STRONG);
        style.spacing.item_spacing = vec2(8.0, 8.0);
    });
}

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("inter-semibold".into()))
}

fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("inter-medium".into()))
}

fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

impl eframe::App for Setup {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(PAPER).to_array()
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain();
        if self.preview && self.step == Step::Installing {
            self.preview_tick(ctx.input(|i| i.time));
            ctx.request_repaint();
        } else if self.step == Step::Installing {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        egui::Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, LINE_STRONG)).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing.y = 0.0;
            self.title_bar(ui);
            self.step_strip(ui);
            egui::Frame::new().inner_margin(Margin::same(28)).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                match self.step {
                    Step::Choose => self.choose(ui),
                    Step::Installing => self.installing(ui),
                    Step::Done => self.done(ui),
                }
            });
        });
    }
}

impl Setup {
    fn title_bar(&mut self, ui: &mut egui::Ui) {
        let w = self.words();
        let (rect, drag) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, Color32::from_rgb(0xfc, 0xfc, 0xfb));
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let mut bar = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(22.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
        logo(&mut bar, 20.0);
        bar.add_space(4.0);
        bar.label(RichText::new(w.window).font(semibold(13.5)));
        bar.with_layout(Layout::right_to_left(Align::Center), |bar| {
            let close_label = if self.lang == Lang::Sq { "Mbyll" } else { "Close" };
            if glyph_button(bar, Glyph::Close, close_label).clicked() && self.step != Step::Installing {
                bar.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
            let min_label = if self.lang == Lang::Sq { "Minimizo" } else { "Minimize" };
            if glyph_button(bar, Glyph::Minimize, min_label).clicked() {
                bar.ctx().send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            bar.add_space(6.0);
            // The language: EN, SQ.
            for (lang, code) in [(Lang::Sq, "SQ"), (Lang::En, "EN")] {
                let on = self.lang == lang;
                let b = egui::Button::selectable(on, RichText::new(code).font(semibold(11.0)).color(if on { INK } else { MUTED }));
                if bar.add(b).clicked() {
                    self.lang = lang;
                }
            }
            bar.add_space(10.0);
            if self.preview {
                bar.label(RichText::new(w.preview).font(medium(12.0)).color(ORANGE_DEEP));
            } else {
                bar.label(RichText::new(w.strip_meta).font(regular(12.5)).color(FAINT));
            }
        });
    }

    fn step_strip(&self, ui: &mut egui::Ui) {
        let w = self.words();
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
        ui.painter().rect_filled(rect, 0.0, PAPER);
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, LINE));
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(28.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
        let at = match self.step {
            Step::Choose => 0,
            Step::Installing => 1,
            Step::Done => 2,
        };
        for (n, label) in [w.step_choose, w.step_install, w.step_ready].iter().enumerate() {
            let (fill, num, text) = if n < at {
                (GREEN, Color32::WHITE, GREEN)
            } else if n == at {
                (INK, Color32::WHITE, INK)
            } else {
                (SOFT, MUTED, FAINT)
            };
            let (dot, _) = strip.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            strip.painter().circle(dot.center(), 10.0, fill, Stroke::new(1.0, if n > at { LINE_STRONG } else { fill }));
            if n < at {
                tick(strip.painter(), dot.shrink(5.0), num);
            } else {
                strip.painter().text(dot.center(), egui::Align2::CENTER_CENTER, (n + 1).to_string(), semibold(11.0), num);
            }
            strip.label(RichText::new(*label).font(medium(12.5)).color(text));
            strip.add_space(16.0);
        }
    }

    fn choose(&mut self, ui: &mut egui::Ui) {
        let w = self.words();
        let side = 330.0;
        // The summary card adds its margins (20 a side) and its edge to `side`.
        let left_w = ui.available_width() - side - 42.0 - 24.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 24.0;
            ui.vertical(|ui| {
                ui.set_width(left_w);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    ui.label(RichText::new(w.choose_a).font(semibold(24.0)));
                    ui.label(RichText::new(w.choose_b).font(semibold(24.0)).color(BLUE));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let all = self.apps.iter().zip(&self.chosen).filter(|(a, _)| a.package.is_some()).all(|(_, c)| *c);
                        let label = if all { w.clear_all } else { w.select_all };
                        if ui.add(egui::Button::new(RichText::new(label).font(semibold(12.5)).color(BLUE)).frame(false)).clicked() {
                            for (i, app) in self.apps.iter().enumerate() {
                                if app.package.is_some() {
                                    self.chosen[i] = !all;
                                }
                            }
                        }
                    });
                });
                ui.add_space(10.0);
                for i in 0..self.apps.len() {
                    self.app_row(ui, i);
                    ui.add_space(2.0);
                }
            });
            ui.vertical(|ui| {
                ui.set_width(side);
                self.summary(ui);
            });
        });
    }

    fn app_row(&mut self, ui: &mut egui::Ui, i: usize) {
        let w = self.words();
        let app = &self.apps[i];
        let ready = app.package.is_some();
        let checked = ready && self.chosen[i];
        let sense = if ready { Sense::click() } else { Sense::hover() };
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), sense);
        let label = format!("{} — {}", app.name, if self.lang == Lang::Sq { app.sq } else { app.en });
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, ready, checked, &label));
        if response.clicked() {
            self.chosen[i] = !self.chosen[i];
        }
        let app = &self.apps[i];
        let p = ui.painter();
        let (fill, stroke) = if checked {
            (Color32::from_rgb(0xf6, 0xf8, 0xfe), Color32::from_rgb(0xa9, 0xbf, 0xf5))
        } else if !ready {
            (SOFT, LINE)
        } else if response.hovered() {
            (Color32::from_rgb(0xfc, 0xfc, 0xfb), LINE_STRONG)
        } else {
            (SURFACE, LINE)
        };
        p.rect(rect, CornerRadius::same(14), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        if response.has_focus() {
            p.rect_stroke(rect.expand(2.0), CornerRadius::same(16), Stroke::new(2.0, BLUE), StrokeKind::Outside);
        }
        let mut x = rect.left() + 15.0;
        let cy = rect.center().y;
        // The check box.
        let check = egui::Rect::from_center_size(egui::pos2(x + 10.0, cy), vec2(20.0, 20.0));
        if checked {
            p.rect_filled(check, CornerRadius::same(6), BLUE);
            tick(p, check.shrink(5.0), Color32::WHITE);
        } else {
            p.rect(check, CornerRadius::same(6), SURFACE, Stroke::new(1.5, LINE_STRONG), StrokeKind::Inside);
        }
        x += 34.0;
        let tile = egui::Rect::from_min_size(egui::pos2(x, cy - 19.0), vec2(38.0, 38.0));
        app_icon(p, tile, app, if ready { 1.0 } else { 0.55 });
        x += 52.0;
        let ink = if ready { INK } else { MUTED };
        let name = p.layout_no_wrap(app.name.to_owned(), semibold(14.5), ink);
        let name_w = name.size().x;
        p.galley(egui::pos2(x, cy - 18.0), name, ink);
        let (tag, tag_fill, tag_ink) = if !ready {
            (Some(w.soon), ORANGE_SOFT, ORANGE_DEEP)
        } else if app.id == "pdfly" {
            (Some(w.core), BLUE_SOFT, BLUE_DEEP)
        } else {
            (None, SOFT, MUTED)
        };
        if let Some(tag) = tag {
            let g = p.layout_no_wrap(tag.to_owned(), semibold(10.5), tag_ink);
            let r = egui::Rect::from_min_size(egui::pos2(x + name_w + 8.0, cy - 16.0), g.size() + vec2(14.0, 4.0));
            p.rect_filled(r, CornerRadius::same(255), tag_fill);
            p.galley(r.min + vec2(7.0, 2.0), g, tag_ink);
        }
        let blurb = if self.lang == Lang::Sq { app.sq } else { app.en };
        p.text(egui::pos2(x, cy + 3.0), egui::Align2::LEFT_TOP, blurb, regular(12.5), MUTED);
        if let Some(bytes) = app.package.as_ref().and_then(install::Package::bytes) {
            p.text(egui::pos2(rect.right() - 16.0, cy), egui::Align2::RIGHT_CENTER, megabytes(bytes), medium(12.0), FAINT);
        }
    }

    fn summary(&mut self, ui: &mut egui::Ui) {
        let w = self.words();
        egui::Frame::new().fill(PAPER).stroke(Stroke::new(1.0, LINE)).corner_radius(CornerRadius::same(16)).inner_margin(Margin::same(20)).show(
            ui,
            |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 12.0;
                ui.label(RichText::new(w.summary).font(semibold(11.0)).color(FAINT));
                let chosen = self.chosen_apps();
                let bytes: Option<u64> = chosen.iter().map(|i| self.apps[*i].package.as_ref().and_then(install::Package::bytes)).sum();
                ui.horizontal(|ui| {
                    ui.label(RichText::new(bytes.map_or("—".to_owned(), megabytes)).font(semibold(26.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(w.count_n(chosen.len())).font(medium(13.0)).color(MUTED));
                    });
                });
                // The kind of setup this is: it carries its apps, or downloads them.
                let (kind, note) = if install::offline() { (w.offline_setup, w.offline_note) } else { (w.online_setup, w.online_note) };
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.label(RichText::new(kind).font(semibold(12.5)));
                        ui.label(RichText::new(note).font(regular(11.5)).color(MUTED));
                    });
                // Who for, and where.
                ui.label(RichText::new(w.install_for).font(semibold(11.0)).color(FAINT));
                ui.horizontal(|ui| {
                    for (scope, label) in [(Scope::User, w.for_me), (Scope::Machine, w.for_everyone)] {
                        let on = self.scope == scope;
                        if ui.add(egui::Button::selectable(on, RichText::new(label).font(medium(12.5)))).clicked() && !on {
                            self.scope = scope;
                            if !self.folder_changed {
                                self.folder = install::default_folder(scope);
                            }
                        }
                    }
                });
                if self.scope == Scope::Machine {
                    ui.label(RichText::new(w.everyone_note).font(regular(11.5)).color(MUTED));
                }
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(12, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(w.folder).font(semibold(11.0)).color(FAINT));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let change = ui.add(egui::Button::new(RichText::new(w.change).font(semibold(11.0)).color(BLUE)).frame(false));
                                if change.clicked()
                                    && let Some(folder) = rfd::FileDialog::new().set_directory(&self.folder).pick_folder()
                                {
                                    self.folder = folder.join(pdfcraft_brand::SUITE);
                                    self.folder_changed = true;
                                }
                            });
                        });
                        ui.add(egui::Label::new(RichText::new(self.folder.display().to_string()).monospace().size(12.0)).truncate());
                    });
                check_row(ui, &mut self.desktop, w.desktop);
                check_row(ui, &mut self.default_pdf, w.default_pdf);
                let n = chosen.len();
                let enabled = n > 0 && (cfg!(windows) || self.preview);
                let button = egui::Button::new(RichText::new(w.install_n(n)).font(semibold(14.5)).color(Color32::WHITE))
                    .fill(if enabled { BLUE } else { BLUE.gamma_multiply(0.45) })
                    .corner_radius(CornerRadius::same(12))
                    .min_size(vec2(ui.available_width(), 46.0));
                if ui.add_enabled(enabled, button).clicked() {
                    self.start(ui.ctx());
                }
                if !cfg!(windows) && !self.preview {
                    ui.label(RichText::new(w.not_windows).font(regular(11.5)).color(RED));
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let trust = if install::offline() { w.trust_offline } else { w.trust_online };
                    let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 3.5, GREEN);
                    ui.label(RichText::new(trust).font(semibold(12.0)).color(GREEN));
                });
                ui.label(
                    RichText::new(format!(
                        "{} {} · x64 · {}",
                        if self.lang == Lang::Sq { "Krijuar nga" } else { "Created by" },
                        pdfcraft_brand::AUTHOR,
                        install::VERSION
                    ))
                    .font(medium(11.5))
                    .color(FAINT),
                );
            },
        );
    }

    fn installing(&mut self, ui: &mut egui::Ui) {
        let w = self.words();
        if let Some((reason, log)) = self.failure.clone() {
            self.failed(ui, &reason, &log);
            return;
        }
        ui.vertical_centered(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(w.installing_title).font(semibold(26.0)));
            ui.label(RichText::new(if install::offline() { w.installing_offline } else { w.installing_online }).font(regular(14.0)).color(MUTED));
            ui.add_space(26.0);
            // The apps lighting up one after another.
            let n = self.run.len() as f32;
            let width = n * 112.0 + (n - 1.0).max(0.0) * 16.0;
            ui.allocate_ui_with_layout(vec2(width, 120.0), Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for (app, state) in &self.run {
                    dock_item(ui, &self.apps[*app], state);
                }
            });
            ui.add_space(26.0);
            let task = self
                .run
                .iter()
                .find_map(|(app, s)| {
                    let name = self.apps[*app].name;
                    match s {
                        AppState::Downloading(..) => Some(w.downloading(name)),
                        AppState::Checking => Some(w.checking(name)),
                        AppState::Installing => Some(w.installing(name)),
                        _ => None,
                    }
                })
                .unwrap_or_else(|| w.preparing.to_owned());
            let fraction = self.progress();
            ui.allocate_ui(vec2(600.0, 40.0), |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(task).font(medium(13.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}%", (fraction * 100.0).round())).font(medium(13.0)));
                    });
                });
                let (bar, response) = ui.allocate_exact_size(vec2(600.0, 10.0), Sense::hover());
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{}%", (fraction * 100.0).round())));
                ui.painter().rect(bar, CornerRadius::same(255), SOFT, Stroke::new(1.0, LINE), StrokeKind::Inside);
                let mut fill = bar;
                fill.set_width(bar.width() * fraction);
                ui.painter().rect_filled(fill, CornerRadius::same(255), BLUE);
            });
        });
    }

    fn failed(&mut self, ui: &mut egui::Ui, reason: &str, log: &std::path::Path) {
        let w = self.words();
        ui.vertical_centered(|ui| {
            ui.add_space(20.0);
            ui.label(RichText::new(w.failed_title).font(semibold(26.0)).color(RED));
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(reason).font(regular(14.0)).color(MUTED)).wrap());
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 340.0).max(0.0) / 2.0);
                if log.is_file() && ui.button(RichText::new(w.open_log).font(medium(13.0))).clicked() {
                    open(log.as_os_str());
                }
                if ui.button(RichText::new(w.back).font(medium(13.0))).clicked() {
                    self.failure = None;
                    self.step = Step::Choose;
                }
            });
        });
    }

    fn done(&mut self, ui: &mut egui::Ui) {
        let w = self.words();
        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            let (badge, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            ui.painter().rect_filled(badge, CornerRadius::same(16), GREEN_SOFT);
            tick(ui.painter(), badge.shrink(16.0), GREEN);
            ui.add_space(8.0);
            ui.label(RichText::new(w.ready_title).font(semibold(28.0)));
            ui.label(RichText::new(w.ready_text).font(regular(14.5)).color(MUTED));
            if self.restart {
                ui.label(RichText::new(w.restart).font(medium(13.0)).color(ORANGE_DEEP));
            }
            let pdfly = self.run.iter().any(|(app, _)| self.apps[*app].id == "pdfly");
            if self.default_pdf && pdfly {
                ui.add_space(6.0);
                ui.add(egui::Label::new(RichText::new(w.default_note).font(regular(12.5)).color(MUTED)).wrap());
                if ui.button(RichText::new(w.open_default_apps).font(medium(12.5))).clicked() {
                    open(std::ffi::OsStr::new("ms-settings:defaultapps"));
                }
            }
            ui.add_space(18.0);
        });
        let run = self.run.clone();
        // The cards centred: each is 180 wide plus its margins (14 a side) and edge, 12 apart.
        let cards = run.len() as f32 * 210.0 + (run.len() as f32 - 1.0).max(0.0) * 12.0;
        ui.horizontal_wrapped(|ui| {
            ui.add_space(((ui.available_width() - cards) / 2.0).max(0.0));
            ui.spacing_mut().item_spacing = vec2(12.0, 12.0);
            for (app, state) in run {
                let exe = match state {
                    AppState::Installed(exe) => exe,
                    _ => None,
                };
                egui::Frame::new()
                    .fill(PAPER)
                    .stroke(Stroke::new(1.0, LINE))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(Margin::same(14))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(180.0);
                            ui.horizontal(|ui| {
                                let (tile, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                                app_icon(ui.painter(), tile, &self.apps[app], 1.0);
                                ui.label(RichText::new(self.apps[app].name).font(semibold(13.5)));
                            });
                            match exe {
                                Some(exe) => {
                                    let label = if self.launched.contains(&app) { w.launched } else { w.launch };
                                    if ui.button(RichText::new(label).font(semibold(12.0))).clicked()
                                        && std::process::Command::new(&exe).spawn().is_ok()
                                    {
                                        self.launched.push(app);
                                    }
                                }
                                None => {
                                    ui.label(RichText::new(w.not_found).font(regular(12.0)).color(MUTED));
                                }
                            }
                        })
                    });
            }
        });
        ui.add_space(22.0);
        ui.vertical_centered(|ui| {
            let finish = egui::Button::new(RichText::new(w.finish).font(semibold(14.0)).color(Color32::WHITE))
                .fill(INK)
                .corner_radius(CornerRadius::same(11))
                .min_size(vec2(160.0, 42.0));
            if ui.add(finish).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    }
}

/// A tick drawn in `rect`, so it needs no glyph from the font.
fn tick(p: &egui::Painter, rect: egui::Rect, color: Color32) {
    let pt = |x: f32, y: f32| egui::pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    p.line(vec![pt(0.0, 0.55), pt(0.38, 0.9), pt(1.0, 0.12)], Stroke::new((rect.width() / 6.0).max(1.6), color));
}

#[derive(Clone, Copy)]
enum Glyph {
    Close,
    Minimize,
}

/// A title-bar button drawing its own mark, named `label` for the screen reader and the tooltip.
fn glyph_button(ui: &mut egui::Ui, glyph: Glyph, label: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let hovered = response.hovered() || response.has_focus();
    let (fill, ink) = match (glyph, hovered) {
        (Glyph::Close, true) => (Color32::from_rgb(0xfe, 0xe2, 0xe2), Color32::from_rgb(0xb9, 0x1c, 0x1c)),
        (_, true) => (SOFT, INK),
        (_, false) => (Color32::TRANSPARENT, MUTED),
    };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(7), fill);
    let c = rect.center();
    let stroke = Stroke::new(1.4, ink);
    match glyph {
        Glyph::Close => {
            p.line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
            p.line_segment([c + vec2(4.5, -4.5), c + vec2(-4.5, 4.5)], stroke);
        }
        Glyph::Minimize => {
            p.line_segment([c + vec2(-5.0, 0.0), c + vec2(5.0, 0.0)], stroke);
        }
    }
    response.on_hover_text(label)
}

/// A square check box with its label after it; the whole row toggles it.
fn check_row(ui: &mut egui::Ui, value: &mut bool, label: &str) {
    let text = ui.painter().layout_no_wrap(label.to_owned(), regular(12.5), MUTED);
    let size = vec2(15.0 + 9.0 + text.size().x, 18.0_f32.max(text.size().y));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *value, label));
    if response.clicked() {
        *value = !*value;
    }
    let boxed = egui::Rect::from_min_size(egui::pos2(rect.left(), rect.center().y - 7.5), vec2(15.0, 15.0));
    let p = ui.painter();
    if *value {
        p.rect_filled(boxed, CornerRadius::same(4), BLUE);
        tick(p, boxed.shrink(3.5), Color32::WHITE);
    } else {
        p.rect(boxed, CornerRadius::same(4), SURFACE, Stroke::new(1.5, LINE_STRONG), StrokeKind::Inside);
    }
    if response.has_focus() {
        p.rect_stroke(boxed.expand(2.0), CornerRadius::same(6), Stroke::new(2.0, BLUE), StrokeKind::Outside);
    }
    p.galley(egui::pos2(boxed.right() + 9.0, rect.center().y - text.size().y / 2.0), text, MUTED);
}

/// An app's icon in `rect`, at `fade` opacity. The picture is decoded once and kept with the context.
fn app_icon(p: &egui::Painter, rect: egui::Rect, app: &App, fade: f32) {
    let id = egui::Id::unique(("app-icon", app.id));
    let kept = p.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
    let texture = kept.or_else(|| {
        let icon = image::load_from_memory(app.icon).ok()?.into_rgba8();
        let size = [icon.width() as usize, icon.height() as usize];
        let picture = egui::ColorImage::from_rgba_unmultiplied(size, icon.as_raw());
        let options = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        let texture = p.ctx().load_texture(app.id, picture, options);
        p.ctx().data_mut(|d| d.insert_temp(id, texture.clone()));
        Some(texture)
    });
    if let Some(texture) = texture {
        let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        p.image(texture.id(), rect, whole, Color32::WHITE.gamma_multiply(fade));
    }
}

/// The suite mark: four tiles, one per app.
fn logo(ui: &mut egui::Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let gap = size * 0.125;
    let tile = (size - gap) / 2.0;
    let colors = [Color32::from_rgb(0x08, 0x91, 0xb2), Color32::from_rgb(0xea, 0x58, 0x0c), BLUE, Color32::from_rgb(0x05, 0x96, 0x69)];
    for (i, c) in colors.into_iter().enumerate() {
        let x = rect.left() + (i % 2) as f32 * (tile + gap);
        let y = rect.top() + (i / 2) as f32 * (tile + gap);
        ui.painter().rect_filled(egui::Rect::from_min_size(egui::pos2(x, y), Vec2::splat(tile)), CornerRadius::same(2), c);
    }
}

/// An app on the install screen: dim while it waits, raised while it installs, ticked when it is in.
fn dock_item(ui: &mut egui::Ui, app: &App, state: &AppState) {
    let (rect, _) = ui.allocate_exact_size(vec2(112.0, 110.0), Sense::hover());
    let p = ui.painter();
    let (active, done) =
        (matches!(state, AppState::Downloading(..) | AppState::Checking | AppState::Installing), matches!(state, AppState::Installed(_)));
    let (fill, stroke) = if done {
        (SURFACE, Color32::from_rgb(0xa7, 0xdc, 0xc5))
    } else if active {
        (SURFACE, LINE_STRONG)
    } else {
        (PAPER, LINE)
    };
    p.rect(rect, CornerRadius::same(16), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let fade = if active || done { 1.0 } else { 0.45 };
    let tile = egui::Rect::from_center_size(rect.center() - vec2(0.0, 12.0), vec2(38.0, 38.0));
    app_icon(p, tile, app, fade);
    p.text(
        rect.center() + vec2(0.0, 28.0),
        egui::Align2::CENTER_CENTER,
        app.name.trim_start_matches("Brother "),
        semibold(12.5),
        if active || done { INK } else { MUTED },
    );
    if done {
        let c = egui::pos2(rect.right() - 17.0, rect.top() + 17.0);
        p.circle_filled(c, 9.0, GREEN);
        tick(p, egui::Rect::from_center_size(c, vec2(9.0, 9.0)), Color32::WHITE);
    }
}

/// Bytes as megabytes, rounded.
fn megabytes(bytes: u64) -> String {
    format!("{} MB", (bytes as f64 / 1_000_000.0).round())
}

/// Opens a file or a settings page with Windows' default handler.
fn open(target: &std::ffi::OsStr) {
    if cfg!(windows) {
        let _ = std::process::Command::new("explorer").arg(target).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT as _, Queryable as _};

    fn setup(lang: Lang) -> Harness<'static, Setup> {
        Harness::builder().with_size(vec2(920.0, 640.0)).build_eframe(move |cc| {
            let mut s = Setup::new(&cc.egui_ctx, true);
            s.lang = lang;
            s
        })
    }

    #[test]
    fn apps_that_are_not_out_cannot_be_chosen() {
        let mut h = setup(Lang::En);
        h.run();
        let soon = h.get_by_label_contains("Brother Slidely");
        assert!(soon.accesskit_node().is_disabled(), "an app without a package is listed but cannot be ticked");
        let pdfly = h.get_by_label_contains("Brother Pdfly");
        assert!(!pdfly.accesskit_node().is_disabled());
        pdfly.click();
        h.run();
        assert!(h.get_by_label("Install 0 apps").accesskit_node().is_disabled(), "with nothing chosen there is nothing to install");
    }

    #[test]
    fn every_word_on_the_first_screen_follows_the_language() {
        let mut h = setup(Lang::Sq);
        h.run();
        h.get_by_label("Zgjidh zyrën");
        h.get_by_label("Instalo 1 aplikacion");
        h.get_by_label("EN").click();
        h.run();
        h.get_by_label("Choose your");
        h.get_by_label("Install 1 app");
        assert!(h.query_by_label("Zgjidh zyrën").is_none());
    }

    /// Writes the three screens to `WORKLY_SETUP_SHOTS` (a folder): `cargo test -p workly-setup -- --ignored shots`.
    #[test]
    #[ignore = "writes screenshots for the docs"]
    fn shots() {
        let dir = std::path::PathBuf::from(std::env::var_os("WORKLY_SETUP_SHOTS").expect("WORKLY_SETUP_SHOTS"));
        for lang in [Lang::En, Lang::Sq] {
            let mut h = setup(lang);
            h.run();
            let tag = if lang == Lang::Sq { "sq" } else { "en" };
            let save = |h: &mut Harness<'static, Setup>, name: &str| {
                let image = h.render().expect("render");
                image.save(dir.join(format!("setup-{name}-{tag}.png"))).expect("save");
            };
            save(&mut h, "1-choose");
            let ctx = h.ctx.clone();
            h.state_mut().start(&ctx);
            for _ in 0..3 {
                h.step();
            }
            save(&mut h, "2-installing");
            h.state_mut().step = Step::Done;
            h.state_mut().run.iter_mut().for_each(|(_, s)| *s = AppState::Installed(None));
            h.run();
            save(&mut h, "3-done");
        }
    }
}
