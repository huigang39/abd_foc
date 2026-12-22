use super::*;
use crate::ui::{
    canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, characteristic_view},
    state::with_tracked_data,
    theme::pal,
    widgets::{BtnTone, action_btn, compact_icon_btn, num_input_box},
};
use nsh_core::element::scroll;

const MAX_TORQUE_POINTS: usize = 32;
const MAX_STALL_POINTS: usize = 16;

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
        return Some("最多填写 16 组堵转数据");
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

pub(super) fn render_torque(ctx: &StudioCtx, _block: &Value) -> AnyElement {
    let c_data = ctx.clone();
    let state = computed(move || {
        with_tracked_data(&c_data, false, false, |dc| {
            let ptr = dc.interpolate("{{$actPtr}}");
            let rows = dc
                .resolve("$act/torqueCalibration")
                .as_array()
                .cloned()
                .unwrap_or_default();
            (ptr, rows)
        })
    });
    let ctx = ctx.clone();
    dynamic(move || {
        let (act_ptr, rows) = state.get();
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
                    text(count_txt)
                        .app_class("tabular-nums")
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                )
                .child(add_btn),
        );

        if let Some(err) = validate_torque_rows(&rows) {
            root = root.child(error_banner(err));
        }

        if rows.is_empty() {
            root = root.child(
                view()
                    .w_full()
                    .px_3p5()
                    .py_3()
                    .rounded(px(8.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text("暂无电流—力矩数据, 未配置时将使用电机 Kt 与减速比换算")
                            .text_xs()
                            .text_color(pal::TEXT_MUTED),
                    ),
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
        if let Some(plot) = build_curve_plot(plot_pts, "输出轴力矩", "N·m", [45, 138, 245]) {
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

        root.child(table).into_element()
    })
    .into_element()
}

pub(super) fn render_stall(ctx: &StudioCtx, _block: &Value) -> AnyElement {
    let c_data = ctx.clone();
    let state = computed(move || {
        with_tracked_data(&c_data, false, false, |dc| {
            let ptr = dc.interpolate("{{$actPtr}}");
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
            (ptr, rated_a, rows)
        })
    });
    let ctx = ctx.clone();
    dynamic(move || {
        let (act_ptr, rated_a, rows) = state.get();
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
                        text(count_txt)
                            .app_class("tabular-nums")
                            .text_xs()
                            .text_color(pal::TEXT_MUTED),
                    )
                    .child(add_btn),
            );

        if let Some(err) = validate_stall_rows(&rows) {
            root = root.child(error_banner(err));
        }

        if rows.is_empty() {
            root = root.child(
                view()
                    .w_full()
                    .px_3p5()
                    .py_3()
                    .rounded(px(8.0))
                    .bg(pal::card_subtle())
                    .border_1()
                    .border_color(pal::BORDER)
                    .child(
                        text("暂未配置堵转数据. 实测后点击 [添加数据点] 录入电流与允许持续时间, 再前往 应用 -> 故障 开启堵转保护")
                            .text_xs()
                            .text_color(pal::TEXT_MUTED),
                    ),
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
        if let Some(plot) = build_curve_plot(plot_pts, "允许持续时间", "s", [244, 125, 48]) {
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

        root.child(table).into_element()
    })
    .into_element()
}
