use super::*;
use egui::{Event, Modifiers, PointerButton, pos2};
use tokio::sync::mpsc;

struct Fixture {
    ctx: Context,
    assets: Assets,
    backend: Backend,
    commands: mpsc::Receiver<Action>,
}

impl Fixture {
    fn new() -> Self {
        let ctx = Context::default();
        crate::assets::fonts(&ctx);
        let assets = Assets::load(&ctx).unwrap();
        let (backend, commands) = Backend::isolated(&ctx);
        Self {
            ctx,
            assets,
            backend,
            commands,
        }
    }

    fn click(&self, x: f32, y: f32, mut draw: impl FnMut(&FrameData<'_>, &mut Ui)) {
        let pos = pos2(x, y);
        for pressed in [None, Some(true), Some(false)] {
            let mut input = egui::RawInput {
                screen_rect: Some(rect(0., 0., 480., 490.)),
                events: vec![Event::PointerMoved(pos)],
                ..Default::default()
            };
            if let Some(pressed) = pressed {
                input.events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                });
            }
            let _ = self.ctx.run(input, |ctx| {
                let view = self.backend.snapshot();
                let audio = self.backend.audio.snapshot();
                let frame = FrameData {
                    backend: &self.backend,
                    assets: &self.assets,
                    view: &view,
                    audio: &audio,
                    t: THEMES[0],
                };
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE)
                    .show(ctx, |ui| draw(&frame, ui));
            });
        }
    }
}

#[tokio::test]
async fn menu_opens_each_dialog_and_requests_lists() {
    let mut f = Fixture::new();
    for (x, expected) in [(42., 0), (120., 1), (209., 2), (292., 3), (385., 4)] {
        let mut selected = None;
        f.click(x, 38., |frame, ui| {
            if let Some(dialog) = frame.navigation(ui) {
                selected = Some(dialog);
            }
        });
        let kind = match selected.expect("menu click") {
            Dialog::Tracks {
                kind: List::History,
                ..
            } => 0,
            Dialog::Tracks {
                kind: List::Ratings(_),
                ..
            } => 1,
            Dialog::Account(_) => 2,
            Dialog::Settings => 3,
            Dialog::About => 4,
            _ => panic!("unexpected dialog"),
        };
        assert_eq!(kind, expected);
        let action = f.commands.try_recv();
        if kind < 2 {
            assert!(matches!(action, Ok(Action::Tracks(_, 1))));
        } else {
            assert!(action.is_err());
        }
    }
    f.backend.shutdown().await;
}

#[tokio::test]
async fn mute_and_volume_reach_the_audio_engine() {
    let mut f = Fixture::new();
    let mut drag = None;
    let mut changes = f.backend.audio.changes();
    f.click(337., 162., |frame, ui| {
        frame.controls(ui, &mut drag);
    });
    tokio::time::timeout(Duration::from_secs(2), changes.changed())
        .await
        .unwrap()
        .unwrap();
    assert!(f.backend.audio.snapshot().muted);
    f.click(397., 163., |frame, ui| {
        frame.controls(ui, &mut drag);
    });
    tokio::time::timeout(Duration::from_secs(2), changes.changed())
        .await
        .unwrap()
        .unwrap();
    let current = f.backend.audio.snapshot();
    assert!((0.47..0.53).contains(&current.volume));
    assert!(matches!(f.commands.try_recv(), Ok(Action::Volume(48..=52))));
    f.backend.shutdown().await;
}

#[tokio::test]
async fn captions_and_theme_switch() {
    let mut f = Fixture::new();
    f.click(39., 92., |frame, ui| {
        frame.settings(ui);
    });
    assert!(matches!(f.commands.try_recv(), Ok(Action::Theme("desert"))));
    for t in THEMES {
        assert_eq!(palette(t.id).id, t.id);
        assert_ne!(t.face, t.text);
    }
    f.backend.shutdown().await;
}

