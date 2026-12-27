#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod backend;
mod locale;
#[cfg(windows)]
mod platform;
mod ui;

use eframe::egui;
use plaza_core::config::Config;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    let Some(_instance) = platform::Instance::acquire()? else {
        return Ok(());
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let config = runtime.block_on(Config::load())?;
    let _runtime = runtime.enter();
    let mut options = eframe::NativeOptions {
        viewport: ui::viewport("Nightwave Plaza", [454., 222.]).with_icon(assets::icon()?),
        renderer: eframe::Renderer::Wgpu,
        centered: true,
        persist_window: false,
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup {
        setup.power_preference = wgpu::PowerPreference::LowPower;
    }
    let result = eframe::run_native(
        "Nightwave Plaza",
        options,
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            ctx.set_visuals(egui::Visuals::light());
            ctx.style_mut(|s| s.animation_time = 0.);
            ctx.options_mut(|o| o.zoom_with_keyboard = false);
            assets::fonts(ctx);
            let assets = assets::Assets::load(ctx)?;
            let backend = backend::Backend::spawn(ctx, config)?;
            #[cfg(windows)]
            platform::init(cc, &backend)?;
            Ok(Box::new(ui::Player::new(backend, assets)))
        }),
    );
    #[cfg(windows)]
    platform::shutdown();
    drop(_runtime);
    runtime.shutdown_timeout(std::time::Duration::from_secs(3));
    result?;
    Ok(())
}
