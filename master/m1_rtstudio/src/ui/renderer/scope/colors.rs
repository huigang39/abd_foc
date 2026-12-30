use super::*;
use nsh_base::{
    ColorChannel, ColorPickerEvent, ColorSpace, color_area, color_picker, color_slider,
};
use nsh_core::{Hsla, color::rgb};

fn rgb_code(value: Hsla) -> u32 {
    u32::from(value.to_rgb()) >> 8
}

pub(super) fn custom_color(
    controls: ChannelControls,
    id: String,
    base: (u32, u32),
    open: Signal<bool>,
) -> AnyElement {
    let styles = controls.channel_styles;
    let (l, d) = styles
        .get_untracked()
        .get(&id)
        .and_then(|s| s.color_pair)
        .unwrap_or(base);
    let value = signal(rgb(if dark() { d } else { l }).to_hsla());
    let apply = move |color: Hsla| {
        let code = rgb_code(color);
        value.set(rgb(code).to_hsla());
        styles.update(|map| map.entry(id.clone()).or_default().color_pair = Some((code, code)));
    };
    let pick = apply.clone();
    let set_color = apply.clone();
    let hex = signal(value.get_untracked().to_hex());
    effect(move || {
        let code = value.get().to_hex();
        if hex.get_untracked() != code {
            hex.set(code);
        }
    });
    let toast_ctx = use_context::<StudioCtx>();
    let commit = move || {
        let raw = hex.get_untracked();
        let trimmed = raw.trim();
        let current = value.get_untracked();
        if !trimmed.eq_ignore_ascii_case(&current.to_hex()) {
            match trimmed
                .parse::<Hsla>()
                .or_else(|_| Hsla::parse_hex(trimmed))
            {
                Ok(next) => {
                    if let Some(ref ctx) = toast_ctx {
                        ctx.clear_input_warning();
                    }
                    if rgb_code(current) != rgb_code(next) {
                        set_color(next);
                    }
                }
                Err(_) => {
                    if let Some(ref ctx) = toast_ctx {
                        ctx.notify_input_warning(
                            "输入格式无效",
                            format!("\"{trimmed}\" 不是有效的十六进制色值 (如 #00B424)"),
                        );
                    }
                }
            }
        }
        hex.set(value.get_untracked().to_hex());
    };
    let submit = commit.clone();
    view()
        .w(px(248.))
        .p_3()
        .flex()
        .flex_col()
        .gap_2p5()
        .rounded(px(10.))
        .border_1()
        .border_color(pal::control_border())
        .bg(pal::POPOVER_BG)
        .app_class("shadow-xl")
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text("自定义颜色")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(compact_btn("完成", false, move || open.set(false))),
        )
        .child(
            color_picker()
                .w_full()
                .flex()
                .flex_col()
                .gap_2()
                .value(move || Some(value.get()))
                .on_change(move |event: &ColorPickerEvent| {
                    if let ColorPickerEvent::Change(color, _) = event {
                        apply(*color);
                    }
                })
                .child(
                    color_area()
                        .w_full()
                        .h(px(118.))
                        .accessibility_label("饱和度与亮度")
                        .panel_style(|s| s.rounded(px(6.)))
                        .thumb_style(|s| {
                            s.size(px(13.))
                                .rounded_full()
                                .border(px(2.))
                                .border_color(rgb(0xffffff))
                        })
                        .fill_thumb(true),
                )
                .child(
                    color_slider()
                        .color_space(ColorSpace::Hsb)
                        .channel(ColorChannel::Hue)
                        .accessibility_label("色相")
                        .w_full()
                        .h(px(20.))
                        .justify_center()
                        .track_style(|s| s.h(px(12.)).rounded_full())
                        .thumb_style(|s| {
                            s.size(px(15.))
                                .rounded_full()
                                .border(px(2.))
                                .border_color(pal::TEXT_PRIMARY)
                        }),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .items_center()
                        .gap_2()
                        .child(
                            view()
                                .size(px(25.))
                                .rounded(px(6.))
                                .border_1()
                                .border_color(pal::control_border())
                                .bg(move || value.get()),
                        )
                        .child(
                            crate::ui::widgets::editable_input(
                                hex,
                                nsh_core::element::element_ref(),
                            )
                            .on_submit(move |_: &str| submit())
                            .on_blur(move || hex.set(value.get_untracked().to_hex()))
                            .label("十六进制色值")
                            .min_w(px(0.))
                            .flex_1()
                            .h(px(28.))
                            .px_2()
                            .border_1()
                            .border_color(pal::control_border())
                            .bg(pal::RAISED_BG)
                            .rounded(px(6.))
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(eyedropper(pick)),
                ),
        )
        .into_element()
}

#[cfg(windows)]
fn screen_rgb() -> Option<u32> {
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetDC, GetPixel, ReleaseDC},
        UI::WindowsAndMessaging::GetCursorPos,
    };
    let mut point = POINT::default();
    unsafe {
        if GetCursorPos(&mut point).is_err() {
            return None;
        }
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let color = GetPixel(dc, point.x, point.y).0;
        let _ = ReleaseDC(None, dc);
        (color != u32::MAX).then_some(color.swap_bytes() >> 8)
    }
}

#[cfg(windows)]
fn eyedropper(pick: impl Fn(Hsla) + 'static) -> AnyElement {
    let active = signal(false);
    let sample = move || {
        if let Some(color) = screen_rgb() {
            pick(rgb(color).to_hsla());
        }
    };
    view()
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.))
        .px_2()
        .rounded(px(6.))
        .border_1()
        .border_color(pal::control_border())
        .bg(pal::RAISED_BG)
        .cursor(Cursor::Crosshair)
        .claim_touches(TouchClaim::on_start().ask(|req: &ClaimRequest| req.claim()))
        .keep_touches(true)
        .on_responder_grant(move |_: &ResponderEvent| active.set(false))
        .on_responder_move(move |ev: &ResponderEvent| {
            let delta = ev.gesture.delta;
            if delta.x.0.hypot(delta.y.0) > 4.0 {
                active.set(true);
            }
        })
        .on_responder_release(move |_: &ResponderEvent| {
            if active.get_untracked() {
                sample();
            }
            active.set(false);
        })
        .on_responder_terminate(move |_: &ResponderEvent| active.set(false))
        .child(text("拖动取色").text_xs().text_color(pal::TEXT_PRIMARY))
        .into_element()
}

#[cfg(not(windows))]
fn eyedropper(_: impl Fn(Hsla) + 'static) -> AnyElement {
    if can_pick_screen_color() {
        nsh_base::color_eye_dropper()
            .accessibility_label("屏幕取色")
            .cursor(Cursor::Pointer)
            .child(text("取色").text_xs().text_color(pal::TEXT_PRIMARY))
            .into_element()
    } else {
        view().into_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_preserves_rgb() {
        for color in [0, 0xffffff, 0x4499ee, 0x022611, 0xff0000, 0x00ff00, 0xff] {
            assert_eq!(rgb_code(rgb(color).to_hsla()), color);
        }
    }
}
