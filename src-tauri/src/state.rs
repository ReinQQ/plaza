use std::sync::RwLock;
use std::sync::atomic::AtomicBool;

use serde::Deserialize;

use crate::tray::TrayState;

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaSyncPayload {
    pub song_id: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub artwork_url: String,
    pub length_secs: u64,
    pub position_secs: u64,
    pub is_playing: bool,
}

pub struct AppState {
    pub is_exiting: AtomicBool,
    pub is_playing: AtomicBool,
    pub tray: TrayState,
    pub http_client: reqwest::Client,
    pub xsrf_token: RwLock<Option<String>>,
}

pub fn format_track_label(artist: &str, title: &str) -> String {
    let artist = artist.trim();
    let title = title.trim();

    match (artist.is_empty(), title.is_empty()) {
        (true, true) => "Nightwave Plaza".to_string(),
        (true, false) => title.to_string(),
        (false, true) => artist.to_string(),
        (false, false) => format!("{artist} — {title}"),
    }
}

pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }

    let count = input.chars().count();
    if count <= max_chars {
        return input.to_string();
    }

    let mut truncated: String = input.chars().take(max_chars.saturating_sub(1)).collect();
    truncated.push('…');
    truncated
}
