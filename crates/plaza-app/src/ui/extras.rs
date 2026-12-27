use super::*;

impl FrameData<'_> {
    pub(super) fn timer(&self, ui: &mut Ui, value: &mut String) -> bool {
        let t = self.t;
        if let Some(end) = self.view.deadline {
            center(
                ui,
                rect(10., 40., 324., 42.),
                &clock(
                    end.saturating_duration_since(std::time::Instant::now())
                        .as_secs() as u32,
                ),
                font(21., true),
                t.text,
            );
            if text_button(
                ui,
                rect(17., 106., 174., 29.),
                t,
                self.tr("Остановить таймер", "Cancel timer"),
                false,
            ) {
                self.backend.send(Action::Timer(None));
                return true;
            }
        } else {
            center(
                ui,
                rect(10., 31., 324., 25.),
                self.tr("Остановить эфир через (мин)", "Stop playback in (minutes)"),
                font(14., false),
                t.text,
            );
            input(ui, rect(126., 63., 92., 26.), t, value, false);
            for (x, delta) in [(17., -10), (70., -5), (222., 5), (275., 10)] {
                if text_button(ui, rect(x, 63., 50., 26.), t, &format!("{delta:+}"), false) {
                    *value = value
                        .parse::<i32>()
                        .unwrap_or_default()
                        .saturating_add(delta)
                        .clamp(1, 1440)
                        .to_string();
                }
            }
            if text_button(
                ui,
                rect(17., 106., 174., 29.),
                t,
                self.tr("Запустить", "Start"),
                false,
            ) {
                if let Ok(minutes @ 1..=1440) = value.parse() {
                    self.backend.send(Action::Timer(Some(minutes)));
                    return true;
                }
                self.backend
                    .error("Введите от 1 до 1440 минут.", "Enter 1 to 1440 minutes.");
            }
        }
        text_button(
            ui,
            rect(205., 106., 120., 29.),
            t,
            self.tr("Закрыть", "Close"),
            false,
        )
    }

    pub(super) fn about(&self, ui: &Ui) -> Option<Dialog> {
        let t = self.t;
        sunken(ui, rect(14., 39., 92., 92.), t, t.field);
        image(ui, rect(16., 41., 88., 88.), self.assets.id("plaza"));
        label(
            ui,
            rect(121., 42., 240., 25.),
            "Nightwave Plaza",
            font(19., true),
            t.text,
        );
        label(
            ui,
            rect(121., 71., 250., 20.),
            self.tr("Интернет-радио • Vaporwave", "Internet radio • Vaporwave"),
            font(14., false),
            t.text,
        );
        label(
            ui,
            rect(121., 98., 185., 22.),
            concat!("Rust   /   v", env!("CARGO_PKG_VERSION")),
            font(13., false),
            t.text,
        );
        image(
            ui,
            rect(324., 86., 35., 41.),
            self.assets.mobile.frame(ui.ctx()),
        );
        for (i, (name, url)) in [
            ("plaza.one", "https://plaza.one"),
            ("Discord", "https://discord.gg/nightwaveplaza"),
            ("GitHub", "https://github.com/nightwaveplaza"),
            (
                self.tr("Переводы", "Translations"),
                "https://translate.plaza.one",
            ),
            (
                self.tr("Заявки", "Submissions"),
                "https://plaza.one/submissions",
            ),
            (
                self.tr("Приватность", "Privacy"),
                "https://plaza.one/privacy",
            ),
            ("iOS", "https://plaza.one/ios"),
            ("Google Play", "https://plaza.one/googleplay"),
            ("plaza.pls", "https://plaza.one/plaza.pls"),
            ("MP3", "https://radio.plaza.one/mp3"),
            ("Ogg", "https://radio.plaza.one/ogg"),
            ("HLS", "https://radio.plaza.one/hls"),
            ("plaza.m3u", "https://plaza.one/plaza.m3u"),
            (
                "Discord DM",
                "https://discordapp.com/users/104038869388775424",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(
                14. + (i % 3) as f32 * 121.,
                143. + (i / 3) as f32 * 26.,
                117.,
                24.,
            );
            if button(ui, r, t, false, |r| {
                center(ui, r, name, font(13., false), t.link)
            })
            .clicked()
            {
                self.backend.send(Action::Open(url.into()));
            }
        }
        if text_button(
            ui,
            rect(14., 293., 117., 28.),
            t,
            self.tr("Новости", "News"),
            false,
        ) {
            self.backend.send(Action::News(1));
            return Some(Dialog::News(1));
        }
        if text_button(
            ui,
            rect(135., 293., 117., 28.),
            t,
            self.tr("Поддержать", "Support"),
            false,
        ) {
            return Some(Dialog::Support);
        }
        if text_button(ui, rect(256., 293., 117., 28.), t, "OK", false) {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
        None
    }

    pub(super) fn support(&self, ui: &Ui) -> Option<Dialog> {
        for (i, (name, url)) in [
            ("Patreon", "https://www.patreon.com/nightwaveplaza"),
            ("Boosty", "https://boosty.to/nightwaveplaza"),
            ("PayPal", "https://www.paypal.com/paypalme/potatoru"),
        ]
        .into_iter()
        .enumerate()
        {
            if text_button(
                ui,
                rect(13. + i as f32 * 113., 41., 108., 27.),
                self.t,
                name,
                false,
            ) {
                self.backend.send(Action::Open(url.into()));
            }
        }
        text_button(
            ui,
            rect(108., 88., 144., 27.),
            self.t,
            self.tr("< О программе", "< About"),
            false,
        )
        .then_some(Dialog::About)
    }
}
