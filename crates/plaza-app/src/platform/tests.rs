use super::*;
use crate::{assets, ui};
use std::time::Duration;
use winit::platform::windows::EventLoopBuilderExtWindows;

// Requires an interactive Windows desktop, Explorer, a GPU and SMTC. The test
// instance has its own mutex and marker. No credentials or startup writes.
#[test]
#[ignore = "Windows desktop integration"]
fn native_lifecycle() {
    for quit_from_tray in [true, false] {
        run_once(quit_from_tray);
    }
}
fn run_once(quit_from_tray: bool) {
    let instance = Instance::acquire().unwrap().expect("unique test instance");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let guard = runtime.enter();
    let options = eframe::NativeOptions {
        viewport: ui::viewport("Nightwave Plaza", [454., 222.])
            .with_taskbar(false)
            .with_active(false)
            .with_position([-3000., -3000.]),
        event_loop_builder: Some(Box::new(|builder| {
            builder.with_any_thread(true);
        })),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let driver = std::thread::spawn(move || {
        let remote: AudioRemote = rx.recv_timeout(Duration::from_secs(30)).unwrap();
        let hwnd = ROOT.load(Ordering::Acquire);
        let wait = || std::thread::sleep(Duration::from_millis(450));
        wait();
        dispatch(VISIBILITY);
        wait();
        // SAFETY: inspection only, on this test's own HWND.
        let hidden = unsafe { IsWindowVisible(hwnd) == 0 };
        // Exercise the real media command path while the UI is hidden.
        remote.try_send(Command::SetMuted(true)).unwrap();
        dispatch(PLAY);
        wait();
        let started = remote.snapshot().active();
        let duplicate = Instance::acquire().is_ok_and(|second| second.is_none());
        wait();
        let restored = unsafe { IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 };
        if quit_from_tray {
            dispatch(VISIBILITY);
            wait();
            dispatch(QUIT);
        } else {
            // SAFETY: ask only our own root window to close.
            unsafe {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
            }
        }
        (remote, hidden, duplicate, restored, started)
    });
    eframe::run_native(
        "Nightwave Plaza",
        options,
        Box::new(move |cc| {
            assets::fonts(&cc.egui_ctx);
            let assets = assets::Assets::load(&cc.egui_ctx)?;
            let backend = Backend::spawn(&cc.egui_ctx, Default::default())?;
            init(cc, &backend)?;
            assert!(DESKTOP.with(|d| d.borrow().as_ref().unwrap().smtc.is_some()));
            tx.send(backend.audio.remote()).unwrap();
            Ok(Box::new(ui::Player::new(backend, assets)))
        }),
    )
    .unwrap();
    let (remote, hidden, duplicate, restored, started) = driver.join().unwrap();
    assert!(started, "tray did not start audio");
    assert!(hidden, "hide from tray");
    assert!(duplicate, "second instance refused");
    assert!(restored, "activated existing HWND");
    assert!(ROOT.load(Ordering::Acquire).is_null());
    assert!(DESKTOP.with(|d| d.borrow().is_none()));
    assert!(
        remote.try_send(Command::Play).is_err(),
        "audio actor is still running"
    );
    drop(guard);
    runtime.shutdown_timeout(Duration::from_secs(3));
    drop(instance);
    assert!(Instance::acquire().unwrap().is_some());
}
