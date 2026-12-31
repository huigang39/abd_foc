use super::*;
use crate::ui::widgets::{
    choice_bar_reactive, empty_state, empty_state_warning, empty_state_with_hint,
};
use crate::ui::{
    canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, characteristic_view},
    theme::pal,
};
use nsh_core::element::blocking;
use rt_shared::friction::curve;

const FRICTION_RESULT: &str = "op::friction_result";
const RIPPLE_RESULT: &str = "op::harmonic_reducer_torque_ripple_result";
const ZERO_RESULT: &str = "op::zero_result";
const SELECTION_OVERLAY: &str = "all";
const TEMP_TARGET_COLD_C: u64 = 30;
const TEMP_TARGET_WARM_C: u64 = 50;
const TEMP_TARGET_HOT_C: u64 = 70;
const MIN_OVERLAY_TEMPERATURES: usize = 2;
const COLOR_TEMP_COLD_RGB: [u8; 3] = [45, 138, 245];
const COLOR_TEMP_WARM_RGB: [u8; 3] = [244, 125, 48];
const COLOR_TEMP_HOT_RGB: [u8; 3] = [220, 62, 72];
const COLOR_TEMP_DEFAULT_RGB: [u8; 3] = [16, 163, 127];
const FRICTION_AXIS_PADDING: f64 = 1.04;
const FIT_CURVE_LINE_WIDTH: f32 = 2.5;
const SINGLE_SAMPLE_POINT_SIZE: f32 = 6.5;
const OVERLAY_SAMPLE_POINT_SIZE: f32 = 5.5;
const TRANSIENT_CURRENT_LINE_WIDTH: f32 = 1.8;
const TRANSIENT_VELOCITY_LINE_WIDTH: f32 = 1.3;

pub(super) fn panel(id: &str) -> Option<Value> {
    let (title, kind) = match id {
        FRICTION_RESULT => ("摩擦特性", "friction_result"),
        RIPPLE_RESULT => (
            "谐波减速机力矩倍频特性",
            "harmonic_reducer_torque_ripple_result",
        ),
        ZERO_RESULT => ("力矩传感器零位与滞回特性", "zero_result"),
        _ => return None,
    };
    Some(json!({
        "id":id, "title":title, "icon":"scope", "closable":true,
        "layout":"fill", "blocks":[{"kind":kind}]
    }))
}

fn parameter(state: &Value, key: &str) -> Option<f64> {
    if state["connected"] != true {
        return None;
    }
    let entry = state["sdoEntries"]
        .as_array()?
        .iter()
        .find(|v| v["id"] == key && v["preview"] != true)?;
    entry["activeValue"]
        .as_f64()
        .or_else(|| entry["value"].as_f64())
        .filter(|v| v.is_finite())
}

fn saved_friction(state: &Value) -> Option<Value> {
    let p = |k| parameter(state, k);
    let archived = &state["savedFrictionResult"];
    if state["connected"] == true && archived["samples"].is_array() {
        return Some(archived.clone());
    }
    Some(json!({
        "coulomb":p("sdo.E201")?, "viscous":p("sdo.E202")?,
        "positive":p("sdo.E205")?, "negative":p("sdo.E206")?,
        "width":p("sdo.E207")?, "bias":0., "samples":[],
        "modelBound":p("sdo.9302")?.min(5.),
        "lugre":{"sigma0":p("sdo.E208"), "sigma1":p("sdo.E209")}
    }))
}

fn open_result_panel(ctx: &StudioCtx, kind: &str, panel_id: &str) {
    let doc = ctx.workbench.get_untracked();
    let active = ctx.active_workspace.get_untracked();
    if active == super::hardware_test::TEST_WORKSPACE_ID {
        ctx.focus_or_open_dock_panel(Some(&active), panel_id);
    } else if let Some(target) = crate::ui::workbench::panels::find(&doc, kind, &active) {
        ctx.focus_or_open_dock_panel(Some(target.workspace), target.id);
    } else if let Some((workspace, _)) = ctx.scope_target() {
        ctx.focus_or_open_dock_panel(Some(&workspace), panel_id);
    }
}

fn completed_torque_results(
    prev: &mut [Option<String>; 2],
    connected: bool,
    phases: &[Option<String>; 2],
) -> Vec<(&'static str, &'static str)> {
    if !connected {
        *prev = [None, None];
        return Vec::new();
    }
    let mut opened = Vec::new();
    for (slot, (kind, panel_id)) in [
        ("harmonic_reducer_torque_ripple_result", RIPPLE_RESULT),
        ("zero_result", ZERO_RESULT),
    ]
    .into_iter()
    .enumerate()
    {
        let next = phases[slot].clone();
        let last = std::mem::replace(&mut prev[slot], next.clone());
        if last.as_deref() == Some("running") && next.as_deref() == Some("pending_confirm") {
            opened.push((kind, panel_id));
        }
    }
    opened
}

pub(super) fn bind(ctx: &StudioCtx) {
    let full = ctx.link_full;
    let result = computed(move || {
        let state = full.get();
        if state["connected"] != true {
            return None;
        }
        let result = &state["frictionResult"];
        if !result.is_object() {
            return None;
        }
        Some((
            result["start"].as_u64(),
            result["error"].as_str().map(str::to_owned),
        ))
    });
    let ctx_friction = ctx.clone();
    effect(move || {
        if result.get().is_none() {
            return;
        }
        open_result_panel(&ctx_friction, "friction_result", FRICTION_RESULT);
    });

    let fast = ctx.link_fast;
    let torque_phases = computed(move || {
        let state = fast.get();
        let connected = state["connected"] == true;
        let phase_of = |id: &str| {
            state["workflows"]
                .as_array()
                .and_then(|list| list.iter().find(|w| w["id"] == id))
                .and_then(|w| w["phase"].as_str())
                .map(str::to_owned)
        };
        (
            connected,
            [
                phase_of("harmonic_reducer_torque_ripple"),
                phase_of("load_torque_zero"),
            ],
        )
    });
    let ctx_torque = ctx.clone();
    let prev = std::cell::RefCell::new([None, None]);
    effect(move || {
        let (connected, phases) = torque_phases.get();
        for (kind, panel_id) in completed_torque_results(&mut prev.borrow_mut(), connected, &phases)
        {
            open_result_panel(&ctx_torque, kind, panel_id);
        }
    });
}

#[derive(Clone, PartialEq)]
enum Selection {
    Single(Value, Option<u64>),
    Overlay(Vec<Value>),
}

