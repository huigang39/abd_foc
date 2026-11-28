mod app;
mod crash;
mod navigation;
mod notifications;
mod theme;
mod views;
mod widgets;

fn main() -> eframe::Result {
    crash::install();
    if let Some(locale) = rtstore::load_ui_locale() {
        rtcore::i18n::set_locale(&locale);
    }
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(rtcore::tr!("app.title"))
            .with_fullsize_content_view(false)
            .with_title_shown(false)
            .with_resizable(true)
            .with_inner_size([1298.0, 823.0])
            .with_min_inner_size([1060.0, 720.0]),
        centered: true,
        vsync: true,
        ..Default::default()
    };
    eframe::run_native(
        rtcore::tr!("app.title"),
        options,
        Box::new(|cc| Ok(Box::new(app::Workbench::new(cc)))),
    )
}
