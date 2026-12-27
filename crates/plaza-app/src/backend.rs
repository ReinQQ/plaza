//! Background jobs publish immutable views. The UI never waits on the network.
mod session;
use crate::locale::Lang;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use arc_swap::ArcSwap;
use eframe::egui;
use plaza_core::{
    api::{
        ApiClient, ApiError, News, Page, RatingsRange, Reaction, Song, SongDetails, Status,
        UserStats,
    },
    artwork::{Artwork, ArtworkCache},
    audio::{AudioEngine, Command, Source},
    config::{Config, UserReaction},
    state::Snapshot,
};
use tokio::{
    sync::mpsc,
    task::JoinHandle,
    time::{MissedTickBehavior, interval},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum List {
    History,
    Favorites,
    Ratings(RatingsRange),
}

pub struct Row {
    pub song: Song,
    pub detail: String,
    pub favorite: Option<u64>,
}

pub fn date(time: i64, format: &str) -> String {
    chrono::DateTime::from_timestamp(time, 0)
        .map(|d| d.with_timezone(&chrono::Local).format(format).to_string())
        .unwrap_or_default()
}

pub struct Tracks {
    pub range: String,
    pub kind: List,
    pub page: u32,
    pub pages: u32,
    pub rows: Vec<Row>,
}

impl Tracks {
    async fn load(api: &ApiClient, kind: List, page: u32) -> Result<Self, ApiError> {
        let mut period = String::new();
        let (meta, rows) = match kind {
            List::History => {
                let history = api.history(page).await?;
                let d = history.date_range;
                period = format!(
                    "{} – {}",
                    date(d.from_date, "%d.%m %H:%M"),
                    date(d.to_date, "%d.%m %H:%M")
                );
                (
                    history.meta,
                    history
                        .data
                        .into_iter()
                        .map(|p| Row {
                            song: p.song,
                            detail: date(p.played_at, "%H:%M:%S"),
                            favorite: None,
                        })
                        .collect(),
                )
            }
            List::Favorites => {
                let list = api.favorites(page).await?;
                (
                    list.meta,
                    list.data
                        .into_iter()
                        .map(|f| Row {
                            song: f.song,
                            detail: date(f.created_at, "%d.%m.%y"),
                            favorite: Some(f.id),
                        })
                        .collect(),
                )
            }
            List::Ratings(range) => {
                let ratings = api.ratings(range, page).await?;
                let from = ratings.meta.from.unwrap_or(1);
                (
                    ratings.meta,
                    ratings
                        .data
                        .into_iter()
                        .enumerate()
                        .map(|(i, r)| Row {
                            song: r.song,
                            detail: format!("#{}  ♥ {}", from + i as u64, r.likes),
                            favorite: None,
                        })
                        .collect(),
                )
            }
        };
        Ok(Self {
            range: period,
            kind,
            page: meta.current_page,
            pages: meta.last_page,
            rows,
        })
    }
}

#[derive(Clone, Default)]
pub struct View {
    pub app: Snapshot,
    pub cover: Option<Arc<Artwork>>,
    pub offline: bool,
    pub tracks: Option<Arc<Tracks>>,
    pub loading: bool,
    pub busy: bool,
    pub message: Option<(&'static str, bool)>,
    pub stats: Option<Arc<UserStats>>,
    pub info: Option<Arc<SongDetails>>,
    pub news: Option<Arc<Page<News>>>,
    pub export: Option<Arc<str>>,
    pub deadline: Option<std::time::Instant>,
    pub completed: u64,
    #[cfg(windows)]
    pub startup: bool,
}

impl View {
    pub fn lang(&self) -> Lang {
        Lang::from_code(&self.app.settings.language)
    }
    fn error(&mut self, ru: &'static str, en: &'static str) {
        self.message = Some((self.lang().text(ru, en), true));
    }
    fn status(&mut self, status: &Status) {
        if self.app.now_playing.as_ref().is_none_or(|old| {
            old.song.id != status.song.id || old.song.artwork_src != status.song.artwork_src
        }) {
            self.cover = None;
        }
        self.app.now_playing = Some(status.clone());
        self.offline = false;
    }
}

#[derive(Clone)]
struct Hub {
    view: Arc<ArcSwap<View>>,
    visible: Arc<AtomicBool>,
    ctx: egui::Context,
}

impl Hub {
    fn repaint(&self) {
        #[cfg(windows)]
        crate::platform::notify();
        if self.visible.load(Ordering::Relaxed) {
            self.ctx.request_repaint();
        }
    }

    // Only pure changes are allowed here. A simultaneous track or account
    // update may cause ArcSwap to retry the closure on a newer generation.
    fn change(&self, edit: impl Fn(&mut View)) {
        self.view.rcu(|old| {
            let mut next = View::clone(old);
            edit(&mut next);
            Arc::new(next)
        });
        self.repaint();
    }
}

async fn radio(hub: Hub, api: ApiClient, mut cache: ArtworkCache) {
    let mut timer = interval(Duration::from_secs(5));
    timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        timer.tick().await;
        let Ok(status) = api.status().await else {
            if !hub.view.load().offline {
                hub.change(|v| v.offline = true);
            }
            continue;
        };
        hub.change(|v| v.status(&status));
        if hub.view.load().cover.is_some() {
            continue;
        }
        let song = &status.song;
        if let Some(url) = song
            .artwork_src
            .as_deref()
            .or(song.artwork_sm_src.as_deref())
            && let Ok(image) = cache.get(url).await
        {
            hub.change(|v| v.cover = Some(image.clone()));
        }
    }
}

pub enum Action {
    Tracks(List, u32),
    Login(String, String),
    Register(String, String, String),
    ResetMail(String),
    ResetPassword(String, String),
    Profile(String, String, String),
    Password(String, String),
    Delete(String),
    Stats,
    Song(String),
    News(u32),
    Add(String),
    Remove(u64, u32),
    Export,
    Language(Lang),
    ResetSettings,
    Open(String),
    Timer(Option<u32>),
    #[cfg(windows)]
    Tray(bool),
    #[cfg(windows)]
    Startup(bool),
    Logout,
    React(String, Reaction),
    Theme(&'static str),
    Volume(u8),
    Quality(bool),
    Hls(bool),
    ClearMessage,
}

pub struct Backend {
    pub audio: AudioEngine,
    hub: Hub,
    tx: mpsc::Sender<Action>,
    session: JoinHandle<()>,
    events: JoinHandle<()>,
    timer: JoinHandle<()>,
    minutes: tokio::sync::watch::Sender<Option<u32>>,
    radio: JoinHandle<()>,
}

impl Backend {
    #[cfg(test)]
    pub fn isolated(ctx: &egui::Context) -> (Self, mpsc::Receiver<Action>) {
        let (tx, rx) = mpsc::channel(32);
        let hub = Hub {
            ctx: ctx.clone(),
            visible: Arc::new(AtomicBool::new(true)),
            view: Arc::new(ArcSwap::from_pointee(View::default())),
        };
        (
            Self {
                audio: AudioEngine::new().unwrap(),
                hub,
                tx,
                session: tokio::spawn(async {}),
                events: tokio::spawn(async {}),
                timer: tokio::spawn(async {}),
                minutes: tokio::sync::watch::channel(None).0,
                radio: tokio::spawn(async {}),
            },
            rx,
        )
    }

    pub fn spawn(
        ctx: &egui::Context,
        mut config: Config,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut api = ApiClient::new()?;
        if api.set_bearer_token(config.auth_token.as_deref()).is_err() {
            config.auth_token = None;
            tokio::spawn(async {
                let _ = plaza_core::credentials::delete_token().await;
            });
        }
        let audio = AudioEngine::from_settings(&config.settings)?;
        let mut changes = audio.changes();
        let initial = View {
            app: Snapshot {
                settings: config.settings.clone(),
                ..Snapshot::default()
            },
            ..View::default()
        };
        let hub = Hub {
            ctx: ctx.clone(),
            visible: Arc::new(AtomicBool::new(true)),
            view: Arc::new(ArcSwap::from_pointee(initial)),
        };
        let radio = tokio::spawn(radio(hub.clone(), ApiClient::new()?, ArtworkCache::new()?));
        let (tx, rx) = mpsc::channel(32);
        let session = tokio::spawn(session::run(hub.clone(), api, config, rx));
        let events = hub.clone();
        let (minutes, mut receiver) = tokio::sync::watch::channel::<Option<u32>>(None);
        let remote = audio.remote();
        let updates = hub.clone();
        let timer = tokio::spawn(async move {
            while receiver.changed().await.is_ok() {
                let value = *receiver.borrow_and_update();
                let deadline = value
                    .map(|m| std::time::Instant::now() + Duration::from_secs(u64::from(m) * 60));
                updates.change(|v| v.deadline = deadline);
                if let Some(end) = deadline {
                    tokio::select! {
                        _=tokio::time::sleep_until(end.into())=>{
                            let result=remote.try_send(Command::Stop);
                            updates.change(|v|{
                                v.deadline=None;
                                if result.is_err(){v.error("Не удалось остановить эфир","Could not stop playback");}
                            });
                        }
                        changed=receiver.changed()=>{if changed.is_err(){break;} receiver.mark_changed();}
                    }
                }
            }
        });
        let events = tokio::spawn(async move {
            while changes.changed().await.is_ok() {
                events.repaint();
            }
        });
        Ok(Self {
            audio,
            hub,
            tx,
            session,
            events,
            timer,
            minutes,
            radio,
        })
    }

    #[cfg(any(windows, test))]
    pub fn shared_view(&self) -> Arc<ArcSwap<View>> {
        self.hub.view.clone()
    }
    pub fn error(&self, ru: &'static str, en: &'static str) {
        self.hub.change(|v| v.error(ru, en));
    }

    pub fn snapshot(&self) -> Arc<View> {
        self.hub.view.load_full()
    }
    pub fn visible(&self, visible: bool) {
        self.hub.visible.store(visible, Ordering::Relaxed);
    }
    pub fn send(&self, action: Action) {
        match action {
            Action::ClearMessage => {
                self.hub.change(|v| v.message = None);
                return;
            }
            Action::Timer(minutes) => {
                self.minutes.send_replace(minutes);
                return;
            }
            _ => {}
        }
        if self.tx.try_send(action).is_err() {
            self.hub.change(|v| {
                v.error(
                    "Очередь занята. Повторите позже.",
                    "Queue full. Try again later.",
                )
            });
        }
    }

    pub fn command(&self, command: Command) {
        if self.audio.try_send(command).is_err() {
            self.hub
                .change(|v| v.error("Команда плеера не выполнена", "Player command failed"));
            return;
        }
        match command {
            Command::SetLowQuality(low) => self.send(Action::Quality(low)),
            Command::SetSource(source) => self.send(Action::Hls(source == Source::Hls)),
            _ => {}
        }
    }

    pub async fn shutdown(mut self) {
        self.timer.abort();
        let _ = self.timer.await;
        self.radio.abort();
        drop(self.tx);
        let _ = self.audio.shutdown().await;
        let _ = self.radio.await;
        let _ = self.events.await;
        if tokio::time::timeout(Duration::from_secs(3), &mut self.session)
            .await
            .is_err()
        {
            self.session.abort();
            let _ = self.session.await;
        }
    }
}
