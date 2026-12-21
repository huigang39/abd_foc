use super::*;

pub(super) const SUMMARY: &str = "校准状态";
pub(super) const TORQUE_ZERO: (&str, &str) = ("力矩传感器标零", "gauge");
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

fn torque_result(row: &Value) -> bool {
    matches!(storage_key(row), Some(0x6102 | 0x6104 | 0x6105))
}

fn latest(snapshot: &Value) -> bool {
    snapshot["sequence"].is_string() && snapshot["sequence"] == snapshot["versions"][0]["sequence"]
}

fn calibration_view(data: &mut Rc<Value>, parameters: &Value) -> &'static str {
    let has_torque = data["rows"].as_array().is_some_and(|rows| {
        rows.iter()
            .any(|r| torque_result(r) || storage_key(r) == Some(0x9106))
    });
    if has_torque {
        return "";
    }
    if !latest(data) {
        return "历史版本未关联力矩传感器标零结果";
    }
    if parameters.is_null() {
        return "正在读取参数区...";
    }
    if parameters["error"].is_string() {
        return "参数区读取失败, 请重新读取";
    }
    if parameters["region"] == 0
        && latest(parameters)
        && let Some(version) = parameters["sequence"].as_str()
        && let Some(rows) = Rc::make_mut(data)["rows"].as_array_mut()
    {
        let original_len = rows.len();
        for row in parameters["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|r| torque_result(r))
        {
            let mut saved = row.clone();
            saved["backupSource"] = json!(format!("参数区 · 版本 {version}"));
            rows.push(saved);
        }
        if rows.len() > original_len {
            return "";
        }
    }
    "无记录"
}

fn section(row: &mut Value, layer: &str, (title, icon): (&str, &str)) {
    row["layer"] = json!(layer);
    row["page"] = json!(title);
    row["group"] = json!(title);
    row["icon"] = json!(icon);
}

fn calibration_group(row: &Value) -> usize {
    match storage_key(row) {
        Some(0x9109) => 0,
        Some(0x9101..=0x9104 | 0x9107) => 1,
        Some(0x6202..=0x6204 | 0x6206..=0x620b | 0x6210..=0x622f) => 2,
        Some(0x6503..=0x650f) => 3,
        Some(0x9106 | 0x9108) => 4,
        _ if torque_result(row) => 4,
        _ => CALIBRATIONS.len(),
    }
}

fn log_group(row: &Value) -> usize {
    match storage_key(row) {
        Some(0xa001 | 0xa018 | 0xa019 | 0xa025 | 0xa026) => 0,
        Some(0xa003 | 0xa004 | 0xa021..=0xa024 | 0xa027 | 0xa028) => 1,
        Some(0xa016 | 0xa017 | 0xa020) => 2,
        _ => LOGS.len(),
    }
}

