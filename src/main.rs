#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod crash;
mod gui;
mod navigation;
mod notifications;
mod search;
mod theme;
mod updates;
mod views;
mod widgets;
fn main() -> Result<(), rtui::Error> {
    crash::install();
    if let Some(locale) = rtstore::load_ui_locale() {
        rtcore::i18n::set_locale(&locale);
    }
    let (light, dark) = theme::themes();
    let options = rtui::Options::new(rtcore::tr!("app.title"))
        .size(1298, 823)
        .min_size(1060, 720)
        .themes(light, dark);
    rtui::run(options, app::Workbench::new())
}
