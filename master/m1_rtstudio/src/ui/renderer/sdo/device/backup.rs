use super::*;

pub(super) const SUMMARY: &str = "校准状态";
pub(super) const TORQUE_ZERO: (&str, &str) = ("力矩传感器零位校准", "gauge");
pub(super) const CALIBRATIONS: [(&str, &str); 5] = [
    (SUMMARY, "activity"),
    ("电角度零位校准", "target"),
    ("摩擦辨识", "activity"),
    ("负载力矩倍频辨识", "wave"),
    TORQUE_ZERO,
];
const LOGS: [(&str, &str); 3] = [
    ("事件记录", "logs"),
    ("故障", "shield"),
    ("运行时间", "clock"),
];

fn storage_key(row: &Value) -> Option<u32> {
    u32::from_str_radix(row["key"].as_str()?.strip_prefix("0x")?, 16).ok()
}

fn section(row: &mut Value, layer: &str, (title, icon): (&str, &str)) {
    row["layer"] = json!(layer);
    row["page"] = json!(title);
    row["group"] = json!(title);
    row["icon"] = json!(icon);
}

fn calibration_group(row: &Value) -> usize {
    match storage_key(row) {
        Some(0xE001..=0xE0FF) => 0,
        Some(0xE101..=0xE1FF) => 1,
        Some(0xE201..=0xE2FF) => 2,
        Some(0xE301..=0xE3FF) => 3,
        Some(0xE401..=0xE4FF) => 4,
        _ => CALIBRATIONS.len(),
    }
}

fn log_group(row: &Value) -> usize {
    match storage_key(row) {
        Some(0xF101..=0xF1FF) => 0,
        Some(0xF201..=0xF2FF) => 1,
        Some(0xF301..=0xF3FF) => 2,
        _ => LOGS.len(),
    }
}

pub(super) fn backup_navigation(entries: &[Value], calibration: bool) -> Vec<Value> {
    let mut nav = navigation(entries);
    if let Some(first) = nav.first_mut() {
        first["items"][0]["title"] = json!("全部记录");
        if calibration && let Some(items) = first["items"].as_array_mut() {
            for (i, (title, icon)) in CALIBRATIONS.iter().enumerate() {
                if !items.get(i + 1).is_some_and(|item| item["id"] == *title) {
                    items.insert(
                        i + 1,
                        json!({"id":title,"title":title,"icon":icon,"count":0}),
                    );
                }
            }
        }
    }
    nav
}

fn catalog_rows(
    data: &Value,
    code: &Value,
    wb: &Value,
    workspace: &str,
    shown: impl Fn(&Value) -> bool,
) -> Vec<Value> {
    let mut rows = data["rows"].as_array().cloned().unwrap_or_default();
    let region = data["region"].as_u64();
    for row in &mut rows {
        row["id"] = if let Some(inst) = row["instance"].as_u64().filter(|&i| i > 0) {
            json!(format!("{}:{inst}", row["key"].as_str().unwrap_or("")))
        } else {
            row["key"].clone()
        };
        if let Some(id) = row["index"]
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|s| u32::from_str_radix(s, 16).ok())
        {
            row["sdoId"] = json!(id);
            row["integer"] = json!(true);
        }
    }
    if region != Some(2) {
        order_entries(&mut rows, &code["sdoPreview"], wb, workspace);
    }
    if matches!(region, Some(1 | 2)) {
        type BackupGroupDef = (&'static [(&'static str, &'static str)], fn(&Value) -> usize);
        let (groups, classify): BackupGroupDef = if region == Some(1) {
            (&CALIBRATIONS, calibration_group)
        } else {
            (&LOGS, log_group)
        };
        rows.sort_by_key(classify);
        for row in &mut rows {
            let group = groups
                .get(classify(row))
                .copied()
                .unwrap_or(("其他记录", "database"));
            section(row, "", group);
            match storage_key(row) {
                Some(0xE208) => row["label"] = json!("LuGre 刚度"),
                Some(0xE209) => row["label"] = json!("LuGre 阻尼"),
                _ => {}
            }
        }
        return rows;
    }

    layout_entries(&mut rows, wb, workspace, code, shown);
    let mut expanded = Vec::with_capacity(rows.len());
    for mut row in rows {
        if let Some(inline) = row
            .as_object_mut()
            .and_then(|obj| obj.remove("inlineSdoEntries"))
            .and_then(|v| match v {
                Value::Array(items) => Some(items),
                _ => None,
            })
        {
            expanded.extend(inline);
        }
        expanded.push(row);
    }
    rows = expanded;
    rows.retain(|row| row["key"].is_string());
    for row in &mut rows {
        if storage_key(row) == Some(0xDF01) {
            section(row, "应用", ("其他", "database"));
            row["label"] = json!("输出轴零位");
        } else if storage_key(row) == Some(0xDF02) {
            section(row, "应用", ("其他", "database"));
            row["label"] = json!("上电音效");
        } else if row["group"].as_str().unwrap_or("").is_empty() {
            section(row, "应用", ("其他", "database"));
        }
    }
    rows.sort_by_key(|row| match storage_key(row) {
        Some(0xDF01) => 1u8,
        Some(0xDF02) => 2u8,
        _ if row["group"] == "其他" => 3u8,
        _ => 0u8,
    });
    rows
}