fn resolve_selection(report: &Value, selected: &str) -> Selection {
    let models = report["temperatures"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if selected == SELECTION_OVERLAY && models.len() >= MIN_OVERLAY_TEMPERATURES {
        return Selection::Overlay(models);
    }
    let pick = selected.parse::<u64>().ok();
    let data = models
        .into_iter()
        .find(|p| p["targetC"].as_u64() == pick)
        .unwrap_or_else(|| report.clone());
    let target = data["targetC"].as_u64();
    Selection::Single(data, target)
}

fn temp_rgb(target: u64) -> [u8; 3] {
    match target {
        TEMP_TARGET_COLD_C => COLOR_TEMP_COLD_RGB,
        TEMP_TARGET_WARM_C => COLOR_TEMP_WARM_RGB,
        TEMP_TARGET_HOT_C => COLOR_TEMP_HOT_RGB,
        _ => COLOR_TEMP_DEFAULT_RGB,
    }
}

fn temp_color(target: u64) -> AdaptiveColor {
    let [r, g, b] = temp_rgb(target);
    let hex = (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b);
    AdaptiveColor::rgb(hex, hex)
}

fn fit(result: &Value) -> Option<ScopePlot> {
    let curve::FrictionCurve {
        samples,
        model,
        bound,
    } = curve::fit(result)?;
    let series = |label: &str, rgb, points, line_width, point_size| ScopeCurve {
        label: label.into(),
        source_col: 0,
        unit: "A".into(),
        rgb,
        points,
        right_axis: false,
        pattern: CurvePattern::Solid,
        line_width,
        point_size,
        normalization: None,
        latest: None,
        overview: Vec::new(),
    };
    Some(ScopePlot {
        axes: json!({
            "compact": true,
            "xMin": -bound * FRICTION_AXIS_PADDING,
            "xMax": bound * FRICTION_AXIS_PADDING,
            "xUnit": "rad/s"
        }),
        curves: vec![
            series("拟合", COLOR_TEMP_WARM_RGB, model, FIT_CURVE_LINE_WIDTH, 0.),
            series(
                "实测",
                COLOR_TEMP_COLD_RGB,
                samples,
                0.,
                SINGLE_SAMPLE_POINT_SIZE,
            ),
        ],
    })
}

fn fit_overlay(models: &[Value]) -> Option<ScopePlot> {
    let mut bound = 0.0_f64;
    let mut fitted = Vec::new();
    let mut measured = Vec::new();
    let series = |label: String, rgb, points, line_width, point_size, source_col| ScopeCurve {
        label,
        source_col,
        unit: "A".into(),
        rgb,
        points,
        right_axis: false,
        pattern: CurvePattern::Solid,
        line_width,
        point_size,
        normalization: None,
        latest: None,
        overview: Vec::new(),
    };
    for (idx, item) in models.iter().enumerate() {
        let Some(curve::FrictionCurve {
            samples,
            model,
            bound: item_bound,
        }) = curve::fit(item)
        else {
            continue;
        };
        let target = item["targetC"].as_u64().unwrap_or(0);
        let rgb = temp_rgb(target);
        bound = bound.max(item_bound);
        let tag = if target > 0 {
            format!("{target}°C")
        } else {
            format!("温点 {}", idx + 1)
        };
        fitted.push(series(
            format!("{tag} 拟合"),
            rgb,
            model,
            FIT_CURVE_LINE_WIDTH,
            0.,
            idx * 2,
        ));
        if !samples.is_empty() {
            measured.push(series(
                format!("{tag} 实测"),
                rgb,
                samples,
                0.,
                OVERLAY_SAMPLE_POINT_SIZE,
                idx * 2 + 1,
            ));
        }
    }
    if fitted.is_empty() || bound <= 0.0 {
        return None;
    }
    fitted.extend(measured);
    Some(ScopePlot {
        axes: json!({
            "compact": true,
            "xMin": -bound * FRICTION_AXIS_PADDING,
            "xMax": bound * FRICTION_AXIS_PADDING,
            "xUnit": "rad/s"
        }),
        curves: fitted,
    })
}

fn chart_header(title: &str, details: AnyElement) -> AnyElement {
    scroll()
        .horizontal()
        .w_full()
        .h(px(32.))
        .flex_shrink_0()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .px_3()
                .h(px(32.))
                .child(
                    text(title.to_owned())
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(details),
        )
        .into_element()
}

fn history(
    ctx: &StudioCtx,
    workflow: &'static str,
    session: Value,
    target: Option<u64>,
) -> Signal<Option<Rc<Value>>> {
    let result = signal(None);
    let orch = ctx.orch.clone();
    spawn(async move {
        let params = json!({"workflow":workflow,"deviceSessionId":session,"targetC":target});
        let response =
            blocking(move || orch.call("rtlink", "records.characteristic", params)).await;
        let data = match response {
            Ok(Ok(value)) => value,
            Ok(Err(error)) => json!({"error":error}),
            Err(_) => json!({"error":"读取录波失败"}),
        };
        result.set(Some(Rc::new(data)));
    });
    result
}

fn history_many(
    ctx: &StudioCtx,
    workflow: &'static str,
    session: Value,
    targets: Vec<u64>,
) -> Signal<Option<Rc<Vec<(u64, Value)>>>> {
    let result = signal(None);
    let orch = ctx.orch.clone();
    spawn(async move {
        let rows = blocking(move || {
            targets
                .into_iter()
                .map(|target| {
                    let params = json!({
                        "workflow": workflow,
                        "deviceSessionId": session,
                        "targetC": target,
                    });
                    let data = match orch.call("rtlink", "records.characteristic", params) {
                        Ok(value) => value,
                        Err(error) => json!({"error": error}),
                    };
                    (target, data)
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        result.set(Some(Rc::new(rows)));
    });
    result
}

fn trace_plot(rows: &Value) -> Option<ScopePlot> {
    let rows = rows.as_array()?;
    let x0 = rows.first()?[0].as_f64()?;
    let x1 = rows.last()?[0].as_f64()?;
    if x1 <= x0 {
        return None;
    }
    let series = |column: usize, label: &str, unit: &str, rgb, right_axis| -> Option<ScopeCurve> {
        let points = rows
            .iter()
            .map(|r| Some([r[0].as_f64()?, r[column].as_f64()?]))
            .collect::<Option<Vec<_>>>()?;
        Some(ScopeCurve {
            label: label.into(),
            source_col: column,
            unit: unit.into(),
            rgb,
            points,
            right_axis,
            pattern: CurvePattern::Solid,
            line_width: 1.6,
            point_size: 3.,
            normalization: None,
            latest: None,
            overview: Vec::new(),
        })
    };
    Some(ScopePlot {
        axes: json!({"compact":true,"xMin":x0,"xMax":x1,"xUnit":"ms"}),
        curves: vec![
            series(2, "q 轴电流", "A", [45, 138, 245], false)?,
            series(1, "输出轴速度", "rad/s", [244, 125, 48], true)?,
        ],
    })
}

fn trace_overlay_plot(sources: &[(u64, Value)], index: usize) -> Option<ScopePlot> {
    let mut x_min = f64::INFINITY;
    let mut x_max = f64::NEG_INFINITY;
    let mut currents = Vec::new();
    let mut velocities = Vec::new();
    for (idx, (target, source)) in sources.iter().enumerate() {
        let Some(rows) = source["traces"][index].as_array() else {
            continue;
        };
        let (Some(x0), Some(x1)) = (
            rows.first().and_then(|r| r[0].as_f64()),
            rows.last().and_then(|r| r[0].as_f64()),
        ) else {
            continue;
        };
        if x1 <= x0 {
            continue;
        }
        let iq = rows
            .iter()
            .map(|r| Some([r[0].as_f64()?, r[2].as_f64()?]))
            .collect::<Option<Vec<_>>>();
        let vel = rows
            .iter()
            .map(|r| Some([r[0].as_f64()?, r[1].as_f64()?]))
            .collect::<Option<Vec<_>>>();
        let (Some(iq), Some(vel)) = (iq, vel) else {
            continue;
        };
        let rgb = temp_rgb(*target);
        x_min = x_min.min(x0);
        x_max = x_max.max(x1);
        currents.push(ScopeCurve {
            label: format!("{target}°C Iq"),
            source_col: idx * 2,
            unit: "A".into(),
            rgb,
            points: iq,
            right_axis: false,
            pattern: CurvePattern::Solid,
            line_width: TRANSIENT_CURRENT_LINE_WIDTH,
            point_size: 0.,
            normalization: None,
            latest: None,
            overview: Vec::new(),
        });
        velocities.push(ScopeCurve {
            label: format!("{target}°C 速度"),
            source_col: idx * 2 + 1,
            unit: "rad/s".into(),
            rgb,
            points: vel,
            right_axis: true,
            pattern: CurvePattern::Dashed,
            line_width: TRANSIENT_VELOCITY_LINE_WIDTH,
            point_size: 0.,
            normalization: None,
            latest: None,
            overview: Vec::new(),
        });
    }
    if currents.is_empty() || !x_min.is_finite() || !x_max.is_finite() || x_max <= x_min {
        return None;
    }
    currents.extend(velocities);
    Some(ScopePlot {
        axes: json!({"compact":true,"xMin":x_min,"xMax":x_max,"xUnit":"ms"}),
        curves: currents,
    })
}

fn transient_view(
    ctx: &StudioCtx,
    session: Value,
    trial: Signal<String>,
    target: Option<u64>,
) -> AnyElement {
    let data = history(ctx, "friction_id", session, target);

    dynamic(move || {
        let source = data.get();
        let index = trial.get().parse::<usize>().unwrap_or_default();
        let Some(plot) = source
            .as_ref()
            .and_then(|s| trace_plot(&s["traces"][index]))
        else {
            return match &source {
                None => empty_state("loader-circle", "正在读取启动录波..."),
                Some(value) => match value["error"].as_str() {
                    Some(err) => empty_state_warning("triangle-alert", err),
                    None => empty_state("scope", "没有匹配的六次启动录波"),
                },
            };
        };
        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::card_bg())
            .child(characteristic_view(plot, "friction-transient"))
            .into_element()
    })
    .into_element()
}

fn transient_overlay_view(
    ctx: &StudioCtx,
    session: Value,
    trial: Signal<String>,
    targets: Vec<u64>,
) -> AnyElement {
    let data = history_many(ctx, "friction_id", session, targets);

    dynamic(move || {
        let source = data.get();
        let index = trial.get().parse::<usize>().unwrap_or_default();
        let Some(plot) = source
            .as_ref()
            .and_then(|rows| trace_overlay_plot(rows, index))
        else {
            return match &source {
                None => empty_state("loader-circle", "正在读取启动录波..."),
                Some(rows) => match rows.iter().find_map(|(_, v)| v["error"].as_str()) {
                    Some(err) => empty_state_warning("triangle-alert", err),
                    None => empty_state("scope", "没有匹配的六次启动录波"),
                },
            };
        };
        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::card_bg())
            .child(characteristic_view(plot, "friction-transient-overlay"))
            .into_element()
    })
    .into_element()
}

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let ctx = ctx.clone();
    let full = ctx.link_full;
    let trial = signal("0".to_owned());
    let mode = signal("steady".to_owned());
    let temperature = signal(String::new());
    let source = computed(move || {
        let state = full.get();
        let connected = state["connected"] == true;
        let report = &state["frictionResult"];
        let report = if report.is_object() {
            report.clone()
        } else {
            saved_friction(&state).unwrap_or_default()
        };
        (connected, state["deviceSessionId"].clone(), report)
    });
    let connected = computed(move || source.get().0);
    let temp_targets = computed(move || {
        let (_, _, report) = source.get();
        report["temperatures"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["targetC"].as_u64())
            .collect::<Vec<_>>()
    });
    let selection = computed(move || {
        let (_, session, report) = source.get();
        let sel = resolve_selection(&report, &temperature.get());
        (session, sel)
    });
    dynamic(move || {
        if !connected.get() {
            return view()
                .flex()
                .flex_col()
                .size_full()
                .bg(pal::app_bg())
                .child(empty_state_with_hint(
                    "scope",
                    "未连接设备",
                    "连接设备并完成摩擦辨识后将在此显示特性曲线",
                ))
                .into_element();
        }
        let ctx_chart = ctx.clone();
        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::card_bg())
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h(px(32.))
                    .flex_shrink_0()
                    .px_2()
                    .gap_2()
                    .child(choice_bar_reactive(
                        move || mode.get(),
                        &[("steady", "稳态特性"), ("dynamic", "动态特性")],
                        true,
                        false,
                        move |v| mode.set(v),
                    ))
                    .child(dynamic(move || {
                        let avail = temp_targets.get();
                        if avail.is_empty() {
                            return view().into_element();
                        }
                        let mut options = Vec::new();
                        if avail.len() >= MIN_OVERLAY_TEMPERATURES {
                            options.push((SELECTION_OVERLAY, "叠加"));
                        }
                        for (id, label) in [("30", "30 °C"), ("50", "50 °C"), ("70", "70 °C")] {
                            if id.parse::<u64>().ok().is_some_and(|t| avail.contains(&t)) {
                                options.push((id, label));
                            }
                        }
                        if options.is_empty() {
                            return view().into_element();
                        }
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(choice_bar_reactive(
                                move || match selection.get().1 {
                                    Selection::Overlay(_) => SELECTION_OVERLAY.to_owned(),
                                    Selection::Single(_, target) => {
                                        target.map(|t| t.to_string()).unwrap_or_default()
                                    }
                                },
                                &options,
                                true,
                                false,
                                move |v| temperature.set(v),
                            ))
                            .child(dynamic(move || match selection.get().1 {
                                Selection::Overlay(_) => view().into_element(),
                                Selection::Single(data, _) => {
                                    let label = match data["meanC"].as_f64() {
                                        Some(mean) => format!("均温 {mean:.2} °C"),
                                        None => "均温 —".to_owned(),
                                    };
                                    view()
                                        .min_w(px(96.0))
                                        .flex_shrink_0()
                                        .child(
                                            text(label)
                                                .app_class("tabular-nums")
                                                .font_family(pal::FONT_MONO)
                                                .text_xs()
                                                .text_color(pal::TEXT_SECONDARY),
                                        )
                                        .into_element()
                                }
                            }))
                            .into_element()
                    }))
                    .child(view().flex_1().min_w(px(0.)).child(dynamic(move || {
                        let is_dynamic = mode.get() == "dynamic";
                        match selection.get().1 {
                            Selection::Overlay(models) => {
                                overlay_caption(&models, is_dynamic, trial)
                            }
                            Selection::Single(data, _) => {
                                if is_dynamic {
                                    curve_caption(&Value::Null, true, trial)
                                } else {
                                    curve_caption(&data, false, trial)
                                }
                            }
                        }
                    }))),
            )
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.))
                    .child(dynamic(move || {
                        let (session, sel) = selection.get();
                        match (mode.get() == "dynamic", sel) {
                            (true, Selection::Single(_, target)) => {
                                transient_view(&ctx_chart, session, trial, target)
                            }
                            (true, Selection::Overlay(models)) => {
                                let targets = models
                                    .iter()
                                    .filter_map(|m| m["targetC"].as_u64())
                                    .collect();
                                transient_overlay_view(&ctx_chart, session, trial, targets)
                            }
                            (false, Selection::Single(data, _)) => steady_view(&data),
                            (false, Selection::Overlay(models)) => steady_overlay_view(&models),
                        }
                    })),
            )
            .into_element()
    })
    .into_element()
}

