use super::{PLAY, QUIT, SHOW, VISIBILITY, dispatch};
use crate::locale::Lang;
use std::sync::Arc;
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

pub(super) struct Tray {
    icon: TrayIcon,
    track: MenuItem,
    visibility: MenuItem,
    play: MenuItem,
    exit: MenuItem,
    last: Option<(Lang, bool, bool, String)>,
}

impl Tray {
    pub fn new() -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let data = crate::assets::icon()?;
        let icon = Icon::from_rgba(data.rgba, data.width, data.height)?;
        let track = MenuItem::new("Nightwave Plaza", false, None);
        let visibility = MenuItem::with_id("visibility", "Show", true, None);
        let play = MenuItem::with_id("play", "Play", true, None);
        let exit = MenuItem::with_id("exit", "Exit", true, None);
        let menu = Menu::with_items(&[
            &track,
            &PredefinedMenuItem::separator(),
            &visibility,
            &play,
            &PredefinedMenuItem::separator(),
            &exit,
        ])?;
        let icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_icon(icon)
            .with_menu_on_left_click(false)
            .with_tooltip("Nightwave Plaza")
            .build()?;
        TrayIconEvent::set_event_handler(Some(|ev| {
            if matches!(
                ev,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                }
            ) {
                dispatch(SHOW);
            }
        }));
        MenuEvent::set_event_handler(Some(Arc::new(|ev| match ev.id.as_ref() {
            "visibility" => dispatch(VISIBILITY),
            "play" => dispatch(PLAY),
            "exit" => dispatch(QUIT),
            _ => {}
        })));
        Ok(Self {
            icon,
            track,
            visibility,
            play,
            exit,
            last: None,
        })
    }

    pub fn sync(&mut self, lang: Lang, shown: bool, playing: bool, track: String) {
        let key = (lang, shown, playing, track);
        if self.last.as_ref() == Some(&key) {
            return;
        }
        self.visibility.set_text(if shown {
            lang.text("Скрыть", "Hide")
        } else {
            lang.text("Показать", "Show")
        });
        self.play.set_text(if playing {
            lang.text("Пауза", "Pause")
        } else {
            lang.text("Играть", "Play")
        });
        self.exit.set_text(lang.text("Выход", "Exit"));
        let mut units = 0;
        let tip: String = key
            .3
            .chars()
            .take_while(|c| {
                units += c.len_utf16();
                units <= 127
            })
            .collect();
        self.track.set_text(tip.replace('&', "&&"));
        let _ = self.icon.set_tooltip(Some(tip));
        self.last = Some(key);
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        MenuEvent::set_event_handler(None);
    }
}