pub fn render_backup_table(
    ctx: &StudioCtx,
    data: Rc<Value>,
    query: Signal<String>,
    workspace: &'static str,
) -> AnyElement {
    let calibration = data["region"] == 1;
    let c = ctx.clone();
    let entries = computed(move || {
        let wb = c.workbench.get();
        let code = c.code_state.get();
        c.with_data_untracked(|dc| {
            Rc::new(catalog_rows(&data, &code, &wb, workspace, |when| {
                dc.eval_when(when)
            }))
        })
    });
    let group = signal("全部".to_owned());
    let layer = signal("全部".to_owned());
    let active = computed(move || group.get());
    let compact = signal(false);
    let ctx = ctx.clone();
    view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.))
        .min_w(px(0.))
        .bg(pal::app_bg())
        .on_layout(
            move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                let narrow = bounds.size.width.0 < 1000.;
                if narrow != compact.get_untracked() {
                    compact.set(narrow);
                }
            },
        )
        .child(dynamic(move || {
            grouped_body(
                &ctx,
                entries,
                active,
                group,
                layer,
                query,
                compact.get(),
                Display::Backup { calibration },
            )
        }))
        .into_element()
}

fn completed_mask(items: &[&Value]) -> Option<u16> {
    let row = items.iter().find(|r| storage_key(r) == Some(0xE001))?;
    u16::from_str_radix(row["value"].as_str()?.strip_prefix("0x")?, 16).ok()
}

const STATUS_ROWS: [(&str, u16, &str, &str); 7] = [
    ("编码器", 6, "已校准", "未校准"),
    ("电角度零位", 1, "已校准", "未校准"),
    ("摩擦辨识模型", 16, "已辨识", "未辨识"),
    ("齿槽补偿表", 4096, "已辨识", "未辨识"),
    ("负载力矩倍频辨识", 32, "已辨识", "未辨识"),
    ("力矩传感器零位", 8, "已校准", "未校准"),
    ("输出轴零位", 64, "已标零", "未标零"),
];

fn completion(mask: Option<u16>, flag: u16) -> Option<bool> {
    mask.map(|bits| bits & flag != 0)
}

