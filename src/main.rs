#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod config;
mod debug_log;
mod filename;
mod hotkeys;
mod i18n;
mod recorder;
mod single_instance;
mod speex;
mod tray;
mod window;

fn main() -> eframe::Result<()> {
    let (single_instance, instance_warning) = match single_instance::SingleInstance::acquire() {
        Ok(single_instance::Startup::Primary(guard)) => (Some(guard), None),
        Ok(single_instance::Startup::Secondary) => return Ok(()),
        Err(error) => (
            None,
            Some(crate::msg!(
                "Could not enable single-instance mode: {error}",
                "Не удалось включить режим одного экземпляра: {error}"
            )),
        ),
    };
    let (config, warning) = match config::AppConfig::load() {
        Ok(loaded) => loaded,
        Err(error) => (config::AppConfig::default(), Some(error)),
    };
    let warning = i18n::Message::join([warning, instance_warning].into_iter().flatten());
    debug_log::set_enabled(config.logging_enabled);
    debug_log::reset();
    debug_log::write("hidden-screen-recorder started");
    let viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size(app::WINDOW_SIZE)
        .with_min_inner_size(app::MIN_WINDOW_SIZE)
        .with_title(app::WINDOW_TITLE)
        .with_icon(window::app_icon(false))
        .with_resizable(true);

    eframe::run_native(
        app::WINDOW_TITLE,
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(move |cc| {
            Ok(Box::new(app::HiddenScreenRecorderApp::new(
                cc,
                config,
                warning,
                single_instance,
            )))
        }),
    )
}
