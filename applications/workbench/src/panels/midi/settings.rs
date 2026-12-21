use super::*;

pub(super) fn render(
    ctx: &StudioCtx,
    file_controls: AnyElement,
    clip_range: Signal<Option<(f64, f64)>>,
    select_mode: Signal<bool>,
    audio_mode: bool,
    live_audio_mode: bool,
) -> AnyElement {
    let c = ctx.clone();
    let settings = ctx.link_full;
    let fast = ctx.link_fast;
    let setting = move |key: &'static str, default: f64| {
        computed(move || settings.get()["midi"][key].as_f64().unwrap_or(default))
    };
    let amp_ext = setting("amplitudeA", 0.8);
    let vol_ext = setting("volumePct", 100.);
    let bass_ext = setting("bassDb", 0.);
    let mid_ext = setting("midDb", 0.);
    let treble_ext = setting("trebleDb", 0.);
    let drum_vol_ext = setting("drumVolumePct", 75.);
    let rate_ext = setting("rate", 1.);
    let tr_ext = setting("transpose", 0.);
    let link_max_ext = setting("speedLinkMaxRadS", 1.5);
    let link_ref_ext = setting("speedLinkRefRadS", 1.0);
    let curr_lim_ext = setting("currentLimitA", 15.0);
    let effect_cur = computed(move || {
        settings.get()["midi"]["effect"]
            .as_str()
            .unwrap_or("off")
            .to_owned()
    });
    let ax_cur = computed(move || {
        settings.get()["midi"]["torqueAxis"]
            .as_str()
            .unwrap_or("d")
            .to_owned()
    });
    let drum_mode_cur = computed(move || {
        settings.get()["midi"]["drumMode"]
            .as_str()
            .unwrap_or("track")
            .to_owned()
    });
    let native_drum_count = computed(move || {
        settings.get()["midi"]["nativeDrumCount"]
            .as_u64()
            .unwrap_or(0)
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
    let c_fx = c.clone();
    let c_tone_rst = c.clone();
    let c_drum = c.clone();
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
                    &[("d", "d 轴"), ("q", "q 轴"), ("split", "分频 (低q高d)")],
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
        .when(!audio_mode && !live_audio_mode, |col| {
            col.child(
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
        })
        .into_element();

    let tone_is_modified = computed(move || {
        bass_ext.get().abs() >= 0.05
            || mid_ext.get().abs() >= 0.05
            || treble_ext.get().abs() >= 0.05
            || effect_cur.get() != "off"
    });
    let tone_header_right = Some(
        view()
            .flex()
            .items_center()
            .h(px(24.0))
            .child(dynamic(move || {
                if !tone_is_modified.get() {
                    return view().into_element();
                }
                let cr = c_tone_rst.clone();
                compact_btn("复位", false, move || {
                    cr.call_rtlink("midi.set", json!({"toneReset": true}), None);
                })
            }))
            .into_element(),
    );
    let eq_slider_ctx = c.clone();
    let mk_eq_slider = move |lbl: &str, ext: Memo<f64>, key: &'static str| -> AnyElement {
        let c_s = eq_slider_ctx.clone();
        let sp_m = computed(|| 24.0_f64);
        let u_m = computed(|| "dB".to_owned());
        let (_, sl) = make_synced_slider(
            ext.get_untracked(),
            ext,
            sp_m,
            Some(-12.0),
            Some(12.0),
            None,
            28.0,
            false,
            u_m,
            live_parameter(c_s, "midi.set", key),
        );
        view()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(74.0))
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
    let tone_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .w_full()
                .gap_2()
                .child(mk_eq_slider("低音", bass_ext, "bassDb"))
                .child(mk_eq_slider("中音", mid_ext, "midDb"))
                .child(mk_eq_slider("高音", treble_ext, "trebleDb")),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .justify_between()
                .gap_1p5()
                .child(
                    text("音效")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || effect_cur.get(),
                    &[
                        ("off", "原声"),
                        ("reverb", "混响"),
                        ("warm", "温暖"),
                        ("vocal", "人声"),
                        ("retro", "复古"),
                        ("radio", "收音机"),
                    ],
                    true,
                    false,
                    move |v| c_fx.call_rtlink("midi.set", json!({"effect": v}), None),
                )),
        )
        .child(dynamic(move || {
            let hint = match effect_cur.get().as_str() {
                "reverb" => "增加空间混响与尾音延展, 单声道电机更具层次感",
                "warm" => "柔化高频并加入低频偶次谐波激励, 听感更厚实温暖",
                "vocal" => "削减低频浑浊并突出中频人声与主旋律清晰度",
                "retro" => "8-bit 复古电子风格, 颗粒感与清脆起音",
                "radio" => "老式收音机 / 电话中频带通音色",
                _ => "实时作用于 MIDI, MP3 音频与实时扬声器",
            };
            text(hint.to_owned())
                .text_size(px(11.0))
                .text_color(pal::TEXT_MUTED)
                .into_element()
        }))
        .into_element();

    let drum_header_right = Some(
        dynamic(move || {
            let cnt = native_drum_count.get();
            let label = if cnt > 0 {
                format!("原曲 {cnt} 记")
            } else {
                "无原生鼓轨".to_owned()
            };
            text(label)
                .app_class("tabular-nums")
                .text_size(px(11.0))
                .font_family(pal::FONT_MONO)
                .text_color(pal::TEXT_MUTED)
                .into_element()
        })
        .into_element(),
    );
    let drum_slider_mk = mk_mini_slider.clone();
    let drum_body = view()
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
                    text("鼓点模式")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || drum_mode_cur.get(),
                    &[
                        ("off", "关闭"),
                        ("track", "原曲"),
                        ("metronome", "节拍"),
                        ("pop", "流行"),
                        ("rnb", "R&B"),
                        ("electronic", "电子"),
                    ],
                    true,
                    false,
                    move |v| c_drum.call_rtlink("midi.set", json!({"drumMode": v}), None),
                )),
        )
        .child(dynamic(move || {
            let mode = drum_mode_cur.get();
            if mode == "off" {
                return view().into_element();
            }
            let hint = match mode.as_str() {
                "track" => {
                    let cnt = native_drum_count.get();
                    if cnt > 0 {
                        format!("播放 MIDI 第 10 通道原曲鼓轨 ({cnt} 记), 底鼓带侧链闪避")
                    } else {
                        "当前曲目无原生鼓轨, 可切至节拍 / 流行 / 电子自动伴奏".to_owned()
                    }
                }
                "metronome" => "按曲目节拍自动生成四拍强弱节拍器".to_owned(),
                "pop" => "按曲目节拍自动生成 4/4 流行鼓组 (底鼓/军鼓/踩镲)".to_owned(),
                "rnb" => {
                    "按曲目节拍自动生成 R&B 摇摆切分鼓点 (Swing 踩镲/切分底鼓/边击)".to_owned()
                }
                "electronic" => "按曲目节拍自动生成四拍底鼓电子节奏与过门".to_owned(),
                _ => String::new(),
            };
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1p5()
                .child(drum_slider_mk(
                    "鼓点音量",
                    drum_vol_ext,
                    100.0,
                    0.0,
                    100.0,
                    None,
                    "%",
                    "drumVolumePct",
                ))
                .child(text(hint).text_size(px(11.0)).text_color(pal::TEXT_MUTED))
                .into_element()
        }))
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
                        let active = st["midi"]["playing"] == true && st["midi"]["paused"] != true;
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
                            text("按当前音高与力度平滑驱动转速, 休止符自动减速归零")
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
                        let active = st["midi"]["playing"] == true && st["midi"]["paused"] != true;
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
                                text("等待电机转动 (低于死区已静音保持进度)")
                                    .text_size(px(11.0))
                                    .text_color(pal::WARNING)
                                    .into_element()
                            }
                        } else {
                            text("电机实际转速控制播放倍速, 支持 CSV 调速或 CST 零力矩手摇")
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

    let startup_dur_opt = signal("5".to_owned());
    let startup_conn = computed(move || fast.get()["connected"] == true);
    let startup_drive_busy = computed(move || {
        let st = fast.get();
        st["disableAvailable"] == true || st["enabled"] == true
    });
    let startup_info = computed(move || settings.get()["midi"]["startupSound"].clone());
    let startup_has_notes = computed(move || {
        settings.get()["midi"]["notes"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
    });

    let startup_header_right = Some(
        dynamic(move || {
            if !startup_conn.get() {
                return status_badge("未连接", "neutral");
            }
            let info = startup_info.get();
            if info.is_null() {
                status_badge("读取中", "neutral")
            } else if info["supported"] == false {
                status_badge("不支持", "warning")
            } else if info["stored"] == true && info["enabled"] == true {
                status_badge("已启用", "success")
            } else if info["stored"] == true {
                status_badge("已关闭", "neutral")
            } else {
                status_badge("未写入", "neutral")
            }
        })
        .into_element(),
    );

    let c_startup = c.clone();
    let startup_body = dynamic(move || {
        let conn = startup_conn.get();
        let drive_busy = startup_drive_busy.get();
        let info = startup_info.get();
        let has_notes = startup_has_notes.get();
        let supported = conn && info["supported"] == true;
        let stored = supported && info["stored"] == true;
        let enabled = stored && info["enabled"] == true;

        let c_toggle = c_startup.clone();
        let c_save = c_startup.clone();
        let c_preview = c_startup.clone();
        let c_clear = c_startup.clone();

        let stored_view: Option<AnyElement> = if stored {
            let name = info["name"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("未命名曲目");
            let dur_s = info["durationMs"].as_f64().unwrap_or(0.0) / 1000.0;
            let notes = info["noteCount"].as_u64().unwrap_or(0);
            let amp = info["amplitudeA"].as_f64().unwrap_or(0.0);
            Some(
                view()
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_1p5()
                    .child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .gap_2()
                            .child(
                                text("上电自动发声")
                                    .text_size(px(11.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(rtstudio_ui::widgets::toggle(
                                "midi-startup-enabled",
                                "上电自动发声".into(),
                                enabled,
                                drive_busy,
                                move |next| {
                                    let on = *next;
                                    c_toggle.call_rtlink(
                                        "midi.startup_toggle",
                                        json!({"enabled": on}),
                                        Some(if on {
                                            "已开启上电音效"
                                        } else {
                                            "已关闭上电音效"
                                        }),
                                    );
                                },
                            )),
                    )
                    .child(
                        text(format!("{name} · {dur_s:.2}s · {notes} 音符 · {amp:.2} A"))
                            .app_class("tabular-nums")
                            .text_size(px(11.0))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    )
                    .into_element(),
            )
        } else {
            None
        };

        let clip = clip_range.get();
        let selecting = select_mode.get();
        let cur_rate = rate_ext.get().clamp(0.25, 4.0);

        let range_row: AnyElement = if let Some((c0, c1)) = clip {
            let real_s = ((c1 - c0) / cur_rate).max(0.0);
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .gap_1p5()
                .child(
                    text(format!("已选片段 {c0:.2}s–{c1:.2}s ({real_s:.1}s)"))
                        .app_class("tabular-nums")
                        .text_size(px(11.0))
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(compact_btn("清除选区", false, move || {
                    clip_range.set(None);
                }))
                .into_element()
        } else {
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .justify_between()
                .gap_1p5()
                .child(
                    text("截取时长")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || startup_dur_opt.get(),
                    &[("3", "3s"), ("5", "5s"), ("8", "8s"), ("15", "15s")],
                    true,
                    false,
                    move |v| startup_dur_opt.set(v.to_owned()),
                ))
                .into_element()
        };

        let actions = view()
            .flex()
            .flex_row()
            .items_center()
            .w_full()
            .gap_1()
            .child(action_btn_flex(
                if stored { "覆盖" } else { "写入" },
                Some("download"),
                BtnTone::Primary,
                !supported || drive_busy || !has_notes,
                false,
                true,
                move || {
                    let (start_s, max_s) = if let Some((c0, c1)) = clip_range.get_untracked() {
                        let r = rate_ext.get_untracked().clamp(0.25, 4.0);
                        (c0, ((c1 - c0) / r).clamp(0.3, 15.0))
                    } else {
                        let d = startup_dur_opt
                            .get_untracked()
                            .parse::<f64>()
                            .unwrap_or(5.0);
                        (0.0, d)
                    };
                    c_save.call_rtlink(
                        "midi.startup_save",
                        json!({"maxDurationS": max_s, "startS": start_s, "enabled": true}),
                        Some("已写入上电音效"),
                    );
                },
            ))
            .child(action_btn_flex(
                if selecting {
                    "完成选区"
                } else {
                    "选取片段"
                },
                Some("cursors"),
                if selecting {
                    BtnTone::Subtle
                } else {
                    BtnTone::Outline
                },
                !has_notes,
                false,
                true,
                move || {
                    select_mode.set(!selecting);
                },
            ))
            .when(stored || clip.is_some(), |row| {
                let preview_disabled = if clip.is_some() {
                    !has_notes
                } else {
                    drive_busy
                };
                row.child(action_btn_flex(
                    "试播",
                    Some("play"),
                    BtnTone::Outline,
                    preview_disabled,
                    false,
                    true,
                    move || {
                        if let Some((c0, c1)) = clip_range.get_untracked() {
                            if startup_conn.get_untracked() {
                                c_preview.call_rtlink(
                                    "midi.preview_clip",
                                    json!({"startS": c0, "endS": c1}),
                                    None,
                                );
                            } else {
                                LocalMidi::get(&c_preview).play_clip(&c_preview, c0, c1);
                            }
                        } else {
                            c_preview.call_rtlink(
                                "midi.startup_preview",
                                json!({"start": true}),
                                Some("开始试播上电音效"),
                            );
                        }
                    },
                ))
            })
            .when(stored, |row| {
                row.child(action_btn_flex(
                    "清除",
                    Some("trash"),
                    BtnTone::Danger,
                    drive_busy,
                    false,
                    true,
                    move || {
                        c_clear.call_rtlink(
                            "midi.startup_clear",
                            json!({}),
                            Some("已清除上电音效"),
                        );
                    },
                ))
            });

        view()
            .flex()
            .flex_col()
            .w_full()
            .gap_2()
            .when_some(stored_view, |col, el| col.child(el))
            .child(range_row)
            .child(actions)
            .into_element()
    })
    .into_element();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .when(!live_audio_mode, |col| {
            col.child(section_card("曲目", "", None, file_controls))
        })
        .child(section_card("参数", "", param_header_right, levels))
        .child(section_card("均衡与音效", "", tone_header_right, tone_body))
        .when(!audio_mode && !live_audio_mode, |col| {
            col.child(section_card("鼓点", "", drum_header_right, drum_body))
                .child(section_card("转速联动", "", None, speed_link_body))
                .child(section_card(
                    "上电音效",
                    "",
                    startup_header_right,
                    startup_body,
                ))
        })
        .into_element()
}
