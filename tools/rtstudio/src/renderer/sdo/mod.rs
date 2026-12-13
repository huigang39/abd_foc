use super::*;

mod device;
mod groups;
use device::render_device_table;
use groups::*;

pub(crate) fn is_live_entry(entry: &Value) -> bool {
    entry["writable"] == true
        && entry["preview"] == false
        && entry["hidden"] != true
        && entry["phase"] != "compile"
        && entry["phase"] != "reboot"
}

pub(crate) fn visible_sdo_entry(entry: &Value, offline: bool) -> bool {
    if offline {
        entry["preview"] == true
            && entry["writable"] == false
            && entry["hidden"] != true
            && !matches!(entry["phase"].as_str(), Some("compile" | "reboot"))
    } else {
        is_live_entry(entry)
    }
}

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
    let reader = ctx.clone();
    let pending = computed(move || source.get() == "pending");
    effect(move || {
        if pending.get() {
            reader.call_rtlink("sdo.refresh", json!({}), None);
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
                .bg(pal::APP_BG)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_live_controls_from_present_firmware_are_editable() {
        let live = json!({"id":"param.6000","type":"bool","label":"闭环使能","writable":true,"preview":false});
        assert!(is_live_entry(&live));
        for (key, value) in [
            ("writable", json!(false)),
            ("preview", json!(true)),
            ("hidden", json!(true)),
            ("phase", json!("compile")),
            ("phase", json!("reboot")),
        ] {
            let mut excluded = live.clone();
            excluded[key] = value;
            assert!(!is_live_entry(&excluded));
        }
        assert!(!is_live_entry(&json!({"writable":true})));
    }
}
