use super::*;

pub struct HistoryPlot {
    buf: Rc<ScopeSampleBuffer>,
    heading: String,
    captions: Vec<String>,
    cursors: [Option<f64>; 2],
}

fn definition(live: &ScopeSampleBuffer, id: &str, custom_label: Option<&str>) -> Value {
    if let Some(word) = rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
        .iter()
        .position(|&s| s == id)
    {
        let title = rt_shared::drive_error::FAULT_WORD_TITLES[word];
        return json!({"id":id,"label":format!("故障字 · {title}"),"unit":"","color":"#ED4040"});
    }
    if let Some(raw) = custom_label.map(str::trim).filter(|s| !s.is_empty()) {
        if let Some(pos) = raw.rfind('(')
            && raw.ends_with(')')
        {
            let label = raw[..pos].trim();
            let unit = raw[pos + 1..raw.len() - 1].trim();
            if !label.is_empty() {
                return json!({"id": id, "label": label, "unit": unit});
            }
        }
        return json!({"id": id, "label": raw, "unit": ""});
    }
    if let Some(def) = live
        .channels
        .iter()
        .position(|name| name == id)
        .and_then(|i| live.channel_defs.get(i))
        .filter(|d| d["label"].is_string())
    {
        return def.clone();
    }
    let (label, unit) = match id {
        "bus_voltage_v" => ("Tx 母线电压", "V"),
        "input_power_w" => ("Tx 输入功率", "W"),
        "output_power_w" => ("Tx 输出功率", "W"),
        "loss_power_w" => ("Tx 损耗功率", "W"),
        "phase_current_rms_a" => ("Tx 相电流有效值", "A"),
        "iq_a" => ("Tx q 轴电流", "A"),
        "id_a" => ("Tx d 轴电流", "A"),
        "iq_ref_a" => ("Rx q 轴电流", "A"),
        "id_ref_a" => ("Rx d 轴电流", "A"),
        "electrical_angle_rad" => ("Tx 电角度", "rad"),
        "motor_position_rad" => ("Tx 电机轴位置", "rad"),
        "motor_velocity_rad_s" => ("Tx 电机轴速度", "rad/s"),
        "warning_bits" => ("警告字", ""),
        "output_position_rad" => ("Tx 输出轴位置", "rad"),
        "output_velocity_rad_s" => ("Tx 输出轴速度", "rad/s"),
        "load_torque_nm" => ("Tx 负载力矩", "N·m"),
        "em_torque_nm" => ("Tx 电磁力矩", "N·m"),
        _ => (id, ""),
    };
    let dashed = rt_shared::contracts::is_default_dashed_channel(id, None, Some(label));
    json!({"id":id,"label":label,"unit":unit,"dashed":dashed})
}

