use super::*;

mod device;
mod groups;
use device::render_device_table;
pub use device::render_backup_table;
use groups::*;

use crate::state::sdo::{is_live_entry, visible_sdo_entry};

pub(super) fn render_sdo_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let compact = signal(false);
    let fast = ctx.link_fast;
    let full = ctx.link_full;
    let connected = computed(move || fast.get()["connected"] == true);
    let source = computed(move || {
        let state = full.get();
        if connected.get() && state["connected"] == true {
            state["sdoSource"]
                .as_str()
                .unwrap_or("unsupported")
                .to_owned()
        } else {
            "offline".to_owned()
        }
    });
    let panel = ctx.clone();
    let spec = block.clone();
    view()
        .size_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .on_layout(
            move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let narrow = bounds.size.width.0 < 1000.0;
                if narrow != compact.get_untracked() {
                    compact.set(narrow);
                }
            },
        )
        .child(dynamic(move || {
            let current = source.get();
            let (title, hint, read) = match current.as_str() {
                "pending" => ("正在读取设备参数…", "正在获取固件已开放的参数和范围", false),
                "failed" => ("读取设备参数失败", "请检查设备连接后重试", true),
                "profile"
                    if !full.get()["sdoEntries"]
                        .as_array()
                        .is_some_and(|items| items.iter().any(is_live_entry)) =>
                {
                    ("读取在线参数", "从设备读取当前值后可进行调整", true)
                }
                "offline" | "profile" | "firmware" => {
                    return render_device_table(&panel, &spec, compact.get(), &current);
                }
                _ => (
                    "当前连接不支持在线调参",
                    "请检查连接方式和固件的参数接口",
                    false,
                ),
            };
            let c = panel.clone();
            view()
                .flex()
                .flex_col()
                .size_full()
                .items_center()
                .justify_center()
                .gap_2()
                .p_3()
                .bg(pal::app_bg())
                .child(icon_svg("sliders", 24.).text_color(pal::TEXT_MUTED))
                .child(
                    text(title)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(text(hint).text_xs().text_color(pal::TEXT_MUTED))
                .when(read, |v| {
                    v.child(action_btn(
                        "读取设备",
                        Some("refresh"),
                        BtnTone::Outline,
                        false,
                        move || c.call_rtlink("sdo.refresh", json!({}), None),
                    ))
                })
                .into_element()
        }))
        .into_element()
}
