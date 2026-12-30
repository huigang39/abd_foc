use super::*;

pub(super) fn render(
    ctx: &StudioCtx,
    file_controls: AnyElement,
    clip_range: Signal<Option<(f64, f64)>>,
    select_mode: Signal<bool>,
    acoustic_open: Signal<bool>,
    audio_mode: bool,
    live_audio_mode: bool,
    band_cards: Option<AnyElement>,
) -> AnyElement {
    let band_mode = band_cards.is_some();
    let c = ctx.clone();
    let settings = ctx.link_full;
    let fast = ctx.link_fast;
    let setting = move |key: &'static str, default: f64| {
        computed(move || {
            fast.get()["sound"][key]
                .as_f64()
                .or_else(|| settings.get()["sound"][key].as_f64())
                .unwrap_or(default)
        })
    };
    let amp_ext = setting("amplitudeA", 1.0);
    let bass_ext = setting("bassDb", 0.);
    let mid_ext = setting("midDb", 0.);
    let treble_ext = setting("trebleDb", 0.);
    let drum_vol_ext = setting("drumVolumePct", 75.);
    let rate_ext = setting("rate", 1.);
    let tr_ext = setting("transpose", 0.);
    let link_max_ext = setting("velocityLinkMaxRadS", 1.5);
    let link_ref_ext = setting("velocityLinkRefRadS", 1.0);
    let curr_lim_ext = setting("currentLimitA", 15.0);
    let effects_cur = computed(move || {
        let mut mask = 0u16;
        if let Some(arr) = settings.get()["sound"]["effects"].as_array() {
            for item in arr {
                if let Some(fx) = item.as_str().and_then(rt_shared::sound::SoundEffect::parse) {
                    mask |= fx.bit();
                }
            }
        } else if let Some(fx) = settings.get()["sound"]["effect"]
            .as_str()
            .and_then(rt_shared::sound::SoundEffect::parse)
        {
            mask |= fx.bit();
        }
        mask
    });
    let voice_pitch_cur = computed(move || {
        fast.get()["sound"]["voicePitch"]
            .as_i64()
            .or_else(|| settings.get()["sound"]["voicePitch"].as_i64())
            .unwrap_or(0) as i8
    });
    let voice_mode_cur = computed(move || {
        let st = voice_pitch_cur.get();
        if st > 0 {
            "cartoon".to_owned()
        } else if st < 0 {
            "deep".to_owned()
        } else {
            "off".to_owned()
        }
    });
    let ax_cur = computed(move || {
        settings.get()["sound"]["torqueAxis"]
            .as_str()
            .unwrap_or("d")
            .to_owned()
    });
    let drum_mode_cur = computed(move || {
        settings.get()["sound"]["drumMode"]
            .as_str()
            .unwrap_or("track")
            .to_owned()
    });
    let native_drum_count = computed(move || {
        settings.get()["sound"]["nativeDrumCount"]
            .as_u64()
            .unwrap_or(0)
    });
    let velocity_link_cur = computed(move || {
        settings.get()["sound"]["velocityLink"]
            .as_str()
            .unwrap_or("off")
            .to_owned()
    });
    let link_dir_cur = computed(move || {
        settings.get()["sound"]["velocityLinkDirection"]
            .as_str()
            .unwrap_or("unidirectional")
            .to_owned()
    });
    let c_ax = c.clone();
    let c_fx = c.clone();
    let c_voice = c.clone();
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
            live_parameter(c_s, "sound.set", key),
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
                    move |v| c_ax.call_rtlink("sound.set", json!({"torqueAxis": v}), None),
                )),
        )
        .child(mk_mini_slider(
            "电流限幅",
            amp_ext,
            3.0,
            0.05,
            30.0,
            Some(3.0),
            "A",
            "amplitudeA",
        ))
        .when(!audio_mode && !live_audio_mode && !band_mode, |col| {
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
            || effects_cur.get() != 0
            || voice_pitch_cur.get() != 0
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
                    cr.call_rtlink("sound.set", json!({"toneReset": true}), None);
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
            live_parameter(c_s, "sound.set", key),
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
    let fx_rack_items: &[(&str, &str, rt_shared::sound::SoundEffect)] = &[
        ("autotune", "电音", rt_shared::sound::SoundEffect::AutoTune),
        ("robot", "机甲", rt_shared::sound::SoundEffect::Robot),
        (
            "overdrive",
            "失真",
            rt_shared::sound::SoundEffect::Overdrive,
        ),
        ("flanger", "扫频", rt_shared::sound::SoundEffect::Flanger),
        ("retro", "复古", rt_shared::sound::SoundEffect::Retro),
        ("radio", "收音机", rt_shared::sound::SoundEffect::Radio),
        ("echo", "回声", rt_shared::sound::SoundEffect::Echo),
        ("reverb", "混响", rt_shared::sound::SoundEffect::Reverb),
    ];
    let c_ac_ab = c.clone();
    let acoustic_has_profile =
        computed(move || fast.get()["sound"]["acoustic"]["hasProfile"] == true);
    let acoustic_comp_mode = computed(move || {
        if fast.get()["sound"]["acoustic"]["compEnabled"] == true {
            "on".to_owned()
        } else {
            "off".to_owned()
        }
    });
    let tone_body = view()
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
                    text("声学补偿")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(dynamic(move || {
                    let has_p = acoustic_has_profile.get();
                    let ca = c_ac_ab.clone();
                    if has_p {
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(choice_bar_reactive(
                                move || acoustic_comp_mode.get(),
                                &[("off", "原声"), ("on", "补偿")],
                                true,
                                false,
                                move |v| {
                                    ca.call_rtlink(
                                        "acoustic.toggle_comp",
                                        json!({"enabled": v == "on"}),
                                        None,
                                    );
                                },
                            ))
                            .child(compact_btn("校音", false, move || {
                                acoustic_open.set(true);
                            }))
                            .into_element()
                    } else {
                        compact_btn("去校音", false, move || {
                            acoustic_open.set(true);
                        })
                    }
                })),
        )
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
                    text("变声")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(choice_bar_reactive(
                    move || voice_mode_cur.get(),
                    &[("off", "原调"), ("cartoon", "卡通"), ("deep", "大叔")],
                    true,
                    false,
                    move |v| c_voice.call_rtlink("sound.set", json!({"voiceMode": v}), None),
                )),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_1p5()
                .child(
                    text("效果器")
                        .text_size(px(11.0))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::TEXT_SECONDARY),
                )
                .child(dynamic(move || {
                    let mask = effects_cur.get();
                    let mut row = view().flex().flex_row().flex_wrap().w_full().gap_1p5();
                    for &(id, label, fx) in fx_rack_items {
                        let active = (mask & fx.bit()) != 0;
                        let cf = c_fx.clone();
                        row = row.child(compact_btn(label, active, move || {
                            cf.call_rtlink("sound.set", json!({"toggleEffect": id}), None);
                        }));
                    }
                    row.into_element()
                })),
        )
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
                    move |v| c_drum.call_rtlink("sound.set", json!({"drumMode": v}), None),
                )),
        )
        .child(dynamic(move || {
            let mode = drum_mode_cur.get();
            if mode == "off" {
                return view().into_element();
            }
            drum_slider_mk(
                "鼓点音量",
                drum_vol_ext,
                100.0,
                0.0,
                100.0,
                None,
                "%",
                "drumVolumePct",
            )
        }))
        .into_element();

    let c_dir = c.clone();
    let c_vlink_toast = c.clone();
    let prev_vlink_warn = std::rc::Rc::new(std::cell::Cell::new(false));
    effect(move || {
        let mode = velocity_link_cur.get();
        let st = fast.get();
        let conn = st["connected"] == true;
        let eff_mode = st["effectiveMode"].as_i64().unwrap_or(9);
        let need_warn = mode == "music_to_velocity" && conn && !matches!(eff_mode, 3 | 9);
        if need_warn != prev_vlink_warn.get() {
            prev_vlink_warn.set(need_warn);
            if need_warn {
                c_vlink_toast.push_keyed_toast(
                    "sound-velocity-link-mode",
                    "warning",
                    "声速联动提示",
                    "请切至速度模式 (CSV / PV) 以输出联动转速",
                );
            }
        }
    });
    let link_slider_mk = mk_mini_slider.clone();
    let velocity_link_body = view()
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
                    move || velocity_link_cur.get(),
                    &[
                        ("off", "关闭"),
                        ("music_to_velocity", "乐动转速"),
                        ("velocity_to_music", "转速控乐"),
                    ],
                    true,
                    false,
                    move |v| c_link.call_rtlink("sound.set", json!({"velocityLink": v}), None),
                )),
        )
        .child(dynamic(move || {
            let mode = velocity_link_cur.get();
            match mode.as_str() {
                "music_to_velocity" => {
                    let c_d = c_dir.clone();
                    let status_line = dynamic(move || {
                        let st = fast.get();
                        let conn = st["connected"] == true;
                        let eff_mode = st["effectiveMode"].as_i64().unwrap_or(9);
                        let active =
                            st["sound"]["playing"] == true && st["sound"]["paused"] != true;
                        if conn && active && matches!(eff_mode, 3 | 9) {
                            let vel = st["sound"]["linkedVelocityRadS"].as_f64().unwrap_or(0.0);
                            text(format!("当前联动转速: {vel:+.2} rad/s"))
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::brand_ink())
                                .into_element()
                        } else {
                            text("待机")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_FAINT)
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
                                            "sound.set",
                                            json!({"velocityLinkDirection": v}),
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
                            "velocityLinkMaxRadS",
                        ))
                        .child(status_line)
                        .into_element()
                }
                "velocity_to_music" => {
                    let status_line = dynamic(move || {
                        let st = fast.get();
                        let conn = st["connected"] == true;
                        let active =
                            st["sound"]["playing"] == true && st["sound"]["paused"] != true;
                        if conn && active {
                            let r = st["sound"]["effectiveRate"].as_f64().unwrap_or(0.0);
                            text(format!("当前联动倍速: {r:.2}x"))
                                .app_class("tabular-nums")
                                .text_size(px(11.0))
                                .font_family(pal::FONT_MONO)
                                .text_color(if r > 0.01 {
                                    pal::brand_ink()
                                } else {
                                    pal::TEXT_FAINT
                                })
                                .into_element()
                        } else {
                            text("待机")
                                .text_size(px(11.0))
                                .text_color(pal::TEXT_FAINT)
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
                            "velocityLinkRefRadS",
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
    let startup_info = computed(move || settings.get()["sound"]["startupSound"].clone());
    let startup_has_notes = computed(move || {
        settings.get()["sound"]["notes"]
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

    let startup_stored = computed(move || {
        startup_conn.get() && {
            let info = startup_info.get();
            info["supported"] == true && info["stored"] == true
        }
    });
    let startup_enabled =
        computed(move || startup_stored.get() && startup_info.get()["enabled"] == true);
    let startup_meta = computed(move || {
        let info = startup_info.get();
        let name = info["name"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or("未命名曲目");
        let dur_s = info["durationMs"].as_f64().unwrap_or(0.0) / 1000.0;
        let notes = info["noteCount"].as_u64().unwrap_or(0);
        let amp = info["amplitudeA"].as_f64().unwrap_or(0.0);
        format!("{name} · {dur_s:.2} s · {notes} 音符 · {amp:.2} A")
    });

    let c_toggle = c.clone();
    let stored_section = dynamic(move || {
        if !startup_stored.get() {
            return view().into_element();
        }
        let c_t = c_toggle.clone();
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
                    .child(crate::ui::widgets::toggle_reactive(
                        "midi-startup-enabled",
                        "上电自动发声".into(),
                        move || startup_enabled.get(),
                        move || startup_drive_busy.get(),
                        move |next| {
                            let on = *next;
                            c_t.call_rtlink(
                                "sound.startup_toggle",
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
                text(move || startup_meta.get())
                    .app_class("tabular-nums")
                    .text_size(px(11.0))
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_MUTED),
            )
            .into_element()
    });

    let has_clip = computed(move || clip_range.get().is_some());
    let range_section = view()
        .w_full()
        .min_h(px(28.0))
        .flex()
        .items_center()
        .child(dynamic(move || {
            if has_clip.get() {
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap_1p5()
                    .child(
                        text(move || {
                            let Some((c0, c1)) = clip_range.get() else {
                                return String::new();
                            };
                            let cur_rate = rate_ext.get().clamp(0.25, 4.0);
                            let real_s = ((c1 - c0) / cur_rate).max(0.0);
                            format!("已选片段 {c0:.2} s - {c1:.2} s ({real_s:.1} s)")
                        })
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
            }
        }));

    let c_startup = c.clone();
    let actions_section = dynamic(move || {
        let conn = startup_conn.get();
        let drive_busy = startup_drive_busy.get();
        let info = startup_info.get();
        let has_notes = startup_has_notes.get();
        let supported = conn && info["supported"] == true;
        let stored = supported && info["stored"] == true;
        let clip = clip_range.get();
        let selecting = select_mode.get();

        let c_save = c_startup.clone();
        let c_preview = c_startup.clone();
        let c_clear = c_startup.clone();

        let preview_disabled = if clip.is_some() {
            !has_notes
        } else {
            !stored || drive_busy
        };

        view()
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
                        "sound.startup_save",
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
            .child(action_btn_flex(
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
                                "sound.preview_clip",
                                json!({"startS": c0, "endS": c1}),
                                None,
                            );
                        } else {
                            LocalMidi::get(&c_preview).play_clip(&c_preview, c0, c1);
                        }
                    } else {
                        c_preview.call_rtlink(
                            "sound.startup_preview",
                            json!({"start": true}),
                            Some("开始试播上电音效"),
                        );
                    }
                },
            ))
            .child(action_btn_flex(
                "清除",
                Some("trash"),
                BtnTone::Danger,
                !stored || drive_busy,
                false,
                true,
                move || {
                    c_clear.call_rtlink("sound.startup_clear", json!({}), Some("已清除上电音效"));
                },
            ))
            .into_element()
    });

    let startup_body = view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2()
        .child(range_section)
        .child(actions_section)
        .child(stored_section)
        .into_element();

    view()
        .flex()
        .flex_col()
        .w_full()
        .gap_2p5()
        .when(band_cards.is_some(), |col| col.child(band_cards.unwrap()))
        .when(!live_audio_mode && !band_mode, |col| {
            col.child(section_card("曲目", "", None, file_controls))
        })
        .child(section_card("参数", "", param_header_right, levels))
        .child(section_card("均衡与音效", "", tone_header_right, tone_body))
        .when(!audio_mode && !live_audio_mode && !band_mode, |col| {
            col.child(section_card("鼓点", "", drum_header_right, drum_body))
                .child(section_card("转速联动", "", None, velocity_link_body))
                .child(section_card(
                    "上电音效",
                    "",
                    startup_header_right,
                    startup_body,
                ))
        })
        .into_element()
}
