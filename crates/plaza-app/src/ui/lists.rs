use super::*;

impl FrameData<'_> {
    pub(super) fn song(&self, id: &str) -> Dialog {
        self.backend.send(Action::Song(id.into()));
        Dialog::Song(id.into())
    }

    pub(super) fn list(&self, ui: &mut Ui, kind: &mut List, page: &mut u32) -> Option<Dialog> {
        let t = self.t;
        let mut next = None;
        let mut reload = false;
        let list = self
            .view
            .tracks
            .as_deref()
            .filter(|l| l.kind == *kind && l.page == *page);
        match kind {
            List::Ratings(_) => {
                for (i, (range, text)) in [
                    (RatingsRange::Overtime, self.tr("Всё время", "All time")),
                    (RatingsRange::Monthly, self.tr("Месяц", "Monthly")),
                    (RatingsRange::Weekly, self.tr("Неделя", "Weekly")),
                ]
                .into_iter()
                .enumerate()
                {
                    if text_button(
                        ui,
                        rect(11. + i as f32 * 117., 34., 113., 26.),
                        t,
                        text,
                        *kind == List::Ratings(range),
                    ) {
                        *kind = List::Ratings(range);
                        *page = 1;
                        reload = true;
                    }
                }
            }
            List::History => {
                label(
                    ui,
                    rect(12., 34., 348., 26.),
                    list.map_or(
                        self.tr("Недавно в эфире", "Recently played"),
                        |l| l.range.as_str(),
                    ),
                    font(15., true),
                    t.text,
                );
            }
            List::Favorites => {
                if text_button(
                    ui,
                    rect(11., 34., 123., 26.),
                    t,
                    self.tr("< Профиль", "< Profile"),
                    false,
                ) {
                    self.backend.send(Action::Stats);
                    return Some(Dialog::account());
                }
                if text_button(
                    ui,
                    rect(139., 34., 124., 26.),
                    t,
                    self.tr("Экспорт…", "Export…"),
                    false,
                ) {
                    return Some(Dialog::Export);
                }
            }
        }
        reload |= text_button(
            ui,
            rect(369., 34., 100., 26.),
            t,
            self.tr("Обновить", "Refresh"),
            false,
        );
        let panel = rect(10., 68., 460., 373.);
        sunken(ui, panel, t, t.field);
        if self.view.loading {
            image(
                ui,
                rect(224., 230., 32., 32.),
                self.assets.hourglass.frame(ui.ctx()),
            );
        } else if let Some(list) = list {
            if list.rows.is_empty() {
                center(
                    ui,
                    panel,
                    self.tr("Нет записей", "No results"),
                    font(14., false),
                    t.text,
                );
            }
            let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(panel.shrink(4.)));
            rows.spacing_mut().item_spacing.y = 0.;
            egui::ScrollArea::vertical()
                .id_salt((list.page, format!("{kind:?}")))
                .auto_shrink(false)
                .show_rows(&mut rows, 50., list.rows.len(), |ui, range| {
                    for n in range {
                        let row = &list.rows[n];
                        let song = &row.song;
                        let (r, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), 50.),
                            egui::Sense::hover(),
                        );
                        let x = r.left() + 3.;
                        let y = r.top();
                        let name = format!("{} — {}", song.artist, song.title);
                        label(
                            ui,
                            rect(x, y + 3., 238., 21.),
                            &song.artist,
                            font(14., true),
                            t.text,
                        );
                        label(
                            ui,
                            rect(x, y + 24., 238., 20.),
                            &song.title,
                            font(14., false),
                            t.text,
                        );
                        if ui
                            .interact(
                                rect(x, y, 238., 46.),
                                ui.id().with(("song", n)),
                                egui::Sense::click(),
                            )
                            .on_hover_text(&name)
                            .clicked()
                        {
                            next = Some(self.song(&song.id));
                        }
                        center(
                            ui,
                            rect(x + 241., y + 10., 92., 27.),
                            &row.detail,
                            font(13., false),
                            t.text,
                        );
                        if text_button(
                            ui,
                            rect(x + 337., y + 11., 70., 26.),
                            t,
                            self.tr("Копия", "Copy"),
                            false,
                        ) {
                            ui.ctx().copy_text(name);
                        }
                        if let Some(id) = row.favorite
                            && button(ui, rect(x + 410., y + 11., 23., 26.), t, false, |r| {
                                center(ui, r, "×", font(16., true), t.text)
                            })
                            .on_hover_text(
                                self.tr("Удалить из избранного", "Remove from favorites"),
                            )
                            .clicked()
                            && !self.view.busy
                        {
                            *page = after_removal(*page, list.rows.len());
                            self.backend.send(Action::Remove(id, *page));
                        }
                        fill(ui, rect(x, y + 48., r.width() - 6., 1.), t.face);
                    }
                });
            reload |= self.pagination(ui, page, list.pages, 451., 460.);
        }
        if reload {
            self.backend.send(Action::Tracks(*kind, *page));
        }
        next
    }

    fn pagination(&self, ui: &Ui, page: &mut u32, pages: u32, y: f32, width: f32) -> bool {
        center(
            ui,
            rect(110., y, width - 200., 28.),
            &format!(
                "{} {} / {}",
                self.tr("Страница", "Page"),
                page,
                pages.max(1)
            ),
            font(13., false),
            self.t.text,
        );
        if *page > 1
            && text_button(
                ui,
                rect(10., y, 94., 28.),
                self.t,
                self.tr("< Назад", "< Prev"),
                false,
            )
        {
            *page -= 1;
            return true;
        }
        if *page < pages
            && text_button(
                ui,
                rect(width - 84., y, 94., 28.),
                self.t,
                self.tr("Далее >", "Next >"),
                false,
            )
        {
            *page += 1;
            return true;
        }
        false
    }

    pub(super) fn details(&self, ui: &Ui, id: &str) -> Option<Dialog> {
        let t = self.t;
        let Some(info) = self.view.info.as_ref().filter(|s| s.data.id == id) else {
            if self.view.busy {
                image(
                    ui,
                    rect(174., 103., 32., 32.),
                    self.assets.hourglass.frame(ui.ctx()),
                );
            } else if text_button(
                ui,
                rect(115., 103., 150., 28.),
                t,
                self.tr("Повторить", "Retry"),
                false,
            ) {
                self.backend.send(Action::Song(id.into()));
            }
            return None;
        };
        let song = &info.data;
        let r = rect(13., 37., 354., 132.);
        sunken(ui, r, t, t.field);
        label(
            ui,
            rect(23., 44., 335., 24.),
            &song.artist,
            font(16., true),
            t.text,
        );
        label(
            ui,
            rect(23., 72., 335., 22.),
            &song.title,
            font(15., false),
            t.text,
        );
        label(
            ui,
            rect(23., 99., 335., 22.),
            song.album.as_deref().unwrap_or_default(),
            font(14., false),
            t.text,
        );
        let first = info
            .stats
            .first_played_at
            .map(|v| crate::backend::date(v, "%d.%m.%Y"))
            .unwrap_or_default();
        label(
            ui,
            rect(23., 130., 335., 24.),
            &format!(
                "{}    ♥ {}    {} {}",
                clock(song.length),
                info.stats.likes,
                self.tr("В эфире с", "First played"),
                first
            ),
            font(13., false),
            t.text,
        );
        if text_button(
            ui,
            rect(13., 188., 127., 28.),
            t,
            self.tr("Копировать", "Copy"),
            false,
        ) {
            ui.ctx()
                .copy_text(format!("{} — {}", song.artist, song.title));
        }
        let saved = info
            .current_user
            .as_ref()
            .is_some_and(|s| s.favorite_id.is_some());
        if text_button(
            ui,
            rect(149., 188., 218., 28.),
            t,
            if saved {
                self.tr("Открыть избранное", "View favorites")
            } else {
                self.tr("В избранное", "Add to favorites")
            },
            false,
        ) && !self.view.busy
        {
            if !self.view.app.is_authenticated() {
                return Some(Dialog::account());
            }
            if saved {
                self.backend.send(Action::Tracks(List::Favorites, 1));
                return Some(Dialog::list(List::Favorites));
            }
            self.backend.send(Action::Add(id.into()));
        }
        None
    }

    pub(super) fn export(&self, ui: &Ui) -> Option<Dialog> {
        let link = self.view.export.as_deref();
        center(
            ui,
            rect(10., 35., 335., 30.),
            self.tr("Список избранных треков", "Your favorite tracks"),
            font(15., true),
            self.t.text,
        );
        if text_button(
            ui,
            rect(17., 85., 155., 28.),
            self.t,
            self.tr("< Избранное", "< Favorites"),
            false,
        ) {
            self.backend.send(Action::Tracks(List::Favorites, 1));
            return Some(Dialog::list(List::Favorites));
        }
        if text_button(
            ui,
            rect(180., 85., 155., 28.),
            self.t,
            if link.is_some() {
                self.tr("Скачать", "Download")
            } else {
                self.tr("Экспорт", "Export")
            },
            false,
        ) && !self.view.busy
        {
            self.backend
                .send(link.map_or(Action::Export, |s| Action::Open(s.into())));
        }
        None
    }

    pub(super) fn news(&self, ui: &mut Ui, page: &mut u32) -> Option<Dialog> {
        let panel = rect(10., 35., 390., 309.);
        sunken(ui, panel, self.t, self.t.field);
        if self.view.loading {
            image(
                ui,
                rect(189., 180., 32., 32.),
                self.assets.hourglass.frame(ui.ctx()),
            );
        } else if let Some(news) = self
            .view
            .news
            .as_ref()
            .filter(|n| n.meta.current_page == *page)
        {
            let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(panel.shrink(7.)));
            rows.visuals_mut().override_text_color = Some(self.t.text);
            egui::ScrollArea::vertical()
                .id_salt(*page)
                .auto_shrink(false)
                .show(&mut rows, |ui| {
                    for n in &news.data {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}   •   {}",
                                crate::backend::date(n.created_at, "%d.%m.%Y"),
                                n.author
                            ))
                            .font(font(14., true)),
                        );
                        ui.label(plain_text(&n.text));
                        ui.separator();
                    }
                });
            if self.pagination(ui, page, news.meta.last_page, 357., 390.) {
                self.backend.send(Action::News(*page));
            }
        } else if text_button(
            ui,
            rect(130., 170., 150., 28.),
            self.t,
            self.tr("Повторить", "Retry"),
            false,
        ) {
            self.backend.send(Action::News(*page));
        }
        None
    }
}

fn after_removal(page: u32, count: usize) -> u32 {
    if count == 1 {
        page.saturating_sub(1).max(1)
    } else {
        page
    }
}

// Render the feed as text only. Never dispatch links supplied in news HTML.
fn plain_text(source: &str) -> String {
    let mut tag = false;
    source
        .replace("<br>", "\n")
        .replace("</p>", "\n")
        .chars()
        .filter(|c| match c {
            '<' => {
                tag = true;
                false
            }
            '>' => {
                tag = false;
                false
            }
            _ => !tag,
        })
        .collect::<String>()
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
}
#[cfg(test)]
mod tests {
    #[test]
    fn last_favorite_goes_back_one_page() {
        assert_eq!(super::after_removal(1, 1), 1);
        assert_eq!(super::after_removal(3, 1), 2);
        assert_eq!(super::after_removal(4, 2), 4);
    }
}
