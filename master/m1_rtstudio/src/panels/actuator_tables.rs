use super::*;
use crate::ui::{
    canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, characteristic_view},
    state::with_tracked_data,
    theme::pal,
    widgets::{BtnTone, action_btn, compact_icon_btn, empty_state_compact, num_input_box},
};
use nsh_core::element::scroll;

const MAX_TORQUE_POINTS: usize = 32;
const MAX_STALL_POINTS: usize = 32;

fn round_clean(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

fn commit_array(ctx: &StudioCtx, pointer: String, rows: Vec<Value>) {
    ctx.call_rtcode(
        "project.mutate",
        json!({
            "op": "set_pointer",
            "pointer": pointer,
            "value": Value::Array(rows),
        }),
        None,
    );
}

fn validate_torque_rows(rows: &[Value]) -> Option<&'static str> {
    if rows.is_empty() {
        return None;
    }
    if rows.len() > MAX_TORQUE_POINTS {
        return Some("最多填写 32 个测量点");
    }
    let mut parsed = Vec::with_capacity(rows.len());
    for r in rows {
        let (Some(i), Some(t)) = (r["currentA"].as_f64(), r["torqueNm"].as_f64()) else {
            return Some("请填写有效的电流和力矩");
        };
        if !i.is_finite() || !t.is_finite() || (i == 0.0) != (t == 0.0) || (i < 0.0) != (t < 0.0) {
            return Some("电流与力矩须同号, 零点须同时为 0");
        }
        parsed.push((i, t));
    }
    if parsed
        .windows(2)
        .any(|p| p[0].0 >= p[1].0 || p[0].1 >= p[1].1)
    {
        return Some("按电流升序填写, 力矩须递增");
    }
    if parsed.iter().all(|p| p.0 == 0.0) {
        return Some("至少填写一个非零测量点");
    }
    None
}

fn validate_stall_rows(rows: &[Value]) -> Option<&'static str> {
    if rows.is_empty() {
        return None;
    }
    if rows.len() > MAX_STALL_POINTS {
        return Some("最多填写 32 组堵转数据");
    }
    let mut parsed = Vec::with_capacity(rows.len());
    for r in rows {
        let (Some(i), Some(s)) = (r["currentA"].as_f64(), r["durationS"].as_f64()) else {
            return Some("请填写有效的堵转电流和时间");
        };
        if !i.is_finite() || i <= 0.0 || !s.is_finite() || s <= 0.0 {
            return Some("堵转电流与允许时间须为大于 0 的有限值");
        }
        parsed.push((i, s));
    }
    if parsed.windows(2).any(|p| p[0].0 >= p[1].0) {
        return Some("堵转数据请按电流严格升序填写");
    }
    if parsed.windows(2).any(|p| p[0].1 < p[1].1) {
        return Some("电流越大, 允许堵转时间不能更长");
    }
    None
}

fn build_curve_plot(
    points: Vec<[f64; 2]>,
    label: &str,
    y_unit: &str,
    rgb: [u8; 3],
) -> Option<ScopePlot> {
    if points.len() < 2 {
        return None;
    }
    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    for p in &points {
        x_min = x_min.min(p[0]);
        x_max = x_max.max(p[0]);
    }
    if !x_min.is_finite() || !x_max.is_finite() {
        return None;
    }
    let span = (x_max - x_min).max(1.0);
    let pad_min = if x_min >= 0.0 {
        (x_min - span * 0.04).max(0.0)
    } else {
        x_min - span * 0.04
    };
    let pad_max = x_max + span * 0.04;
    Some(ScopePlot {
        axes: json!({
            "compact": true,
            "xMin": pad_min,
            "xMax": pad_max,
            "xUnit": "A",
        }),
        curves: vec![ScopeCurve {
            label: label.into(),
            source_col: 0,
            unit: y_unit.into(),
            rgb,
            points,
            right_axis: false,
            pattern: CurvePattern::Solid,
            line_width: 2.0,
            point_size: 5.5,
            normalization: None,
            latest: None,
            overview: Vec::new(),
        }],
    })
}

fn error_banner(message: &str) -> AnyElement {
    view()
        .w_full()
        .px_3()
        .py_2()
        .rounded(px(7.0))
        .bg(pal::DANGER_SOFT)
        .border_1()
        .border_color(pal::DANGER_BORDER)
        .child(text(message.to_owned()).text_xs().text_color(pal::DANGER))
        .into_element()
}

