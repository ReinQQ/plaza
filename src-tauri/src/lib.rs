mod api_proxy;
mod smtc;
mod state;
mod tray;

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, State, WindowEvent};

use crate::api_proxy::api_request;
use crate::state::{AppState, MediaSyncPayload};
use crate::tray::{restore_and_focus_window, shutdown_and_exit};

#[tauri::command]
fn update_media_state(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: MediaSyncPayload,
) -> Result<(), String> {
    state.is_playing.store(payload.is_playing, Ordering::Relaxed);
    state.tray.update(&payload);
    smtc::update(&app, payload);
    Ok(())
}

#[tauri::command]
fn minimize_to_tray(app: AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.hide().map_err(|e| format!("Failed to hide window: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn exit_app(app: AppHandle) {
    shutdown_and_exit(&app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            restore_and_focus_window(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle();
            let tray_state = tray::init(handle)?;
            let http_client = reqwest::Client::builder()
                .timeout(Duration::from_secs(15))
                .user_agent("NightwavePlazaDesktop/1.0")
                .build()?;

            app.manage(AppState {
                is_exiting: AtomicBool::new(false),
                is_playing: AtomicBool::new(false),
                tray: tray_state,
                http_client,
            });

            if let Err(err) = smtc::init(handle) {
                eprintln!("SMTC initialization skipped: {err}");
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                let exiting = app
                    .try_state::<AppState>()
                    .is_some_and(|s| s.is_exiting.load(Ordering::SeqCst));
                if !exiting {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            update_media_state,
            api_request,
            minimize_to_tray,
            exit_app
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("Failed to run Nightwave Plaza desktop client: {err}");
    }
}

#[cfg(test)]
mod tests {
    use crate::api_proxy::build_api_url;
    use crate::state::{format_track_label, truncate_chars};

    #[test]
    fn test_format_track_label() {
        assert_eq!(format_track_label("", ""), "Nightwave Plaza");
        assert_eq!(
            format_track_label("vcr-classique", "web 1.0"),
            "vcr-classique — web 1.0"
        );
        assert_eq!(format_track_label("", "web 1.0"), "web 1.0");
        assert_eq!(format_track_label("vcr-classique", ""), "vcr-classique");
    }

    #[test]
    fn test_truncate_chars_utf8_safe() {
        assert_eq!(truncate_chars("Привет мир", 20), "Привет мир");
        assert_eq!(truncate_chars("Привет мир!", 7), "Привет…");
        assert_eq!(truncate_chars("abc", 0), "");
    }

    #[test]
    fn test_build_api_url_validation() {
        assert_eq!(
            build_api_url("/v2/status").as_deref(),
            Ok("https://api.plaza.one/v2/status")
        );
        assert_eq!(
            build_api_url("v2/history").as_deref(),
            Ok("https://api.plaza.one/v2/history")
        );
        assert!(build_api_url("https://evil.example/steal").is_err());
        assert!(build_api_url("../secret").is_err());
        assert!(build_api_url("").is_err());
    }
}
