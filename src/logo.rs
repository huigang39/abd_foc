pub fn window_icon() -> rtui::Bitmap {
    static ICON: std::sync::OnceLock<rtui::Bitmap> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        rtui::Bitmap::from_png(include_bytes!("../assets/app_icon.png"))
            .expect("embedded application icon")
    })
    .clone()
}
