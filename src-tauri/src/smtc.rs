use std::cell::RefCell;
use std::time::Duration;

use souvlaki::{
    MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig,
};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::MediaSyncPayload;

#[derive(Default)]
struct SmtcInner {
    controls: Option<MediaControls>,
    last_song_id: String,
    last_artwork: String,
    has_metadata: bool,
}

thread_local! {
    static SMTC_STATE: RefCell<SmtcInner> = RefCell::new(SmtcInner::default());
}

pub fn init(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;
    let hwnd = window
        .hwnd()
        .map_err(|e| format!("Failed to get HWND: {e}"))?;

    let config = PlatformConfig {
        dbus_name: "nightwave_plaza",
        display_name: "Nightwave Plaza",
        hwnd: Some(hwnd.0),
    };

    let mut controls =
        MediaControls::new(config).map_err(|e| format!("Failed to create SMTC controls: {e}"))?;

    let app_handle = app.clone();
    controls
        .attach(move |event| {
            let cmd = match event {
                MediaControlEvent::Play => Some("play"),
                MediaControlEvent::Pause => Some("pause"),
                MediaControlEvent::Toggle => Some("toggle"),
                MediaControlEvent::Stop => Some("stop"),
                _ => None,
            };

            if let Some(command) = cmd {
                let _ = app_handle.emit("media:command", command);
            }
        })
        .map_err(|e| format!("Failed to attach SMTC handler: {e}"))?;

    let _ = controls.set_playback(MediaPlayback::Stopped);

    SMTC_STATE.with(|cell| {
        cell.borrow_mut().controls = Some(controls);
    });

    Ok(())
}

pub fn update(app: &AppHandle, payload: MediaSyncPayload) {
    let _ = app.run_on_main_thread(move || {
        SMTC_STATE.with(|cell| {
            let mut guard = cell.borrow_mut();
            let inner = &mut *guard;
            let Some(controls) = inner.controls.as_mut() else {
                return;
            };

            let metadata_changed = !payload.title.trim().is_empty()
                && (inner.last_song_id != payload.song_id
                    || inner.last_artwork != payload.artwork_url);

            if metadata_changed {
                let cover_url = (!payload.artwork_url.trim().is_empty())
                    .then_some(payload.artwork_url.trim());
                let duration = (payload.length_secs > 0)
                    .then(|| Duration::from_secs(payload.length_secs));
                let artist = (!payload.artist.trim().is_empty()).then_some(payload.artist.trim());
                let album = (!payload.album.trim().is_empty()).then_some(payload.album.trim());

                if controls
                    .set_metadata(MediaMetadata {
                        title: Some(payload.title.trim()),
                        artist,
                        album,
                        cover_url,
                        duration,
                    })
                    .is_ok()
                {
                    inner.last_song_id = payload.song_id.clone();
                    inner.last_artwork = payload.artwork_url.clone();
                    inner.has_metadata = true;
                }
            }

            let progress = Some(MediaPosition(Duration::from_secs(payload.position_secs)));
            let playback = if payload.is_playing {
                MediaPlayback::Playing { progress }
            } else if inner.has_metadata {
                MediaPlayback::Paused { progress }
            } else {
                MediaPlayback::Stopped
            };

            let _ = controls.set_playback(playback);
        });
    });
}

pub fn shutdown(app: &AppHandle) {
    let _ = app.run_on_main_thread(|| {
        SMTC_STATE.with(|cell| {
            let mut inner = cell.borrow_mut();
            if let Some(mut controls) = inner.controls.take() {
                let _ = controls.detach();
            }
        });
    });
}
