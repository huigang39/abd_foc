use super::*;
use crate::ui::widgets::values_loose_eq;

#[derive(Clone, PartialEq)]
struct SpecEntry {
    group: String,
    label: String,
    value: String,
    unit: String,
}

fn format_spec_value(raw: &Value, options: Option<&[Value]>, is_number: bool) -> String {
    if let Some(opts) = options
        && let Some(found) = opts.iter().find(|o| values_loose_eq(&o["value"], raw))
        && let Some(lbl) = found["label"].as_str().filter(|s| !s.is_empty())
    {
        return lbl.to_owned();
    }
    if is_number && let Some(n) = raw.as_f64() {
        return format_smart_num(n);
    }
    let plain = value_to_plain_str(raw);
    if plain.trim().is_empty() {
        "-".to_owned()
    } else {
        plain
    }
}

fn collect_spec_entries(
    dc: &crate::ui::data_bind::DataContext<'_>,
    children: &[Value],
) -> Vec<SpecEntry> {
    let mut entries = Vec::new();
    for item in children {
        if !item["when"].is_null() && !dc.eval_when(&item["when"]) {
            continue;
        }
        match item["kind"].as_str() {
            Some("dynamic_fields") => {
                let fallback_group = item["group"].as_str().unwrap_or("").to_owned();
                for row in project_schema_fields(dc.code, item) {
                    let group = row["group"]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| fallback_group.clone());
                    let label = row["label"].as_str().unwrap_or("").to_owned();
                    let is_num = matches!(row["type"].as_str(), Some("number" | "integer"));
                    let value = format_spec_value(
                        &row["value"],
                        row["options"].as_array().map(Vec::as_slice),
                        is_num,
                    );
                    let unit = row["unit"].as_str().unwrap_or("").to_owned();
                    entries.push(SpecEntry {
                        group,
                        label,
                        value,
                        unit,
                    });
                }
            }
            Some("field") => {
                let group = item["group"].as_str().unwrap_or("").to_owned();
                let label = dc.interpolate(item["label"].as_str().unwrap_or(""));
                let vp = item["valuePath"].as_str().unwrap_or("");
                let raw = if vp.is_empty() {
                    Value::Null
                } else {
                    dc.resolve(vp)
                };
                let is_num = matches!(item["control"].as_str(), Some("number" | "integer"));
                let value =
                    format_spec_value(&raw, item["options"].as_array().map(Vec::as_slice), is_num);
                let unit = item["unit"].as_str().unwrap_or("").to_owned();
                entries.push(SpecEntry {
                    group,
                    label,
                    value,
                    unit,
                });
            }
            _ => {}
        }
    }
    entries
}

fn render_spec_value(entry: &SpecEntry, value_pill: bool) -> AnyElement {
    if value_pill {
        let mut pill = view()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .px_2()
            .py_0p5()
            .rounded(px(6.0))
            .bg(pal::MUTED_BG)
            .border_1()
            .border_color(pal::BORDER);
        if let Some((pin, channel)) = entry.value.split_once(" · ") {
            pill = pill
                .child(
                    text(pin.to_owned())
                        .app_class("tabular-nums")
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(text("·").text_xs().text_color(pal::TEXT_FAINT))
                .child(
                    text(channel.to_owned())
                        .app_class("tabular-nums")
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_MUTED),
                );
        } else {
            pill = pill.child(
                text(entry.value.clone())
                    .app_class("tabular-nums")
                    .font_family(pal::FONT_MONO)
                    .text_xs()
                    .whitespace_nowrap()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_PRIMARY),
            );
        }
        return pill.into_element();
    }

    let mut row = view()
        .flex()
        .flex_row()
        .items_baseline()
        .flex_shrink_0()
        .gap_1()
        .child(
            text(entry.value.clone())
                .app_class("tabular-nums")
                .font_family(pal::FONT_MONO)
                .text_xs()
                .whitespace_nowrap()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY),
        );
    if !entry.unit.is_empty() {
        row = row.child(
            text(entry.unit.clone())
                .text_xs()
                .whitespace_nowrap()
                .text_color(pal::TEXT_FAINT),
        );
    }
    row.into_element()
}

fn render_spec_cell(entry: &SpecEntry, value_pill: bool) -> AnyElement {
    view()
        .flex_1()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .px_3()
        .py_1p5()
        .child(
            text(entry.label.clone())
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_xs()
                .text_color(pal::TEXT_MUTED),
        )
        .child(render_spec_value(entry, value_pill))
        .into_element()
}

fn render_spec_table(entries: &[&SpecEntry], cols: usize, value_pill: bool) -> AnyElement {
    let eff_cols = cols.min(entries.len()).max(1);
    let mut box_v = view()
        .flex()
        .flex_col()
        .w_full()
        .rounded(px(8.0))
        .border_1()
        .border_color(pal::BORDER)
        .bg(pal::card_subtle())
        .overflow_hidden();

    for (row_idx, chunk) in entries.chunks(eff_cols).enumerate() {
        let mut row = view()
            .flex()
            .flex_row()
            .items_stretch()
            .w_full()
            .when(row_idx > 0, |v| v.border_t_1().border_color(pal::BORDER));
        for (col_idx, entry) in chunk.iter().enumerate() {
            if col_idx > 0 {
                row = row.child(view().w(px(1.0)).flex_shrink_0().bg(pal::BORDER));
            }
            row = row.child(render_spec_cell(entry, value_pill));
        }
        box_v = box_v.child(row);
    }

    box_v.into_element()
}

