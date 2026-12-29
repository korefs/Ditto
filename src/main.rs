#![cfg_attr(windows, windows_subsystem = "windows")]
mod app;
mod aura;
mod design;
mod glass;
mod light;
mod page;
mod prefs;
#[cfg(feature = "teste")]
mod script;
mod strip;
mod waveform;

use ditado::win;
use eframe::egui;

const TITLE: &str = if cfg!(feature = "teste") { "Ditto" } else { ditado::profile::CURRENT.name() };

fn main() -> eframe::Result {
    if !cfg!(feature = "teste") && !win::only_instance(TITLE) {
        return Ok(());
    }
    let settings = win::data_dir().join("app.ron");
    #[cfg(windows)]
    win::bring_settings(&settings);
    let icon = eframe::icon_data::from_png_bytes(include_bytes!(concat!(env!("OUT_DIR"), "/icon.png"))).unwrap_or_default();
    let window = egui::ViewportBuilder::default();
    // um teste roda fora da tela e não rouba o teclado de quem está usando o PC
    #[cfg(feature = "teste")]
    let window = window.with_active(false).with_position([-4000.0, 100.0]).with_taskbar(false);
    let options = eframe::NativeOptions {
        viewport: window
            .with_title(TITLE)
            .with_app_id(win::ID)
            .with_icon(icon)
            .with_inner_size(win::SIZE)
            .with_min_inner_size(win::LEAST)
            .with_decorations(false),
        persistence_path: Some(settings),
        centered: !cfg!(feature = "teste"),
        // esperar o monitor faz o driver girar um núcleo inteiro à toa; quem anima já se limita a 60 quadros
        glow_options: eframe::egui_glow::GlowConfiguration { vsync: false, ..Default::default() },
        ..Default::default()
    };
    eframe::run_native(win::ID, options, Box::new(|cc| {
        if std::env::args().any(|a| a == win::MINIMIZED) {
            cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        Ok(Box::new(app::App::new(cc)))
    }))
}
