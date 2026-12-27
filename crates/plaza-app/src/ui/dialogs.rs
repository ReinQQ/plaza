use super::forms::Form;
use super::*;
use crate::locale::Lang;

pub enum Dialog {
    Tracks { kind: List, page: u32 },
    Account(Form),
    Settings,
    About,
    Support,
    Timer(String),
    Export,
    Song(String),
    News(u32),
    Reset,
}

impl Dialog {
    pub fn account() -> Self {
        Self::Account(Form::default())
    }
    pub fn list(kind: List) -> Self {
        Self::Tracks { kind, page: 1 }
    }

    pub fn show(&mut self, ctx: &Context, f: &FrameData<'_>, focus: &mut bool) -> bool {
        if let Self::Account(form) = self {
            form.advance(f);
        }
        let (caption, icon, size) = match self {
            Self::Tracks { kind, .. } => (
                match kind {
                    List::History => f.tr("История", "History"),
                    List::Ratings(_) => f.tr("Рейтинги", "Ratings"),
                    List::Favorites => f.tr("Избранное", "Favorites"),
                },
                match kind {
                    List::History => "calendar",
                    List::Ratings(_) => "chart",
                    List::Favorites => "star",
                },
                [480., 490.],
            ),
            Self::Account(form) => (form.caption(f), "person", [432., 302.]),
            Self::Settings => (f.tr("Настройки", "Settings"), "gears", [396., 390.]),
            Self::Reset => (
                f.tr("Сброс настроек", "Reset settings"),
                "msg_warning",
                [360., 125.],
            ),
            Self::About => (
                f.tr("О программе", "About"),
                "help_question_mark",
                [388., 338.],
            ),
            Self::Support => (
                f.tr("Поддержать радио", "Support the station"),
                "heart",
                [360., 132.],
            ),
            Self::Timer(_) => (f.tr("Таймер сна", "Sleep timer"), "clock", [344., 152.]),
            Self::Export => (
                f.tr("Экспорт избранного", "Export favorites"),
                "star",
                [355., 140.],
            ),
            Self::Song(_) => (
                f.tr("О треке", "Track information"),
                "cd_audio",
                [380., 233.],
            ),
            Self::News(_) => (f.tr("Новости", "News"), "world", [410., 398.]),
        };
        let mut next = None;
        let mut close = false;
        let blocked = f.view.message.is_some();
        let builder = near_parent(ctx, caption, size);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of(("plaza-dialog", std::mem::discriminant(self))),
            builder,
            |ctx, _| {
                if !blocked && std::mem::take(focus) {
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                close = !blocked
                    && ctx.input(|i| i.viewport().close_requested() || i.key_pressed(Key::Escape));
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        if blocked {
                            ui.disable();
                        }
                        close |= title(ui, f.t, caption, f.assets.id(icon), false, f.view.lang());
                        next = match self {
                            Self::Account(form) => form.draw(ui, f),
                            Self::Tracks { kind, page } => f.list(ui, kind, page),
                            Self::Settings => f.settings(ui).then_some(Self::Reset),
                            Self::Reset => f.reset(ui),
                            Self::About => f.about(ui),
                            Self::Timer(value) => {
                                close |= f.timer(ui, value);
                                None
                            }
                            Self::Support => f.support(ui),
                            Self::News(page) => f.news(ui, page),
                            Self::Export => f.export(ui),
                            Self::Song(id) => f.details(ui, id),
                        };
                    });
            },
        );
        if let Some(dialog) = next {
            *self = dialog;
            *focus = true;
            ctx.request_repaint();
        }
        close
    }
}

fn near_parent(ctx: &Context, title: &str, size: [f32; 2]) -> egui::ViewportBuilder {
    let mut builder = viewport(title, size).with_taskbar(false);
    if let Some(bounds) = ctx.input(|i| i.viewport().outer_rect) {
        let pos = bounds.center() - vec2(size[0], size[1]) * 0.5;
        builder = builder.with_position(egui::pos2(pos.x, pos.y.max(0.)));
    }
    builder
}

