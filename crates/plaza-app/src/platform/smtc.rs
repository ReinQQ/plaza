use std::time::{Duration, SystemTime, UNIX_EPOCH};

use plaza_core::{
    api::{Song, Status},
    audio::{AudioRemote, AudioSnapshot, Command, PlaybackState},
};
use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use windows_sys::Win32::Foundation::HWND;

pub(super) struct Smtc {
    controls: MediaControls,
    song: Option<Song>,
    last: Option<MediaPlayback>,
}

fn command(event: MediaControlEvent) -> Option<Command> {
    match event {
        MediaControlEvent::Play => Some(Command::Play),
        MediaControlEvent::Pause => Some(Command::Pause),
        MediaControlEvent::Toggle => Some(Command::Toggle),
        MediaControlEvent::Stop => Some(Command::Stop),
        _ => None,
    }
}

impl Smtc {
    pub fn new(hwnd: HWND, remote: AudioRemote) -> Result<Self, Box<dyn std::error::Error>> {
        let mut controls = MediaControls::new(PlatformConfig {
            dbus_name: "nightwave_plaza",
            display_name: "Nightwave Plaza",
            hwnd: Some(hwnd),
        })?;
        controls.attach(move |event| {
            if let Some(cmd) = command(event) {
                let _ = remote.try_send(cmd);
            }
        })?;
        Ok(Self {
            controls,
            song: None,
            last: None,
        })
    }

    pub fn sync(&mut self, status: Option<&Status>, audio: &AudioSnapshot) {
        if let Some(song) = status.map(|s| &s.song)
            && self.song.as_ref() != Some(song)
        {
            let cover = song
                .artwork_src
                .as_deref()
                .or(song.artwork_sm_src.as_deref())
                .filter(|url| {
                    url.starts_with("https://media.plaza.one/")
                        || url.starts_with("https://i.plaza.one/")
                });
            let metadata = MediaMetadata {
                title: Some(&song.title),
                artist: Some(&song.artist),
                album: Some(song.album.as_deref().unwrap_or_default()),
                cover_url: Some(cover.unwrap_or("https://i.plaza.one/artwork_dead.jpg")),
                duration: Some(Duration::from_secs(song.length.into())),
            };
            if self.controls.set_metadata(metadata).is_ok() {
                self.song = Some(song.clone());
                self.last = None;
            }
        }
        let progress = status.map(|s| {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            let position = s
                .position
                .saturating_add(now.saturating_sub(s.updated_at))
                .clamp(0, s.song.length.into());
            MediaPosition(Duration::from_secs(position as u64))
        });
        let playback = if audio.state == PlaybackState::Playing {
            MediaPlayback::Playing { progress }
        } else if audio.paused || audio.active() {
            MediaPlayback::Paused { progress }
        } else {
            MediaPlayback::Stopped
        };
        if self.last.as_ref() != Some(&playback)
            && self.controls.set_playback(playback.clone()).is_ok()
        {
            self.last = Some(playback);
        }
    }
}

impl Drop for Smtc {
    fn drop(&mut self) {
        let _ = self.controls.set_playback(MediaPlayback::Stopped);
        // MediaControls::drop detaches the WinRT handlers.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hardware_controls_match_audio_commands() {
        assert_eq!(command(MediaControlEvent::Play), Some(Command::Play));
        assert_eq!(command(MediaControlEvent::Pause), Some(Command::Pause));
        assert_eq!(command(MediaControlEvent::Stop), Some(Command::Stop));
        assert_eq!(command(MediaControlEvent::Next), None);
    }
}
