#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod crash;
mod gui;
mod navigation;
mod notifications;
mod simulator;
mod store;
mod search;
mod theme;
mod toolkit;
mod updates;
mod views;
mod widgets;
fn main() -> Result<(), toolkit::Error> {
    crash::install();
    if let Some(locale) = store::load_ui_locale() {
        abd_core::i18n::set_locale(&locale);
    } else {
        abd_core::i18n::set_locale(abd_core::i18n::DEFAULT_LOCALE);
    }
    let (light, dark) = theme::themes();
    let options = toolkit::Options::new(abd_core::tr!("app.title"))
        .size(1298, 823)
        .min_size(1060, 720)
        .themes(light, dark);
    toolkit::run(options, app::Workbench::new())
}