impl HistoryPlot {
    pub fn new(data: &mut Value, live: &ScopeSampleBuffer) -> Result<Self, String> {
        let mut rows = data
            .as_object_mut()
            .and_then(|o| o.remove("points"))
            .ok_or("缺少采样点")?;
        let rows_ref = rows.as_array_mut().ok_or("采样格式错误")?;
        if data["subsampled"] != false
            || rows_ref.len() < 2
            || rows_ref.len() > 200_000
            || data["samples"].as_u64() != Some(rows_ref.len() as u64)
        {
            return Err("绘图需要 2 至 200000 个连续原始采样点, 建议调整时间范围".into());
        }
        let channels: Vec<_> = data["columns"]
            .as_array()
            .ok_or("缺少通道")?
            .iter()
            .skip(1)
            .filter_map(Value::as_str)
            .collect();
        if !(1..=6).contains(&channels.len()) {
            return Err("绘图需要 1 至 6 个通道".into());
        }
        let defs = channels
            .iter()
            .map(|id| definition(live, id, data["channelLabels"][*id].as_str()))
            .collect::<Vec<_>>();
        let count = rows_ref.len();
        let origin = rows_ref[0][0].as_f64().ok_or("缺少采样时间")?;
        for row in rows_ref {
            if row.as_array().is_none_or(|r| r.len() != channels.len() + 1) {
                return Err("采样列数不匹配".into());
            }
            row[0] = (row[0].as_f64().ok_or("采样时间无效")? - origin).into();
        }
        let mut delta = json!({"channels":channels,"channelDefs":defs,"seq":count});
        delta["rows"] = rows;
        let mut buf = ScopeSampleBuffer::default();
        if !buf.ingest_delta(&delta) || buf.len() != count || buf.time_at(count - 1) <= 0. {
            return Err("历史采样时间异常".into());
        }
        let sn = match data["sn"].as_str() {
            Some("_unassigned") | None => "未填写",
            Some(sn) => sn,
        };
        let start = data["startedAt"].as_str().unwrap_or("").replace('T', " ");
        let heading =
            format!("SN {sn}   ·   {start}   ·   {count} 个采样点   ·   窗口起点 {origin:.4} s");
        let mut captions = Vec::new();
        let mut cursors = [None, None];
        let mut markers = Vec::new();
        let column = |id| {
            buf.channels
                .iter()
                .position(|name| name == id)
                .map(|i| i + 1)
        };
        if let Some(col) = column("bus_voltage_v") {
            let mut baseline: Vec<_> = (0..(count / 20).clamp(3, 1000).min(count))
                .filter_map(|i| buf.raw_value_at(i, col))
                .filter(|v| v.is_finite())
                .collect();
            baseline.sort_by(f64::total_cmp);
            if let Some(&v) = baseline.get(baseline.len() / 2).filter(|&&v| v > 0.) {
                let mut run = 0;
                for i in 0..count {
                    let cur_v = buf.raw_value_at(i, col).unwrap_or(f64::NAN);
                    run = if cur_v <= v * 0.95 { run + 1 } else { 0 };
                    if run == 3 {
                        let t = buf.time_at(i - 2);
                        cursors[0] = Some(t);
                        captions.push(format!("A   母线较初段 {v:.2} V 下降 5%   {t:.4} s"));
                        markers.push(json!({"cursor":"A","event":"busVoltageDown5Percent","baselineV":v,"consecutive":3,"timeS":t}));
                        break;
                    }
                }
            }
        }
        if let Some(col) = column("fault_bits") {
            for i in 1..count {
                let prev_v = buf.raw_value_at(i - 1, col).unwrap_or(f64::NAN);
                let cur_v = buf.raw_value_at(i, col).unwrap_or(f64::NAN);
                if prev_v.is_finite() && cur_v.is_finite() && prev_v != cur_v {
                    let (before, after, t) = (prev_v as u32, cur_v as u32, buf.time_at(i));
                    cursors[1] = Some(t);
                    captions.push(format!(
                        "B   故障字 0x{before:04X} → 0x{after:04X}   {t:.4} s"
                    ));
                    markers.push(json!({"cursor":"B","event":"faultBitsChanged","from":before,"to":after,"timeS":t}));
                    break;
                }
            }
        }
        data["windowStartS"] = origin.into();
        data["markers"] = markers.into();
        Ok(Self {
            buf: Rc::new(buf),
            heading,
            captions,
            cursors,
        })
    }

    pub fn into_scope_data(
        self,
        data: &Value,
        live: &ScopeSampleBuffer,
        scope_frame: &Value,
    ) -> crate::ui::state::HistoryScopeData {
        let mut buf = (*self.buf).clone();
        let mut custom_labels = std::collections::BTreeMap::new();
        if let Some(map) = data["channelLabels"].as_object() {
            for (k, v) in map {
                if let Some(lbl) = v.as_str() {
                    custom_labels.insert(k.clone(), lbl.to_owned());
                }
            }
        }
        buf.channel_defs = crate::ui::state::build_history_channel_defs(
            &buf.channels,
            live,
            scope_frame,
            &custom_labels,
        );
        buf.axis_groups = crate::ui::state::default_history_axis_groups(live);
        let initial_channels = buf.channels.clone();
        let sn = match data["sn"].as_str() {
            Some("_unassigned") | None | Some("") => "未填 SN".to_owned(),
            Some(sn) => format!("SN {sn}"),
        };
        let title = if let Some(t) = data["title"].as_str().filter(|s| !s.trim().is_empty()) {
            format!("历史 · {t}")
        } else {
            format!("历史 · {sn}")
        };
        let subtitle = if self.captions.is_empty() {
            self.heading
        } else {
            format!("{}   |   {}", self.heading, self.captions.join("   "))
        };
        crate::ui::state::HistoryScopeData {
            title,
            subtitle,
            buffer: Rc::new(RefCell::new(buf)),
            initial_channels,
            initial_cursors: self.cursors,
            records_db: None,
            session_id: data["session"].as_i64(),
            calibration_id: data["calibration"].as_i64(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_preserves_sample_spacing_and_keeps_raw_rows_local() {
        let mut data = json!({"columns":["elapsed_s","fault_bits","bus_voltage_v"],"samples":7,
            "points":[[11,0,48],[11.1,0,44],[11.2,0,48],[11.4,0,45],[11.41,8,45],[11.5,8,44],[11.8,8,43]],
            "subsampled":false,"sn":"_unassigned"});
        let plot = HistoryPlot::new(&mut data, &ScopeSampleBuffer::default()).unwrap();
        assert!(data.get("points").is_none());
        assert_eq!(data["windowStartS"], 11.);
        assert_eq!(data["markers"][1]["to"], 8);
        assert!((plot.cursors[0].unwrap() - 0.4).abs() < 1e-9);
        assert!((plot.cursors[1].unwrap() - 0.41).abs() < 1e-9);
        assert!((plot.buf.time_at(6) - 0.8).abs() < 1e-9);
    }
}
