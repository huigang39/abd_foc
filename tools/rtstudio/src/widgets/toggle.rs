use super::*;

pub fn toggle(
    test_id: &str,
    label: String,
    checked: bool,
    locked: bool,
    on_change: impl Fn(&bool) + 'static,
) -> AnyElement {
    nsh_base::switch()
        .test_id(test_id)
        .accessibility_label(label)
        .checked(checked)
        .disabled(locked)
        .when(!locked, |s| s.cursor(Cursor::Pointer))
        .when(locked, |s| s.opacity(0.5))
        .track_style(move |s| {
            s.flex()
                .flex_row()
                .items_center()
                .w(px(32.))
                .h(px(18.))
                .rounded_full()
                .bg(if checked && !locked {
                    pal::primary()
                } else {
                    pal::TEXT_FAINT
                })
        })
        .thumb_style(move |s| {
            s.size(px(14.))
                .rounded_full()
                .ml(px(if checked { 16. } else { 2. }))
                .bg(if checked && !locked {
                    pal::primary_fg()
                } else {
                    pal::card_bg()
                })
        })
        .on_change(on_change)
        .into_element()
}
