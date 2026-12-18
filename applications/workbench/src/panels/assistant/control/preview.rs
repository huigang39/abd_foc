//! Expanded confirmation for one local project edit. Its contents participate
//! in Plan equality, so a different source value invalidates a pending approval.
use super::*;
use nsh_base::{DiffLayout, diff_view, editor};
use rtstudio_ui::widgets::choice_bar_reactive;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Preview {
    pub summary: String,
    pub before: Option<String>,
    pub after: String,
    pub order: Vec<(String, String)>,
}

// Compare the complete multiset, not just rule ids or the row count.
fn sorted_entries(items: &[Value]) -> Vec<String> {
    let mut entries: Vec<_> = items.iter().map(Value::to_string).collect();
    entries.sort_unstable();
    entries
}

fn fault_label(rule: &Value, rows: &Value) -> Option<String> {
    let code = rule["code"].as_u64()?;
    let name = rows
        .as_array()
        .into_iter()
        .flatten()
        .find(|row| row["id"] == rule["id"] && row["kind"] == rule["detection"]["kind"])
        .and_then(|row| row["displayName"].as_str())
        .or_else(|| rule["name"].as_str())
        .or_else(|| rule["id"].as_str())?;
    Some(format!("0x{code:04X}    {name}"))
}

pub(super) fn project(command: &Value, state: &Value) -> Option<Preview> {
    let (args, path) = if command["cmd"] == "project" && command["op"] == "set" {
        (
            json!({"path": command["path"], "value":command["value"]}),
            command["path"].as_str(),
        )
    } else if command["service"] == "rtcode" && command["method"] == "project.mutate" {
        let params = &command["params"];
        let path = if params["op"] == "set_pointer" {
            params["pointer"].as_str()
        } else {
            None
        };
        (params.clone(), path)
    } else {
        return None;
    };
    let prior = path.and_then(|s| state["configuration"].pointer(s));
    // A small replacement (including an empty array) can remove a large table.
    let long = |v: &Value| v.to_string().chars().count() > 640;
    if path != Some("/design/faults") && !long(&args) && !prior.is_some_and(long) {
        return None;
    }
    let mut summary = if path == Some("/design/faults") {
        "故障表".to_owned()
    } else if prior.is_some() {
        "配置变更".to_owned()
    } else {
        "操作内容".to_owned()
    };
    let mut order = Vec::new();
    if let (Some(old), Some(new)) = (prior.and_then(Value::as_array), args["value"].as_array()) {
        summary.push_str(&format!("  ·  {} 项 → {} 项", old.len(), new.len()));
        if old == new {
            summary.push_str("  ·  内容一致");
        } else if old.len() == new.len() && sorted_entries(old) == sorted_entries(new) {
            summary.push_str("  ·  仅顺序变化");
            if path == Some("/design/faults") {
                let rows = &state["faultRows"];
                order = old
                    .iter()
                    .zip(new)
                    .map(|(a, b)| Some((fault_label(a, rows)?, fault_label(b, rows)?)))
                    .collect::<Option<_>>()
                    .unwrap_or_default();
            }
        }
    }
    let pretty = |v: &Value| serde_json::to_string_pretty(v).expect("serializable JSON value");
    let after = pretty(&args);
    let before = prior.map(|old| {
        let mut original = args;
        original["value"] = old.clone();
        pretty(&original)
    });
    Some(Preview {
        summary,
        before,
        after,
        order,
    })
}

pub(super) fn render(data: &Preview) -> AnyElement {
    if data.order.is_empty() {
        return full(data);
    }
    let show_json = signal(false);
    let data = data.clone();
    view()
        .w_full()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .gap_2()
        .child(view().flex().flex_row().child(choice_bar_reactive(
            move || if show_json.get() { "json" } else { "order" }.into(),
            &[("order", "顺序对照"), ("json", "完整内容")],
            true,
            false,
            move |v| show_json.set(v == "json"),
        )))
        .child(dynamic(move || {
            if show_json.get() {
                full(&data)
            } else {
                order_table(&data.order)
            }
        }))
        .into_element()
}

fn order_table(rows: &[(String, String)]) -> AnyElement {
    let row = |index: String, old: String, new: String, header: bool| {
        let changed = !header && old != new;
        let color = if header {
            pal::TEXT_SECONDARY
        } else {
            pal::TEXT_PRIMARY
        };
        view()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .min_h(px(25.))
            .border_b_1()
            .border_color(pal::BORDER)
            .when(header, |v| v.bg(pal::card_subtle()))
            .child(text(index).text_xs().w(px(32.)).text_color(pal::TEXT_MUTED))
            .child(text(old).text_xs().flex_1().text_color(color))
            .child(text(new).text_xs().flex_1().text_color(if changed {
                pal::SUCCESS
            } else {
                color
            }))
    };
    let mut records = view().flex().flex_col().w_full();
    for (i, (old, new)) in rows.iter().enumerate() {
        records = records.child(row((i + 1).to_string(), old.clone(), new.clone(), false));
    }
    view()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .w_full()
        .border_1()
        .border_color(pal::BORDER)
        .rounded_md()
        .overflow_hidden()
        .child(row("序号".into(), "当前顺序".into(), "拟写入顺序".into(), true).flex_shrink_0())
        .child(
            nsh_core::element::scroll()
                .w_full()
                .flex_1()
                .min_h(px(0.))
                .child(records),
        )
        .into_element()
}

fn full(data: &Preview) -> AnyElement {
    let new = SharedString::from(data.after.clone());
    let body = if let Some(old) = &data.before {
        diff_view()
            .old_value(SharedString::from(old.clone()))
            .new_value(new)
            .language(SharedString::from("json"))
            .layout(DiffLayout::Split)
            .expand_all(true)
            .soft_wrap(true)
            .line_numbers(true)
            .font_size(px(13.))
            .line_height(px(20.))
            .size_full()
            .into_element()
    } else {
        editor()
            .default_value(new)
            .language(SharedString::from("json"))
            .read_only(true)
            .line_numbers(true)
            .soft_wrap(true)
            .font_size(px(13.))
            .line_height(px(20.))
            .size_full()
            .into_element()
    };
    let label = |title: &'static str| {
        view().flex_1().px_3().child(
            text(title)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_SECONDARY),
        )
    };
    let heading = if data.before.is_some() {
        view()
            .flex()
            .flex_row()
            .child(label("当前值"))
            .child(label("拟写入值"))
    } else {
        view().flex().flex_row().child(label("完整操作内容"))
    };
    view()
        .w_full()
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .border_1()
        .border_color(pal::BORDER)
        .rounded_md()
        .overflow_hidden()
        .child(heading.py_1().bg(pal::card_subtle()).flex_shrink_0())
        .child(
            view()
                .flex_1()
                .min_h(px(0.))
                .w_full()
                .overflow_hidden()
                .child(body),
        )
        .into_element()
}