fn overlay_caption(models: &[Value], dynamic: bool, trial: Signal<String>) -> AnyElement {
    let swatch = |target: u64, label: String| {
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(
                view()
                    .w(px(14.))
                    .h(px(3.))
                    .rounded_full()
                    .bg(temp_color(target)),
            )
            .child(
                text(label)
                    .app_class("tabular-nums")
                    .text_xs()
                    .text_color(pal::TEXT_SECONDARY),
            )
    };
    if dynamic {
        let mut row = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(choice_bar_reactive(
                move || trial.get(),
                &[
                    ("0", "正 1"),
                    ("1", "反 1"),
                    ("2", "正 2"),
                    ("3", "反 2"),
                    ("4", "正 3"),
                    ("5", "反 3"),
                ],
                true,
                false,
                move |v| trial.set(v),
            ));
        for item in models {
            if let Some(target) = item["targetC"].as_u64() {
                let label = match item["meanC"].as_f64() {
                    Some(mean) => format!("{target} °C ({mean:.1} °C)"),
                    None => format!("{target} °C"),
                };
                row = row.child(swatch(target, label));
            }
        }
        return chart_header(
            "静摩擦启动与回弹 · 时间 (ms)",
            row.child(
                text("实线 左轴 Iq (A) · 虚线 右轴速度 (rad/s)")
                    .text_xs()
                    .text_color(pal::TEXT_MUTED),
            )
            .into_element(),
        );
    }
    let mut row = view().flex().flex_row().items_center().gap_3();
    let mut any_samples = false;
    for item in models {
        let Some(target) = item["targetC"].as_u64() else {
            continue;
        };
        let count = item["samples"].as_array().map_or(0, Vec::len);
        if count > 0 {
            any_samples = true;
        }
        let sample_note = if count > 0 {
            format!("{count} 点")
        } else {
            "无采样点".to_owned()
        };
        let label = match item["meanC"].as_f64() {
            Some(mean) => format!("{target} °C ({mean:.1} °C · {sample_note})"),
            None => format!("{target} °C ({sample_note})"),
        };
        row = row.child(swatch(target, label));
    }
    chart_header(
        "输出轴速度 (rad/s) · q 轴电流 (A)",
        row.child(
            text(if any_samples {
                "实线 拟合 · 圆点 实测"
            } else {
                "实线 稳态模型"
            })
            .text_xs()
            .text_color(pal::TEXT_MUTED),
        )
        .into_element(),
    )
}

