use super::*;
use nsh_core::{
    access::file_url_path,
    element::{FileDragEvent, FileDropEvent, pick_paths},
    file_dialog::{FileFilter, OpenDialog},
};

pub(crate) fn fast_snapshot(value: &Value) -> Value {
    json!({
        "running": value["running"] == true,
        "loaded": value["loaded"] == true,
        "elapsedS": value["elapsedS"].as_f64().unwrap_or(0.0),
        "durationS": value["durationS"].as_f64().unwrap_or(0.0),
        "loopEnabled": value["loopEnabled"] == true
    })
}

#[derive(Clone, Copy)]
pub(super) struct TrajChannelDraft {
    pub scale: Signal<f64>,
    pub offset: Signal<f64>,
}

impl TrajChannelDraft {
    fn new() -> Self {
        Self {
            scale: signal(1.0),
            offset: signal(0.0),
        }
    }

    fn sync_from_json(self, cj: &Value) {
        if !cj.is_object() {
            return;
        }
        let sc = cj["scale"].as_f64().unwrap_or(1.0);
        if (self.scale.get_untracked() - sc).abs() > 1e-9 {
            self.scale.set(sc);
        }
        let off = cj["offset"].as_f64().unwrap_or(0.0);
        if (self.offset.get_untracked() - off).abs() > 1e-9 {
            self.offset.set(off);
        }
    }

    fn matches_live(self, cj: &Value) -> bool {
        let live_sc = cj["scale"].as_f64().unwrap_or(1.0);
        let live_off = cj["offset"].as_f64().unwrap_or(0.0);
        (self.scale.get() - live_sc).abs() <= 1e-6 && (self.offset.get() - live_off).abs() <= 1e-6
    }

