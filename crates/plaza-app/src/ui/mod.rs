mod dialogs;
mod extras;
mod forms;
#[cfg(test)]
mod interaction_tests;
mod lists;
mod win95;

use eframe::egui::{
    self, Color32, ColorImage, Context, Key, TextureHandle, TextureId, TextureOptions, Ui,
    ViewportCommand, vec2,
};
use plaza_core::{
    api::{RatingsRange, Reaction, Status},
    artwork::Artwork,
    audio::{AudioSnapshot, Command, PlaybackState, Source},
};
use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{
    assets::Assets,
    backend::{Action, Backend, List, View},
};
use dialogs::Dialog;
use win95::*;

pub fn viewport(title: &str, size: [f32; 2]) -> egui::ViewportBuilder {
    egui::ViewportBuilder::default()
        .with_title(title)
        .with_decorations(false)
        .with_resizable(false)
        .with_maximize_button(false)
        .with_inner_size(size)
        .with_min_inner_size(size)
        .with_max_inner_size(size)
}

pub struct Player {
    backend: Option<Backend>,
    assets: Assets,
    texture: Option<(Arc<Artwork>, TextureHandle)>,
    dialog: Option<Dialog>,
    focus: bool,
    alert: bool,
    volume_drag: Option<u8>,
}

impl Player {
    pub fn new(backend: Backend, assets: Assets) -> Self {
        Self {
            backend: Some(backend),
            assets,
            texture: None,
            dialog: None,
            focus: false,
            alert: false,
            volume_drag: None,
        }
    }

    fn cover(&mut self, ctx: &Context, view: &View) -> TextureId {
        let Some(art) = &view.cover else {
            return self.assets.id("plaza");
        };
        if let Some((previous, texture)) = &self.texture
            && Arc::ptr_eq(art, previous)
        {
            return texture.id();
        }
        let pixels = ColorImage::from_rgba_unmultiplied(art.size, &art.rgba);
        let texture = ctx.load_texture("current-cover", pixels, TextureOptions::LINEAR);
        let id = texture.id();
        self.texture = Some((art.clone(), texture));
        id
    }
}

impl eframe::App for Player {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        let backend = self.backend.as_ref().unwrap();
        let hidden = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        backend.visible(!hidden);
        if hidden {
            return;
        }
        let view = backend.snapshot();
        let audio = backend.audio.snapshot();
        let t = palette(&view.app.settings.theme);
        let art = self.cover(ctx, &view);
        let backend = self.backend.as_ref().unwrap();
        let frame = FrameData {
            backend,
            assets: &self.assets,
            view: &view,
            audio: &audio,
            t,
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                if view.message.is_some() {
                    ui.disable();
                }
                if title(
                    ui,
                    t,
                    "Nightwave Plaza",
                    self.assets.id("32x32"),
                    true,
                    view.lang(),
                ) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
                if let Some(dialog) = frame.navigation(ui) {
                    self.dialog = Some(dialog);
                    self.focus = true;
                }
                frame.track(ui, art);
                if ui
                    .interact(
                        rect(15., 62., 122., 122.),
                        ui.id().with("cover"),
                        egui::Sense::click(),
                    )
                    .on_hover_text(frame.tr("О треке", "Track information"))
                    .clicked()
                    && let Some(s) = &view.app.now_playing
                {
                    self.dialog = Some(frame.song(&s.song.id));
                    self.focus = true;
                }
                if ui
                    .interact(
                        rect(150., 113., 110., 26.),
                        ui.id().with("timer"),
                        egui::Sense::click(),
                    )
                    .on_hover_text(frame.tr("Таймер сна", "Sleep timer"))
                    .clicked()
                {
                    self.dialog = Some(Dialog::Timer("20".into()));
                    self.focus = true;
                }
                if frame.controls(ui, &mut self.volume_drag) {
                    self.dialog = Some(Dialog::account());
                    self.focus = true;
                }
                frame.status_bar(ui);
            });
        if let Some(dialog) = &mut self.dialog
            && dialog.show(ctx, &frame, &mut self.focus)
        {
            self.dialog = None;
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if let Some((message, error)) = view.message
            && frame.alert(ctx, message, error, !self.alert)
        {
            backend.send(Action::ClearMessage);
            if self.dialog.is_some() {
                self.focus = true;
            } else {
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
        }
        self.alert = view.message.is_some();
        if view.app.now_playing.is_some() || view.deadline.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn on_exit(&mut self) {
        #[cfg(windows)]
        crate::platform::shutdown();
        if let Some(backend) = self.backend.take() {
            tokio::runtime::Handle::current().block_on(backend.shutdown());
        }
    }
}

struct FrameData<'a> {
    backend: &'a Backend,
    assets: &'a Assets,
    view: &'a View,
    audio: &'a AudioSnapshot,
    t: Theme,
}