pub(super) fn summary(items: &[&Value]) -> AnyElement {
    let mask = completed_mask(items);
    let header = view()
        .flex()
        .flex_row()
        .items_center()
        .px_3p5()
        .py_1p5()
        .bg(pal::card_subtle())
        .child(
            text("校准项目")
                .w(px(168.))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .child(
            text("状态")
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        );
    let mut table = view()
        .w_full()
        .flex()
        .flex_col()
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(pal::BORDER)
        .child(header);
    for (row_idx, (label, flag, done, pending)) in STATUS_ROWS.into_iter().enumerate() {
        let state = completion(mask, flag);
        let mut status = view()
            .flex_1()
            .min_w(px(0.))
            .flex()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .items_center();
        let points = mask.map(|bits| (bits >> 8) & 15).unwrap_or(0);
        let (name, tone) = match state {
            None => ("无记录".to_owned(), ""),
            _ if flag == 6 => {
                let axes = mask.unwrap_or(0) & 6;
                match axes {
                    6 => ("已校准".to_owned(), "success"),
                    2 | 4 => ("已校准 1/2".to_owned(), "info"),
                    _ => ("未校准".to_owned(), ""),
                }
            }
            _ if flag == 16 && points != 0 => (
                format!("已辨识 {}/4", points.count_ones()),
                if points == 15 { "success" } else { "info" },
            ),
            Some(true) if flag == 16 => ("普通模型已辨识".to_owned(), "info"),
            Some(true) => (done.to_owned(), "success"),
            Some(false) => (pending.to_owned(), ""),
        };
        status = status.child(status_badge(name, tone));
        if flag == 6
            && let Some(bits) = mask
        {
            for (axis, bit) in [("电机轴", 2u16), ("输出轴", 4u16)] {
                let calibrated = bits & bit != 0;
                status = status.child(status_badge(
                    format!("{axis} {}", if calibrated { "已校准" } else { "未校准" }),
                    if calibrated { "success" } else { "" },
                ));
            }
        }
        if flag == 16 && mask.is_some() {
            for i in 0..4 {
                let (label, tone) = if points & (1 << i) != 0 {
                    ("已辨识", "success")
                } else if points == 0 && state == Some(true) {
                    ("无记录", "")
                } else {
                    ("未辨识", "")
                };
                status = status.child(status_badge(format!("{} °C {label}", 20 + 20 * i), tone));
            }
        }
        table = table.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .when(row_idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
                .border_t_1()
                .border_color(pal::BORDER)
                .px_3p5()
                .py_1()
                .child(
                    text(label)
                        .w(px(168.))
                        .flex_shrink_0()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(status),
        );
    }
    table.into_element()
}

pub(super) fn backup_row(row: &Value) -> ParameterRow {
    let raw = row["value"].as_str().unwrap_or("-");
    let label = row["options"]
        .get(raw)
        .and_then(Value::as_str)
        .unwrap_or(raw);
    let unit = row["unit"]
        .as_str()
        .filter(|u| !u.is_empty())
        .unwrap_or("-");
    ParameterRow {
        index: row["index"]
            .as_str()
            .or_else(|| row["key"].as_str())
            .map(str::to_owned),
        name: row["label"].as_str().unwrap_or("未识别记录").to_owned(),
        field: text(label.to_owned())
            .app_class("tabular-nums")
            .text_xs()
            .text_color(pal::TEXT_PRIMARY)
            .into_element(),
        range: unit.to_owned(),
        disabled: false,
        span_range: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_completion_distinguishes_a_general_model_from_independent_points() {
        let row = json!({"key":"0xE001","value":"0x003F"});
        let mask = completed_mask(&[&row]);
        assert_eq!(
            STATUS_ROWS.map(|r| completion(mask, r.1).unwrap()),
            [true, true, true, false, true, true, false]
        );
        let with_cog = completed_mask(&[&json!({"key":"0xE001","value":"0x103F"})]);
        assert_eq!(
            STATUS_ROWS.map(|r| completion(with_cog, r.1).unwrap()),
            [true, true, true, true, true, true, false]
        );
        assert_eq!(
            [2, 4].map(|bit| completion(mask, bit).unwrap()),
            [true, true]
        );
        assert_eq!(completion(mask, 0xf00), Some(false));
        let one = json!({"key":"0xE001","value":"0x0410"});
        let mask = completed_mask(&[&one]);
        assert_eq!(
            [256, 512, 1024, 2048].map(|bit| completion(mask, bit).unwrap()),
            [false, false, true, false]
        );
        assert_eq!(completion(completed_mask(&[]), 1), None);
        assert_eq!(
            completed_mask(&[&json!({"key":"0xE001","value":"已清除"})]),
            None
        );
    }
    #[test]
    fn backup_uses_configuration_groups_without_injecting_project_values() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"sdoPreview":[{"sdoId":0x1401,"label":"力矩传感器型号","moduleId":"actuator","group":"力矩传感器","value":2}],
            "sdoFieldIndices":{"$code/driverDevices/torqueDeviceId":"0x1401"}});
        let stored = json!({"region":0,"rows":[{"index":"0x1401","key":"0x1401","value":"1","group":"原始分组"}]});
        let rows = catalog_rows(&stored, &code, &wb, "configure", |_| true);
        assert_eq!(rows.len(), 1);
        assert_eq!(module(&rows[0]).1, "执行器");
        assert_eq!(heading(&rows[0]), "力矩传感器");
        assert_eq!(rows[0]["value"], "1");
        assert!(rows[0].get("projectField").is_none());
        assert!(matches_filter(&rows[0], "全部", "全部", "1401"));
    }

    #[test]
    fn non_sdo_records_keep_device_keys_and_independent_sections() {
        for (part, key, section) in [
            (1, "0xE101", "电角度零位校准"),
            (2, "0xF101", "事件记录"),
            (2, "0xF201", "故障"),
        ] {
            let data = json!({"region":part,"rows":[{"key":key,"value":"saved"}]});
            let rows = catalog_rows(&data, &Value::Null, &Value::Null, "configure", |_| true);
            assert_eq!(heading(&rows[0]), section);
            assert_eq!(module(&rows[0]).1, section);
            assert_eq!(rows[0]["key"], key);
        }
    }

    fn snapshot(region: u8, keys: &[u32]) -> Value {
        let rows: Vec<_> = keys
            .iter()
            .map(|k| {
                json!({
                    "key":format!("0x{k:04X}"),"value":"2.25","group":"旧分组"
                })
            })
            .collect();
        json!({"region":region,"sequence":"13","versions":[{"sequence":"13"}],"rows":rows})
    }

    fn check_groups(rows: &[Value], calibration: bool, groups: &[(&str, usize)]) {
        let nav = backup_navigation(rows, calibration);
        assert_eq!(nav.len(), 1);
        let items = nav[0]["items"].as_array().unwrap();
        assert_eq!(items.len(), groups.len() + 1);
        assert_eq!(items[0]["count"], rows.len());
        for ((name, count), item) in groups.iter().copied().zip(&items[1..]) {
            assert_eq!(item["title"], name);
            assert_eq!(item["count"], count);
            let filtered = rows
                .iter()
                .filter(|row| matches_filter(row, "全部", name, ""));
            assert_eq!(filtered.clone().count(), count);
            assert!(filtered.into_iter().all(|r| heading(r) == name));
        }
    }

    #[test]
    fn calibration_groups_override_sdo_layout_with_native_zero_results() {
        let mut cal = snapshot(
            1,
            &[
                0xE401, 0xE402, 0xE403, 0xE301, 0xE302, 0xE303, 0xE304, 0xE305, 0xE306, 0xE307,
                0xE308, 0xE309, 0xE201, 0xE202, 0xE203, 0xE204, 0xE205, 0xE206, 0xE207, 0xE208,
                0xE209, 0xE101, 0xE102, 0xE103, 0xE001, 0xE30a, 0xE30b, 0xE30c, 0xE30d,
            ],
        );
        cal["sequence"] = json!("19");
        cal["versions"][0]["sequence"] = json!("19");
        cal["rows"][19]["index"] = json!("0xE208");
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"sdoPreview":[{"sdoId":0xE208,"moduleId":"compensator","group":"摩擦补偿","value":999}]});
        let rows = catalog_rows(&cal, &code, &wb, "configure", |_| true);
        check_groups(
            &rows,
            true,
            &[
                ("校准状态", 1),
                ("电角度零位校准", 3),
                ("摩擦辨识", 9),
                ("负载力矩倍频辨识", 13),
                ("力矩传感器零位校准", 3),
            ],
        );
        assert!(rows.iter().all(|r| r.get("backupSource").is_none()));
        let sigma = rows.iter().find(|r| r["key"] == "0xE208").unwrap();
        assert_eq!(sigma["label"], "LuGre 刚度");
        assert_eq!(sigma["value"], "2.25");
        assert!(matches_filter(sigma, "全部", "摩擦辨识", "e208"));
    }

    #[test]
    fn calibration_without_zero_results_leaves_torque_zero_section_empty() {
        let mut old = snapshot(1, &[0xE101]);
        old["sequence"] = json!("12");
        let rows = catalog_rows(&old, &Value::Null, &Value::Null, "", |_| true);
        check_groups(
            &rows,
            true,
            &[
                ("校准状态", 0),
                ("电角度零位校准", 1),
                ("摩擦辨识", 0),
                ("负载力矩倍频辨识", 0),
                ("力矩传感器零位校准", 0),
            ],
        );
    }

    #[test]
    fn parameter_history_places_output_zero_and_startup_sound_in_trailing_other_card() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({"sdoPreview":[{"sdoId":0x1401,"label":"力矩传感器型号","moduleId":"actuator","group":"力矩传感器","value":2}],
            "sdoFieldIndices":{"$code/driverDevices/torqueDeviceId":"0x1401"}});
        let params = json!({
            "region": 0,
            "rows": [
                {"key": "0xDF01", "index": "0xDF01", "value": "0.15", "unit": "rad"},
                {"key": "0x1401", "index": "0x1401", "value": "2"},
                {"key": "0xDF02", "value": "开启 · demo"}
            ]
        });
        let rows = catalog_rows(&params, &code, &wb, "configure", |_| true);
        assert_eq!(rows.len(), 3);
        assert_eq!(module(&rows[0]).1, "执行器");
        assert_eq!(heading(&rows[0]), "力矩传感器");
        assert_eq!(module(&rows[1]), ("应用", "其他", "database"));
        assert_eq!(heading(&rows[1]), "其他");
        assert_eq!(rows[1]["label"], "输出轴零位");
        assert_eq!(module(&rows[2]), ("应用", "其他", "database"));
        assert_eq!(heading(&rows[2]), "其他");
        assert_eq!(rows[2]["label"], "上电音效");
    }

    #[test]
    fn log_navigation_counts_and_filters_match_the_cards() {
        let mut logs = snapshot(
            2,
            &[
                0xF101, 0xF102, 0xF201, 0xF202, 0xF302, 0xF303, 0xF103, 0xF104, 0xF301, 0xF105,
                0xF203,
            ],
        );
        logs["rows"][2]["label"] = json!("错误 #1");
        logs["rows"][3]["label"] = json!("警告 #2");
        logs["rows"][10]["label"] = json!("力矩故障原因");
        let rows = catalog_rows(&logs, &Value::Null, &Value::Null, "", |_| true);
        check_groups(
            &rows,
            false,
            &[("事件记录", 5), ("故障", 3), ("运行时间", 3)],
        );
        assert_eq!(rows[5]["label"], "错误 #1");
        assert_eq!(rows[6]["label"], "警告 #2");
        assert_eq!(rows[7]["label"], "力矩故障原因");
        assert!(matches_filter(&rows[5], "全部", "故障", "错误"));

        let other = snapshot(2, &[0xF201, 0xffff]);
        let rows = catalog_rows(&other, &Value::Null, &Value::Null, "", |_| true);
        check_groups(&rows, false, &[("故障", 1), ("其他记录", 1)]);
        assert_eq!(rows[0]["key"], "0xF201");
    }

    #[test]
    fn parameter_history_retains_fault_threshold_records_from_inline_table() {
        let wb: Value = crate::ui::workbench::load_repo_workbench();
        let code = json!({
            "sdoPreview": [
                {"sdoId": 0xD201, "moduleId": "app-fault", "group": "电机过温", "label": "预警温度"}
            ],
            "faultThresholdCards": [
                {
                    "id": "fault-motor_overtemperature",
                    "title": "电机过温",
                    "fields": [{"key": "warningC", "label": "预警温度", "sdoIndex": "0xD201"}]
                }
            ]
        });
        let params = json!({
            "region": 0,
            "rows": [{"key": "0xD201", "index": "0xD201", "value": "80", "unit": "°C"}]
        });
        let rows = catalog_rows(&params, &code, &wb, "configure", |_| true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["key"], "0xD201");
        assert_eq!(module(&rows[0]).1, "故障");
        assert_eq!(heading(&rows[0]), "电机过温");
    }
}
