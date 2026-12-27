//! Serialize authenticated requests so a late response cannot restore a signed-out session.
use super::*;
use plaza_core::{
    api::{Login, ProfileUpdate, Registration},
    config::Settings,
    credentials,
};

async fn sign_out(hub: &Hub, config: &mut Config) {
    config.auth_token = None;
    config.settings.user_reaction = UserReaction::default();
    let removed = credentials::delete_token().await.is_ok();
    hub.change(|v| {
        v.app.user = None;
        v.stats = None;
        v.info = None;
        v.export = None;
        v.tracks = None;
        v.app.settings.user_reaction = UserReaction::default();
        if !removed {
            v.error(
                "Выход выполнен, но токен не удалён из хранилища.",
                "Signed out, but could not remove saved session.",
            );
        }
    });
}

async fn save(hub: &Hub, config: &Config) {
    hub.change(|v| v.app.settings = config.settings.clone());
    if config.save().await.is_err() {
        hub.change(|v| v.error("Ошибка сохранения настроек", "Could not save settings"));
    }
}

pub(super) async fn run(
    hub: Hub,
    mut api: ApiClient,
    mut config: Config,
    mut rx: mpsc::Receiver<Action>,
) {
    #[cfg(windows)]
    match tokio::task::spawn_blocking(crate::platform::startup::enabled).await {
        Ok(Ok(value)) => hub.change(|v| v.startup = value),
        _ => hub.change(|v| v.error("Ошибка чтения автозапуска", "Cannot read startup settings")),
    }
    if config.auth_token.is_some() {
        match api.profile().await {
            Ok(profile) => hub.change(|v| v.app.user = Some(profile.data.clone())),
            Err(ApiError::Http { status, .. }) if status.as_u16() == 401 => {
                let before_settings = config.settings.clone();
                let _ = api.set_bearer_token(None);
                sign_out(&hub, &mut config).await;
                if before_settings != config.settings {
                    save(&hub, &config).await;
                }
                hub.change(|v| {
                    v.error(
                        "Сеанс истёк. Войдите снова.",
                        "Session expired. Sign in again.",
                    )
                });
            }
            Err(_) => {
                hub.change(|v| v.error("Не удалось проверить профиль", "Could not verify session"))
            }
        }
    }
    while let Some(action) = rx.recv().await {
        let loading = matches!(
            action,
            Action::Tracks(..) | Action::Remove(..) | Action::News(_) | Action::Song(_)
        );
        let form = matches!(
            action,
            Action::Login(..)
                | Action::Register(..)
                | Action::ResetMail(_)
                | Action::ResetPassword(..)
                | Action::Password(..)
                | Action::Delete(..)
                | Action::Profile(..)
                | Action::Logout
        );
        let login = matches!(action, Action::Login(..));
        let before_settings = config.settings.clone();
        hub.change(|v| {
            v.busy = true;
            v.loading = loading;
        });
        let mut result = execute(&hub, &mut api, &mut config, action).await;
        if let Err(ApiError::Http { status, .. }) = &result
            && status.as_u16() == 401
            && !login
            && config.auth_token.is_some()
        {
            let _ = api.set_bearer_token(None);
            sign_out(&hub, &mut config).await;
            result = Err(ApiError::InvalidToken);
        }
        hub.change(|v| {
            v.busy = false;
            v.loading = false;
            match &result {
                Ok(Some((ru, en))) => v.message = Some((v.lang().text(ru, en), false)),
                Err(ApiError::InvalidToken) => v.error(
                    "Сеанс недействителен. Войдите снова.",
                    "Session invalid. Sign in again.",
                ),
                Err(ApiError::Challenge | ApiError::MissingCsrf) => v.error(
                    "Не удалось пройти проверку. Повторите позже.",
                    "Verification failed. Try again later.",
                ),
                Err(ApiError::Http { status, .. }) => match status.as_u16() {
                    429 => v.error(
                        "Слишком много запросов. Повторите позже.",
                        "Too many requests. Try again later.",
                    ),
                    400..=422 if login => v.error(
                        "Проверьте логин и пароль.",
                        "Check your username and password.",
                    ),
                    401 | 403 => v.error(
                        "Доступ запрещён. Проверьте пароль.",
                        "Access denied. Check your password.",
                    ),
                    409 | 422 => v.error(
                        "Проверьте данные. Логин или почта могут быть заняты.",
                        "Check your details. The name or email may be taken.",
                    ),
                    _ => v.error(
                        "Сервер отклонил запрос.",
                        "The server rejected the request.",
                    ),
                },
                Err(_) => v.error(
                    "Ошибка запроса. Проверьте соединение.",
                    "Request failed. Check your connection.",
                ),
                Ok(None) => {}
            }
            if form && result.is_ok() {
                v.completed += 1;
            }
        });
        if before_settings != config.settings {
            save(&hub, &config).await;
        }
    }
}

