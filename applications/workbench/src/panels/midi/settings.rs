use super::*;

pub(super) fn render(ctx: &StudioCtx, file_controls: AnyElement) -> AnyElement {
    let c = ctx.clone();
    let settings = ctx.link_full;
    let setting = move |key: &'static str, default: f64| {
        computed(move || settings.get()["midi"][key].as_f64().unwrap_or(default))
    };
    let amp_ext = setting("amplitudeA", 0.8);
    let vol_ext = setting("volumePct", 100.);
    let rate_ext = setting("rate", 1.);
    let tr_ext = setting("transpose", 0.);
    let atk_ext = setting("attackMs", 8.);
    let dec_ext = setting("decayMs", 50.);
    let sus_ext = setting("sustain", 0.8);
    let rel_ext = setting("releaseMs", 60.);

    let c_ax = c.clone();
    let c_hm = c.clone();
    let c_po = c.clone();
    let ax_cur = computed(move || {
        settings.get()["midi"]["torqueAxis"]
            .as_str()
            .unwrap_or("d")
            .to_owned()
    });
    let hm_cur = computed(move || {
        settings.get()["midi"]["harmonics"]
            .as_str()
            .unwrap_or("sine")
            .to_owned()
    });
    let po_cur = computed(move || {
        settings.get()["midi"]["polyphony"]
            .as_u64()
            .unwrap_or(4)
            .to_string()
    });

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

    let voice = view()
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
                .child(text("注入").text_xs().text_color(pal::TEXT_MUTED))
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
                .items_center()
                .w_full()
                .justify_between()
                .gap_1p5()
                .child(text("音色").text_xs().text_color(pal::TEXT_MUTED))
                .child(choice_bar_reactive(
                    move || hm_cur.get(),
                    &[("sine", "正弦"), ("harmonic", "谐波")],
                    true,
                    false,
                    move |v| c_hm.call_rtlink("midi.set", json!({"harmonics": v}), None),
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .justify_between()
                .gap_1p5()
                .child(text("声部").text_xs().text_color(pal::TEXT_MUTED))
                .child(choice_bar_reactive(
                    move || po_cur.get(),
                    &[("1", "单音"), ("2", "双音"), ("4", "四音")],
                    true,
                    false,
                    move |v| {
                        let n = v.parse::<u8>().unwrap_or(4);
                        c_po.call_rtlink("midi.set", json!({"polyphony": n}), None);
                    },
                )),
        )
        .into_element();
    let levels = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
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
                    15.0,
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
    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .child(section_card("曲目", "", None, file_controls))
        .child(section_card("声音设置", "", None, voice))
        .child(section_card("播放参数", "", None, levels))
        .child(dynamic(move || {
            if po_cur.get() == "1" {
                return view().into_element();
            }
            let envelope = view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2p5()
                        .child(mk_mini_slider(
                            "起音 (Attack)",
                            atk_ext,
                            100.0,
                            2.0,
                            250.0,
                            None,
                            "ms",
                            "attackMs",
                        ))
                        .child(mk_mini_slider(
                            "衰减 (Decay)",
                            dec_ext,
                            100.0,
                            2.0,
                            250.0,
                            None,
                            "ms",
                            "decayMs",
                        )),
                )
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2p5()
                        .child(mk_mini_slider(
                            "保持 (Sustain)",
                            sus_ext,
                            1.0,
                            0.0,
                            1.0,
                            None,
                            "",
                            "sustain",
                        ))
                        .child(mk_mini_slider(
                            "释音 (Release)",
                            rel_ext,
                            120.0,
                            4.0,
                            250.0,
                            None,
                            "ms",
                            "releaseMs",
                        )),
                )
                .into_element();
            section_card("音量包络", "", None, envelope)
        }))
        .into_element()
}