fn curve_caption(data: &Value, dynamic: bool, trial: Signal<String>) -> AnyElement {
    if dynamic {
        return chart_header(
            "静摩擦启动与回弹 · 时间 (ms)",
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(choice_bar_reactive(
                    move || trial.get(),
                    &[
                        ("0", "正 1"),
                        ("1", "反 1"),
                        ("2", "正 2"),
                        ("3", "反 2"),
                        ("4", "正 3"),
                        ("5", "反 3"),
                    ],
                    true,
                    false,
                    move |v| trial.set(v),
                ))
                .child(
                    text("左轴 · 实测 Iq (A)")
                        .text_xs()
                        .text_color(AdaptiveColor::rgb(0x2D8AF5, 0x2D8AF5)),
                )
                .child(
                    text("右轴 · 输出轴速度 (rad/s)")
                        .text_xs()
                        .text_color(AdaptiveColor::rgb(0xF47D30, 0xF47D30)),
                )
                .into_element(),
        );
    }
    let count = data["samples"].as_array().map_or(0, Vec::len);
    let legend = |color, wide, label: String| {
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_1p5()
            .child(
                view()
                    .w(px(if wide { 17. } else { 7. }))
                    .h(px(if wide { 3. } else { 7. }))
                    .rounded_full()
                    .bg(color),
            )
            .child(text(label).text_xs().text_color(pal::TEXT_SECONDARY))
    };
    chart_header(
        "输出轴速度 (rad/s) · q 轴电流 (A)",
        view()
            .flex()
            .flex_row()
            .items_center()
            .gap_3()
            .child(legend(
                AdaptiveColor::rgb(0x2D8AF5, 0x2D8AF5),
                false,
                if count > 0 {
                    format!("{count} 个实测点")
                } else {
                    "无采样点".into()
                },
            ))
            .child(legend(
                AdaptiveColor::rgb(0xF47D30, 0xF47D30),
                true,
                if count > 0 {
                    "拟合曲线"
                } else {
                    "稳态补偿模型"
                }
                .into(),
            ))
            .when_some(data["residual"].as_f64(), |row, v| {
                row.child(
                    text(format!("RMSE {v:.4} A"))
                        .text_xs()
                        .text_color(pal::TEXT_MUTED),
                )
            })
            .when_some(data["lugre"]["sigma0"].as_f64(), |row, k| {
                let model = &data["lugre"];
                let width = data["width"].as_f64().unwrap_or_default();
                let label = if width == 0. {
                    "库仑 + 黏滞".into()
                } else if k == 0. {
                    "Stribeck".into()
                } else {
                    let d = model["sigma1"].as_f64().unwrap_or_default();
                    let mut label = format!("LuGre   σ₀ {k:.2} A/rad    σ₁ {d:.4} A·s/rad");
                    if let Some(rms) = model["residual"].as_f64() {
                        label.push_str(&format!("    瞬态 RMSE {rms:.4} A"));
                    }
                    label
                };
                row.child(text(label).text_xs().text_color(pal::TEXT_SECONDARY))
            })
            .into_element(),
    )
}