fn elapsed(status: &Status, now: i64) -> u32 {
    let age = if status.updated_at > 0 {
        now.saturating_sub(status.updated_at)
    } else {
        0
    };
    status
        .position
        .saturating_add(age)
        .clamp(0, i64::from(status.song.length)) as u32
}

fn clock(seconds: u32) -> String {
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

impl FrameData<'_> {
    fn tr<'a>(&self, ru: &'a str, en: &'a str) -> &'a str {
        self.view.lang().text(ru, en)
    }
    fn navigation(&self, ui: &Ui) -> Option<Dialog> {
        let buttons = [
            (
                5.,
                80.,
                "calendar",
                self.tr("История", "History"),
                Dialog::list(List::History),
            ),
            (
                85.,
                85.,
                "chart",
                self.tr("Рейтинги", "Ratings"),
                Dialog::list(List::Ratings(RatingsRange::Overtime)),
            ),
            (
                170.,
                76.,
                "person",
                if self.view.app.is_authenticated() {
                    self.tr("Аккаунт", "Account")
                } else {
                    self.tr("Вход", "Sign in")
                },
                Dialog::account(),
            ),
            (
                246.,
                94.,
                "gears",
                self.tr("Настройки", "Settings"),
                Dialog::Settings,
            ),
            (
                340.,
                110.,
                "help_question_mark",
                self.tr("О программе", "About"),
                Dialog::About,
            ),
        ];
        for (x, w, icon, text, dialog) in buttons {
            if menu(ui, rect(x, 27., w, 23.), self.t, self.assets.id(icon), text) {
                if let Dialog::Tracks { kind, .. } = dialog {
                    self.backend.send(Action::Tracks(kind, 1));
                } else if matches!(dialog, Dialog::Account(_)) && self.view.app.is_authenticated() {
                    self.backend.send(Action::Stats);
                }
                return Some(dialog);
            }
        }
        None
    }

    fn track(&self, ui: &Ui, art: TextureId) {
        let t = self.t;
        sunken(ui, rect(5., 52., 444., 142.), t, t.face);
        sunken(ui, rect(13., 60., 126., 126.), t, t.field);
        image(ui, rect(15., 62., 122., 122.), art);
        let mut artist = "Nightwave Plaza";
        let mut song = if self.view.offline {
            self.tr("Нет соединения", "Offline")
        } else {
            self.tr("Загрузка эфира…", "Loading…")
        };
        let (mut current, mut length) = (0, 0);
        if let Some(status) = &self.view.app.now_playing {
            artist = &status.song.artist;
            song = &status.song.title;
            length = status.song.length;
            current = elapsed(
                status,
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64,
            );
        }
        for (y, text, bold) in [(61., artist, true), (84., song, false)] {
            let r = rect(150., y, 288., 22.);
            label(
                ui,
                r,
                text,
                font(if bold { 18. } else { 16. }, bold),
                t.text,
            );
            ui.interact(r, ui.id().with(bold), egui::Sense::hover())
                .on_hover_text(text);
        }
        let timer = rect(150., 113., 110., 26.);
        sunken(ui, timer, t, t.field);
        center(
            ui,
            timer,
            &format!("{} / {}", clock(current), clock(length)),
            font(15., false),
            t.text,
        );
        progress(
            ui,
            rect(268., 117., 170., 18.),
            t,
            current as f32 / length.max(1) as f32,
        );
    }

    fn controls(&self, ui: &Ui, drag: &mut Option<u8>) -> bool {
        let t = self.t;
        let active = !matches!(
            self.audio.state,
            PlaybackState::Stopped | PlaybackState::Error(_)
        );
        let waiting = matches!(
            self.audio.state,
            PlaybackState::Buffering | PlaybackState::Reconnecting
        );
        let play = button(ui, rect(150., 151., 77., 31.), t, false, |r| {
            let x = r.left() + 9.;
            let y = r.top() + 9.;
            if waiting {
                image(
                    ui,
                    rect(x - 4., y - 3., 18., 18.),
                    self.assets.hourglass.frame(ui.ctx()),
                );
            } else if active {
                for dx in [0., 6.] {
                    fill(ui, rect(x + dx, y, 4., 13.), t.text);
                }
            } else {
                for i in 0..10 {
                    let inset = (i as f32 * 0.65).round();
                    fill(
                        ui,
                        rect(x + i as f32, y + inset, 1., 13. - 2. * inset),
                        t.text,
                    );
                }
            }
            center(
                ui,
                r.translate(vec2(9., 0.)),
                if active {
                    self.tr("Пауза", "Pause")
                } else {
                    self.tr("Играть", "Play")
                },
                font(13., true),
                t.text,
            );
        });
        if play.clicked()
            || (ui.input(|i| i.key_pressed(Key::Space))
                && ui.is_enabled()
                && !ui.ctx().wants_keyboard_input())
        {
            self.backend.command(if active {
                Command::Pause
            } else {
                Command::Play
            });
        }
        let track = self.view.app.now_playing.as_ref();
        let reaction = &self.view.app.settings.user_reaction;
        let rate = if track.is_some_and(|s| Some(&s.song.id) == reaction.song_id.as_ref()) {
            reaction.rate
        } else {
            Reaction::None
        };
        let count = track.map_or(0, |s| s.reactions);
        let like = button(
            ui,
            rect(232., 151., 56., 31.),
            t,
            rate != Reaction::None,
            |r| {
                image(
                    ui,
                    rect(r.left() + 6., r.top() + 7., 17., 17.),
                    self.assets.id(if rate == Reaction::Star {
                        "star"
                    } else {
                        "heart"
                    }),
                );
                center(
                    ui,
                    rect(r.left() + 22., r.top(), 30., r.height()),
                    &count.to_string(),
                    font(14., false),
                    t.text,
                );
            },
        )
        .on_hover_text(if rate == Reaction::Heart {
            self.tr("Поставить звезду", "Star")
        } else {
            self.tr("Нравится", "Like")
        });
        let unlike = button(ui, rect(289., 151., 29., 31.), t, false, |r| {
            image(
                ui,
                rect(r.left() + 6., r.top() + 7., 17., 17.),
                self.assets.id("heart_gray"),
            );
            fill(ui, rect(r.left() + 14., r.top() + 18., 10., 5.), t.face);
            fill(ui, rect(r.left() + 15., r.top() + 20., 8., 2.), t.text);
        })
        .on_hover_text(self.tr("Не нравится — снять оценку", "Remove reaction"));

        let mute = button(ui, rect(325., 151., 28., 31.), t, self.audio.muted, |r| {
            image(
                ui,
                rect(r.left() + 6., r.top() + 8., 11., 16.),
                self.assets.id("volume"),
            );
            if self.audio.muted {
                for i in 0..6 {
                    for d in [i, 5 - i] {
                        fill(
                            ui,
                            rect(r.left() + 16. + d as f32, r.top() + 13. + i as f32, 2., 1.),
                            Color32::DARK_RED,
                        );
                    }
                }
            } else {
                for dx in [0., 3.] {
                    fill(
                        ui,
                        rect(r.left() + 18. + dx, r.top() + 14. - dx, 1., 4. + dx * 2.),
                        t.text,
                    );
                }
            }
        });
        if mute
            .on_hover_text(if self.audio.muted {
                self.tr("Включить звук", "Unmute")
            } else {
                self.tr("Выключить звук", "Mute")
            })
            .clicked()
        {
            self.backend.command(Command::SetMuted(!self.audio.muted));
        }
        let mut value = drag.unwrap_or((self.audio.volume * 100.).round() as u8);
        let slider = volume(
            ui,
            rect(357., 151., 81., 31.),
            t,
            &mut value,
            self.view.lang(),
        );
        if slider.changed() {
            *drag = Some(value);
            self.backend
                .command(Command::SetVolume(value as f32 / 100.));
        }
        if !slider.is_pointer_button_down_on()
            && let Some(value) = drag.take()
        {
            self.backend.send(Action::Volume(value));
        }
        if (like.clicked() || unlike.clicked())
            && !self.view.busy
            && let Some(status) = track
        {
            if !self.view.app.is_authenticated() {
                return true;
            }
            let rate = if unlike.clicked() {
                Reaction::None
            } else if rate == Reaction::Heart {
                Reaction::Star
            } else {
                Reaction::Heart
            };
            self.backend
                .send(Action::React(status.song.id.clone(), rate));
        }
        false
    }

    fn status_bar(&self, ui: &Ui) {
        let t = self.t;
        let listeners = self
            .view
            .app
            .now_playing
            .as_ref()
            .map(|s| s.listeners.to_string())
            .unwrap_or_else(|| "—".into());
        status(
            ui,
            rect(5., 197., 155., 21.),
            t,
            Some(self.assets.id("user_computer")),
            &format!("{}: {listeners}", self.tr("Слушатели", "Listeners")),
        );
        let (icon, text) = match self.audio.state {
            PlaybackState::Playing => ("cd_audio", self.tr("В эфире", "Live")),
            PlaybackState::Stopped if self.audio.paused => ("cd_audio", self.tr("Пауза", "Paused")),
            PlaybackState::Stopped => ("cd_audio", self.tr("Остановлено", "Stopped")),
            PlaybackState::Buffering => ("modem", self.tr("Буферизация…", "Buffering…")),
            PlaybackState::Reconnecting => ("modem", self.tr("Переподключение…", "Reconnecting…")),
            PlaybackState::Error(_) => ("msg_warning", self.tr("Ошибка звука", "Audio error")),
        };
        let r = rect(162., 197., 174., 21.);
        let text = if self.view.offline {
            self.tr("Нет данных эфира", "No track data")
        } else {
            text
        };
        status(ui, r, t, Some(self.assets.id(icon)), text);
        let detail = match &self.audio.state {
            PlaybackState::Error(e) => e.as_str(),
            _ => self.audio.last_error.as_deref().unwrap_or(text),
        };
        let msg = ui
            .interact(r, ui.id().with("status"), egui::Sense::click())
            .on_hover_text(detail);
        if msg.clicked() {
            self.backend.send(Action::ClearMessage);
        }
        let format = match self.audio.source {
            Source::Hls => "HLS / AAC",
            Source::Mp3 => "MP3",
            Source::Ogg => "Ogg Opus",
        };
        let stream = if self.audio.low_quality {
            format!("{format} LQ")
        } else {
            format.into()
        };
        status(
            ui,
            rect(338., 197., 111., 21.),
            t,
            Some(self.assets.id("world")),
            &stream,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn track_clock_is_bounded() {
        let status = Status {
            song: plaza_core::api::Song {
                id: "one".into(),
                title: "test".into(),
                artist: "a".into(),
                album: None,
                length: 120,
                artwork_src: None,
                artwork_sm_src: None,
                preview_src: None,
            },
            updated_at: 100,
            position: 30,
            reactions: 4,
            listeners: 50,
        };
        assert_eq!(elapsed(&status, 60), 0);
        assert_eq!(clock(elapsed(&status, 135)), "01:05");
        assert_eq!(elapsed(&status, 300), 120);
    }
}
