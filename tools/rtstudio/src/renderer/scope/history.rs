use super::*;

pub(crate) struct HistoryPlot {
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
        "bus_voltage_v" => ("母线电压", "V"),
        "iq_a" => ("q 轴电流", "A"),
        "id_a" => ("d 轴电流", "A"),
        "iq_ref_a" => ("q 轴目标电流", "A"),
        "id_ref_a" => ("d 轴目标电流", "A"),
        "electrical_angle_rad" => ("电角度", "rad"),
        "motor_position_rad" => ("电机轴位置", "rad"),
        "motor_speed_rad_s" => ("电机轴速度", "rad/s"),
        "warning_bits" => ("警告字", ""),
        "output_position_rad" => ("输出轴位置", "rad"),
        "output_speed_rad_s" => ("输出轴速度", "rad/s"),
        "load_torque_nm" => ("负载力矩", "N·m"),
        _ => (id, ""),
    };
    json!({"id":id,"label":label,"unit":unit})
}

impl HistoryPlot {
    pub(crate) fn new(data: &mut Value, live: &ScopeSampleBuffer) -> Result<Self, String> {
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
        if !buf.ingest_delta(&delta) || buf.rows.len() != count || buf.rows[count - 1][0] <= 0. {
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
            let mut baseline: Vec<_> = buf
                .rows
                .iter()
                .take((count / 20).clamp(3, 1000))
                .map(|r| r[col])
                .filter(|v| v.is_finite())
                .collect();
            baseline.sort_by(f64::total_cmp);
            if let Some(&v) = baseline.get(baseline.len() / 2).filter(|&&v| v > 0.) {
                let mut run = 0;
                for (i, row) in buf.rows.iter().enumerate() {
                    run = if row[col] <= v * 0.95 { run + 1 } else { 0 };
                    if run == 3 {
                        let t = buf.rows[i - 2][0];
                        cursors[0] = Some(t);
                        captions.push(format!("A   母线较初段 {v:.2} V 下降 5%   {t:.4} s"));
                        markers.push(json!({"cursor":"A","event":"busVoltageDown5Percent","baselineV":v,"consecutive":3,"timeS":t}));
                        break;
                    }
                }
            }
        }
        if let Some(col) = column("fault_bits") {
            for (prev, row) in buf.rows.iter().zip(buf.rows.iter().skip(1)) {
                if prev[col].is_finite() && row[col].is_finite() && prev[col] != row[col] {
                    let (before, after, t) = (prev[col] as u32, row[col] as u32, row[0]);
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

    pub(crate) fn render(&self) -> AnyElement {
        let end = self.buf.rows.back().unwrap()[0].max(MIN_TIME_SPAN_S);
        let range = signal((0., end));
        let hover = signal(None::<f64>);
        let mut body = view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .gap_1()
            .p_2()
            .font_family(pal::FONT_UI)
            .text_color(pal::TEXT_PRIMARY)
            .bg(pal::app_bg())
            .child(
                view()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .p_1()
                    .child(text("历史波形").text_sm().font_weight(FontWeight::SEMIBOLD))
                    .child(
                        text(self.heading.clone())
                            .text_xs()
                            .text_color(pal::TEXT_SECONDARY),
                    ),
            );
        if !self.captions.is_empty() {
            body = body.child(
                text(self.captions.join("      "))
                    .text_xs()
                    .px_1()
                    .font_weight(FontWeight::SEMIBOLD),
            );
        }
        for (i, id) in self.buf.channels.iter().enumerate() {
            let def = &self.buf.channel_defs[i];
            let mut title = def["label"].as_str().unwrap_or(id).to_string();
            if let Some(unit) = def["unit"].as_str().filter(|s| !s.is_empty()) {
                title.push_str(&format!(" ({unit})"));
            }
            body = body.child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .rounded_lg()
                    .border_1()
                    .border_color(pal::BORDER)
                    .bg(pal::card_bg())
                    .p_1()
                    .child(
                        text(title)
                            .px_2()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(self.chart(id.clone(), range, hover, end)),
            );
        }
        body.into_element()
    }

    fn chart(
        &self,
        id: String,
        range: Signal<(f64, f64)>,
        hover: Signal<Option<f64>>,
        end: f64,
    ) -> AnyElement {
        let size = signal((900_f64, 170_f64));
        let buf = self.buf.clone();
        let [cursor_a, cursor_b] = self.cursors;
        let plot = computed(move || {
            let (x_min, x_max) = range.get();
            let (mut plot, _, _) = build_time_plot(
                &buf,
                &LocalScopeViewParams {
                    visible: std::slice::from_ref(&id),
                    styles: &Default::default(),
                    is_dark: dark(),
                    show_value_labels: false,
                    position_view: PositionView::default(),
                    win_s: x_max - x_min,
                    view_mode: ScopeViewMode::Manual { x_min, x_max },
                    scale_mode: "single",
                    trig_mode: "auto",
                    trig_ch: "",
                    trig_edge: "rising",
                    trig_lvl: 0.,
                    frozen_t: None,
                    min_t_cut: None,
                    cursor_a,
                    cursor_b,
                    px_cols: ((size.get().0 - 145.).round() as usize).clamp(128, 2400),
                    show_overview: false,
                },
            );
            plot.axes["alignTimeAxis"] = true.into();
            plot.axes["emptyHint"] = "无采样".into();
            if id == "fault_bits"
                && let Some(curve) = plot.curves.first_mut()
            {
                plot.axes["bitfield"] = true.into();
                let pts = std::mem::take(&mut curve.points);
                for p in pts {
                    if let Some(&[_, last]) = curve.points.last()
                        && last != p[1]
                    {
                        curve.points.push([p[0], last]);
                    }
                    curve.points.push(p);
                }
            }
            Rc::new(plot)
        });
        let buf = self.buf.clone();
        let drawing = computed(move || {
            let (w, h) = size.get();
            let pos = PositionView::default();
            let read = |curve: &ScopeCurve, t| time_domain::hover_value(&buf, curve, t, &pos);
            paint_scope_plot(&plot.get(), w, h, dark(), hover.get(), Some(&read))
                .0
                .finish()
        });
        pannable_plot(
            hover,
            1.5,
            move |dx| {
                let (_, width, lo, hi) = plot.get_untracked().x_bounds(size.get_untracked(), None);
                if width > 10. {
                    let span = (hi - lo).min(end);
                    let start = (lo - dx * span / width).clamp(0., end - span);
                    range.set((start, start + span));
                }
            },
            move |e| {
                if e.clicks == 2 {
                    range.set((0., end))
                }
            },
        )
        .on_layout(
            move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                size.set((
                    f64::from(b.size.width.0.round()).max(100.),
                    f64::from(b.size.height.0.round()).max(40.),
                ));
            },
        )
        .on_wheel(move |e: &WheelEvent| {
            let (_, dy) = e.delta.xy();
            if dy.abs() < 0.15 {
                return;
            }
            let (left, width, lo, hi) = plot.get_untracked().x_bounds(size.get_untracked(), None);
            if width <= 10. {
                return;
            }
            let fraction = ((f64::from(e.position.x.0) - left) / width).clamp(0., 1.);
            let factor = if dy < 0. { 1. / 1.18 } else { 1.18 };
            let span = ((hi - lo) * factor).clamp(MIN_TIME_SPAN_S, end);
            let start = (lo + (hi - lo - span) * fraction).clamp(0., end - span);
            range.set((start, start + span));
        })
        .child(
            canvas(move || Painter::from(drawing.get()))
                .w_full()
                .h_full(),
        )
        .into_element()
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
        assert!((plot.buf.rows[6][0] - 0.8).abs() < 1e-9);
    }
}