pub(super) fn render_spec_grid_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let children = block["children"].as_array().cloned().unwrap_or_default();
    let cols = block["columns"].as_u64().unwrap_or(1) as usize;
    let value_pill = block["valuePill"].as_bool().unwrap_or(false);
    let group_labels = block["groupLabels"].clone();
    let group_order: Vec<String> = block["groupOrder"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();

    let c_entries = ctx.clone();
    let entries_memo = computed(move || {
        with_tracked_data(&c_entries, false, false, |dc| {
            collect_spec_entries(dc, &children)
        })
    });

    dynamic(move || {
        let entries = entries_memo.get();
        if entries.is_empty() {
            return empty_state_compact("sliders", "暂无信息");
        }
        let has_groups = entries.iter().any(|e| !e.group.is_empty());
        if !has_groups {
            let refs: Vec<&SpecEntry> = entries.iter().collect();
            return render_spec_table(&refs, cols, value_pill);
        }

        let mut keys: Vec<String> = Vec::new();
        for key in &group_order {
            if entries.iter().any(|e| &e.group == key) && !keys.contains(key) {
                keys.push(key.clone());
            }
        }
        for entry in &entries {
            if !keys.contains(&entry.group) {
                keys.push(entry.group.clone());
            }
        }

        let mut root = view().flex().flex_col().w_full().gap_3();
        for key in keys {
            let group_items: Vec<&SpecEntry> = entries.iter().filter(|e| e.group == key).collect();
            if group_items.is_empty() {
                continue;
            }
            let title = group_labels[&key]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or(if key.is_empty() {
                    "其他"
                } else {
                    key.as_str()
                })
                .to_owned();
            let header = view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .px_0p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(
                            view()
                                .w(px(2.5))
                                .h(px(11.0))
                                .rounded_full()
                                .bg(pal::brand_ink()),
                        )
                        .child(
                            text(title)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_SECONDARY),
                        ),
                )
                .child(
                    text(group_items.len().to_string())
                        .app_class("tabular-nums")
                        .font_family(pal::FONT_MONO)
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                );
            root = root.child(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1p5()
                    .child(header)
                    .child(render_spec_table(&group_items, cols, value_pill)),
            );
        }
        root.into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use nsh_core::{ApproxTextEngine, Core, MountItem, element::Root};

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
    struct SpecGridFixtureProps {}

    #[component]
    fn SpecGridFixture(_props: SpecGridFixtureProps, _cx: Scope<NoEvent>) -> impl IntoElement {
        let ctx = StudioCtx::new_headless(json!({}), true);
        ctx.code_state.set(
            json!({
                "configuration": {
                    "target": { "mcu": "STM32H745" },
                    "instances": {
                        "hw-platform": { "parameters": { "architecture": "arm" } }
                    }
                },
                "pinFields": [
                    { "group": "current", "label": "U 相电流 ADC1", "value": "PA0_C · INP0", "type": "string" },
                    { "group": "pwm", "label": "PWM HRTIM1 A1", "value": "PC6", "type": "string" }
                ]
            })
            .into(),
        );
        let block = json!({
            "kind": "spec_grid",
            "columns": 2,
            "valuePill": true,
            "groupOrder": ["core", "current", "pwm"],
            "groupLabels": {
                "core": "处理器与架构",
                "current": "电流采样",
                "pwm": "PWM"
            },
            "children": [
                {
                    "kind": "field",
                    "group": "core",
                    "control": "text",
                    "label": "MCU 型号",
                    "valuePath": "$code/configuration/target/mcu",
                    "readonly": true
                },
                {
                    "kind": "dynamic_fields",
                    "fieldsPath": "$code/pinFields",
                    "readonly": true
                }
            ]
        });
        render_spec_grid_block(&ctx, &block)
    }

    #[test]
    fn spec_grid_renders_grouped_entries_and_splits_adc_channel_pills() {
        let mut core = Core::new(ApproxTextEngine, Size::new(px(640.0), px(400.0)));
        core.mount_root(&Root::new::<SpecGridFixture>(SpecGridFixtureProps::default));
        let mount = core.commit().expect("mount spec grid");
        let texts: Vec<&str> = mount
            .items
            .iter()
            .filter_map(|item| match item {
                MountItem::Text { text, .. } => Some(text.text.as_str()),
                _ => None,
            })
            .collect();
        for expected in [
            "处理器与架构",
            "MCU 型号",
            "STM32H745",
            "电流采样",
            "U 相电流 ADC1",
            "PA0_C",
            "INP0",
            "PWM",
            "PWM HRTIM1 A1",
            "PC6",
        ] {
            assert!(texts.contains(&expected), "missing {expected} in {texts:?}");
        }
    }
}