fn steady_view(data: &Value) -> AnyElement {
    let Some(plot) = fit(data) else {
        return match data["error"].as_str() {
            Some(err) => empty_state_warning("triangle-alert", err),
            None => empty_state("scope", "暂无摩擦辨识结果"),
        };
    };
    view()
        .flex()
        .flex_col()
        .size_full()
        .child(characteristic_view(plot, "friction-characteristic"))
        .into_element()
}

fn steady_overlay_view(models: &[Value]) -> AnyElement {
    let Some(plot) = fit_overlay(models) else {
        return empty_state("scope", "暂无摩擦辨识结果");
    };
    view()
        .flex()
        .flex_col()
        .size_full()
        .child(characteristic_view(plot, "friction-characteristic-overlay"))
        .into_element()
}

fn torque_characteristic(state: &Value, zero: bool) -> Option<(String, ScopePlot)> {
    let p = |k: &str| parameter(state, k);
    let series = |name: &str, rgb, points| ScopeCurve {
        label: name.into(),
        source_col: 0,
        unit: "N·m".into(),
        rgb,
        points,
        right_axis: false,
        pattern: CurvePattern::Solid,
        line_width: 2.25,
        point_size: 0.,
        normalization: None,
        latest: None,
        overview: Vec::new(),
    };
    let blue = [45, 138, 245];
    let orange = [244, 125, 48];
    if zero {
        let offset = p("sdo.E401")?;
        if let (Some(peak), Some(k), Some(raw_mode)) = (p("sdo.E402"), p("sdo.E403"), p("sdo.1404"))
        {
            let mode = match raw_mode as u32 {
                1 => "方向记忆",
                2 => "动态滞回",
                _ => "补偿关闭",
            };
            let span = if k > 0. && peak != 0. {
                2. * peak.abs() / k
            } else {
                0.
            };
            let bound = if span > 0. { 1.5 * span } else { 0.1 };
            let branch = |sign: f64| {
                (0..=400)
                    .map(|i| {
                        let x = bound * (i as f64 / 200. - 1.);
                        let fraction = if span > 0. {
                            ((bound + sign * x) / span).min(1.)
                        } else {
                            1.
                        };
                        [x, sign * peak * (2. * fraction - 1.)]
                    })
                    .collect::<Vec<_>>()
            };
            let model = if span > 0. {
                format!("滞回模型 · 刚度 {k:.2} N·m/rad")
            } else {
                "双向残余 · 未辨识出刚度".into()
            };
            Some((
                format!("零位结果 {offset:.5} N·m · 正向残余 {peak:+.4} N·m · {model} · {mode}"),
                ScopePlot {
                    axes: json!({"compact":true,"xMin":-bound,"xMax":bound,"xUnit":"rad","xSymbol":"Δθ"}),
                    curves: vec![
                        series("正向回位", blue, branch(1.)),
                        series("反向回位", orange, branch(-1.)),
                    ],
                },
            ))
        } else {
            let bound = 0.1;
            Some((
                format!("零位结果 {offset:.5} N·m"),
                ScopePlot {
                    axes: json!({"compact":true,"xMin":-bound,"xMax":bound,"xUnit":"rad","xSymbol":"Δθ"}),
                    curves: vec![series("标零基准", blue, vec![[-bound, 0.], [bound, 0.]])],
                },
            ))
        }
    } else {
        let mut terms = Vec::new();
        for (i, order) in [1., 2., 4., 8., 20.].into_iter().enumerate() {
            let cos = p(&format!("sdo.E3{:02X}", 2 + i * 2))?;
            let sin = p(&format!("sdo.E3{:02X}", 3 + i * 2))?;
            terms.push((order, cos, sin));
        }
        let points = (0..=720)
            .map(|i| {
                let x = std::f64::consts::TAU * (i as f64 / 720.);
                let y = terms
                    .iter()
                    .map(|(order, c, s)| {
                        let (sin, cos) = (x * order).sin_cos();
                        c * cos + s * sin
                    })
                    .sum();
                [x, y]
            })
            .collect();
        Some((
            "电机轴相位 (rad) · 1, 2, 4, 8, 20 阶合成力矩 (N·m)".into(),
            ScopePlot {
                axes: json!({"compact":true,"xMin":0.,"xMax":std::f64::consts::TAU,"xUnit":"rad"}),
                curves: vec![series("倍频合成", blue, points)],
            },
        ))
    }
}

fn add_measurements(plot: &mut ScopePlot, capture: &Value, zero: bool) -> String {
    let mut append = |key: &str, label: &str, rgb, diameter| {
        let mut points = Vec::new();
        if let Some(rows) = capture[key].as_array() {
            points.extend(
                rows.iter()
                    .filter_map(|v| Some([v[0].as_f64()?, v[1].as_f64()?])),
            );
        }
        let count = points.len();
        if count > 0 {
            if zero {
                let extent = points
                    .iter()
                    .map(|p| p[0].abs() * 1.05)
                    .fold(plot.x_range().1, f64::max);
                plot.axes["xMin"] = json!(-extent);
                plot.axes["xMax"] = json!(extent);
            }
            plot.curves.push(ScopeCurve {
                label: label.into(),
                unit: "N·m".into(),
                rgb,
                points,
                line_width: 0.,
                point_size: diameter,
                source_col: plot.curves.len(),
                pattern: CurvePattern::Solid,
                right_axis: false,
                normalization: None,
                overview: Vec::new(),
                latest: None,
            });
        }
        count
    };
    let release = if zero {
        append("release", "回弹实测", [146, 111, 193], 3.5)
    } else {
        0
    };
    let count = append(
        "points",
        if zero { "静置均值" } else { "双向均值" },
        [10, 157, 119],
        if zero { 8. } else { 4.5 },
    );
    if count == 0 {
        capture["error"].as_str().unwrap_or("无匹配录波").to_owned()
    } else if zero {
        format!("静置均值 {count} 点 · 回弹 {release} 点")
    } else {
        format!("录波实测 {count} 点")
    }
}