fn index_badge(index: Option<&str>) -> AnyElement {
    let Some(idx) = index.filter(|s| !s.is_empty()) else {
        return view().into_element();
    };
    view()
        .px_2()
        .py_0p5()
        .rounded(px(5.0))
        .bg(pal::card_subtle())
        .border_1()
        .border_color(pal::BORDER)
        .child(
            text(idx.to_owned())
                .app_class("tabular-nums")
                .text_xs()
                .font_family(pal::FONT_MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_color(pal::TEXT_SECONDARY),
        )
        .into_element()
}

pub(super) fn render_torque(ctx: &StudioCtx, _block: &Value) -> AnyElement {
    let c_data = ctx.clone();
    let state = computed(move || {
        with_tracked_data(&c_data, false, false, |dc| {
            let ptr = dc.interpolate("{{$actPtr}}");
            let index = dc.code["sdoFieldIndices"]["$act/torqueCalibration"]
                .as_str()
                .map(str::to_owned);
            let rows = dc
                .resolve("$act/torqueCalibration")
                .as_array()
                .cloned()
                .unwrap_or_default();
            (ptr, index, rows)
        })
    });
    let ctx = ctx.clone();
    dynamic(move || {
        let (act_ptr, sdo_index, rows) = state.get();
        let target_ptr = format!("{act_ptr}/torqueCalibration");
        let count_txt = format!("{} / {} 组数据点", rows.len(), MAX_TORQUE_POINTS);

        let c_add = ctx.clone();
        let ptr_add = target_ptr.clone();
        let rows_add = rows.clone();
        let add_btn = action_btn(
            "添加数据点",
            Some("plus"),
            BtnTone::Outline,
            rows.len() >= MAX_TORQUE_POINTS,
            move || {
                let mut next = rows_add.clone();
                let (next_i, next_t) = match next.last() {
                    Some(last) => {
                        let i = last["currentA"].as_f64().unwrap_or(0.0);
                        let t = last["torqueNm"].as_f64().unwrap_or(0.0);
                        (round_clean(i + 1.0), round_clean(t + 1.0))
                    }
                    None => (0.0, 0.0),
                };
                next.push(json!({"currentA": next_i, "torqueNm": next_t}));
                commit_array(&c_add, ptr_add.clone(), next);
            },
        );

        let mut root = view().flex().flex_col().w_full().gap_2p5().child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(index_badge(sdo_index.as_deref()))
                        .child(
                            text(count_txt)
                                .app_class("tabular-nums")
                                .text_xs()
                                .text_color(pal::TEXT_MUTED),
                        ),
                )
                .child(add_btn),
        );

        let validation_err = validate_torque_rows(&rows);

        if rows.is_empty() {
            if let Some(err) = validation_err {
                root = root.child(error_banner(err));
            }
            root = root.child(
                view()
                    .w_full()
                    .rounded(px(8.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(empty_state_compact(
                        "table",
                        "暂无电流力矩数据, 未配置时将使用电机 Kt 与减速比换算",
                    )),
            );
            return root.into_element();
        }

        let plot_pts: Vec<[f64; 2]> = rows
            .iter()
            .filter_map(|r| {
                let (i, t) = (r["currentA"].as_f64()?, r["torqueNm"].as_f64()?);
                (i.is_finite() && t.is_finite()).then_some([i, t])
            })
            .collect();
        let torque_plot = build_curve_plot(plot_pts, "输出轴力矩", "N·m", [45, 138, 245]);

        let header = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                text("#")
                    .w(px(28.0))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text("电流")
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text("输出轴力矩")
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text("Kt (N·m/A)")
                    .w(px(76.0))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(view().w(px(28.0)).flex_shrink_0());

        let mut list = view().flex().flex_col().w_full();
        for (idx, row) in rows.iter().enumerate() {
            let cur_a = row["currentA"].as_f64();
            let tq_nm = row["torqueNm"].as_f64();
            let kt_txt = cur_a
                .zip(tq_nm)
                .filter(|(i, _)| i.abs() > 1e-9)
                .map(|(i, t)| format!("{:.3}", t / i))
                .unwrap_or_else(|| "-".into());

            let c_i = ctx.clone();
            let ptr_i = target_ptr.clone();
            let rows_i = rows.clone();
            let input_i = num_input_box(cur_a, "A", None, false, None, false, move |v| {
                let mut next = rows_i.clone();
                if let Some(item) = next.get_mut(idx) {
                    item["currentA"] = json!(v);
                }
                commit_array(&c_i, ptr_i.clone(), next);
            });

            let c_t = ctx.clone();
            let ptr_t = target_ptr.clone();
            let rows_t = rows.clone();
            let input_t = num_input_box(tq_nm, "N·m", None, false, None, false, move |v| {
                let mut next = rows_t.clone();
                if let Some(item) = next.get_mut(idx) {
                    item["torqueNm"] = json!(v);
                }
                commit_array(&c_t, ptr_t.clone(), next);
            });

            let c_d = ctx.clone();
            let ptr_d = target_ptr.clone();
            let rows_d = rows.clone();
            let del_cell = compact_icon_btn("trash", "删除数据点", false, move || {
                let mut next = rows_d.clone();
                if idx < next.len() {
                    next.remove(idx);
                    commit_array(&c_d, ptr_d.clone(), next);
                }
            });

            let r_el = view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .when(idx > 0, |v| v.border_t_1().border_color(pal::BORDER))
                .child(
                    text(format!("{}", idx + 1))
                        .app_class("tabular-nums")
                        .w(px(28.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_MUTED),
                )
                .child(view().flex_1().min_w(px(0.0)).child(input_i))
                .child(view().flex_1().min_w(px(0.0)).child(input_t))
                .child(
                    text(kt_txt)
                        .app_class("tabular-nums")
                        .w(px(76.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(
                    view()
                        .w(px(28.0))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(del_cell),
                );
            list = list.child(r_el);
        }

        let body_el = if rows.len() > 8 {
            scroll().w_full().h(px(336.0)).child(list).into_element()
        } else {
            list.into_element()
        };

        let table = view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .border_color(pal::BORDER)
            .child(header)
            .child(body_el);

        root = root.child(table);
        if let Some(err) = validation_err {
            root = root.child(error_banner(err));
        }
        if let Some(plot) = torque_plot {
            root = root.child(
                view()
                    .w_full()
                    .h(px(200.0))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(characteristic_view(plot, "actuator-torque-curve")),
            );
        }
        root.into_element()
    })
    .into_element()
}

pub(super) fn render_stall(ctx: &StudioCtx, _block: &Value) -> AnyElement {
    let c_data = ctx.clone();
    let state = computed(move || {
        with_tracked_data(&c_data, false, false, |dc| {
            let ptr = dc.interpolate("{{$actPtr}}");
            let index = dc.code["sdoFieldIndices"]["$act/stallCurve"]
                .as_str()
                .map(str::to_owned);
            let rated_a = dc
                .resolve("$act/motor/ratedCurrentA")
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(10.0);
            let rows = dc
                .resolve("$act/stallCurve")
                .as_array()
                .cloned()
                .unwrap_or_default();
            (ptr, index, rated_a, rows)
        })
    });
    let ctx = ctx.clone();
    dynamic(move || {
        let (act_ptr, sdo_index, rated_a, rows) = state.get();
        let target_ptr = format!("{act_ptr}/stallCurve");
        let count_txt = format!("{} / {} 组数据点", rows.len(), MAX_STALL_POINTS);

        let c_add = ctx.clone();
        let ptr_add = target_ptr.clone();
        let rows_add = rows.clone();
        let add_btn = action_btn(
            "添加数据点",
            Some("plus"),
            BtnTone::Outline,
            rows.len() >= MAX_STALL_POINTS,
            move || {
                let mut next = rows_add.clone();
                let (next_i, next_s) = match next.last() {
                    Some(last) => {
                        let i = last["currentA"].as_f64().unwrap_or(rated_a);
                        let s = last["durationS"].as_f64().unwrap_or(10.0);
                        (round_clean(i + 5.0), round_clean((s * 0.5).max(0.5)))
                    }
                    None => (round_clean(rated_a.max(1.0)), 60.0),
                };
                next.push(json!({"currentA": next_i, "durationS": next_s}));
                commit_array(&c_add, ptr_add.clone(), next);
            },
        );

        let mut root = view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2p5()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(index_badge(sdo_index.as_deref()))
                            .child(
                                text(count_txt)
                                    .app_class("tabular-nums")
                                    .text_xs()
                                    .text_color(pal::TEXT_MUTED),
                            ),
                    )
                    .child(add_btn),
            );

        let stall_err = validate_stall_rows(&rows);

        if rows.is_empty() {
            if let Some(err) = stall_err {
                root = root.child(error_banner(err));
            }
            root = root.child(
                view()
                    .w_full()
                    .rounded(px(8.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(empty_state_compact(
                        "shield",
                        "暂未配置堵转数据, 实测后点击\"添加数据点\"录入电流与允许持续时间, 再前往 应用 → 故障 开启堵转保护",
                    )),
            );
            return root.into_element();
        }

        let plot_pts: Vec<[f64; 2]> = rows
            .iter()
            .filter_map(|r| {
                let (i, s) = (r["currentA"].as_f64()?, r["durationS"].as_f64()?);
                (i.is_finite() && i > 0.0 && s.is_finite() && s > 0.0).then_some([i, s])
            })
            .collect();
        let stall_plot = build_curve_plot(plot_pts, "允许持续时间", "s", [244, 125, 48]);

        let header = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                text("#")
                    .w(px(28.0))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text("电流")
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text("允许时间")
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(view().w(px(28.0)).flex_shrink_0());

        let mut list = view().flex().flex_col().w_full();
        for (idx, row) in rows.iter().enumerate() {
            let cur_a = row["currentA"].as_f64();
            let dur_s = row["durationS"].as_f64();

            let c_i = ctx.clone();
            let ptr_i = target_ptr.clone();
            let rows_i = rows.clone();
            let input_i = num_input_box(cur_a, "A", Some(0.0), true, None, false, move |v| {
                let mut next = rows_i.clone();
                if let Some(item) = next.get_mut(idx) {
                    item["currentA"] = json!(v);
                }
                commit_array(&c_i, ptr_i.clone(), next);
            });

            let c_s = ctx.clone();
            let ptr_s = target_ptr.clone();
            let rows_s = rows.clone();
            let input_s = num_input_box(dur_s, "s", Some(0.0), true, None, false, move |v| {
                let mut next = rows_s.clone();
                if let Some(item) = next.get_mut(idx) {
                    item["durationS"] = json!(v);
                }
                commit_array(&c_s, ptr_s.clone(), next);
            });

            let c_d = ctx.clone();
            let ptr_d = target_ptr.clone();
            let rows_d = rows.clone();
            let del_cell = compact_icon_btn("trash", "删除数据点", false, move || {
                let mut next = rows_d.clone();
                if idx < next.len() {
                    next.remove(idx);
                    commit_array(&c_d, ptr_d.clone(), next);
                }
            });

            let r_el = view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .when(idx > 0, |v| v.border_t_1().border_color(pal::BORDER))
                .child(
                    text(format!("{}", idx + 1))
                        .app_class("tabular-nums")
                        .w(px(28.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_MUTED),
                )
                .child(view().flex_1().min_w(px(0.0)).child(input_i))
                .child(view().flex_1().min_w(px(0.0)).child(input_s))
                .child(
                    view()
                        .w(px(28.0))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(del_cell),
                );
            list = list.child(r_el);
        }

        let body_el = if rows.len() > 8 {
            scroll().w_full().h(px(336.0)).child(list).into_element()
        } else {
            list.into_element()
        };

        let table = view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .border_color(pal::BORDER)
            .child(header)
            .child(body_el);

        root = root.child(table);
        if let Some(err) = stall_err {
            root = root.child(error_banner(err));
        }
        if let Some(plot) = stall_plot {
            root = root.child(
                view()
                    .w_full()
                    .h(px(180.0))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(characteristic_view(plot, "actuator-stall-curve")),
            );
        }
        root.into_element()
    })
    .into_element()
}

fn parse_sdo_curve_points(entry: &Value) -> Vec<[f64; 2]> {
    entry["points"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|pt| {
            let arr = pt.as_array()?;
            let x = arr.first()?.as_f64()?;
            let y = arr.get(1)?.as_f64()?;
            (x.is_finite() && y.is_finite()).then_some([x, y])
        })
        .collect()
}

fn curve_points_equal(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(p, q)| {
            (p[0] as f32).to_bits() == (q[0] as f32).to_bits()
                && (p[1] as f32).to_bits() == (q[1] as f32).to_bits()
        })
}

pub(crate) fn render_sdo_curve(
    ctx: &StudioCtx,
    entry: &Value,
    offline: bool,
    motor_enabled: bool,
) -> AnyElement {
    let is_torque = entry["sdoId"].as_u64() == Some(0x1501);
    let max_points = if is_torque {
        MAX_TORQUE_POINTS
    } else {
        MAX_STALL_POINTS
    };
    let sdo_key = entry["id"]
        .as_str()
        .unwrap_or(if is_torque { "sdo.1501" } else { "sdo.1601" })
        .to_owned();
    let index_txt = entry["index"]
        .as_str()
        .unwrap_or(if is_torque { "0x1501" } else { "0x1601" })
        .to_owned();
    let device_pts = Rc::new(parse_sdo_curve_points(entry));
    let init_pts = if offline {
        (*device_pts).clone()
    } else {
        ctx.sdo_drafts
            .with_untracked(|m| {
                m.get(&sdo_key)
                    .and_then(|v| parse_sdo_curve_points(&json!({"points": v})).into())
                    .filter(|pts: &Vec<[f64; 2]>| !pts.is_empty() || m.contains_key(&sdo_key))
            })
            .unwrap_or_else(|| (*device_pts).clone())
    };
    let staged_modified = !offline && entry["modified"] == true;
    let writable = !offline && entry["writable"] == true;
    let readonly = !writable || motor_enabled;
    let draft = signal(init_pts);
    let entry_for_draft = entry.clone();
    let ctx = ctx.clone();

    dynamic(move || {
        let rows = draft.get();
        let dirty = !curve_points_equal(&rows, &device_pts);
        let row_values: Vec<Value> = rows
            .iter()
            .map(|p| {
                if is_torque {
                    json!({"currentA": p[0], "torqueNm": p[1]})
                } else {
                    json!({"currentA": p[0], "durationS": p[1]})
                }
            })
            .collect();
        let validation_err = if is_torque {
            validate_torque_rows(&row_values)
        } else {
            validate_stall_rows(&row_values)
        };
        if writable {
            if dirty && validation_err.is_none() {
                let pts_json: Vec<Value> = rows.iter().map(|p| json!([p[0], p[1]])).collect();
                ctx.set_sdo_draft(&entry_for_draft, Some(Value::Array(pts_json)));
            } else {
                ctx.set_sdo_draft(&entry_for_draft, None);
            }
        }
        let count_txt = format!("{} / {} 组数据点", rows.len(), max_points);

        let mut left = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(index_badge(Some(&index_txt)))
            .child(
                text(count_txt)
                    .app_class("tabular-nums")
                    .text_xs()
                    .text_color(pal::TEXT_MUTED),
            );
        if staged_modified {
            left = left.child(
                text("已写入 RAM")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::WARNING),
            );
        }
        if dirty {
            left = left.child(
                text("待写入")
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::ACCENT_BLUE),
            );
        }
        if writable && motor_enabled {
            left = left.child(text("需停机修改").text_xs().text_color(pal::TEXT_MUTED));
        }

        let mut actions = view().flex().flex_row().items_center().gap_1p5();
        if writable {
            if dirty {
                let d_reset = draft;
                let base_pts = Rc::clone(&device_pts);
                actions = actions.child(action_btn(
                    "撤销",
                    None,
                    BtnTone::Outline,
                    false,
                    move || {
                        d_reset.set((*base_pts).clone());
                    },
                ));
                let c_apply = ctx.clone();
                let key_apply = sdo_key.clone();
                let pts_apply = rows.clone();
                actions = actions.child(action_btn(
                    "应用",
                    None,
                    BtnTone::Primary,
                    readonly || validation_err.is_some(),
                    move || {
                        let pts_json: Vec<Value> =
                            pts_apply.iter().map(|p| json!([p[0], p[1]])).collect();
                        crate::ui::state::sdo::SdoAction::Write
                            .send(&c_apply, json!({"key": key_apply, "points": pts_json}));
                    },
                ));
            }
            let d_add = draft;
            let rows_add = rows.clone();
            actions = actions.child(action_btn(
                "添加数据点",
                Some("plus"),
                BtnTone::Outline,
                readonly || rows.len() >= max_points,
                move || {
                    let mut next = rows_add.clone();
                    let pt = match next.last() {
                        Some(&[i, y]) if is_torque => [round_clean(i + 1.0), round_clean(y + 1.0)],
                        Some(&[i, y]) => [round_clean(i + 5.0), round_clean((y * 0.5).max(0.5))],
                        None if is_torque => [0.0, 0.0],
                        None => [10.0, 60.0],
                    };
                    next.push(pt);
                    d_add.set(next);
                },
            ));
        }

        let mut root = view().flex().flex_col().w_full().gap_2p5().child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(left)
                .child(actions),
        );

        if rows.is_empty() {
            if let Some(err) = validation_err {
                root = root.child(error_banner(err));
            }
            let empty_msg = if is_torque {
                "暂无电流力矩数据, 未配置时将使用电机 Kt 与减速比换算"
            } else {
                "暂未配置堵转数据"
            };
            root = root.child(
                view()
                    .w_full()
                    .rounded(px(8.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(empty_state_compact(
                        if is_torque { "table" } else { "shield" },
                        empty_msg,
                    )),
            );
            return root.into_element();
        }

        let plot_pts: Vec<[f64; 2]> = rows
            .iter()
            .copied()
            .filter(|p| is_torque || (p[0] > 0.0 && p[1] > 0.0))
            .collect();
        let plot = if is_torque {
            build_curve_plot(plot_pts, "输出轴力矩", "N·m", [45, 138, 245])
        } else {
            build_curve_plot(plot_pts, "允许持续时间", "s", [244, 125, 48])
        };

        let mut header = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py_1p5()
            .bg(pal::card_subtle())
            .border_b_1()
            .border_color(pal::BORDER)
            .child(
                text("#")
                    .w(px(28.0))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text("电流")
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            )
            .child(
                text(if is_torque {
                    "输出轴力矩"
                } else {
                    "允许时间"
                })
                .flex_1()
                .min_w(px(0.0))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
            );
        if is_torque {
            header = header.child(
                text("Kt (N·m/A)")
                    .w(px(76.0))
                    .flex_shrink_0()
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(pal::TEXT_MUTED),
            );
        }
        if writable {
            header = header.child(view().w(px(28.0)).flex_shrink_0());
        }

        let mut list = view().flex().flex_col().w_full();
        for (idx, &[cur_a, val_y]) in rows.iter().enumerate() {
            let d_x = draft;
            let rows_x = rows.clone();
            let input_x = num_input_box(
                Some(cur_a),
                "A",
                if is_torque { None } else { Some(0.0) },
                !is_torque,
                None,
                readonly,
                move |v| {
                    let mut next = rows_x.clone();
                    if let Some(pt) = next.get_mut(idx) {
                        pt[0] = v;
                    }
                    d_x.set(next);
                },
            );

            let d_y = draft;
            let rows_y = rows.clone();
            let input_y = num_input_box(
                Some(val_y),
                if is_torque { "N·m" } else { "s" },
                if is_torque { None } else { Some(0.0) },
                !is_torque,
                None,
                readonly,
                move |v| {
                    let mut next = rows_y.clone();
                    if let Some(pt) = next.get_mut(idx) {
                        pt[1] = v;
                    }
                    d_y.set(next);
                },
            );

            let mut r_el = view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .when(idx > 0, |v| v.border_t_1().border_color(pal::BORDER))
                .child(
                    text(format!("{}", idx + 1))
                        .app_class("tabular-nums")
                        .w(px(28.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_MUTED),
                )
                .child(view().flex_1().min_w(px(0.0)).child(input_x))
                .child(view().flex_1().min_w(px(0.0)).child(input_y));

            if is_torque {
                let kt_txt = if cur_a.abs() > 1e-9 {
                    format!("{:.3}", val_y / cur_a)
                } else {
                    "-".into()
                };
                r_el = r_el.child(
                    text(kt_txt)
                        .app_class("tabular-nums")
                        .w(px(76.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_SECONDARY),
                );
            }
            if writable {
                let d_del = draft;
                let rows_del = rows.clone();
                let del_cell = compact_icon_btn("trash", "删除数据点", readonly, move || {
                    let mut next = rows_del.clone();
                    if idx < next.len() {
                        next.remove(idx);
                        d_del.set(next);
                    }
                });
                r_el = r_el.child(
                    view()
                        .w(px(28.0))
                        .flex_shrink_0()
                        .flex()
                        .justify_end()
                        .child(del_cell),
                );
            }
            list = list.child(r_el);
        }

        let body_el = if rows.len() > 8 {
            scroll().w_full().h(px(336.0)).child(list).into_element()
        } else {
            list.into_element()
        };

        let table = view()
            .flex()
            .flex_col()
            .w_full()
            .rounded(px(8.0))
            .overflow_hidden()
            .border_1()
            .border_color(pal::BORDER)
            .child(header)
            .child(body_el);

        root = root.child(table);
        if let Some(err) = validation_err {
            root = root.child(error_banner(err));
        }
        if let Some(plot) = plot {
            let plot_id = if is_torque {
                "sdo-actuator-torque-curve"
            } else {
                "sdo-actuator-stall-curve"
            };
            root = root.child(
                view()
                    .w_full()
                    .h(px(180.0))
                    .rounded(px(8.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(characteristic_view(plot, plot_id)),
            );
        }
        root.into_element()
    })
    .into_element()
}