type Feedback = Option<(&'static str, &'static str)>;

async fn execute(
    hub: &Hub,
    api: &mut ApiClient,
    config: &mut Config,
    action: Action,
) -> Result<Feedback, ApiError> {
    match action {
        Action::Login(name, password) => {
            let login = api
                .token(&Login {
                    username: &name,
                    password: &password,
                    remember: true,
                })
                .await?;
            let token = login
                .token
                .filter(|s| !s.is_empty())
                .ok_or(ApiError::InvalidToken)?;
            let saved = credentials::save_token(token.clone()).await.is_ok();
            config.auth_token = Some(token);
            hub.change(|v| {
                v.app.user = Some(login.data.clone());
                if !saved {
                    v.error(
                        "Вход выполнен, но сеанс не сохранён в хранилище.",
                        "Signed in, but the session could not be saved.",
                    );
                }
            });
        }
        Action::Register(username, email, password) => {
            let captcha = api.captcha_response().await?;
            api.submit_registration(&Registration {
                username: &username,
                email: &email,
                password: &password,
                captcha_response: &captcha,
            })
            .await?;
            return Ok(Some((
                "Аккаунт создан. Теперь войдите.",
                "Account created. You can now sign in.",
            )));
        }
        Action::ResetMail(email) => {
            let captcha = api.captcha_response().await?;
            api.reset_password(&email, &captcha).await?;
            return Ok(Some((
                "Проверьте почту и вставьте ссылку из письма.",
                "Check your email and paste the reset link.",
            )));
        }
        Action::ResetPassword(token, password) => {
            api.confirm_password(&password, &token).await?;
            return Ok(Some((
                "Пароль изменён. Войдите снова.",
                "Password reset. Sign in again.",
            )));
        }
        Action::Profile(name, email, password) => {
            let profile = api
                .update_profile(&ProfileUpdate {
                    username: &name,
                    email: &email,
                    current_password: &password,
                })
                .await?;
            hub.change(|v| v.app.user = Some(profile.data.clone()));
        }
        Action::Password(old, new) => {
            api.update_password(&old, &new).await?;
            return Ok(Some(("Пароль изменён.", "Password changed.")));
        }
        Action::Delete(password) => {
            api.delete_profile(&password).await?;
            sign_out(hub, config).await;
        }
        Action::Logout => {
            api.logout().await?;
            sign_out(hub, config).await;
        }
        Action::Stats => {
            if config.auth_token.is_some() {
                let stats = Arc::new(api.user_stats().await?.data);
                hub.change(|v| v.stats = Some(stats.clone()));
            }
        }
        Action::React(id, rate) => {
            if hub
                .view
                .load()
                .app
                .now_playing
                .as_ref()
                .is_some_and(|s| s.song.id == id)
            {
                let count = api.react(rate).await?;
                config.settings.user_reaction = UserReaction {
                    song_id: Some(id.clone()),
                    rate,
                };
                hub.change(|v| {
                    v.app.settings.user_reaction = config.settings.user_reaction.clone();
                    if let Some(track) = &mut v.app.now_playing
                        && track.song.id == id
                    {
                        track.reactions = count.reactions;
                    }
                });
            }
        }
        Action::Tracks(kind, page) => load_tracks(hub, api, kind, page).await?,
        Action::Add(id) => {
            api.add_favorite(&id).await?;
            hub.change(|v| {
                v.stats = None;
                v.export = None;
                v.tracks = None;
                v.info = None;
            });
            load_song(hub, api, &id).await?;
        }
        Action::Remove(id, page) => {
            api.delete_favorite(id).await?;
            hub.change(|v| {
                v.stats = None;
                v.export = None;
                v.info = None;
                v.tracks = None;
            });
            load_tracks(hub, api, List::Favorites, page).await?;
        }
        Action::Export => {
            let link = api.export_favorites().await?.link;
            if export_link(&link) {
                hub.change(|v| v.export = Some(Arc::from(link.as_str())));
            } else {
                hub.change(|v| v.error("Недопустимая ссылка", "Invalid download link"));
            }
        }
        Action::Song(id) => load_song(hub, api, &id).await?,
        Action::News(page) => {
            let news = Arc::new(api.news(page).await?);
            hub.change(|v| v.news = Some(news.clone()));
        }
        Action::Theme(theme) => config.settings.theme = theme.to_owned(),
        Action::Volume(volume) => config.settings.volume = volume,
        Action::Quality(low) => config.settings.low_quality = low,
        Action::Hls(hls) => config.settings.use_hls = hls,
        Action::Language(lang) => config.settings.language = lang.code().into(),
        #[cfg(windows)]
        Action::Tray(enabled) => config.settings.minimize_to_tray = enabled,
        #[cfg(windows)]
        Action::Startup(enabled) => set_startup(hub, enabled).await,
        Action::ResetSettings => {
            config.settings = Settings::default();
            #[cfg(windows)]
            if hub.view.load().startup {
                set_startup(hub, false).await;
            }
        }
        Action::Open(link) => {
            if !matches!(
                tokio::task::spawn_blocking(move || open::that(link)).await,
                Ok(Ok(()))
            ) {
                hub.change(|v| v.error("Не удалось открыть ссылку", "Could not open link"));
            }
        }
        Action::ClearMessage | Action::Timer(_) => unreachable!("handled locally"),
    }
    Ok(None)
}