pub(super) fn backup_navigation(entries: &[Value], calibration: bool) -> Vec<Value> {
    let mut nav = navigation(entries);
    nav[0]["items"][0]["title"] = json!("全部记录");
    if calibration && let Some(items) = nav[0]["items"].as_array_mut() {
        for (i, (title, icon)) in CALIBRATIONS.iter().enumerate() {
            if !items.get(i + 1).is_some_and(|item| item["id"] == *title) {
                items.insert(
                    i + 1,
                    json!({"id":title,"title":title,"icon":icon,"count":0}),
                );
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
        row["id"] = row["key"].clone();
        if let Some(id) = row["index"]
            .as_str()
            .and_then(|s| s.strip_prefix("0x"))
            .and_then(|s| u32::from_str_radix(s, 16).ok())
        {
            row["parameterId"] = json!(id);
            row["integer"] = json!(true);
        }
    }
    if region != Some(2) {
        order_entries(&mut rows, &code["sdoPreview"], wb, workspace);
    }
    if matches!(region, Some(1 | 2)) {
        let (groups, classify): (&[(&str, &str)], fn(&Value) -> usize) = if region == Some(1) {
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
                Some(0x620a) => row["label"] = json!("LuGre 刚度"),
                Some(0x620b) => row["label"] = json!("LuGre 阻尼"),
                Some(0xa003) if !row["label"].as_str().is_some_and(|s| s.contains(" · ")) => {
                    row["label"] = json!("故障字");
                }
                Some(0xa028) => row["label"] = json!("故障码"),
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
    rows.retain(|row| row["key"].is_string() && storage_key(row) != Some(0x6106));
    for row in &mut rows {
        if matches!(storage_key(row), Some(0x5101 | 0x5102)) {
            section(row, "", ("输出轴零位", "target"));
            row["label"] = json!("零位");
        } else if torque_result(row) {
            section(row, "应用", TORQUE_ZERO);
            row["page"] = json!("校准");
            row["icon"] = json!("app-calibration");
        } else if row["group"].as_str().unwrap_or("").is_empty() {
            section(row, "应用", ("其他记录", "database"));
        }
    }
    rows.sort_by_key(|row| !matches!(storage_key(row), Some(0x5101 | 0x5102)));
    rows
}

pub fn render_backup_table(
    ctx: &StudioCtx,
    mut data: Rc<Value>,
    parameters: Option<Rc<Value>>,
    query: Signal<String>,
    workspace: &'static str,
) -> AnyElement {
    let calibration = parameters
        .as_deref()
        .map(|p| calibration_view(&mut data, p));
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
    let row = items.iter().find(|r| storage_key(r) == Some(0x9109))?;
    u16::from_str_radix(row["value"].as_str()?.strip_prefix("0x")?, 16).ok()
}

const STATUS_ROWS: [(&str, u16, &str, &str); 6] = [
    ("编码器", 6, "已标定", "未标定"),
    ("电角度零位", 1, "已校准", "未校准"),
    ("摩擦辨识", 16, "已辨识", "未辨识"),
    ("负载力矩倍频辨识", 32, "已辨识", "未辨识"),
    ("力矩传感器", 8, "已标零", "未标零"),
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
                    6 => ("已标定".to_owned(), "success"),
                    2 | 4 => ("已标定 1/2".to_owned(), "info"),
                    _ => ("未标定".to_owned(), ""),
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
                    format!("{axis} {}", if calibrated { "已标定" } else { "未标定" }),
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
    let raw = row["value"].as_str().unwrap_or("—");
    let label = row["options"]
        .get(raw)
        .and_then(Value::as_str)
        .unwrap_or(raw);
    let unit = row["unit"]
        .as_str()
        .filter(|u| !u.is_empty())
        .unwrap_or("—");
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
        let row = json!({"key":"0x9109","value":"0x003F"});
        let mask = completed_mask(&[&row]);
        assert_eq!(
            STATUS_ROWS.map(|r| completion(mask, r.1).unwrap()),
            [true, true, true, true, true, false]
        );
        assert_eq!(
            [2, 4].map(|bit| completion(mask, bit).unwrap()),
            [true, true]
        );
        assert_eq!(completion(mask, 0xf00), Some(false));
        let one = json!({"key":"0x9109","value":"0x0410"});
        let mask = completed_mask(&[&one]);
        assert_eq!(
            [256, 512, 1024, 2048].map(|bit| completion(mask, bit).unwrap()),
            [false, false, true, false]
        );
        assert_eq!(completion(completed_mask(&[]), 1), None);
        assert_eq!(
            completed_mask(&[&json!({"key":"0x9109","value":"已清除"})]),
            None
        );
    }
    #[test]
    fn backup_uses_configuration_groups_without_injecting_project_values() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({"sdoPreview":[{"parameterId":0x1280,"label":"力矩传感器型号","moduleId":"actuator","group":"力矩传感器","value":2}],
            "sdoFieldIndices":{"$code/driverDevices/torqueDeviceId":"0x1280"}});
        let stored = json!({"region":0,"rows":[{"index":"0x1280","key":"0x6108","value":"1","group":"原始分组"}]});
        let rows = catalog_rows(&stored, &code, &wb, "configure", |_| true);
        assert_eq!(rows.len(), 1);
        assert_eq!(module(&rows[0]).1, "执行器");
        assert_eq!(heading(&rows[0]), "力矩传感器");
        assert_eq!(rows[0]["value"], "1");
        assert!(rows[0].get("projectField").is_none());
        assert!(matches_filter(&rows[0], "全部", "全部", "6108"));
    }

    #[test]
    fn non_sdo_records_keep_device_keys_and_independent_sections() {
        for (part, key, section) in [
            (1, "0x9101", "电角度零位校准"),
            (2, "0xA025", "事件记录"),
            (2, "0xA003", "故障"),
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
    fn calibration_groups_override_sdo_layout_and_show_separately_versioned_zero_results() {
        let params = snapshot(0, &[0x5101, 0x6101, 0x6102, 0x6104, 0x6105, 0x6106, 0x6107]);
        let mut cal = snapshot(
            1,
            &[
                0x6503, 0x6504, 0x6505, 0x6506, 0x6507, 0x6508, 0x6509, 0x650a, 0x650b, 0x6202,
                0x6203, 0x6204, 0x6206, 0x6207, 0x6208, 0x6209, 0x620a, 0x620b, 0x9101, 0x9102,
                0x9103, 0x9109, 0x650c, 0x650d, 0x650e, 0x650f,
            ],
        );
        cal["sequence"] = json!("19");
        cal["versions"][0]["sequence"] = json!("19");
        cal["rows"][16]["index"] = json!("0x82A0");
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({"sdoPreview":[{"parameterId":0x82a0,"moduleId":"compensator","group":"摩擦补偿","value":999}]});
        let original = Rc::new(cal);
        let mut view = original.clone();
        assert!(calibration_view(&mut view, &params).is_empty());
        let rows = catalog_rows(&view, &code, &wb, "configure", |_| true);
        check_groups(
            &rows,
            true,
            &[
                ("校准状态", 1),
                ("电角度零位校准", 3),
                ("摩擦辨识", 9),
                ("负载力矩倍频辨识", 13),
                ("力矩传感器标零", 3),
            ],
        );
        assert_eq!(original["rows"].as_array().unwrap().len(), 26);
        assert!(
            rows[26..]
                .iter()
                .all(|r| r["backupSource"] == "参数区 · 版本 13")
        );
        let sigma = rows.iter().find(|r| r["key"] == "0x620A").unwrap();
        assert_eq!(sigma["label"], "LuGre 刚度");
        assert_eq!(sigma["value"], "2.25");
        assert!(matches_filter(sigma, "全部", "摩擦辨识", "82a0"));
    }

    #[test]
    fn historical_or_native_zero_results_are_never_filled_in_from_another_version() {
        let params = snapshot(0, &[0x6102, 0x6104, 0x6105]);
        let mut old = snapshot(1, &[0x9101]);
        old["sequence"] = json!("12");
        let mut old = Rc::new(old);
        assert!(calibration_view(&mut old, &params).contains("历史版本"));
        let rows = catalog_rows(&old, &Value::Null, &Value::Null, "", |_| true);
        check_groups(
            &rows,
            true,
            &[
                ("校准状态", 0),
                ("电角度零位校准", 1),
                ("摩擦辨识", 0),
                ("负载力矩倍频辨识", 0),
                ("力矩传感器标零", 0),
            ],
        );
        let mut native = Rc::new(snapshot(1, &[0x6104]));
        calibration_view(&mut native, &params);
        assert_eq!(native["rows"].as_array().unwrap().len(), 1);
        assert!(native["rows"][0].get("backupSource").is_none());
    }

    #[test]
    fn parameter_history_retains_encoder_zero_and_groups_torque_zero() {
        let params = snapshot(0, &[0x5101, 0x5102, 0x6102, 0x6104, 0x6105, 0x6106]);
        let rows = catalog_rows(&params, &Value::Null, &Value::Null, "", |_| true);
        assert_eq!(rows.len(), 5);
        assert!(
            rows[..2]
                .iter()
                .all(|row| module(row) == ("", "输出轴零位", "target")
                    && heading(row) == "输出轴零位")
        );
        assert!(
            rows[2..]
                .iter()
                .all(|row| module(row).1 == "校准" && heading(row) == "力矩传感器标零")
        );
    }

    #[test]
    fn log_navigation_counts_and_filters_match_the_cards() {
        let logs = snapshot(
            2,
            &[
                0xa025, 0xa001, 0xa003, 0xa004, 0xa016, 0xa017, 0xa018, 0xa019, 0xa020, 0xa026,
                0xa028,
            ],
        );
        let rows = catalog_rows(&logs, &Value::Null, &Value::Null, "", |_| true);
        check_groups(
            &rows,
            false,
            &[("事件记录", 5), ("故障", 3), ("运行时间", 3)],
        );
        assert_eq!(rows[5]["label"], "故障字");
        assert_eq!(rows[7]["label"], "故障码");
        assert!(matches_filter(&rows[7], "全部", "故障", "故障码"));
        let changes = snapshot(2, &[0xa021, 0xa022, 0xa023, 0xa024, 0xa027, 0xffff]);
        let rows = catalog_rows(&changes, &Value::Null, &Value::Null, "", |_| true);
        check_groups(&rows, false, &[("故障", 5), ("其他记录", 1)]);
    }

    #[test]
    fn parameter_history_retains_fault_threshold_records_from_inline_table() {
        let wb: Value = serde_json::from_str(include_str!(
            "../../../../../../catalog/templates/joint-module.rtstudio.json"
        ))
        .unwrap();
        let code = json!({
            "sdoPreview": [
                {"parameterId": 0xD310, "moduleId": "app-fault", "group": "电机过温", "label": "预警温度"}
            ],
            "faultThresholdCards": [
                {
                    "id": "fault-motor_overtemperature",
                    "title": "电机过温",
                    "fields": [{"key": "warningC", "label": "预警温度", "sdoIndex": "0xD310"}]
                }
            ]
        });
        let params = json!({
            "region": 0,
            "rows": [{"key": "0xD310", "index": "0xD310", "value": "80", "unit": "°C"}]
        });
        let rows = catalog_rows(&params, &code, &wb, "configure", |_| true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["key"], "0xD310");
        assert_eq!(module(&rows[0]).1, "故障");
        assert_eq!(heading(&rows[0]), "电机过温");
    }
}