    fn to_json_untracked(self) -> Value {
        json!({
            "scale": self.scale.get_untracked(),
            "offset": self.offset.get_untracked(),
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct TrajectoryDraft {
    pub loop_enabled: Signal<bool>,
    pub interp: Signal<String>,
    pub target: TrajChannelDraft,
    pub velocity_ff: TrajChannelDraft,
    pub torque_ff: TrajChannelDraft,
    pub edited: Signal<bool>,
}

impl TrajectoryDraft {
    pub fn new() -> Self {
        Self {
            loop_enabled: signal(false),
            interp: signal("linear".to_owned()),
            target: TrajChannelDraft::new(),
            velocity_ff: TrajChannelDraft::new(),
            torque_ff: TrajChannelDraft::new(),
            edited: signal(false),
        }
    }

    pub fn channel(self, key: &str) -> TrajChannelDraft {
        match key {
            "velocityFf" => self.velocity_ff,
            "torqueFf" => self.torque_ff,
            _ => self.target,
        }
    }

    pub fn sync_keep_flag(self, traj: &Value) {
        if !traj.is_object() {
            return;
        }
        let lp = traj["loopEnabled"] == true;
        if self.loop_enabled.get_untracked() != lp {
            self.loop_enabled.set(lp);
        }
        let ip = match traj["interp"].as_str() {
            Some("step") => "step",
            _ => "linear",
        };
        if self.interp.get_untracked() != ip {
            self.interp.set(ip.to_owned());
        }
        let chs = &traj["channels"];
        self.target.sync_from_json(&chs["target"]);
        self.velocity_ff.sync_from_json(&chs["velocityFf"]);
        self.torque_ff.sync_from_json(&chs["torqueFf"]);
    }

    pub fn reset_from(self, traj: &Value) {
        self.sync_keep_flag(traj);
        if self.edited.get_untracked() {
            self.edited.set(false);
        }
    }

    pub fn is_dirty(self, meta: &MotionMeta) -> bool {
        if !self.edited.get() {
            return false;
        }
        let traj = &meta.trajectory;
        let live_lp = traj["loopEnabled"] == true;
        let live_ip = match traj["interp"].as_str() {
            Some("step") => "step",
            _ => "linear",
        };
        let chs = &traj["channels"];
        self.loop_enabled.get() != live_lp
            || self.interp.get() != live_ip
            || !self.target.matches_live(&chs["target"])
            || (meta.has_vel_ff && !self.velocity_ff.matches_live(&chs["velocityFf"]))
            || (meta.has_trq_ff && !self.torque_ff.matches_live(&chs["torqueFf"]))
    }

    pub fn to_set_json_untracked(self) -> Value {
        json!({
            "log": true,
            "loopEnabled": self.loop_enabled.get_untracked(),
            "interp": self.interp.get_untracked(),
            "channels": {
                "target": self.target.to_json_untracked(),
                "velocityFf": self.velocity_ff.to_json_untracked(),
                "torqueFf": self.torque_ff.to_json_untracked(),
            }
        })
    }

    pub fn to_toggle_json_untracked(self, running: bool) -> Value {
        if running {
            json!({
                "running": true,
                "loopEnabled": self.loop_enabled.get_untracked(),
                "interp": self.interp.get_untracked(),
                "channels": {
                    "target": self.target.to_json_untracked(),
                    "velocityFf": self.velocity_ff.to_json_untracked(),
                    "torqueFf": self.torque_ff.to_json_untracked(),
                }
            })
        } else {
            json!({ "running": false })
        }
    }
}

fn open_csv_picker(ctx: &StudioCtx) {
    let owner = ctx.clone();
    ctx.spawn_task(async move {
        let dialog = OpenDialog::files()
            .title("导入轨迹")
            .filter(FileFilter::new("CSV 轨迹文件", ["csv", "txt"]));
        match pick_paths(dialog).await {
            Ok(Some(files)) => {
                if let Some(chosen) = files.into_iter().next() {
                    owner.call_rtlink(
                        "trajectory.load",
                        json!({ "path": chosen.display().to_string() }),
                        None,
                    );
                }
            }
            Ok(None) => {}
            Err(err) => owner.push_toast(
                "danger",
                "打开文件对话框失败",
                rt_shared::diagnostics::with_detail("未能打开文件选择对话框", err),
            ),
        }
    });
}

fn handle_csv_drop(ctx: &StudioCtx, event: &FileDropEvent) {
    if let Some(path) = event.uris.iter().find_map(|u| file_url_path(u)) {
        ctx.call_rtlink(
            "trajectory.load",
            json!({ "path": path.display().to_string() }),
            None,
        );
        return;
    }
    if let Some(file) = event.files.first() {
        if let Ok(text_content) = std::str::from_utf8(file.data.bytes()) {
            ctx.call_rtlink(
                "trajectory.load",
                json!({ "name": file.name, "csvText": text_content }),
                None,
            );
        } else {
            ctx.push_toast("danger", "导入轨迹失败", "文件不是有效的 UTF-8 编码文本");
        }
    }
}

fn filter_display_label(col: &str) -> String {
    match col.trim().to_ascii_lowercase().as_str() {
        "joint" | "joint_name" | "joints" => "关节".into(),
        "axis" => "轴".into(),
        "motor" | "actuator" => "电机".into(),
        "phase" | "stage" | "segment" => "阶段".into(),
        _ => col.to_owned(),
    }
}

fn format_duration_brief(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        "0 s".into()
    } else if seconds < 10.0 {
        format!("{seconds:.2} s")
    } else if seconds < 100.0 {
        format!("{seconds:.1} s")
    } else {
        format!("{seconds:.0} s")
    }
}

fn resolve_channel(meta: &MotionMeta, raw: &str) -> String {
    if (raw == "velocityFf" && !meta.has_vel_ff) || (raw == "torqueFf" && !meta.has_trq_ff) {
        "target".to_owned()
    } else {
        raw.to_owned()
    }
}

fn small_toolbar_icon_btn(
    test_id: &'static str,
    icon: &'static str,
    tip: &'static str,
    danger_hover: bool,
    disabled: bool,
    on_click: impl Fn() + 'static,
) -> AnyElement {
    button()
        .test_id(test_id)
        .accessibility_label(tip)
        .disabled(disabled)
        .app_class("transition duration-150 ease-out active:scale-[0.95]")
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .size(px(22.0))
        .rounded(px(5.0))
        .bg(pal::HOVER_CLEAR)
        .border_1()
        .border_color(pal::HOVER_CLEAR)
        .when(!disabled, |b| {
            b.cursor(Cursor::Pointer).hover(move |h| {
                if danger_hover {
                    h.bg(pal::DANGER_SOFT).border_color(pal::DANGER_BORDER)
                } else {
                    h.bg(pal::HOVER_SURFACE).border_color(pal::BORDER)
                }
            })
        })
        .when(disabled, |b| b.opacity(0.4))
        .on_press(move || {
            if !disabled {
                on_click();
            }
        })
        .child(
            icon_svg(icon, 12.0)
                .flex_shrink_0()
                .text_color(pal::TEXT_SECONDARY),
        )
        .tooltip(
            view()
                .px_2()
                .py_1()
                .rounded(px(5.5))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border())
                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                .child(text(tip).text_xs().text_color(pal::TEXT_PRIMARY)),
        )
        .into_element()
}

pub(super) fn render(
    c: &StudioCtx,
    meta_memo: Memo<Rc<MotionMeta>>,
    wave_ch: Signal<String>,
    preview_w: Signal<f32>,
    traj_draft: TrajectoryDraft,
    id_input: manual::Input,
) -> AnyElement {
    let fast_sig = c.link_fast;
    let traj_running_memo = computed(move || {
        fast_sig.with(|s| s["trajectory"]["running"] == true)
            || meta_memo.with(|m| m.trajectory["running"] == true)
    });
    let loaded_memo = computed(move || meta_memo.get().trajectory["loaded"] == true);
    let drag_active = signal(false);

    let c_drop = c.clone();
    let c_body = c.clone();

    view()
        .flex()
        .flex_col()
        .w_full()
        .on_file_drag_enter(move |_: &FileDragEvent| drag_active.set(true))
        .on_file_drag_leave(move |_: &()| drag_active.set(false))
        .on_file_drop(move |e: &FileDropEvent| {
            drag_active.set(false);
            if !traj_running_memo.get_untracked() {
                handle_csv_drop(&c_drop, e);
            }
        })
        .child(dynamic(move || {
            if !loaded_memo.get() {
                let c_open = c_body.clone();
                return button()
                    .test_id("trajectory-import-dropzone")
                    .accessibility_label("导入轨迹")
                    .app_class("group transition-colors duration-150 ease-out active:scale-[0.99]")
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .h(px(128.0))
                    .px_4()
                    .gap_2()
                    .rounded(px(8.0))
                    .border_1()
                    .border_dashed()
                    .cursor(Cursor::Pointer)
                    .bg(move || {
                        if drag_active.get() {
                            pal::brand_soft()
                        } else {
                            pal::card_subtle()
                        }
                    })
                    .border_color(move || {
                        if drag_active.get() {
                            pal::brand_border()
                        } else {
                            pal::BORDER_STRONG
                        }
                    })
                    .hover(|h| h.bg(pal::HOVER_SURFACE).border_color(pal::brand_border()))
                    .on_press(move || open_csv_picker(&c_open))
                    .child(
                        view()
                            .size(px(32.0))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(pal::brand_soft())
                            .border_1()
                            .border_color(pal::brand_border())
                            .child(
                                icon_svg("download", 14.5)
                                    .app_class(
                                        "transition-transform duration-150 group-hover:scale-110",
                                    )
                                    .text_color(pal::brand_ink()),
                            ),
                    )
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_0p5()
                            .child(
                                text(move || {
                                    if drag_active.get() {
                                        "松开鼠标导入轨迹"
                                    } else {
                                        "导入轨迹"
                                    }
                                })
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(
                                text("点击选择或拖入 CSV 文件")
                                    .text_size(px(11.0))
                                    .text_color(pal::TEXT_MUTED),
                            ),
                    )
                    .into_element();
            }

            let header_meta = computed(move || {
                let m = meta_memo.get();
                let traj = &m.trajectory;
                let file_name = traj["fileName"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("trajectory.csv")
                    .to_owned();
                let file_path = traj["filePath"].as_str().unwrap_or("").to_owned();
                let point_count = traj["pointCount"].as_u64().unwrap_or(0);
                let duration_s = traj["durationS"].as_f64().unwrap_or(0.0);
                let rate_hz = traj["estimatedRateHz"].as_f64().unwrap_or(0.0);
                (
                    file_name,
                    file_path,
                    point_count,
                    duration_s.to_bits(),
                    rate_hz.to_bits(),
                )
            });

            let status_readout = dynamic(move || {
                let (_, _, point_count, dur_bits, rate_bits) = header_meta.get();
                let duration_s = f64::from_bits(dur_bits);
                let rate_hz = f64::from_bits(rate_bits);
                let ft = &fast_sig.get()["trajectory"];
                if ft["running"] == true {
                    let el = ft["elapsedS"].as_f64().unwrap_or(0.0);
                    text(format!("{el:.1} / {}", format_duration_brief(duration_s)))
                        .app_class("tabular-nums")
                        .font_family(pal::FONT_MONO)
                        .text_size(px(10.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(pal::brand_ink())
                        .into_element()
                } else {
                    let rate_part = if rate_hz >= 10.0 {
                        format!(" · {rate_hz:.0}Hz")
                    } else if rate_hz > 0.0 {
                        format!(" · {rate_hz:.1}Hz")
                    } else {
                        String::new()
                    };
                    text(format!(
                        "{point_count}点 · {}{rate_part}",
                        format_duration_brief(duration_s)
                    ))
                    .app_class("tabular-nums")
                    .font_family(pal::FONT_MONO)
                    .text_size(px(10.5))
                    .text_color(pal::TEXT_MUTED)
                    .into_element()
                }
            });

            let file_info = computed(move || {
                let (name, path, ..) = header_meta.get();
                (name, path)
            });
            let file_label = dynamic(move || {
                let (file_name, file_path) = file_info.get();
                let mut row = view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .min_w(px(0.0))
                    .flex_1()
                    .gap_1p5()
                    .child(
                        icon_svg("file-text", 12.5)
                            .flex_shrink_0()
                            .text_color(pal::brand_ink()),
                    )
                    .child(
                        text(file_name)
                            .min_w(px(0.0))
                            .truncate()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(pal::TEXT_PRIMARY),
                    );
                if !file_path.is_empty() {
                    row = row.tooltip(
                        view()
                            .px_2()
                            .py_1()
                            .rounded(px(5.5))
                            .bg(pal::POPOVER_BG)
                            .border_1()
                            .border_color(pal::control_border())
                            .app_class(crate::ui::theme::TOOLTIP_CLASS)
                            .child(text(file_path).text_xs().text_color(pal::TEXT_PRIMARY)),
                    );
                }
                row.into_element()
            });

            let c_rep = c_body.clone();
            let c_clr = c_body.clone();
            let header_strip = view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .h(px(30.0))
                .px_2p5()
                .gap_2()
                .bg(pal::card_subtle())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(file_label)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .flex_shrink_0()
                        .gap_1()
                        .child(status_readout)
                        .child(dynamic(move || {
                            let running = traj_running_memo.get();
                            let c_r = c_rep.clone();
                            let c_c = c_clr.clone();
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .child(small_toolbar_icon_btn(
                                    "trajectory-csv-replace",
                                    "download",
                                    "重新导入轨迹",
                                    false,
                                    running,
                                    move || open_csv_picker(&c_r),
                                ))
                                .child(small_toolbar_icon_btn(
                                    "trajectory-csv-clear",
                                    "close",
                                    "移除当前轨迹",
                                    true,
                                    running,
                                    move || c_c.call_rtlink("trajectory.clear", json!({}), None),
                                ))
                                .into_element()
                        })),
                );

            let units_prev = c_body.display_units;
            let preview_canvas = view()
                .w_full()
                .h(px(106.0))
                .overflow_hidden()
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        let w = b.size.width.0.max(160.0);
                        if (w - preview_w.get_untracked()).abs() >= 2.0 {
                            preview_w.set(w);
                        }
                    },
                )
                .child(
                    canvas(move || {
                        let m = meta_memo.get();
                        let u = units_prev.get();
                        let tj = &m.trajectory;
                        let ft = &fast_sig.get()["trajectory"];
                        let dur = tj["durationS"].as_f64().unwrap_or(0.0);
                        let is_step = traj_draft.interp.get() == "step";
                        let running = ft["running"] == true || tj["running"] == true;
                        let playhead = running.then(|| ft["elapsedS"].as_f64().unwrap_or(0.0));

                        let mk_curve = |key: &str,
                                        lbl: &str,
                                        native_u: &str,
                                        idx: usize|
                         -> TrajectoryPreviewCurve {
                            let cj = &tj["channels"][key];
                            if cj["enabled"] != true {
                                return TrajectoryPreviewCurve {
                                    label: lbl.to_owned(),
                                    points: Vec::new(),
                                    step: is_step,
                                    rgb: pal::scope_rgb(dark(), idx),
                                };
                            }
                            let disp_scale = u.scale_for(native_u);
                            let ch_d = traj_draft.channel(key);
                            let ch_scale = ch_d.scale.get();
                            let ch_offset = ch_d.offset.get();
                            let pts = cj["preview"]
                                .as_array()
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|pair| {
                                            let p = pair.as_array()?;
                                            let t = p.first()?.as_f64()?;
                                            let base = p.get(1)?.as_f64()?;
                                            Some([t, (base * ch_scale + ch_offset) * disp_scale])
                                        })
                                        .collect::<Vec<[f64; 2]>>()
                                })
                                .unwrap_or_default();
                            TrajectoryPreviewCurve {
                                label: lbl.to_owned(),
                                points: pts,
                                step: is_step,
                                rgb: pal::scope_rgb(dark(), idx),
                            }
                        };

                        let mut curves =
                            vec![mk_curve("target", &m.target_name, &m.target_unit, 0)];
                        if m.has_vel_ff {
                            curves.push(mk_curve("velocityFf", "前馈速度", "rad/s", 1));
                        }
                        if m.has_trq_ff {
                            curves.push(mk_curve("torqueFf", &m.effort_ff_lbl, &m.effort_unit, 3));
                        }
                        paint_trajectory_preview_canvas(
                            preview_w.get(),
                            106.0,
                            true,
                            dur,
                            playhead,
                            &curves,
                            dark(),
                        )
                    })
                    .size_full(),
                );

            let preview_card = view()
                .flex()
                .flex_col()
                .w_full()
                .rounded(px(8.0))
                .bg(pal::card_bg())
                .border_1()
                .border_color(move || {
                    if drag_active.get() {
                        pal::brand_border()
                    } else {
                        pal::BORDER
                    }
                })
                .overflow_hidden()
                .child(header_strip)
                .child(preview_canvas);

            let filter_time_key = computed(move || {
                let m = meta_memo.get();
                let traj = &m.trajectory;
                let filters = traj["filters"].as_array().cloned().unwrap_or_default();
                let time_col_val = traj["timeColumn"].as_str().unwrap_or("__none__").to_owned();
                let time_opts = traj["timeOptions"].as_array().cloned().unwrap_or_default();
                (filters, time_col_val, time_opts, traj_running_memo.get())
            });
            let c_ft = c_body.clone();
            let filter_time_section = dynamic(move || {
                let (filters, time_col_val, time_opts, traj_running) = filter_time_key.get();
                let has_filters = !filters.is_empty();
                let has_time = time_opts.len() > 1 || time_col_val == "__none__";
                if !has_filters && !has_time {
                    return view().into_element();
                }
                let mut sub = view().flex().flex_col().w_full().gap_2p5();
                for pair in filters.chunks(2) {
                    let mut row = view().flex().flex_row().w_full().gap_2();
                    for f_item in pair {
                        let col_key = f_item["column"].as_str().unwrap_or("").to_owned();
                        let cur_val = f_item["value"].clone();
                        let opts = f_item["options"].as_array().cloned().unwrap_or_default();
                        let lbl = filter_display_label(&col_key);
                        let dd = if traj_running {
                            readonly_dropdown(&cur_val, &opts, "选择项", 0.0)
                        } else {
                            let c_flt = c_ft.clone();
                            let ck = col_key.clone();
                            dropdown_select_plain_with_commit(
                                &cur_val,
                                &opts,
                                "选择项",
                                0.0,
                                false,
                                move |v| {
                                    c_flt.call_rtlink(
                                        "trajectory.set",
                                        json!({"filter": {"column": ck, "value": v}}),
                                        None,
                                    );
                                },
                            )
                        };
                        row = row.child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.0))
                                .gap_1()
                                .child(
                                    text(lbl)
                                        .text_xs()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                                .child(dd),
                        );
                    }
                    sub = sub.child(row);
                }
                if has_time {
                    let time_dd = if traj_running {
                        readonly_dropdown(&json!(time_col_val), &time_opts, "选择时间轴", 0.0)
                    } else {
                        let c_tm = c_ft.clone();
                        let tc_cur = time_col_val.clone();
                        dropdown_select_plain_with_commit(
                            &json!(tc_cur),
                            &time_opts,
                            "选择时间轴",
                            0.0,
                            false,
                            move |v| {
                                c_tm.call_rtlink("trajectory.set", json!({"timeColumn": v}), None);
                            },
                        )
                    };
                    let mut time_row = view().flex().flex_row().w_full().gap_2().child(
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap_1()
                            .child(
                                text("时间轴")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(time_dd),
                    );
                    if time_col_val == "__none__" {
                        let c_hz = c_ft.clone();
                        let init_hz = meta_memo.get_untracked().trajectory["sampleRateHz"]
                            .as_f64()
                            .unwrap_or(1000.0);
                        let hz_sig = signal(init_hz);
                        let hz_inter = signal(false);
                        effect(move || {
                            let live_hz = meta_memo.get().trajectory["sampleRateHz"]
                                .as_f64()
                                .unwrap_or(1000.0);
                            if !hz_inter.get_untracked()
                                && (hz_sig.get_untracked() - live_hz).abs() > 1e-9
                            {
                                hz_sig.set(live_hz);
                            }
                        });
                        time_row = time_row.child(
                            view()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(96.0))
                                .gap_1()
                                .child(
                                    text("采样率")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                                .child(value_slider_box_with_commit_mode(
                                    hz_sig,
                                    hz_inter,
                                    computed(|| 1000.0),
                                    Some(1.0),
                                    Some(50_000.0),
                                    Some(2000.0),
                                    30.0,
                                    traj_running,
                                    computed(|| "Hz".to_owned()),
                                    true,
                                    move |v| {
                                        c_hz.call_rtlink(
                                            "trajectory.set",
                                            json!({"sampleRateHz": v.clamp(1.0, 50_000.0)}),
                                            None,
                                        );
                                    },
                                )),
                        );
                    }
                    sub = sub.child(time_row);
                }
                sub.into_element()
            });

            let loop_memo = computed(move || {
                if traj_draft.loop_enabled.get() {
                    "loop".to_owned()
                } else {
                    "once".to_owned()
                }
            });
            let interp_memo = computed(move || traj_draft.interp.get());
            let playback_row = view()
                .flex()
                .flex_row()
                .w_full()
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text("播放模式")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(choice_bar_reactive(
                            move || loop_memo.get(),
                            &[("once", "单次"), ("loop", "循环")],
                            false,
                            true,
                            move |next| {
                                let want_loop = next == "loop";
                                if traj_draft.loop_enabled.get_untracked() != want_loop {
                                    traj_draft.edited.set(true);
                                    traj_draft.loop_enabled.set(want_loop);
                                }
                            },
                        )),
                )
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text("插值方式")
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(choice_bar_reactive(
                            move || interp_memo.get(),
                            &[("linear", "线性"), ("step", "阶梯")],
                            false,
                            true,
                            move |next| {
                                if traj_draft.interp.get_untracked() != next {
                                    traj_draft.edited.set(true);
                                    traj_draft.interp.set(next);
                                }
                            },
                        )),
                );

            let channel_layout = computed(move || {
                let m = meta_memo.get();
                (
                    m.has_vel_ff,
                    m.has_trq_ff,
                    m.target_name.clone(),
                    m.effort_ff_lbl.clone(),
                )
            });
            let channel_bar = dynamic(move || {
                let (has_vel_ff, has_trq_ff, target_name, effort_ff_lbl) = channel_layout.get();
                if !has_vel_ff && !has_trq_ff {
                    return view().into_element();
                }
                let mk_seg = |key: &'static str, title: &str| {
                    Segment::new(key, title, crate::ui::theme::tab_icon(key), false).with_dot(
                        move || meta_memo.get().trajectory["channels"][key]["enabled"] == true,
                    )
                };
                let mut items = vec![mk_seg("target", &target_name)];
                if has_vel_ff {
                    items.push(mk_seg("velocityFf", "前馈速度"));
                }
                if has_trq_ff {
                    items.push(mk_seg("torqueFf", &effort_ff_lbl));
                }
                segment_tabs(
                    move || {
                        let cur = wave_ch.get();
                        if (cur == "velocityFf" && !has_vel_ff)
                            || (cur == "torqueFf" && !has_trq_ff)
                        {
                            "target".into()
                        } else {
                            cur
                        }
                    },
                    items,
                    true,
                    true,
                    false,
                    move |next| wave_ch.set(next),
                )
            });

            let units_sig = c_body.display_units;
            let ch_layout_key = computed(move || {
                let m = meta_memo.get();
                let units = units_sig.get();
                let traj = &m.trajectory;
                let sel_ch = resolve_channel(&m, &wave_ch.get());
                let ch_cfg = &traj["channels"][&sel_ch];
                let cur_col = ch_cfg["column"].as_str().unwrap_or("").to_owned();
                let cur_unit = ch_cfg["unit"].as_str().unwrap_or("").to_owned();
                let ch_enabled = ch_cfg["enabled"] == true && !cur_col.is_empty();
                let num_cols: Vec<String> = traj["numericColumns"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let unit_opts: Vec<String> = ch_cfg["unitOptions"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(str::to_owned))
                            .collect()
                    })
                    .unwrap_or_default();
                let col_dd_label = if !m.has_vel_ff && !m.has_trq_ff {
                    format!("{}列", m.target_name)
                } else {
                    "数据列".to_owned()
                };
                let ch_native_unit = match sel_ch.as_str() {
                    "velocityFf" => "rad/s".to_owned(),
                    "torqueFf" => m.effort_unit.clone(),
                    _ => m.target_unit.clone(),
                };
                let ch_span = match sel_ch.as_str() {
                    "velocityFf" => m.vel_span,
                    "torqueFf" => m.effort_span,
                    _ => m.target_max,
                };
                let ch_bounds = match sel_ch.as_str() {
                    "velocityFf" => m.vel_bounds,
                    "torqueFf" => m.effort_bounds,
                    _ => m.target_bounds,
                };
                let capture_hint = m.capture_offset_hint(&sel_ch).map(str::to_owned);
                (
                    sel_ch,
                    (
                        cur_col,
                        cur_unit,
                        ch_enabled,
                        num_cols,
                        unit_opts,
                        col_dd_label,
                    ),
                    (
                        m.is_conn,
                        traj_running_memo.get(),
                        units,
                        ch_native_unit,
                        ch_span.to_bits(),
                        ch_bounds.map(|(lo, hi)| (lo.to_bits(), hi.to_bits())),
                        capture_hint,
                    ),
                )
            });

            let c_ch = c_body.clone();
            let channel_detail = dynamic(move || {
                let (
                    sel_ch,
                    (cur_col, cur_unit, ch_enabled, num_cols, raw_unit_opts, col_dd_label),
                    (
                        is_conn,
                        traj_running,
                        units,
                        ch_native_unit,
                        ch_span_bits,
                        ch_bounds_bits,
                        capture_hint,
                    ),
                ) = ch_layout_key.get();

                let mut col_opts = vec![json!({"value": "", "label": "不启用"})];
                for s in &num_cols {
                    col_opts.push(json!({"value": s, "label": s}));
                }
                let unit_opts: Vec<Value> = raw_unit_opts
                    .iter()
                    .map(|u| json!({"value": u, "label": u}))
                    .collect();

                let col_dd = if traj_running {
                    readonly_dropdown(&json!(cur_col), &col_opts, "选择数据列", 0.0)
                } else {
                    let c_cd = c_ch.clone();
                    let ch_cd = sel_ch.clone();
                    let cc_val = cur_col.clone();
                    dropdown_select_plain_with_commit(
                        &json!(cc_val),
                        &col_opts,
                        "选择数据列",
                        0.0,
                        false,
                        move |v| {
                            c_cd.call_rtlink(
                                "trajectory.set",
                                json!({"channel": ch_cd, "patch": {"column": v}}),
                                None,
                            );
                        },
                    )
                };

                let mut col_unit_row = view().flex().flex_row().w_full().gap_2().child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap_1()
                        .child(
                            text(col_dd_label)
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(col_dd),
                );
                if ch_enabled && unit_opts.len() > 1 {
                    let unit_dd = if traj_running {
                        readonly_dropdown(&json!(cur_unit), &unit_opts, "单位", 0.0)
                    } else {
                        let c_ud = c_ch.clone();
                        let ch_ud = sel_ch.clone();
                        let cu_val = cur_unit.clone();
                        dropdown_select_plain_with_commit(
                            &json!(cu_val),
                            &unit_opts,
                            "单位",
                            0.0,
                            false,
                            move |v| {
                                c_ud.call_rtlink(
                                    "trajectory.set",
                                    json!({"channel": ch_ud, "patch": {"unit": v}}),
                                    None,
                                );
                            },
                        )
                    };
                    col_unit_row = col_unit_row.child(
                        view()
                            .flex()
                            .flex_col()
                            .w(px(78.0))
                            .flex_shrink_0()
                            .gap_1()
                            .child(
                                text("单位")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            )
                            .child(unit_dd),
                    );
                }

                let mut detail_col = view()
                    .key(sel_ch.clone())
                    .app_class(crate::ui::theme::PAGE_ENTER_CLASS)
                    .flex()
                    .flex_col()
                    .w_full()
                    .gap_2p5()
                    .child(col_unit_row);

                if ch_enabled {
                    let ch_span = f64::from_bits(ch_span_bits);
                    let ch_bounds =
                        ch_bounds_bits.map(|(lo, hi)| (f64::from_bits(lo), f64::from_bits(hi)));
                    let (disp_unit, disp_scale) = units.convert_unit(&ch_native_unit);
                    let ch_disp_span = (ch_span * disp_scale).max(1e-3);

                    let ch_draft = traj_draft.channel(&sel_ch);
                    let sc_sig = signal(ch_draft.scale.get_untracked());
                    let sc_inter = signal(false);
                    effect(move || {
                        let next_sc = ch_draft.scale.get();
                        if !sc_inter.get_untracked()
                            && (sc_sig.get_untracked() - next_sc).abs() > 1e-9
                        {
                            sc_sig.set(next_sc);
                        }
                    });
                    let scale_box = view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(96.0))
                        .gap_1()
                        .child(
                            view().flex().flex_row().items_center().h(px(20.0)).child(
                                text("倍率")
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_SECONDARY),
                            ),
                        )
                        .child(value_slider_box_opts(
                            sc_sig,
                            sc_inter,
                            computed(|| 2.0),
                            Some(-100.0),
                            Some(100.0),
                            Some(2.0),
                            30.0,
                            false,
                            computed(|| "x".to_owned()),
                            move |n| {
                                let clamped = n.clamp(-100.0, 100.0);
                                sc_sig.set(clamped);
                                if (ch_draft.scale.get_untracked() - clamped).abs() > 1e-9 {
                                    traj_draft.edited.set(true);
                                    ch_draft.scale.set(clamped);
                                }
                            },
                        ));

                    let capture_disabled = !is_conn || capture_hint.is_none();
                    let capture_tip = if !is_conn {
                        "请先连接设备后再读取当前值".to_owned()
                    } else if let Some(what) = capture_hint.as_deref() {
                        format!("按{what}对齐轨迹起点 (点击下发指令后生效)")
                    } else {
                        "当前模式无对应实时反馈量".to_owned()
                    };
                    let c_cap = c_ch.clone();
                    let ch_cap = sel_ch.clone();
                    let capture_btn = button()
                        .test_id("trajectory-offset-capture")
                        .accessibility_label(capture_tip.clone())
                        .disabled(capture_disabled)
                        .app_class("transition duration-150 ease-out active:scale-[0.96]")
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .flex_shrink_0()
                        .h(px(20.0))
                        .px_1p5()
                        .gap_1()
                        .rounded(px(5.0))
                        .bg(pal::RAISED_BG)
                        .border_1()
                        .border_color(pal::control_border())
                        .when(!capture_disabled, |b| {
                            b.cursor(Cursor::Pointer)
                                .hover(|h| {
                                    h.bg(pal::HOVER_SURFACE).border_color(pal::BORDER_STRONG)
                                })
                                .active(|a| a.opacity(0.92))
                        })
                        .when(capture_disabled, |b| b.opacity(0.45))
                        .on_press(move || {
                            if capture_disabled {
                                return;
                            }
                            let fast = c_cap.link_fast.get_untracked();
                            let req = json!({
                                "channel": ch_cap,
                                "scale": ch_draft.scale.get_untracked(),
                                "expectedMode": fast["effectiveMode"],
                                "deviceSessionId": fast["deviceSessionId"],
                                "dryRun": true,
                            });
                            let orch = std::sync::Arc::clone(&c_cap.orch);
                            let owner = c_cap.clone();
                            c_cap.spawn_task(async move {
                                let res = nsh_core::element::blocking(move || {
                                    orch.call("rtlink", "trajectory.capture_offset", req)
                                })
                                .await;
                                match res {
                                    Ok(Ok(val)) => {
                                        if let Some(off) = val["offset"].as_f64() {
                                            traj_draft.edited.set(true);
                                            ch_draft.offset.set(off);
                                            owner.push_toast(
                                                "success",
                                                "已按当前值填入轨迹偏置",
                                                val["message"].as_str().unwrap_or(""),
                                            );
                                        }
                                    }
                                    Ok(Err(err)) => {
                                        owner.push_toast("danger", "采集轨迹偏置失败", err)
                                    }
                                    Err(err) => owner.push_toast(
                                        "danger",
                                        "采集轨迹偏置失败",
                                        err.to_string(),
                                    ),
                                }
                            });
                        })
                        .child(
                            icon_svg("target", 11.0)
                                .flex_shrink_0()
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .child(
                            text("当前值")
                                .text_size(px(11.0))
                                .whitespace_nowrap()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_SECONDARY),
                        )
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class(crate::ui::theme::TOOLTIP_CLASS)
                                .child(text(capture_tip).text_xs().text_color(pal::TEXT_PRIMARY)),
                        );

                    let off_sig = signal(ch_draft.offset.get_untracked() * disp_scale);
                    let off_inter = signal(false);
                    effect(move || {
                        let next_off = ch_draft.offset.get() * disp_scale;
                        if !off_inter.get_untracked()
                            && (off_sig.get_untracked() - next_off).abs() > 1e-9
                        {
                            off_sig.set(next_off);
                        }
                    });
                    let off_lo = ch_bounds.map(|(lo, hi)| (lo - (hi - lo)) * disp_scale);
                    let off_hi = ch_bounds.map(|(lo, hi)| (hi + (hi - lo)) * disp_scale);
                    let off_def_max = ch_bounds
                        .filter(|(lo, hi)| *lo < 0.0 && *hi > 0.0)
                        .map(|(_, hi)| (ch_span.min(hi) * disp_scale).max(1e-3));
                    let disp_u_label = disp_unit;
                    let offset_box = view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(104.0))
                        .gap_1()
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .w_full()
                                .h(px(20.0))
                                .gap_1()
                                .child(
                                    text("偏置")
                                        .text_xs()
                                        .whitespace_nowrap()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_SECONDARY),
                                )
                                .child(capture_btn),
                        )
                        .child(value_slider_box_opts(
                            off_sig,
                            off_inter,
                            computed(move || ch_disp_span),
                            off_lo,
                            off_hi,
                            off_def_max,
                            30.0,
                            false,
                            computed(move || disp_u_label.clone()),
                            move |n| {
                                off_sig.set(n);
                                let native = if disp_scale == 1.0 { n } else { n / disp_scale };
                                if (ch_draft.offset.get_untracked() - native).abs() > 1e-9 {
                                    traj_draft.edited.set(true);
                                    ch_draft.offset.set(native);
                                }
                            },
                        ));

                    detail_col = detail_col.child(
                        view()
                            .flex()
                            .flex_row()
                            .w_full()
                            .gap_2()
                            .child(scale_box)
                            .child(offset_box),
                    );
                }
                detail_col.into_element()
            });

            let id_field_key = computed(move || {
                let m = meta_memo.get();
                (
                    m.has_id,
                    m.is_conn,
                    units_sig.get(),
                    m.id_span.to_bits(),
                    m.id_bounds.map(|(lo, hi)| (lo.to_bits(), hi.to_bits())),
                )
            });
            let id_field_el = dynamic(move || {
                let (has_id, is_conn, units, span_bits, bounds_bits) = id_field_key.get();
                if !has_id {
                    return view().into_element();
                }
                let span = f64::from_bits(span_bits);
                let bounds = bounds_bits.map(|(lo, hi)| (f64::from_bits(lo), f64::from_bits(hi)));
                id_input.field("d 轴电流 (加热)", span, "A", bounds, units, 32., !is_conn)
            });

            let live_id = computed(move || {
                fast_sig.get()["rxpdoValues"]["id_target"]
                    .as_f64()
                    .filter(|v| v.is_finite())
                    .unwrap_or(0.0)
            });
            let run_state = computed(move || {
                let m = meta_memo.get();
                let traj = &m.trajectory;
                let traj_running = traj_running_memo.get();
                let any_traj_on = traj["channels"]["target"]["enabled"] == true
                    || (m.has_vel_ff && traj["channels"]["velocityFf"]["enabled"] == true)
                    || (m.has_trq_ff && traj["channels"]["torqueFf"]["enabled"] == true);
                let traj_dirty = traj_draft.is_dirty(&m);
                let id_dirty = m.has_id && (id_input.value.get() - live_id.get()).abs() > 1e-6;
                (m.is_conn, traj_running, any_traj_on, traj_dirty, id_dirty)
            });
            let c_run = c_body.clone();
            let run_row = view().flex().flex_row().w_full().child(dynamic(move || {
                let (is_conn, traj_running, any_traj_on, traj_dirty, id_dirty) = run_state.get();
                if traj_running && (traj_dirty || id_dirty) {
                    let c_apply = c_run.clone();
                    let c_stop = c_run.clone();
                    return view()
                        .flex()
                        .flex_row()
                        .w_full()
                        .gap_2()
                        .child(action_btn_flex(
                            "下发指令",
                            Some("check"),
                            BtnTone::Primary,
                            !is_conn,
                            true,
                            false,
                            move || {
                                if id_dirty {
                                    let id_a = id_input.value.get_untracked();
                                    c_apply.call_rtlink(
                                        "pdo.write",
                                        json!({
                                            "writes": {"rxpdo.id_target": id_a},
                                            "log": "设置 d 轴电流"
                                        }),
                                        None,
                                    );
                                }
                                if traj_dirty {
                                    let payload = traj_draft.to_set_json_untracked();
                                    traj_draft.edited.set(false);
                                    c_apply.call_rtlink("trajectory.set", payload, None);
                                }
                            },
                        ))
                        .child(action_btn_flex(
                            "停止下发",
                            Some("stop"),
                            BtnTone::Danger,
                            !is_conn,
                            true,
                            false,
                            move || {
                                c_stop.call_rtlink(
                                    "trajectory.toggle",
                                    json!({"running": false}),
                                    None,
                                );
                            },
                        ))
                        .into_element();
                }
                let run_disabled = !is_conn || (!traj_running && !any_traj_on);
                let c_act = c_run.clone();
                action_btn_flex(
                    if traj_running {
                        "停止下发"
                    } else {
                        "下发指令"
                    },
                    Some(if traj_running { "stop" } else { "play" }),
                    if traj_running {
                        BtnTone::Danger
                    } else {
                        BtnTone::Primary
                    },
                    run_disabled,
                    true,
                    false,
                    move || {
                        if traj_running {
                            c_act.call_rtlink("trajectory.toggle", json!({"running": false}), None);
                        } else {
                            if id_dirty {
                                let id_a = id_input.value.get_untracked();
                                c_act.call_rtlink(
                                    "pdo.write",
                                    json!({
                                        "writes": {"rxpdo.id_target": id_a},
                                        "log": "设置 d 轴电流"
                                    }),
                                    None,
                                );
                            }
                            let payload = traj_draft.to_toggle_json_untracked(true);
                            traj_draft.edited.set(false);
                            c_act.call_rtlink("trajectory.toggle", payload, None);
                        }
                    },
                )
            }));

            view()
                .flex()
                .flex_col()
                .w_full()
                .gap_2p5()
                .child(preview_card)
                .child(filter_time_section)
                .child(playback_row)
                .child(channel_bar)
                .child(channel_detail)
                .child(id_field_el)
                .child(run_row)
                .into_element()
        }))
        .into_element()
}
