use super::*;

pub fn toggle_reactive(
    test_id: &str,
    label: String,
    checked: impl Fn() -> bool + Clone + 'static,
    locked: impl Fn() -> bool + Clone + 'static,
    on_change: impl Fn(&bool) + 'static,
) -> AnyElement {
    let ch_track = checked.clone();
    let lk_track = locked.clone();
    let ch_thumb = checked.clone();
    let lk_thumb = locked.clone();
    let lk_cur = locked.clone();
    let lk_op = locked.clone();
    nsh_base::switch()
        .test_id(test_id)
        .accessibility_label(label)
        .checked(checked)
        .disabled(locked)
        .cursor(move || {
            if lk_cur() {
                Cursor::Default
            } else {
                Cursor::Pointer
            }
        })
        .opacity(move || if lk_op() { 0.5_f32 } else { 1.0_f32 })
        .track_class("transition-colors duration-200 ease-out shadow-2xs")
        .track_style(move |s| {
            s.flex()
                .flex_row()
                .items_center()
                .w(px(32.))
                .h(px(18.))
                .rounded_full()
                .bg(move || {
                    if ch_track() && !lk_track() {
                        pal::primary()
                    } else {
                        pal::TEXT_FAINT
                    }
                })
        })
        .thumb_class("transition-transform ease-spring-[580,34] checked:translate-x-[14px] active:scale-90 shadow-xs")
        .thumb_style(move |s| {
            s.size(px(14.)).rounded_full().ml(px(2.)).bg(move || {
                if ch_thumb() && !lk_thumb() {
                    pal::primary_fg()
                } else {
                    pal::card_bg()
                }
            })
        })
        .on_change(on_change)
        .into_element()
}
