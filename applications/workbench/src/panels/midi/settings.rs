use super::*;

pub(super) fn render(ctx: &StudioCtx, file_controls: AnyElement) -> AnyElement {
    let c = ctx.clone();
    let settings = ctx.link_full;
    let fast = ctx.link_fast;
    let setting = move |key: &'static str, default: f64| {
        computed(move || settings.get()["midi"][key].as_f64().unwrap_or(default))
    };
    let amp_ext = setting("amplitudeA", 0.8);
    let vol_ext = setting("volumePct", 100.);
    let rate_ext = setting("rate", 1.);
    let tr_ext = setting("transpose", 0.);
    let link_max_ext = setting("speedLinkMaxRadS", 1.5);
    let link_ref_ext = setting("speedLinkRefRadS", 1.0);
    let curr_lim_ext = setting("currentLimitA", 15.0);
    let ax_cur = computed(move || {
        settings.get()["midi"]["torqueAxis"]
            .as_str()
            .unwrap_or("d")
            .to_owned()
    });
    let speed_link_cur = computed(move || {
        settings.get()["midi"]["speedLink"]
            .as_str()
            .unwrap_or("off")
            .to_owned()
    });
    let link_dir_cur = computed(move || {
        settings.get()["midi"]["speedLinkDirection"]
            .as_str()
            .unwrap_or("unidirectional")
            .to_owned()
    });
    let c_ax = c.clone();
    let c_link = c.clone();

    let slider_ctx = c.clone();
    let mk_mini_slider = move |lbl: &str,
                               ext: Memo<f64>,
                               span: f64,
                               lo: f64,
                               hi: f64,
                               def_hi: Option<f64>,
                               u: &'static str,
                               key: &'static str|
          -> AnyElement {
        let c_s = slider_ctx.clone();
        let sp_m = computed(move || span);
        let u_m = computed(move || u.to_owned());
        let (_, sl) = make_synced_slider(
            ext.get_untracked(),
            ext,
            sp_m,
            Some(lo),
            Some(hi),
            def_hi,
            28.0,
            false,
            u_m,
            live_parameter(c_s, "midi.set", key),
        );
        view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(116.0))
            .gap_0p5()
            .child(
                text(lbl.to_owned())
                    .text_size(px(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .child(sl)
            .into_element()
    };

    let param_header_right = Some(
        dynamic(move || {
            let lim = curr_lim_ext.get();
            text(format!("上限 {lim:.1} A"))
                .app_class("tabular-nums")
                .text_size(px(11.0))
                .font_family(pal::FONT_MONO)
                .text_color(pal::TEXT_MUTED)
                .into_element()
        })
        .into_element(),
    );

    let levels = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .justify_between()
                .gap_1p5()
                .child(
                    text("注入轴")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || ax_cur.get(),
                    &[("d", "d 轴"), ("q", "q 轴")],
                    true,
                    false,
                    move |v| c_ax.call_rtlink("midi.set", json!({"torqueAxis": v}), None),
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2p5()
                .child(mk_mini_slider(
                    "电流幅值",
                    amp_ext,
                    3.0,
                    0.05,
                    30.0,
                    Some(3.0),
                    "A",
                    "amplitudeA",
                ))
                .child(mk_mini_slider(
                    "音量",
                    vol_ext,
                    100.0,
                    0.0,
                    100.0,
                    None,
                    "%",
                    "volumePct",
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2p5()
                .child(mk_mini_slider(
                    "倍速", rate_ext, 2.0, 0.25, 4.0, None, "x", "rate",
                ))
                .child(mk_mini_slider(
                    "移调",
                    tr_ext,
                    24.0,
                    -24.0,
                    24.0,
                    None,
                    "st",
                    "transpose",
                )),
        )
        .into_element();

    let c_dir = c.clone();
    let link_slider_mk = mk_mini_slider.clone();
    let speed_link_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .justify_between()
                .gap_1p5()
                .child(
                    text("联动模式")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || speed_link_cur.get(),
                    &[
                        ("off", "关闭"),
                        ("music_to_speed", "乐动转速"),
                        ("speed_to_music", "转速控乐"),
                    ],
                    true,
                    false,
                    move |v| c_link.call_rtlink("midi.set", json!({"speedLink": v}), None),
                )),
        )
        .child(dynamic(move || {
            let mode = speed_link_cur.get();
            match mode.as_str() {
                "music_to_speed" => {
                    let c_d = c_dir.clone();
                    let status_line = dynamic(move || {
                        let st = fast.get();
                        let conn = st["connected"] == true;
                        let eff_mode = st["effectiveMode"].as_i64().unwrap_or(9);
                        let active =
                            st["midi"]["playing"] == true && st["midi"]["paused"] != true;
                        if conn && !matches!(eff_mode, 3 | 9) {
                            text("请切至速度模式 (CSV / PV) 以输出联动转速")
                                .text_size(px(11.0))
                                .text_color(pal::WARNING)
                                .into_element()
                        } else if conn && active {
                            let spd = st["midi"]["linkedSpeedRadS"].as_f64().unwrap_or(0.0);
                            text(format!("当前联动转速: {spd:+.2} rad/s"))
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::BRAND_INK)
                                .into_element()
                        } else {
                            text("按当前音高与力度平滑驱动转速，休止符自动减速归零")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_MUTED)
                                .into_element()
                        }
                    });
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_2()
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .w_full()
                                .justify_between()
                                .gap_1p5()
                                .child(
                                    text("转向")
                                        .text_size(px(11.0))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                                .child(choice_bar_reactive(
                                    move || link_dir_cur.get(),
                                    &[("unidirectional", "单向"), ("bidirectional", "往复")],
                                    true,
                                    false,
                                    move |v| {
                                        c_d.call_rtlink(
                                            "midi.set",
                                            json!({"speedLinkDirection": v}),
                                            None,
                                        )
                                    },
                                )),
                        )
                        .child(link_slider_mk(
                            "联动转速幅值",
                            link_max_ext,
                            3.0,
                            0.1,
                            20.0,
                            Some(3.0),
                            "rad/s",
                            "speedLinkMaxRadS",
                        ))
                        .child(status_line)
                        .into_element()
                }
                "speed_to_music" => {
                    let status_line = dynamic(move || {
                        let st = fast.get();
                        let conn = st["connected"] == true;
                        let active =
                            st["midi"]["playing"] == true && st["midi"]["paused"] != true;
                        if conn && active {
                            let r = st["midi"]["effectiveRate"].as_f64().unwrap_or(0.0);
                            if r > 0.01 {
                                text(format!("当前联动倍速: {r:.2}x"))
                                    .app_class("tabular-nums")
                                    .text_size(px(11.0))
                                    .font_family(pal::FONT_MONO)
                                    .text_color(pal::BRAND_INK)
                                    .into_element()
                            } else {
                                text("等待电机转动（低于死区已静音保持进度）")
                                    .text_size(px(11.0))
                                    .text_color(pal::WARNING)
                                    .into_element()
                            }
                        } else {
                            text("电机实际转速控制播放倍速，支持 CSV 调速或 CST 零力矩手摇")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_MUTED)
                                .into_element()
                        }
                    });
                    view()
                        .flex()
                        .flex_col()
                        .w_full()
                        .gap_2()
                        .child(link_slider_mk(
                            "基准转速 (1x)",
                            link_ref_ext,
                            3.0,
                            0.1,
                            20.0,
                            Some(3.0),
                            "rad/s",
                            "speedLinkRefRadS",
                        ))
                        .child(status_line)
                        .into_element()
                }
                _ => view().into_element(),
            }
        }))
        .into_element();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(section_card("曲目", "", None, file_controls))
        .child(section_card("参数", "", param_header_right, levels))
        .child(section_card("转速联动", "", None, speed_link_body))
        .into_element()
}
