//! Native live radio. Create the engine inside a Tokio runtime with I/O and
//! timers enabled. A single actor owns state transitions and publishes whole
//! snapshots. Pause releases the live stream, so Play resumes at the live edge.
mod decode;
mod hls;
mod network;
mod output;
#[cfg(test)]
mod tests;

use std::{
    sync::{Arc, atomic::Ordering},
    time::Duration,
};

use arc_swap::ArcSwap;
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
    time::{Instant, interval, sleep},
};

use crate::config::Settings;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Shared = Arc<ArcSwap<AudioSnapshot>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    Hls,
    Mp3,
    /// The station has a single Ogg Opus rendition.
    Ogg,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Play,
    Toggle,
    Pause,
    Stop,
    /// Linear gain in the range 0.0..=1.0.
    SetVolume(f32),
    SetMuted(bool),
    SetLowQuality(bool),
    SetSource(Source),
    Shutdown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Buffering,
    Playing,
    Reconnecting,
    Error(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioSnapshot {
    pub state: PlaybackState,
    pub paused: bool,
    pub source: Source,
    pub volume: f32,
    pub muted: bool,
    pub low_quality: bool,
    pub last_error: Option<String>,
}

impl AudioSnapshot {
    fn gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume }
    }

    pub fn active(&self) -> bool {
        matches!(
            self.state,
            PlaybackState::Buffering | PlaybackState::Playing | PlaybackState::Reconnecting
        )
    }

    fn apply(&mut self, command: Command) -> Action {
        match command {
            Command::Toggle => {
                return self.apply(if self.active() {
                    Command::Pause
                } else {
                    Command::Play
                });
            }
            Command::Play if !self.active() => {
                self.paused = false;
                self.state = PlaybackState::Buffering;
                self.last_error = None;
                return Action::Restart;
            }
            Command::Pause | Command::Stop | Command::Shutdown => {
                self.paused = command == Command::Pause;
                self.state = PlaybackState::Stopped;
                self.last_error = None;
                return if command == Command::Shutdown {
                    Action::Exit
                } else {
                    Action::Idle
                };
            }
            Command::SetMuted(muted) => self.muted = muted,
            Command::SetSource(source) if self.source != source => {
                self.source = source;
                if self.active() {
                    self.state = PlaybackState::Buffering;
                    self.last_error = None;
                    return Action::Restart;
                }
            }
            Command::SetVolume(value) if value.is_finite() => self.volume = value.clamp(0., 1.),
            Command::SetLowQuality(low) if self.low_quality != low => {
                self.low_quality = low;
                if self.active() && self.source != Source::Ogg {
                    self.state = PlaybackState::Buffering;
                    self.last_error = None;
                    return Action::Restart;
                }
            }
            _ => {}
        }
        Action::Continue
    }
}

pub struct AudioEngine {
    commands: mpsc::Sender<Command>,
    shared: Shared,
    changed: watch::Receiver<()>,
    task: JoinHandle<()>,
}

/// A control handle for native event handlers. Only the engine owns shutdown.
#[derive(Clone)]
pub struct AudioRemote {
    commands: mpsc::Sender<Command>,
    shared: Shared,
}

impl AudioRemote {
    pub fn snapshot(&self) -> Arc<AudioSnapshot> {
        self.shared.load_full()
    }

    pub fn try_send(
        &self,
        command: Command,
    ) -> std::result::Result<(), mpsc::error::TrySendError<Command>> {
        self.commands.try_send(command)
    }
}

impl AudioEngine {
    pub fn remote(&self) -> AudioRemote {
        AudioRemote {
            commands: self.commands.clone(),
            shared: self.shared.clone(),
        }
    }

    pub fn new() -> reqwest::Result<Self> {
        Self::from_settings(&Settings::default())
    }

    pub fn from_settings(settings: &Settings) -> reqwest::Result<Self> {
        let source = if settings.use_hls {
            Source::Hls
        } else {
            Source::Mp3
        };
        Self::with_source(source, settings)
    }

    pub fn with_source(source: Source, settings: &Settings) -> reqwest::Result<Self> {
        let client = network::client()?;
        let initial = AudioSnapshot {
            paused: false,
            state: PlaybackState::Stopped,
            source,
            volume: f32::from(settings.volume.min(100)) / 100.,
            muted: false,
            low_quality: settings.low_quality,
            last_error: None,
        };
        let shared = Arc::new(ArcSwap::from_pointee(initial.clone()));
        let (commands, rx) = mpsc::channel(32);
        let (notify, changed) = watch::channel(());
        let actor = Actor {
            notify,
            client,
            rx,
            current: initial,
            shared: shared.clone(),
        };
        let task = tokio::spawn(actor.run());
        Ok(Self {
            changed,
            commands,
            shared,
            task,
        })
    }

    /// Retain the returned snapshot for one complete UI operation.
    pub fn snapshot(&self) -> Arc<AudioSnapshot> {
        self.shared.load_full()
    }

    /// Wake event-driven clients after publishing. Read the data via `snapshot`.
    pub fn changes(&self) -> watch::Receiver<()> {
        self.changed.clone()
    }

