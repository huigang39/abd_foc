use super::*;

mod device;
mod groups;
pub(super) use device::parameter_row;
use device::render_device_table;
pub use device::{render_backup_table, render_sdo_snapshot_table};
use groups::*;

use crate::ui::state::sdo::{is_live_entry, visible_sdo_entry};
use std::cell::Cell;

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
    let code = ctx.code_state;
    let had_table_entries = Rc::new(Cell::new(false));
    let had_for_placeholder = Rc::clone(&had_table_entries);
    let compute_placeholder = move || {
        let current = source.get();
        let lf = full.get();
        let has_live = lf["sdoEntries"]
            .as_array()
            .is_some_and(|items| items.iter().any(is_live_entry));
        let has_preview = code.get()["sdoPreview"]
            .as_array()
            .is_some_and(|items| !items.is_empty());
        if has_live || has_preview {
            had_for_placeholder.set(true);
        }
        match current.as_str() {
            "pending" if !had_for_placeholder.get() => {
                Some(("loader-circle", "正在读取 SDO...", false, true, true))
            }
            "failed" => Some(("triangle-alert", "读取 SDO 失败", true, true, false)),
            "profile" if !has_live => Some(("sdo", "读取在线参数", false, true, false)),
            "offline" | "pending" | "profile" | "firmware" | "coe" | "device" => None,
            _ => Some(("sdo", "当前连接不支持在线调参", false, false, false)),
        }
    };
    let placeholder = signal(nsh_core::element::untracked(&compute_placeholder));
    effect(move || {
        let next = compute_placeholder();
        if placeholder.get_untracked() != next {
            placeholder.set(next);
        }
    });
    let panel = ctx.clone();
    let spec = block.clone();
    view()
        .flex()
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
            let Some((icon, title, warn, show_read, pending)) = placeholder.get() else {
                return render_device_table(&panel, &spec, compact, source);
            };
            let c = panel.clone();
            let body = if show_read {
                empty_state_with_action(
                    icon,
                    title,
                    None,
                    warn,
                    action_btn(
                        "读取设备",
                        Some("refresh"),
                        BtnTone::Outline,
                        pending,
                        move || c.call_rtlink("sdo.read", json!({}), None),
                    ),
                )
            } else if warn {
                empty_state_warning(icon, title)
            } else {
                empty_state(icon, title)
            };
            view()
                .flex()
                .flex_col()
                .size_full()
                .bg(pal::app_bg())
                .child(body)
                .into_element()
        }))
        .into_element()
}
