use super::pal;
use nsh_core::{
    element::{ImageSrc, svg},
    prelude::*,
};

pub fn toast_kind_icon_and_color(tone: &str) -> (&'static str, pal::AdaptiveColorAlias) {
    match tone {
        "success" => ("circle-check", pal::SUCCESS),
        "danger" | "error" => ("circle-x", pal::DANGER),
        "warning" | "warn" => ("triangle-alert", pal::WARNING),
        "loading" => ("loader-circle", pal::TEXT_MUTED),
        _ => ("info", pal::ACCENT_BLUE),
    }
}

pub fn animated_tab_icon(
    name: &str,
    size_px: f32,
    selected: impl Fn() -> bool + Clone + 'static,
) -> AnyElement {
    let sel_off = selected.clone();
    let sel_off_sc = selected.clone();
    let sel_on = selected.clone();
    let sel_on_sc = selected;
    view()
        .pointer_events(PointerEvents::None)
        .relative()
        .size(px(size_px))
        .flex_shrink_0()
        .child(
            view()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .app_class("transition-all ease-spring-[540,34]")
                .opacity(move || if sel_off() { 0.0_f32 } else { 1.0_f32 })
                .scale(move || if sel_off_sc() { 0.85_f32 } else { 1.0_f32 })
                .child(icon_svg(name, size_px).text_color(pal::TEXT_MUTED)),
        )
        .child(
            view()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .app_class("transition-all ease-spring-[540,34]")
                .opacity(move || if sel_on() { 1.0_f32 } else { 0.0_f32 })
                .scale(move || if sel_on_sc() { 1.0_f32 } else { 0.82_f32 })
                .child(icon_svg(name, size_px).text_color(pal::brand_ink())),
        )
        .into_element()
}

macro_rules! svg_doc {
    ($body:literal) => {
        concat!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">"#,
            $body,
            "</svg>"
        )
    };
}