async fn load_song(hub: &Hub, api: &ApiClient, id: &str) -> Result<(), ApiError> {
    let info = Arc::new(api.song(id).await?);
    hub.change(|v| v.info = Some(info.clone()));
    Ok(())
}

async fn load_tracks(hub: &Hub, api: &ApiClient, kind: List, page: u32) -> Result<(), ApiError> {
    let tracks = Arc::new(Tracks::load(api, kind, page).await?);
    hub.change(|v| v.tracks = Some(tracks.clone()));
    Ok(())
}

fn export_link(link: &str) -> bool {
    url::Url::parse(link).is_ok_and(|url| {
        url.scheme() == "https"
            && url.username().is_empty()
            && url.password().is_none()
            && url.port().is_none()
            && url.as_str() == link
            && url
                .host_str()
                .is_some_and(|h| h == "plaza.one" || h.ends_with(".plaza.one"))
    })
}

#[cfg(windows)]
async fn set_startup(hub: &Hub, value: bool) {
    match tokio::task::spawn_blocking(move || crate::platform::startup::set(value)).await {
        Ok(Ok(())) => hub.change(|v| v.startup = value),
        _ => hub.change(|v| {
            v.error(
                "Не удалось изменить автозапуск",
                "Cannot update startup settings",
            )
        }),
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn only_station_export_urls_can_reach_the_system_opener() {
        assert!(super::export_link(
            "https://api.plaza.one/export/list.csv?token=sample"
        ));
        for link in [
            "file:///tmp/list",
            "https://fakeplaza.one/export",
            "https://user@plaza.one/export",
            "http://plaza.one/export",
        ] {
            assert!(!super::export_link(link));
        }
    }
}