impl FrameData<'_> {
    pub(super) fn alert(&self, ctx: &Context, message: &str, error: bool, focus: bool) -> bool {
        let caption = if error {
            self.tr("Ошибка", "Error")
        } else {
            "Nightwave Plaza"
        };
        let icon = self.assets.id(if error { "msg_warning" } else { "32x32" });
        let mut close = false;
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("plaza-alert"),
            near_parent(ctx, caption, [396., 144.]),
            |ctx, _| {
                if focus {
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                close = ctx.input(|i| {
                    i.viewport().close_requested()
                        || i.key_pressed(Key::Escape)
                        || i.key_pressed(Key::Enter)
                });
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| {
                        close |= title(ui, self.t, caption, icon, false, self.view.lang());
                        image(ui, rect(18., 47., 32., 32.), icon);
                        let text = ui.painter().layout(
                            message.to_owned(),
                            font(14., false),
                            self.t.text,
                            312.,
                        );
                        ui.painter().galley(egui::pos2(63., 43.), text, self.t.text);
                        close |= text_button(ui, rect(151., 103., 94., 27.), self.t, "OK", false);
                    });
            },
        );
        close
    }

    pub(super) fn settings(&self, ui: &Ui) -> bool {
        let t = self.t;
        label(
            ui,
            rect(14., 32., 360., 21.),
            self.tr("Оформление", "Appearance"),
            font(14., true),
            t.text,
        );
        for (n, item) in THEMES.iter().enumerate() {
            let x = 14. + (n / 5) as f32 * 188.;
            let y = 56. + (n % 5) as f32 * 26.;
            let chosen = t.id == item.id;
            let pick = swatch(ui, rect(x, y, 39., 22.), *item, chosen);
            let name = rect(x + 44., y, 140., 22.);
            label(ui, name, item.name, font(13., chosen), t.text);
            if pick
                || ui
                    .interact(name, ui.id().with(item.id), egui::Sense::click())
                    .clicked()
            {
                self.backend.send(Action::Theme(item.id));
            }
        }
        label(
            ui,
            rect(14., 192., 360., 20.),
            self.tr("Аудиопоток", "Audio stream"),
            font(14., true),
            t.text,
        );
        for (n, (source, name)) in [(Source::Hls, "HLS / AAC"), (Source::Mp3, "MP3")]
            .into_iter()
            .enumerate()
        {
            if text_button(
                ui,
                rect(14. + n as f32 * 94., 217., 91., 27.),
                t,
                name,
                self.audio.source == source,
            ) {
                self.backend.command(Command::SetSource(source));
            }
        }
        if text_button(
            ui,
            rect(208., 217., 172., 27.),
            t,
            self.tr("Низкий битрейт", "Low bitrate"),
            self.audio.low_quality,
        ) {
            self.backend
                .command(Command::SetLowQuality(!self.audio.low_quality));
        }

        label(
            ui,
            rect(14., 253., 145., 26.),
            self.tr("Язык", "Language"),
            font(14., true),
            t.text,
        );
        for (i, (lang, name)) in [(Lang::Ru, "Русский"), (Lang::En, "English")]
            .into_iter()
            .enumerate()
        {
            if text_button(
                ui,
                rect(170. + i as f32 * 107., 253., 103., 26.),
                t,
                name,
                self.view.lang() == lang,
            ) {
                self.backend.send(Action::Language(lang));
            }
        }
        #[cfg(windows)]
        {
            let tray = self.view.app.settings.minimize_to_tray;
            if text_button(
                ui,
                rect(14., 292., 176., 28.),
                t,
                self.tr("Сворачивать в трей", "Minimize to tray"),
                tray,
            ) {
                self.backend.send(Action::Tray(!tray));
            }
            if text_button(
                ui,
                rect(195., 292., 185., 28.),
                t,
                self.tr("Автозапуск с Windows", "Start with Windows"),
                self.view.startup,
            ) {
                self.backend.send(Action::Startup(!self.view.startup));
            }
        }
        if text_button(ui, rect(275., 348., 105., 28.), t, "OK", false) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        text_button(
            ui,
            rect(14., 348., 173., 28.),
            t,
            self.tr("Сброс настроек…", "Reset settings…"),
            false,
        )
    }

    fn reset(&self, ui: &Ui) -> Option<Dialog> {
        center(
            ui,
            rect(8., 34., 344., 30.),
            self.tr("Вернуть исходные настройки?", "Restore default settings?"),
            font(14., false),
            self.t.text,
        );
        if text_button(
            ui,
            rect(66., 78., 108., 28.),
            self.t,
            self.tr("Сбросить", "Reset"),
            false,
        ) {
            let settings = plaza_core::config::Settings::default();
            self.backend
                .command(Command::SetVolume(f32::from(settings.volume) / 100.));
            self.backend.command(Command::SetMuted(false));
            self.backend.command(Command::SetSource(Source::Hls));
            self.backend
                .command(Command::SetLowQuality(settings.low_quality));
            self.backend.send(Action::ResetSettings);
            return Some(Dialog::Settings);
        }
        text_button(
            ui,
            rect(183., 78., 108., 28.),
            self.t,
            self.tr("Отмена", "Cancel"),
            false,
        )
        .then_some(Dialog::Settings)
    }
}