    pub fn try_send(
        &self,
        command: Command,
    ) -> std::result::Result<(), mpsc::error::TrySendError<Command>> {
        self.commands.try_send(command)
    }

    pub async fn send(
        &self,
        command: Command,
    ) -> std::result::Result<(), mpsc::error::SendError<Command>> {
        self.commands.send(command).await
    }

    /// Wait for both the network task and the audio device to shut down.
    pub async fn shutdown(self) -> std::result::Result<(), tokio::task::JoinError> {
        let _ = self.commands.send(Command::Shutdown).await;
        self.task.await
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Continue,
    Restart,
    Idle,
    Exit,
    Retry(String),
}

struct Actor {
    notify: watch::Sender<()>,
    client: reqwest::Client,
    rx: mpsc::Receiver<Command>,
    current: AudioSnapshot,
    shared: Shared,
}

fn backoff(failures: u32) -> Duration {
    Duration::from_secs((1u64 << failures.min(5)).min(30))
}

impl Actor {
    fn publish(&self) {
        self.shared.store(Arc::new(self.current.clone()));
        self.notify.send_replace(());
    }

    fn handle(&mut self, command: Option<Command>) -> Action {
        let action = self.current.apply(command.unwrap_or(Command::Shutdown));
        self.publish();
        action
    }

    async fn run(mut self) {
        let mut failures = 0;
        let mut action = Action::Idle;
        loop {
            action = match action {
                Action::Exit => return,
                Action::Idle | Action::Continue => {
                    let command = self.rx.recv().await;
                    self.handle(command)
                }
                Action::Restart => {
                    failures = 0;
                    self.attempt().await
                }
                Action::Retry(reason) => {
                    let delay = backoff(failures);
                    failures = failures.saturating_add(1);
                    self.current.state = PlaybackState::Reconnecting;
                    self.current.last_error = Some(reason);
                    self.publish();
                    let action = self.wait_to_retry(delay).await;
                    if action == Action::Continue {
                        self.current.state = PlaybackState::Buffering;
                        self.publish();
                        let result = self.attempt().await;
                        if self.current.state == PlaybackState::Playing {
                            failures = 0;
                        }
                        result
                    } else {
                        action
                    }
                }
            };
        }
    }

    async fn wait_to_retry(&mut self, delay: Duration) -> Action {
        let timer = sleep(delay);
        tokio::pin!(timer);
        loop {
            tokio::select! {
                _ = &mut timer => return Action::Continue,
                command = self.rx.recv() => {
                    let action = self.handle(command);
                    if action != Action::Continue { return action; }
                }
            }
        }
    }

    async fn attempt(&mut self) -> Action {
        let (cancel, stop) = watch::channel(());
        let (tx, chunks) = mpsc::channel(8);
        let activity = Arc::new(output::Activity::default());
        let loader = tokio::spawn(network::run(
            self.client.clone(),
            self.current.source,
            self.current.low_quality,
            tx,
            stop.clone(),
        ));
        let shared = self.shared.clone();
        let activity_out = activity.clone();
        let mut worker =
            tokio::task::spawn_blocking(move || decode::run(chunks, stop, shared, activity_out));

        let mut tick = interval(Duration::from_millis(100));
        let mut frames = 0;
        let mut last_output = Instant::now();
        let action = loop {
            tokio::select! {
                command = self.rx.recv() => {
                    let action = self.handle(command);
                    if action != Action::Continue { break action; }
                }
                result = &mut worker => {
                    drop(cancel);
                    let loader_result = loader.await;
                    let message = match (result,loader_result) {
                        (Err(e),_) | (_, Err(e)) => e.to_string(),
                        (_,Ok(Err(e))) | (Ok(Err(e)),_) => e.to_string(),
                        _ => "end of radio stream".to_owned(),
                    };
                    if activity.failed.load(Ordering::Relaxed) {
                        self.current.state = PlaybackState::Error(message);
                        self.publish();
                        return Action::Idle;
                    }
                    return Action::Retry(message);
                }
                _ = tick.tick() => {
                    if activity.failed.load(Ordering::Relaxed) {
                        self.current.state = PlaybackState::Error("audio output failed".to_owned());
                        self.publish();
                        break Action::Idle;
                    }
                    let played = activity.frames.load(Ordering::Relaxed);
                    if frames != played {
                        frames = played;
                        last_output = Instant::now();
                        if self.current.state != PlaybackState::Playing {
                            self.current.state = PlaybackState::Playing;
                            self.current.last_error = None;
                            self.publish();
                        }
                    } else if last_output.elapsed() >= Duration::from_secs(20) {
                        break Action::Retry("audio stream stalled".to_owned());
                    } else if self.current.state == PlaybackState::Playing && last_output.elapsed() >= Duration::from_millis(300) {
                        self.current.state = PlaybackState::Buffering;
                        self.publish();
                    }
                }
            }
        };
        // Finish the old generation before any restart can open another device.
        drop(cancel);
        let _ = loader.await;
        let _ = worker.await;
        action
    }
}