#[tokio::test]
async fn account_forms_validate_locally() {
    let mut f = Fixture::new();
    let mut form = forms::Form::default();
    let mut caption = "";
    for (x, y, expected) in [
        (115., 155., "Register"),
        (313., 217., "Register"),
        (105., 216., "Sign in"),
        (330., 157., "Reset password"),
        (214., 129., "New password"),
    ] {
        f.click(x, y, |frame, ui| {
            form.draw(ui, frame);
            caption = form.caption(frame);
        });
        assert_eq!(caption, expected);
        if x == 313. {
            assert!(matches!(f.backend.snapshot().message, Some((_, true))));
            f.backend.send(Action::ClearMessage);
        }
    }
    assert!(f.commands.try_recv().is_err());
    f.backend.shutdown().await;
}

#[tokio::test]
async fn settings_send_commands_and_leave_old_views_unchanged() {
    let mut f = Fixture::new();
    let previous = f.backend.snapshot();
    f.click(220., 267., |frame, ui| {
        frame.settings(ui);
    });
    assert!(matches!(
        f.commands.try_recv(),
        Ok(Action::Language(crate::locale::Lang::Ru))
    ));
    #[cfg(windows)]
    {
        f.click(71., 303., |frame, ui| {
            frame.settings(ui);
        });
        assert!(matches!(f.commands.try_recv(), Ok(Action::Tray(false))));
        f.click(264., 303., |frame, ui| {
            frame.settings(ui);
        });
        assert!(matches!(f.commands.try_recv(), Ok(Action::Startup(true))));
    }
    f.backend.error("Ошибка", "Error");
    assert_eq!(f.backend.snapshot().message, Some(("Error", true)));
    assert_eq!(previous.message, None);
    f.backend.shutdown().await;
}

#[tokio::test]
async fn favorites_remove_by_favorite_id_and_ratings_reset_page() {
    use crate::backend::{Row, Tracks};
    let mut f = Fixture::new();
    let mut kind = List::Favorites;
    let mut page = 2;
    let song = plaza_core::api::Song {
        id: "track".into(),
        artist: "Band".into(),
        title: "Track".into(),
        album: None,
        artwork_src: None,
        artwork_sm_src: None,
        preview_src: None,
        length: 23,
    };
    let tracks = Tracks {
        kind,
        page,
        pages: 2,
        range: String::new(),
        rows: vec![Row {
            song,
            detail: "".into(),
            favorite: Some(71),
        }],
    };
    f.backend.shared_view().store(Arc::new(View {
        tracks: Some(Arc::new(tracks)),
        ..Default::default()
    }));
    f.click(438., 94., |frame, ui| {
        frame.list(ui, &mut kind, &mut page);
    });
    assert!(matches!(f.commands.try_recv(), Ok(Action::Remove(71, 1))));
    kind = List::Ratings(RatingsRange::Overtime);
    page = 3;
    f.click(160., 43., |frame, ui| {
        frame.list(ui, &mut kind, &mut page);
    });
    assert!(matches!(
        f.commands.try_recv(),
        Ok(Action::Tracks(List::Ratings(RatingsRange::Monthly), 1))
    ));
    f.backend.shutdown().await;
}
#[tokio::test]
async fn escape_closes_the_active_dialog_and_login_focus_accepts_input() {
    let f = Fixture::new();
    let mut dialog = Dialog::account();
    let mut focus = true;
    let mut closed = false;
    for escape in [false, true] {
        let mut input = egui::RawInput {
            screen_rect: Some(rect(0., 0., 432., 302.)),
            ..Default::default()
        };
        if escape {
            input.events.push(Event::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            });
        }
        let _ = f.ctx.run(input, |ctx| {
            let view = f.backend.snapshot();
            let audio = f.backend.audio.snapshot();
            let frame = FrameData {
                backend: &f.backend,
                assets: &f.assets,
                view: &view,
                audio: &audio,
                t: THEMES[0],
            };
            closed = dialog.show(ctx, &frame, &mut focus);
        });
        assert_eq!(closed, escape);
        if !escape {
            assert!(f.ctx.wants_keyboard_input());
        }
    }
    f.backend.shutdown().await;
}