fn order_plot(state: &Value, samples: &Value, motor: bool) -> Option<(ScopePlot, String)> {
    let (cos_key, sin_key) = if motor {
        ("sdo.E30A", "sdo.E30B")
    } else {
        ("sdo.E30C", "sdo.E30D")
    };
    let (c, s) = parameter(state, cos_key).zip(parameter(state, sin_key))?;
    let source = "固件模型";
    let points = (0..=360)
        .map(|i| {
            let x = std::f64::consts::TAU * i as f64 / 360.;
            [x, c * x.cos() + s * x.sin()]
        })
        .collect();
    let mut plot = ScopePlot {
        axes: json!({"compact":true,"xMin":0.,"xMax":std::f64::consts::TAU,"xUnit":"rad","xSymbol":"φ"}),
        curves: vec![ScopeCurve {
            source_col: 0,
            unit: "N·m".into(),
            label: source.into(),
            rgb: [45, 138, 245],
            right_axis: false,
            pattern: CurvePattern::Solid,
            points,
            normalization: None,
            line_width: 2.25,
            point_size: 0.,
            overview: vec![],
            latest: None,
        }],
    };
    let mut caption = format!("━ {source} · 幅值 {:.5} N·m", c.hypot(s));
    if let (Some(f), Some(r)) = (samples["forward"].as_f64(), samples["reverse"].as_f64()) {
        caption.push_str(&format!(" · 正向实测 {f:.5} · 反向实测 {r:.5} N·m"));
    }
    let info = add_measurements(&mut plot, samples, false);
    caption.push_str(&format!("  ● {info}"));
    Some((plot, caption))
}

