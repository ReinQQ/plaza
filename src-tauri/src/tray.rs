use std::sync::atomic::Ordering;

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

use crate::smtc;
use crate::state::{AppState, MediaSyncPayload, format_track_label, truncate_chars};

const MENU_TRACK_INFO_ID: &str = "track_info";
const MENU_PLAY_PAUSE_ID: &str = "play_pause";
const MENU_OPEN_WINDOW_ID: &str = "open_window";
const MENU_QUIT_ID: &str = "quit";

pub struct TrayState {
    track_item: MenuItem<Wry>,
    play_pause_item: MenuItem<Wry>,
    tray_icon: TrayIcon<Wry>,
}

impl TrayState {
    pub fn update(&self, payload: &MediaSyncPayload) {
        let track_label = format_track_label(&payload.artist, &payload.title);
        let menu_text = format!("♪ {}", truncate_chars(&track_label, 48));
        let _ = self.track_item.set_text(menu_text);

        let play_label = if payload.is_playing { "Pause" } else { "Play" };
        let _ = self.play_pause_item.set_text(play_label);

        let tooltip = if track_label == "Nightwave Plaza" {
            "Nightwave Plaza".to_string()
        } else {
            format!("Nightwave Plaza — {}", truncate_chars(&track_label, 80))
        };
        let _ = self.tray_icon.set_tooltip(Some(&tooltip));
    }
}

pub fn init(app: &AppHandle) -> tauri::Result<TrayState> {
    let track_item =
        MenuItem::with_id(app, MENU_TRACK_INFO_ID, "Nightwave Plaza", false, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let play_pause_item =
        MenuItem::with_id(app, MENU_PLAY_PAUSE_ID, "Play", true, None::<&str>)?;
    let open_item =
        MenuItem::with_id(app, MENU_OPEN_WINDOW_ID, "Открыть окно", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT_ID, "Выход", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &track_item,
            &sep1,
            &play_pause_item,
            &open_item,
            &sep2,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("nightwave-plaza-tray")
        .menu(&menu)
        .tooltip("Nightwave Plaza")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            MENU_PLAY_PAUSE_ID => {
                let _ = app.emit("media:command", "toggle");
            }
            MENU_OPEN_WINDOW_ID => {
                restore_and_focus_window(app);
            }
            MENU_QUIT_ID => {
                shutdown_and_exit(app);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_window_visibility(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let tray_icon = builder.build(app)?;

    Ok(TrayState {
        track_item,
        play_pause_item,
        tray_icon,
    })
}

pub fn restore_and_focus_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn toggle_window_visibility(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let is_visible = window.is_visible().unwrap_or(false);
        let is_minimized = window.is_minimized().unwrap_or(false);

        if is_visible && !is_minimized {
            let _ = window.hide();
        } else {
            restore_and_focus_window(app);
        }
    }
}

pub fn shutdown_and_exit(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.is_exiting.store(true, Ordering::SeqCst);
    }
    smtc::shutdown(app);
    app.exit(0);
}
