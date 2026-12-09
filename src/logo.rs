pub fn window_icon() -> crate::toolkit::Bitmap {
    static ICON: std::sync::OnceLock<crate::toolkit::Bitmap> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        crate::toolkit::Bitmap::from_png(include_bytes!("../assets/app_icon.png"))
            .expect("embedded application icon")
    })
    .clone()
}