pub(super) fn render_torque(ctx: &StudioCtx, zero: bool) -> AnyElement {
    let ctx = ctx.clone();
    let full = ctx.link_full;
    let kind = if zero {
        "load_torque_zero"
    } else {
        "harmonic_reducer_torque_ripple"
    };
    let entries = computed(move || {
        let state = full.get();
        let phase = state["workflows"]
            .as_array()
            .and_then(|all| all.iter().find(|w| w["id"] == kind))
            .map(|wf| wf["phase"].clone());
        json!({"connected":state["connected"],"deviceSessionId":state["deviceSessionId"],"phase":phase,"sdoEntries":state["sdoEntries"]})
    });
    dynamic(move || {
        let state = entries.get();
        if state["connected"] != true {
            return view()
                .flex()
                .flex_col()
                .size_full()
                .bg(pal::app_bg())
                .child(empty_state_with_hint(
                    "scope",
                    "未连接设备",
                    if zero {
                        "连接设备并完成标零后将在此显示残余力矩曲线"
                    } else {
                        "连接设备并完成谐波减速机力矩倍频辨识后将在此显示特性曲线"
                    },
                ))
                .into_element();
        }
        let capture = history(&ctx, kind, state["deviceSessionId"].clone(), None);
        let mode = signal("motor".to_owned());
        let state_head = state.clone();
        let state_body = state;
        let top_bar = if zero {
            dynamic(move || {
                let data = capture.get();
                let Some((caption, mut plot)) = torque_characteristic(&state_head, true) else {
                    return view().into_element();
                };
                let info = data.as_ref().map_or_else(
                    || "正在读取录波...".into(),
                    |v| add_measurements(&mut plot, v, true),
                );
                let green = AdaptiveColor::rgb(0x098165, 0x27C9A6);
                let key = if data.as_ref().is_some_and(|d| d["points"].is_array()) {
                    let rows = data.as_ref().unwrap();
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(
                            text(format!(
                                "● 静置均值 {} 点",
                                rows["points"].as_array().unwrap().len()
                            ))
                            .text_xs()
                            .text_color(green),
                        )
                        .child(
                            text(format!(
                                "● 回弹 {} 点",
                                rows["release"].as_array().map_or(0, Vec::len)
                            ))
                            .text_xs()
                            .text_color(AdaptiveColor::rgb(0x8856B8, 0xBC91E7)),
                        )
                        .into_element()
                } else {
                    text(info)
                        .text_xs()
                        .text_color(pal::TEXT_MUTED)
                        .into_element()
                };
                chart_header(
                    "输出轴相对中点角位移 (rad) · 残余力矩 (N·m)",
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .child(key)
                        .child(
                            text("正向回位")
                                .text_xs()
                                .text_color(AdaptiveColor::rgb(0x2D8AF5, 0x2D8AF5)),
                        )
                        .child(
                            text("反向回位")
                                .text_xs()
                                .text_color(AdaptiveColor::rgb(0xF47D30, 0xF47D30)),
                        )
                        .child(text(caption).text_xs().text_color(pal::TEXT_SECONDARY))
                        .into_element(),
                )
            })
            .into_element()
        } else {
            view()
                .flex()
                .flex_row()
                .items_center()
                .h(px(32.))
                .flex_shrink_0()
                .px_2()
                .child(choice_bar_reactive(
                    move || mode.get(),
                    &[
                        ("motor", "电机轴合成"),
                        ("motor20", "电机轴 20 阶"),
                        ("output2", "输出轴 2 阶"),
                    ],
                    true,
                    false,
                    move |v| mode.set(v),
                ))
                .child(view().min_w(px(0.)).flex_1().child(dynamic(move || {
                    let data = capture.get();
                    let selected = mode.get();
                    if selected != "motor" {
                        let motor = selected == "motor20";
                        let samples = data
                            .as_deref()
                            .map_or(&Value::Null, |v| &v["orders"][&selected]);
                        let title = if motor {
                            "20 × 电机轴角度 (rad) · 力矩 (N·m)"
                        } else {
                            "2 × 输出轴角度 (rad) · 力矩 (N·m)"
                        };
                        let detail = order_plot(&state_head, samples, motor)
                            .map(|(_, label)| label)
                            .unwrap_or_default();
                        return chart_header(
                            title,
                            text(detail)
                                .text_xs()
                                .text_color(pal::TEXT_SECONDARY)
                                .into_element(),
                        );
                    }
                    let Some((caption, mut plot)) = torque_characteristic(&state_head, false)
                    else {
                        return view().into_element();
                    };
                    let info = data.as_ref().map_or_else(
                        || "正在读取录波...".into(),
                        |v| add_measurements(&mut plot, v, false),
                    );
                    let green = AdaptiveColor::rgb(0x098165, 0x27C9A6);
                    let key = text(info)
                        .text_xs()
                        .text_color(if plot.curves.len() > 1 {
                            green
                        } else {
                            pal::TEXT_MUTED
                        })
                        .into_element();
                    chart_header(
                        &caption,
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                text("━ 辨识模型")
                                    .text_xs()
                                    .text_color(AdaptiveColor::rgb(0x2D8AF5, 0x2D8AF5)),
                            )
                            .child(key)
                            .into_element(),
                    )
                })))
                .into_element()
        };
        let body = dynamic(move || {
            let data = capture.get();
            let selected = mode.get();
            if !zero && selected != "motor" {
                let motor = selected == "motor20";
                let samples = data
                    .as_deref()
                    .map_or(&Value::Null, |v| &v["orders"][&selected]);
                return match order_plot(&state_body, samples, motor) {
                    Some((plot, _)) => characteristic_view(
                        plot,
                        if motor {
                            "ripple-motor20"
                        } else {
                            "ripple-output2"
                        },
                    ),
                    None => {
                        if data.is_none() {
                            empty_state("loader-circle", "正在读取录波...")
                        } else {
                            empty_state("scope", "缺少该阶系数或完整的正反向录波")
                        }
                    }
                };
            }
            let Some((_, mut plot)) = torque_characteristic(&state_body, zero) else {
                return view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .size_full()
                    .bg(pal::app_bg())
                    .child(empty_state("scope", "暂未读取到设备标定参数"))
                    .into_element();
            };
            if let Some(v) = data.as_ref() {
                let _ = add_measurements(&mut plot, v, zero);
            }
            characteristic_view(
                plot,
                if zero {
                    "zero-characteristic"
                } else {
                    "ripple-characteristic"
                },
            )
        });
        view()
            .flex()
            .flex_col()
            .size_full()
            .bg(pal::card_bg())
            .child(top_bar)
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.))
                    .child(body),
            )
            .into_element()
    })
    .into_element()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_nine_level_report_draws_all_measured_points_even_after_velocity_limit_reset() {
        let samples: Vec<_> = [0.02, 0.05, 0.10, 0.20, 0.50, 1., 2., 3.5, 5.]
            .into_iter()
            .cycle()
            .take(18)
            .flat_map(|v| [[v, 0.7], [-v, -0.6]])
            .collect();
        let mut state = json!({
            "connected":true,
            "sdoEntries":[{"id":"sdo.9302","activeValue":0.5}],
            "savedFrictionResult":{
                "coulomb":0.4,"viscous":0.2,"positive":0.7,"negative":0.6,
                "bias":0.005,"width":0.10,"samples":samples,
                "lugre":{"sigma0":600.0,"sigma1":3.1,"residual":0.04}
            }
        });
        let chart = fit(&saved_friction(&state).unwrap()).unwrap();
        assert_eq!(chart.curves[1].points.len(), 36);
        assert_eq!(chart.curves[1].points[0], [-5., -0.6]);
        assert!(chart.axes["xMax"].as_f64().unwrap() > 5.);
        state["connected"] = json!(false);
        assert!(saved_friction(&state).is_none());
    }

    #[test]
    fn saved_models_have_no_synthetic_measurements() {
        let mut entries = vec![];
        for (i, v) in [
            ("1403", -1.),
            ("1404", 0.),
            ("E401", 4.67),
            ("E402", 0.41),
            ("E403", 206.),
            ("E201", 0.5),
            ("E202", 0.2),
            ("E205", 0.7),
            ("E206", 0.6),
            ("E207", 0.05),
            ("9302", 5.),
        ] {
            entries.push(json!({"id":format!("sdo.{i}"), "activeValue":v}));
        }
        for i in 2..=11 {
            entries
                .push(json!({"id":format!("sdo.E3{i:02X}"),"activeValue":if i==2 {1.} else {0.}}));
        }
        let s = json!({"connected":true,"sdoEntries":entries});
        let friction = fit(&saved_friction(&s).unwrap()).unwrap();
        assert!(friction.curves[1].points.is_empty());
        let (caption, ripple) = torque_characteristic(&s, false).unwrap();
        assert!(caption.contains("电机轴相位 (rad)"));
        assert_eq!(ripple.axes["xUnit"], "rad");
        assert_eq!(ripple.axes["xMax"], std::f64::consts::TAU);
        assert_eq!(ripple.curves[0].points[360], [std::f64::consts::PI, -1.]);
        assert_eq!(ripple.curves[0].points[720], [std::f64::consts::TAU, 1.]);
        let (_, zero) = torque_characteristic(&s, true).unwrap();
        assert!(zero.curves[0].points[200][1] > 0.);
        assert!(zero.curves[1].points[200][1] < 0.);
    }
    #[test]
    fn order_views_keep_two_encoders_separate_and_require_firmware_coefficients() {
        let state = json!({"connected": true, "sdoEntries": [
            {"id":"sdo.E30A","activeValue":0.025}, {"id":"sdo.E30B","activeValue":0.},
            {"id":"sdo.E30C","activeValue":0.}, {"id":"sdo.E30D","activeValue":-0.012}
        ]});
        let raw = json!({"points":[[0.,0.04]], "cos":0.033, "sin":0.004});
        let (m, _) = order_plot(&state, &raw, true).unwrap();
        let (o, _) = order_plot(&state, &raw, false).unwrap();
        assert_eq!(m.curves[0].points[0][1], 0.025);
        assert_eq!(m.curves[1].points, [[0., 0.04]]);
        assert_eq!(o.curves[0].points[90][1], -0.012);
        assert_eq!(o.axes["xUnit"], "rad");
        assert!(order_plot(&Value::Null, &raw, false).is_none());
        assert!(order_plot(&Value::Null, &Value::Null, false).is_none());
    }

    #[test]
    fn torque_points_are_measured_and_transient_axes_are_independent() {
        let mut plot = ScopePlot {
            axes: json!({"xMin":-0.006,"xMax":0.006}),
            curves: Vec::new(),
        };
        add_measurements(&mut plot, &Value::Null, true);
        assert!(plot.curves.is_empty());
        let trace = json!({"points":[[0.002,0.3]], "release":[[-0.007,0.55]]});
        add_measurements(&mut plot, &trace, true);
        assert!(plot.x_range().0 < -0.007);
        assert_eq!(plot.curves[1].points, [[0.002, 0.3]]);
        assert!(
            plot.curves
                .iter()
                .all(|c| c.line_width == 0. && c.point_size > 0.)
        );
        let trial = trace_plot(&json!([[-3., 0.02, 0.31], [0., -0.01, 0.]])).unwrap();
        assert_eq!(trial.axes["xUnit"], "ms");
        assert_eq!(trial.curves[0].points[0], [-3., 0.31]);
        assert_eq!(trial.curves[1].points[1], [0., -0.01]);
        assert!(trial.curves[1].right_axis);
        assert!(trace_plot(&Value::Null).is_none());
    }

    #[test]
    fn samples_are_distinct_from_the_signed_fit() {
        let mut data = json!({"coulomb":0.2,"viscous":0.02,"positive":0.35,"negative":0.31,"bias":0.012,"width":0.3,"samples":[[6,0.34],[-6,-0.30]]});
        let plot = fit(&data).unwrap();
        let curve = &plot.curves[0].points;
        assert!((curve.first().unwrap()[1] + 0.308).abs() < 1e-6);
        assert!((curve.last().unwrap()[1] - 0.332).abs() < 1e-6);
        assert!(curve[383][1] < -0.29 && curve[384][1] > 0.36);
        assert_eq!(plot.curves[1].points, [[-6., -0.30], [6., 0.34]]);
        assert_eq!(plot.curves[1].line_width, 0.);
        data["width"] = json!(0.);
        assert!(fit(&data).is_none());
        let cv = json!({"coulomb":0.2,"viscous":0.02,"positive":0.,"negative":0.,"bias":0.012,"width":0.,"samples":[[6,0.332],[-6,-0.308]]});
        let cv_plot = fit(&cv).unwrap();
        assert!((cv_plot.curves[0].points.first().unwrap()[1] + 0.308).abs() < 1e-6);
        assert!((cv_plot.curves[0].points.last().unwrap()[1] - 0.332).abs() < 1e-6);
        assert!(fit(&Value::Null).is_none());
    }

    #[test]
    fn torque_result_panels_auto_open_only_when_active_run_reaches_pending_confirm() {
        let mut prev = [None, None];
        let step = |prev: &mut [Option<String>; 2],
                    connected,
                    ripple: Option<&str>,
                    zero: Option<&str>| {
            completed_torque_results(
                prev,
                connected,
                &[ripple.map(str::to_owned), zero.map(str::to_owned)],
            )
        };
        assert!(step(&mut prev, true, Some("committed"), Some("committed")).is_empty());
        assert!(step(&mut prev, true, Some("committed"), Some("running")).is_empty());
        assert_eq!(
            step(&mut prev, true, Some("committed"), Some("pending_confirm")),
            vec![("zero_result", ZERO_RESULT)]
        );
        assert!(step(&mut prev, true, Some("committed"), Some("committed")).is_empty());
        assert!(step(&mut prev, true, Some("committed"), Some("running")).is_empty());
        assert!(step(&mut prev, true, Some("committed"), Some("committed")).is_empty());
        assert!(step(&mut prev, true, Some("running"), Some("committed")).is_empty());
        assert_eq!(
            step(&mut prev, true, Some("pending_confirm"), Some("committed")),
            vec![("harmonic_reducer_torque_ripple_result", RIPPLE_RESULT)]
        );
        assert!(step(&mut prev, false, Some("running"), Some("running")).is_empty());
        assert!(
            step(
                &mut prev,
                true,
                Some("pending_confirm"),
                Some("pending_confirm")
            )
            .is_empty()
        );

        let direct_zero = json!({
            "connected": true,
            "sdoEntries": [{"id": "sdo.E401", "activeValue": -0.125}]
        });
        let (caption, plot) = torque_characteristic(&direct_zero, true).unwrap();
        assert_eq!(caption, "零位结果 -0.12500 N·m");
        assert_eq!(plot.curves.len(), 1);
    }

    #[test]
    fn multi_temperature_overlay_combines_models_samples_and_transients() {
        let cold = json!({
            "targetC": 30, "meanC": 36.64,
            "coulomb": 0.25, "viscous": 0.17, "positive": 0.38, "negative": 0.40,
            "width": 2.9, "bias": 0.0,
            "samples": [[-5.0, -1.08], [-1.0, -0.59], [1.0, 0.60], [5.0, 1.09]]
        });
        let warm = json!({
            "targetC": 50, "meanC": 49.27,
            "coulomb": 0.20, "viscous": 0.11, "positive": 0.32, "negative": 0.33,
            "width": 1.8, "bias": 0.0, "modelBound": 5.0, "samples": []
        });
        let hot = json!({
            "targetC": 70, "meanC": 69.80,
            "coulomb": 0.16, "viscous": 0.08, "positive": 0.26, "negative": 0.27,
            "width": 1.2, "bias": 0.0,
            "samples": [[-6.0, -0.64], [6.0, 0.65]]
        });
        let report = json!({
            "targetC": 50,
            "temperatures": [cold.clone(), warm.clone(), hot.clone()]
        });

        assert!(matches!(
            resolve_selection(&report, "all"),
            Selection::Overlay(ref items) if items.len() == 3
        ));
        assert!(matches!(
            resolve_selection(&report, "30"),
            Selection::Single(_, Some(30))
        ));
        assert!(matches!(
            resolve_selection(&report, ""),
            Selection::Single(_, Some(50))
        ));
        let single_report = json!({"targetC": 30, "temperatures": [cold.clone()]});
        assert!(matches!(
            resolve_selection(&single_report, "all"),
            Selection::Single(_, Some(30))
        ));

        let plot = fit_overlay(&[cold, warm, hot]).unwrap();
        assert_eq!(plot.curves.len(), 5);
        assert_eq!(plot.curves[0].label, "30°C 拟合");
        assert_eq!(plot.curves[1].label, "50°C 拟合");
        assert_eq!(plot.curves[2].label, "70°C 拟合");
        assert_eq!(plot.curves[3].label, "30°C 实测");
        assert_eq!(plot.curves[4].label, "70°C 实测");
        assert_ne!(plot.curves[0].rgb, plot.curves[1].rgb);
        assert_ne!(plot.curves[1].rgb, plot.curves[2].rgb);
        assert_eq!(plot.curves[0].rgb, plot.curves[3].rgb);
        assert_eq!(plot.curves[2].rgb, plot.curves[4].rgb);
        assert!(plot.axes["xMax"].as_f64().unwrap() > 6.0);
        assert!(fit_overlay(&[]).is_none());

        let sources = vec![
            (
                30,
                json!({"traces": [[[-120., 0.0, 0.42], [40., 0.15, 0.25]]]}),
            ),
            (50, Value::Null),
            (
                70,
                json!({"traces": [[[-100., 0.0, 0.28], [60., 0.22, 0.18]]]}),
            ),
        ];
        let transient = trace_overlay_plot(&sources, 0).unwrap();
        assert_eq!(transient.axes["xMin"], json!(-120.0));
        assert_eq!(transient.axes["xMax"], json!(60.0));
        assert_eq!(transient.curves.len(), 4);
        assert_eq!(transient.curves[0].label, "30°C Iq");
        assert_eq!(transient.curves[1].label, "70°C Iq");
        assert_eq!(transient.curves[2].label, "30°C 速度");
        assert_eq!(transient.curves[3].label, "70°C 速度");
        assert!(!transient.curves[0].right_axis);
        assert!(transient.curves[2].right_axis);
        assert_eq!(transient.curves[0].pattern, CurvePattern::Solid);
        assert_eq!(transient.curves[2].pattern, CurvePattern::Dashed);
        assert!(trace_overlay_plot(&[(50, Value::Null)], 0).is_none());
    }
}
