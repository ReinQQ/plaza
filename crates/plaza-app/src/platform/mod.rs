mod instance;
mod smtc;
pub mod startup;
#[cfg(test)]
mod tests;
mod tray;

use crate::{
    backend::{Backend, View},
    locale::Lang,
};
use arc_swap::ArcSwap;
pub use instance::Instance;
use plaza_core::audio::{AudioRemote, Command};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    ptr,
    sync::{
        Arc,
        atomic::{AtomicPtr, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const MESSAGE: u32 = WM_APP + 0x451;
const SYNC: usize = 1;
const SHOW: usize = 2;
const VISIBILITY: usize = 3;
const PLAY: usize = 4;
const QUIT: usize = 5;
const MINIMIZE: usize = 6;

static ROOT: AtomicPtr<std::ffi::c_void> = AtomicPtr::new(ptr::null_mut());
thread_local! { static DESKTOP:RefCell<Option<Desktop>>=const{RefCell::new(None)}; }

// Tray and COM objects stay on the window thread. Workers only enqueue
// notifications, including when egui is suspended by minimization.
struct Desktop {
    tray: tray::Tray,
    smtc: Option<smtc::Smtc>,
    view: Arc<ArcSwap<View>>,
    audio: AudioRemote,
    ctx: eframe::egui::Context,
}

fn post(hwnd: HWND, cmd: usize) {
    if !hwnd.is_null() {
        // SAFETY: PostMessage validates HWND. No pointers in the message payload.
        unsafe {
            PostMessageW(hwnd, MESSAGE, cmd, 0);
        }
    }
}
fn dispatch(cmd: usize) {
    post(ROOT.load(Ordering::Acquire), cmd);
}
pub fn notify() {
    dispatch(SYNC);
}

pub fn init(
    cc: &eframe::CreationContext<'_>,
    backend: &Backend,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let RawWindowHandle::Win32(window) = cc.window_handle()?.as_raw() else {
        return Err("Missing Win32 handle".into());
    };
    let hwnd = window.hwnd.get() as HWND;
    let audio = backend.audio.remote();
    let tray = tray::Tray::new()?;
    let smtc = match smtc::Smtc::new(hwnd, audio.clone()) {
        Ok(s) => Some(s),
        Err(_) => {
            backend.error("Медиаклавиши недоступны", "Media controls unavailable");
            None
        }
    };
    // SAFETY: called by eframe on the owning thread before entering its event loop.
    unsafe {
        if SetWindowSubclass(hwnd, Some(subclass), 1, 0) == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        if SetPropW(hwnd, instance::MARKER, hwnd) == 0 {
            let error = std::io::Error::last_os_error();
            RemoveWindowSubclass(hwnd, Some(subclass), 1);
            return Err(error.into());
        }
    }
    DESKTOP.with(|d| {
        d.replace(Some(Desktop {
            tray,
            smtc,
            view: backend.shared_view(),
            audio,
            ctx: cc.egui_ctx.clone(),
        }))
    });
    ROOT.store(hwnd, Ordering::Release);
    notify();
    Ok(())
}

pub fn shutdown() {
    let hwnd = ROOT.swap(ptr::null_mut(), Ordering::AcqRel);
    if !hwnd.is_null() {
        // SAFETY: remove precisely the property and callback registered above.
        unsafe {
            RemovePropW(hwnd, instance::MARKER);
            RemoveWindowSubclass(hwnd, Some(subclass), 1);
        }
        DESKTOP.with(|d| d.take());
    }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    _id: usize,
    _data: usize,
) -> isize {
    if msg == MESSAGE {
        DESKTOP.with(|d| {
            if let Ok(mut slot) = d.try_borrow_mut()
                && let Some(desktop) = slot.as_mut()
            {
                desktop.handle(hwnd, wp);
            }
        });
        return 0;
    }
    if msg == WM_SIZE {
        post(
            hwnd,
            if wp == SIZE_MINIMIZED as usize {
                MINIMIZE
            } else {
                SYNC
            },
        );
    }
    // SAFETY: forward original arguments along this window's subclass chain.
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

impl Desktop {
    fn handle(&mut self, hwnd: HWND, cmd: usize) {
        let view = self.view.load_full();
        let settings = &view.app.settings;
        // SAFETY: all window operations execute inside the root HWND callback.
        unsafe {
            let visible = || IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0;
            match cmd {
                MINIMIZE if settings.minimize_to_tray && IsIconic(hwnd) != 0 => {
                    ShowWindow(hwnd, SW_HIDE);
                }
                VISIBILITY if visible() => {
                    ShowWindow(hwnd, SW_MINIMIZE);
                    ShowWindow(hwnd, SW_HIDE);
                }
                SHOW | VISIBILITY | QUIT => {
                    ShowWindow(hwnd, SW_RESTORE);
                    SetForegroundWindow(hwnd);
                    self.ctx.request_repaint();
                    if cmd == QUIT {
                        PostMessageW(hwnd, WM_CLOSE, 0, 0);
                    }
                }
                PLAY => {
                    let _ = self.audio.try_send(Command::Toggle);
                }
                _ => {}
            }
            let audio = self.audio.snapshot();
            let status = view.app.now_playing.as_ref();
            let track = status
                .map(|s| format!("{} — {}", s.song.artist, s.song.title))
                .unwrap_or_else(|| "Nightwave Plaza".into());
            self.tray.sync(
                Lang::from_code(&settings.language),
                visible(),
                audio.active(),
                track,
            );
            if let Some(smtc) = &mut self.smtc {
                smtc.sync(status, &audio);
            }
        }
    }
}
