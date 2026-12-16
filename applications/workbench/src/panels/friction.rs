use super::*;
use rtstudio_ui::{
    canvas_plot::{CurvePattern, ScopeCurve, ScopePlot, paint_scope_plot},
    theme::{dark, pal},
};
use actuator_motion::friction::curve;
use nsh_core::element::canvas;

const FRICTION_RESULT: &str = "op::friction_result";

pub(super) fn panel(id: &str) -> Option<Value> {
    (id == FRICTION_RESULT).then(|| {
        json!({
            "id":id,
            "title":"摩擦特性",
            "icon":"scope",
            "closable":true,
            "layout":"fill",
            "blocks":[{"kind":"friction_result"}]
        })
    })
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
    let ctx = ctx.clone();
    effect(move || {
        if result.get().is_none() {
            return;
        }
        let doc = ctx.workbench.get_untracked();
        let active = ctx.active_workspace.get_untracked();
        if let Some(target) = rtstudio_ui::workbench::panels::find(&doc, "friction_result", &active) {
            ctx.focus_or_open_dock_panel(Some(target.workspace), target.id);
        } else if let Some((workspace, _)) = ctx.scope_target() {
            ctx.focus_or_open_dock_panel(Some(&workspace), FRICTION_RESULT);
        }
    });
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
        axes: json!({"compact":true,"xMin":-bound*1.04,"xMax":bound*1.04,"xUnit":"rad/s"}),
        curves: vec![
            series("拟合", [244, 125, 48], model, 2.5, 0.),
            series("实测", [45, 138, 245], samples, 0., 6.5),
        ],
    })
}

pub(super) fn render(ctx: &StudioCtx) -> AnyElement {
    let full = ctx.link_full;
    let result = computed(move || full.get()["frictionResult"].clone());
    dynamic(move || {
        let data = result.get();
        let Some(plot) = fit(&data) else {
            let msg = data["error"]
                .as_str()
                .unwrap_or("暂无摩擦辨识结果")
                .to_owned();
            return view()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .child(text(msg).text_sm().text_color(pal::TEXT_SECONDARY))
                .into_element();
        };
        let count = plot.curves[1].points.len();
        let size = signal((820., 420.));
        let hover = signal(None::<f64>);
        let drawing = computed(move || {
            let (w, h) = size.get();
            paint_scope_plot(&plot, w, h, dark(), hover.get(), None)
                .0
                .finish()
        });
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
        view()
            .flex()
            .flex_col()
            .size_full()
            .min_h(px(0.))
            .bg(pal::CARD_BG)
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .flex_wrap()
                    .px_3()
                    .py_2()
                    .gap_3()
                    .child(
                        text("输出轴速度 (rad/s) · q 轴电流 (A)")
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    )
                    .child(legend(
                        AdaptiveColor::rgb(0x2D8AF5, 0x2D8AF5),
                        false,
                        format!("{count} 个实测点"),
                    ))
                    .child(legend(
                        AdaptiveColor::rgb(0xF47D30, 0xF47D30),
                        true,
                        "拟合曲线".into(),
                    ))
                    .when_some(data["residual"].as_f64(), |row, v| {
                        row.child(
                            text(format!("RMSE {v:.4} A"))
                                .text_xs()
                                .text_color(pal::TEXT_MUTED),
                        )
                    }),
            )
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .overflow_hidden()
                    .test_id("friction-characteristic")
                    .cursor(Cursor::Crosshair)
                    .on_layout(
                        move |bounds: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                            let next = (
                                f64::from(bounds.size.width.0.round()).max(260.),
                                f64::from(bounds.size.height.0.round()).max(100.),
                            );
                            if size.get_untracked() != next {
                                size.set(next);
                            }
                        },
                    )
                    .on_mouse_move(move |e: &MouseEvent| hover.set(Some(f64::from(e.position.x.0))))
                    .on_mouse_leave(move |_: &MouseEvent| hover.set(None))
                    .child(canvas(move || Painter::from(drawing.get())).size_full()),
            )
            .into_element()
    })
    .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert!(fit(&Value::Null).is_none());
    }
}