pub fn icon_svg(name: &str, size_px: f32) -> Svg {
    let name = (crate::ui::extension::current().icon_alias)(name).unwrap_or(name);
    let markup: &'static str = match name {
        "grip" => svg_doc!(
            r#"<path d="M9 5h.1M15 5h.1M9 12h.1M15 12h.1M9 19h.1M15 19h.1" stroke-width="3" stroke-linecap="round"/>"#
        ),
        "arrow-right" => svg_doc!(r#"<path d="M4 12h16m-7-7 7 7-7 7"/>"#),
        "sparkles" => svg_doc!(
            r#"<path d="M10.5 5.5l2 5.5L18 13l-5.5 2-2 5.5-2-5.5L3 13l5.5-2zM18 3v5m-2.5-2.5h5M19.5 17v3m-1.5-1.5h3"/>"#
        ),
        "paperclip" => svg_doc!(
            r#"<path d="m20 11-9 9a6 6 0 0 1-8.5-8.5l9-9a4 4 0 0 1 5.7 5.7l-9 9a2 2 0 0 1-2.9-2.9l8-8"/>"#
        ),
        "grid" => svg_doc!(
            r#"<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/>"#
        ),
        "thermometer" => svg_doc!(
            r#"<path d="M9 13.6V5a3 3 0 0 1 6 0v8.6a5 5 0 1 1-6 0Z"/><path d="M12 9v9"/><circle cx="12" cy="17.5" r="1"/>"#
        ),
        "guide-left" => svg_doc!(r#"<path d="M20 12H4m7-7-7 7 7 7"/>"#),
        "guide-right" => svg_doc!(r#"<path d="M4 12h16m-7-7 7 7-7 7"/>"#),
        "guide-click" => {
            svg_doc!(r#"<path d="m9 9 12 5-5 2-2 5zM5 3l1 2M3 9h2m4-6v2m5 0-2 2M5 14l2-2"/>"#)
        }
        "circle-check" => {
            svg_doc!(r#"<circle cx="12" cy="12" r="9.5"/><path d="m8.5 12.2 2.4 2.4 4.8-5.1"/>"#)
        }
        "clipboard-check" => svg_doc!(
            r#"<rect x="8" y="2.5" width="8" height="3.5" rx="1"/><path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/><path d="m9 14 2 2 4-4"/>"#
        ),
        "layers" => svg_doc!(
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18M3 15h18M8 6h2M14 6h2M8 12h4M8 18h2M14 18h2"/>"#
        ),
        "circle-x" => svg_doc!(
            r#"<circle cx="12" cy="12" r="9.5"/><path d="m14.8 9.2-5.6 5.6M9.2 9.2l5.6 5.6"/>"#
        ),
        "triangle-alert" => svg_doc!(
            r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3z"/><path d="M12 9v4M12 17h.01"/>"#
        ),
        "info" => svg_doc!(r#"<circle cx="12" cy="12" r="9.5"/><path d="M12 16v-4M12 8h.01"/>"#),
        "loader-circle" => svg_doc!(r#"<path d="M21 12a9 9 0 1 1-6.219-8.56"/>"#),
        "home" | "overview" => svg_doc!(
            r#"<path d="M3 10.5 12 3l9 7.5V20a1 1 0 0 1-1 1h-5.5v-6h-5v6H4a1 1 0 0 1-1-1z"/>"#
        ),
        "folder" => svg_doc!(
            r#"<path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#
        ),
        "cpu" | "board" => svg_doc!(
            r#"<rect x="6" y="6" width="12" height="12" rx="2"/><path d="M9 9h6v6H9zM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4"/>"#
        ),
        "gear" | "configure" => svg_doc!(
            r#"<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>"#
        ),
        "zap" => svg_doc!(r#"<path d="M13 2 4 14h7l-1 8 9-12h-7z"/>"#),
        "power-off" | "power" => {
            svg_doc!(r#"<path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/>"#)
        }
        "gauge" | "status" => {
            svg_doc!(r#"<path d="m12 14 4-4"/><path d="M3.34 19a10 10 0 1 1 17.32 0"/>"#)
        }
        "wave" => svg_doc!(r#"<path d="M2 12c2.5-6 5-6 7.5 0s5 6 7.5 0 3.5-4 5-2"/>"#),
        "copy" => svg_doc!(
            r#"<rect x="8" y="8" width="13" height="13" rx="2"/><path d="M16 8V5a2 2 0 0 0-2-2H5a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h3"/>"#
        ),
        "value-tag" => svg_doc!(
            r#"<path d="M3 5a2 2 0 0 1 2-2h7l9 9a2 2 0 0 1 0 2.8L14.8 21a2 2 0 0 1-2.8 0L3 12Z"/><circle cx="8" cy="8" r="1.5"/>"#
        ),
        "eye-off" => svg_doc!(
            r#"<path d="M3 3l18 18M9 5.4a11 11 0 0 1 3-.4c7 0 10 7 10 7a16 16 0 0 1-2.4 3.6M6 6.5A15 15 0 0 0 2 12s3 7 10 7a10 10 0 0 0 5.5-1.6M10 10a2.8 2.8 0 0 0 4 4"/>"#
        ),
        "eye" => svg_doc!(
            r#"<path d="M2 12s3.5-6 10-6 10 6 10 6-3.5 6-10 6-10-6-10-6z"/><circle cx="12" cy="12" r="2.8"/>"#
        ),
        "filter" => svg_doc!(r#"<path d="M3 5h18l-7 8v5l-4 2v-7z"/>"#),
        "refresh" | "rotate-ccw" => svg_doc!(
            r#"<path d="M20 11a8 8 0 0 0-14.5-4.5M4 4v4h4M4 13a8 8 0 0 0 14.5 4.5M20 20v-4h-4"/>"#
        ),
        "repeat" => svg_doc!(
            r#"<path d="m17 2 4 4-4 4"/><path d="M3 11v-1a4 4 0 0 1 4-4h14"/><path d="m7 22-4-4 4-4"/><path d="M21 13v1a4 4 0 0 1-4 4H3"/>"#
        ),
        "keyboard" | "piano" => svg_doc!(
            r#"<rect x="2" y="4" width="20" height="16" rx="2"/><path d="M7 4v10M12 4v16M17 4v10M7 14h2M15 14h2"/>"#
        ),
        "mic" | "microphone" => svg_doc!(
            r#"<rect x="9" y="2" width="6" height="11" rx="3"/><path d="M5 10a7 7 0 0 0 14 0M12 17v5M8 22h8"/>"#
        ),
        "speaker" | "volume" => svg_doc!(
            r#"<polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M15.5 8.5a5 5 0 0 1 0 7M19 5a10 10 0 0 1 0 14"/>"#
        ),
        "clock" => svg_doc!(r#"<circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/>"#),
        "history" => svg_doc!(
            r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8"/><path d="M3 3v5h5"/><path d="M12 7v5l3.5 2"/>"#
        ),
        "diagram" | "topology" | "control_chain" => svg_doc!(
            r#"<rect x="3" y="4" width="6" height="5" rx="1"/><rect x="15" y="4" width="6" height="5" rx="1"/><rect x="9" y="15" width="6" height="5" rx="1"/><path d="M9 6.5h6M12 9v6"/>"#
        ),
        "sliders" | "control" | "settings" => svg_doc!(
            r#"<path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4"/>"#
        ),
        "monitor" | "operate" => svg_doc!(
            r#"<rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/>"#
        ),
        "link" | "connection" => svg_doc!(
            r#"<path d="M10 13a5 5 0 0 0 7.07 0l2.83-2.83a5 5 0 0 0-7.07-7.07L11 4.93"/><path d="M14 11a5 5 0 0 0-7.07 0L4.1 13.83a5 5 0 0 0 7.07 7.07L13 19.07"/>"#
        ),
        "unlink" | "disconnect" => svg_doc!(
            r#"<path d="m18.84 12.25 1.72-1.71h-.02a5.004 5.004 0 0 0-.12-7.07 5.006 5.006 0 0 0-6.95 0l-1.72 1.71"/><path d="m5.17 11.75-1.71 1.71a5.004 5.004 0 0 0 .12 7.07 5.006 5.006 0 0 0 6.95 0l1.71-1.71"/><path d="M8 2v3M2 8h3M16 19v3M19 16h3"/>"#
        ),
        "target" => svg_doc!(
            r#"<circle cx="12" cy="12" r="8"/><circle cx="12" cy="12" r="3"/><path d="M12 2v2M12 20v2M2 12h2M20 12h2"/>"#
        ),
        "shield" | "inspector" => {
            svg_doc!(r#"<path d="M12 3 4 6.5V12c0 5 3.5 8.2 8 9.5 4.5-1.3 8-4.5 8-9.5V6.5z"/>"#)
        }
        "hammer" | "build" | "wrench" => {
            svg_doc!(r#"<path d="m14.5 5.5 4 4M3 21l8.5-8.5M12 6l6 6 3-3-6-6z"/>"#)
        }
        "download" | "flash" => svg_doc!(
            r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m7 10 5 5 5-5"/><path d="M12 15V3"/>"#
        ),
        "upload" => svg_doc!(
            r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><path d="m17 8-5-5-5 5"/><path d="M12 3v12"/>"#
        ),
        "activity" | "scope" => svg_doc!(r#"<path d="M22 12h-4l-3 8-6-16-3 8H2"/>"#),
        "bode" | "sysid" => svg_doc!(
            r#"<path d="M3 4v16h18"/><path d="M5 8h5c2.2 0 3.2 1.2 4.3 4.2L17 18h3"/><circle cx="11.5" cy="8.5" r="1.3"/>"#
        ),
        "spectrum" | "fft" => {
            svg_doc!(r#"<path d="M3 20h18"/><path d="M6 20v-7M10 20V5M14 20v-11M18 20v-5"/>"#)
        }
        "cursors" | "ab-cursors" => svg_doc!(
            r#"<path d="M6 3v18M18 3v18"/><path d="M9.5 12h5m-5 0 2-2m-2 2 2 2m3-2-2-2m2 2-2 2"/>"#
        ),
        "database" | "sdo" => svg_doc!(
            r#"<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v14c0 1.66 3.58 3 8 3s8-1.34 8-3V5"/><path d="M4 12c0 1.66 3.58 3 8 3s8-1.34 8-3"/>"#
        ),
        "pdo" | "arrows" => svg_doc!(r#"<path d="M7 7h13l-3-3M20 7l-3 3M17 17H4l3-3M4 17l3 3"/>"#),
        "code" | "variables" => svg_doc!(r#"<path d="m8 8-4 4 4 4M16 8l4 4-4 4M14 4l-4 16"/>"#),
        "table" | "stats" => svg_doc!(
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 10h18M9 10v10M15 10v10"/>"#
        ),
        "terminal" | "logs" => svg_doc!(
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m7 9 3 3-3 3M13 15h4"/>"#
        ),
        "layout" | "dock" => svg_doc!(
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16M9 14h12"/>"#
        ),
        "panel-left-close" => svg_doc!(
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18"/><path d="m16 15-3-3 3-3"/>"#
        ),
        "panel-left-open" => svg_doc!(
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M9 3v18"/><path d="m14 9 3 3-3 3"/>"#
        ),
        "panel-right-close" => svg_doc!(
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M15 3v18"/><path d="m8 9 3 3-3 3"/>"#
        ),
        "panel-right-open" => svg_doc!(
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><path d="M15 3v18"/><path d="m10 15-3-3 3-3"/>"#
        ),
        "window-panels" => svg_doc!(
            r#"<rect x="3" y="4" width="7" height="16" rx="1.8"/><rect x="13.5" y="4" width="7.5" height="6.5" rx="1.8"/><rect x="13.5" y="13.5" width="7.5" height="6.5" rx="1.8"/>"#
        ),
        "split" => svg_doc!(
            r#"<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16M15 12h3M16.5 10.5v3"/>"#
        ),
        "play" => svg_doc!(r#"<polygon points="6 4 20 12 6 20 6 4"/>"#),
        "pause" => svg_doc!(
            r#"<rect x="6" y="4" width="4" height="16" rx="1"/><rect x="14" y="4" width="4" height="16" rx="1"/>"#
        ),
        "stop" | "square" => svg_doc!(r#"<rect x="6" y="6" width="12" height="12" rx="1.8"/>"#),
        "music" => svg_doc!(
            r#"<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>"#
        ),
        "scale" => svg_doc!(
            r#"<path d="M12 3v18"/><path d="m19 8 3 8a5 5 0 0 1-6 0zM2 16l3-8 3 8a5 5 0 0 1-6 0z"/><path d="M7 21h10"/><path d="M5 8h14"/>"#
        ),
        "plus" => svg_doc!(r#"<path d="M12 5v14M5 12h14"/>"#),
        "send" => svg_doc!(r#"<path d="m21 3-7 18-4-7-7-4zM10 14 21 3"/>"#),
        "minus" => svg_doc!(r#"<path d="M5 12h14"/>"#),
        "maximize" => svg_doc!(r#"<path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7"/>"#),
        "minimize" => svg_doc!(r#"<path d="M4 14h6v6M20 10h-6V4M14 10l7-7M3 21l7-7"/>"#),
        "close" | "x" => svg_doc!(r#"<path d="M6 6l12 12M18 6 6 18"/>"#),
        "check" => svg_doc!(r#"<path d="m5 12.5 4.5 4.5L19 7.5"/>"#),
        "chevron-down" => svg_doc!(r#"<path d="m6 9 6 6 6-6"/>"#),
        "chevron-right" => svg_doc!(r#"<path d="m9 6 6 6-6 6"/>"#),
        "bell" => svg_doc!(
            r#"<path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.94 1.94 0 0 0 3.4 0"/>"#
        ),
        "camera" => svg_doc!(
            r#"<path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/>"#
        ),
        "video" => svg_doc!(
            r#"<path d="m16 13 5.223 3.482a.5.5 0 0 0 .777-.416V7.87a.5.5 0 0 0-.752-.432L16 10.5"/><rect x="2" y="6" width="14" height="12" rx="2"/>"#
        ),
        "sun" => svg_doc!(
            r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/>"#
        ),
        "search" => svg_doc!(r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/>"#),
        "zoom-in" => {
            svg_doc!(r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5M11 8v6M8 11h6"/>"#)
        }
        "zoom-out" => {
            svg_doc!(r#"<circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5M8 11h6"/>"#)
        }
        "file-text" => svg_doc!(
            r#"<path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z"/><polyline points="14 2 14 8 20 8"/><path d="M8 13h8M8 17h5"/>"#
        ),
        "file" => svg_doc!(
            r#"<path d="M14.5 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7.5L14.5 2z"/><polyline points="14 2 14 8 20 8"/>"#
        ),
        "image" => svg_doc!(
            r#"<rect x="3" y="3" width="18" height="18" rx="2"/><circle cx="9" cy="9" r="2"/><path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>"#
        ),
        "archive" => svg_doc!(
            r#"<rect x="3" y="4" width="18" height="4" rx="1"/><path d="M5 8v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8"/><path d="M10 12h4"/>"#
        ),
        "external-link" => svg_doc!(
            r#"<path d="M15 3h6v6"/><path d="M10 14 21 3"/><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6"/>"#
        ),
        "save" => svg_doc!(
            r#"<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z"/><path d="M17 21v-8H7v8"/><path d="M7 3v5h8"/>"#
        ),
        "trash" | "clear" => svg_doc!(
            r#"<path d="M3 6h18"/><path d="M19 6v14c0 1-1 2-2 2H7c-1 0-2-1-2-2V6"/><path d="M8 6V4c0-1 1-2 2-2h4c1 0 2 1 2 2v2"/>"#
        ),
        _ => svg_doc!(r#"<circle cx="12" cy="12" r="8"/>"#),
    };
    svg(move || ImageSrc::svg_markup(markup)).size(px(size_px))
}

pub fn tab_icon(value: &str) -> Option<&'static str> {
    if let Some(icon) = (crate::ui::extension::current().tab_icon)(value) {
        return Some(icon);
    }
    match value {
        "全部" => Some("grid"),
        "manual" => Some("sliders"),
        "waveform" => Some("wave"),
        "trajectory" => Some("file-text"),
        "free" => Some("search"),
        "follow" => Some("activity"),
        "all" => Some("maximize"),
        "micro" => Some("search"),
        "std" => Some("clock"),
        "env" => Some("wave"),
        _ => None,
    }
}
