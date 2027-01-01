use super::*;
use crate::ui::widgets::compact_icon_btn_stateful;

pub(super) fn render_log_table_block(ctx: &StudioCtx, block: &Value) -> AnyElement {
    let rows_path = block["rowsPath"]
        .as_str()
        .unwrap_or("$link/logs")
        .to_owned();
    let c_rows = ctx.clone();
    let previous = RefCell::new(Rc::<[Value]>::default());
    let logs = computed(move || {
        with_tracked_data(&c_rows, true, false, |dc| {
            log_snapshot(&mut previous.borrow_mut(), dc.rows(&rows_path))
        })
    });

    let level_filter = signal("all".to_owned());
    let search_query = signal(String::new());
    let filtered_logs = computed(move || {
        let all = logs.get();
        let lvl = level_filter.get();
        let q = search_query.get().trim().to_ascii_lowercase();
        if lvl == "all" && q.is_empty() {
            return all;
        }
        let filtered: Vec<Value> = all
            .iter()
            .filter(|row| {
                let r_lvl = row["level"].as_str().unwrap_or("info");
                let level_ok = match lvl.as_str() {
                    "error" => matches!(r_lvl.to_ascii_lowercase().as_str(), "error" | "danger"),
                    "warn" => matches!(
                        r_lvl.to_ascii_lowercase().as_str(),
                        "error" | "danger" | "warn" | "warning"
                    ),
                    _ => true,
                };
                if !level_ok {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                let src = row["source"].as_str().unwrap_or("");
                let src_zh = log_source_label(src);
                let msg = row["message"].as_str().unwrap_or("");
                src.to_ascii_lowercase().contains(&q)
                    || src_zh.to_ascii_lowercase().contains(&q)
                    || msg.to_ascii_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        Rc::from(filtered)
    });

    let selection = signal(LogSelection::None);
    let search_focused = signal(false);
    let panel_focused = signal(false);
    let panel_hovered = signal(false);
    let focus = element_ref();
    let hdr_focus = focus;
    let body_focus = focus;
    let copy_ctx = ctx.clone();
    let btn_copy_ctx = ctx.clone();
    let clear_ctx = ctx.clone();
    let keyboard = ctx.clone();
    {
        let prev_q = RefCell::new(String::new());
        effect(move || {
            let cur = search_query.get();
            let mut prev = prev_q.borrow_mut();
            if *prev != cur {
                *prev = cur;
                selection.set(LogSelection::None);
            }
        });
    }
    {
        let active = computed(move || panel_focused.get() || panel_hovered.get());
        let k_ctx = ctx.clone();
        effect(move || {
            if !active.get() || k_ctx.has_blocking_modal() {
                return;
            }
            on_key_with(
                "mod+a",
                KeyOptions {
                    when: nsh_core::keymap::When::NotEditing,
                    over_focused: nsh_core::keymap::OverFocused::Pointer,
                    ..Default::default()
                },
                move |_| {
                    focus.focus();
                    selection.set(LogSelection::All);
                },
            );
            let c_copy = k_ctx.clone();
            on_key_with(
                "mod+c",
                KeyOptions {
                    when: nsh_core::keymap::When::NotEditing,
                    over_focused: nsh_core::keymap::OverFocused::Pointer,
                    ..Default::default()
                },
                move |_| {
                    if selection.get_untracked() != LogSelection::None {
                        copy_logs(
                            &c_copy,
                            &filtered_logs.get_untracked(),
                            &selection.get_untracked(),
                        );
                    }
                },
            );
            on_key_with(
                "escape",
                KeyOptions {
                    when: nsh_core::keymap::When::NotEditing,
                    over_focused: nsh_core::keymap::OverFocused::Pointer,
                    ..Default::default()
                },
                move |_| {
                    selection.set(LogSelection::None);
                },
            );
        });
    }
    view()
        .element_ref(&focus)
        .focusable(true)
        .on_focus(move || panel_focused.set(true))
        .on_blur(move || panel_focused.set(false))
        .on_mouse_enter(move |_: &MouseEvent| panel_hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| panel_hovered.set(false))
        .on_key_down(move |e: &KeyEvent| {
            if e.default_prevented || search_focused.get_untracked() {
                return;
            }
            if e.key.as_ref() == "Escape" {
                selection.set(LogSelection::None);
            }
            if !(e.modifiers.ctrl || e.modifiers.cmd) || e.modifiers.alt || e.repeat {
                return;
            }
            if e.key.eq_ignore_ascii_case("a") {
                selection.set(LogSelection::All);
            } else if e.key.eq_ignore_ascii_case("c") {
                copy_logs(
                    &keyboard,
                    &filtered_logs.get_untracked(),
                    &selection.get_untracked(),
                );
            }
        })
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .min_h(px(0.0))
        .bg(pal::card_bg())
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .w_full()
                .px_3()
                .py_1p5()
                .gap_2()
                .bg(pal::card_bg())
                .border_b_1()
                .border_color(pal::BORDER)
                .child(choice_bar_reactive(
                    move || level_filter.get(),
                    &[("all", "全部"), ("warn", "警告与错误"), ("error", "仅错误")],
                    true,
                    false,
                    move |next| {
                        selection.set(LogSelection::None);
                        level_filter.set(next);
                    },
                ))
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .gap_1p5()
                        .flex_1()
                        .min_w(px(180.0))
                        .child(view().flex_1().min_w(px(96.0)).max_w(px(240.0)).child(
                            search_filter_box(
                                search_query,
                                "搜索来源或消息",
                                28.0,
                                "logs",
                                Some(search_focused),
                            ),
                        ))
                        .child(dynamic(move || {
                            let sel = selection.get();
                            let rows = filtered_logs.get();
                            let cnt = sel.count(rows.len());
                            if cnt <= 1 {
                                return view().into_element();
                            }
                            let c_cp = btn_copy_ctx.clone();
                            action_btn(
                                format!("复制 ({cnt})"),
                                Some("copy"),
                                BtnTone::Outline,
                                false,
                                move || {
                                    copy_logs(
                                        &c_cp,
                                        &filtered_logs.get_untracked(),
                                        &selection.get_untracked(),
                                    );
                                },
                            )
                        }))
                        .child(dynamic(move || {
                            let c_clr = clear_ctx.clone();
                            let empty = logs.get().is_empty();
                            compact_icon_btn_stateful(
                                "trash",
                                "清空日志",
                                false,
                                empty,
                                move || {
                                    selection.set(LogSelection::None);
                                    c_clr.call_rtlink("logs.clear", json!({}), None);
                                },
                            )
                        })),
                ),
        )
        .child(
            view()
                .w_full()
                .on_press_down(move |_: &PressEvent| hdr_focus.focus())
                .child(log_table_header()),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .on_press_down(move |_: &PressEvent| body_focus.focus())
                .child(
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(dynamic(move || {
                            let items = filtered_logs.get();
                            if items.is_empty() {
                                let msg = if logs.get().is_empty() {
                                    "暂无日志记录"
                                } else {
                                    "无匹配的日志记录"
                                };
                                return empty_state("logs", msg);
                            }
                            log_rows(items, selection, focus, &copy_ctx)
                        })),
                ),
        )
        .into_element()
}

fn log_snapshot(previous: &mut Rc<[Value]>, rows: &[Value]) -> Rc<[Value]> {
    if previous.as_ref() != rows {
        *previous = Rc::from(rows);
    }
    Rc::clone(previous)
}

#[derive(Clone, PartialEq, Eq)]
enum LogSelection {
    None,
    Range(usize, usize),
    Set(std::collections::BTreeSet<usize>),
    All,
}

impl LogSelection {
    fn contains(&self, idx: usize) -> bool {
        match self {
            Self::None => false,
            Self::Range(lo, hi) => (*lo..=*hi).contains(&idx),
            Self::Set(set) => set.contains(&idx),
            Self::All => true,
        }
    }

    fn count(&self, total: usize) -> usize {
        match self {
            Self::None => 0,
            Self::Range(lo, hi) => {
                if total == 0 || *lo >= total {
                    0
                } else {
                    (*hi).min(total - 1) - *lo + 1
                }
            }
            Self::Set(set) => set.iter().filter(|&&i| i < total).count(),
            Self::All => total,
        }
    }

    fn to_set(&self, total: usize) -> std::collections::BTreeSet<usize> {
        match self {
            Self::None => std::collections::BTreeSet::new(),
            Self::Range(lo, hi) => {
                if total == 0 || *lo >= total {
                    std::collections::BTreeSet::new()
                } else {
                    (*lo..=(*hi).min(total - 1)).collect()
                }
            }
            Self::Set(set) => set.iter().copied().filter(|&i| i < total).collect(),
            Self::All => (0..total).collect(),
        }
    }
}

fn sanitize_tsv_cell(raw: &str) -> String {
    if raw.contains(['\t', '\r', '\n']) {
        raw.split(['\t', '\r', '\n'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    } else {
        raw.to_owned()
    }
}

fn log_line(row: &Value) -> String {
    let ts = sanitize_tsv_cell(format_log_timestamp(row).trim());
    let lvl = log_level_label(row["level"].as_str().unwrap_or("info"));
    let src = sanitize_tsv_cell(log_source_label(row["source"].as_str().unwrap_or("-")));
    let msg = sanitize_tsv_cell(row["message"].as_str().unwrap_or_default());
    [ts.as_str(), lvl, src.as_str(), msg.as_str()].join("\t")
}

fn selected_text(rows: &[Value], selected: &LogSelection) -> (usize, String) {
    let mut lines = Vec::new();
    for (idx, row) in rows.iter().enumerate() {
        if selected.contains(idx) {
            lines.push(log_line(row));
        }
    }
    (lines.len(), lines.join("\r\n"))
}

fn copy_logs(ctx: &StudioCtx, rows: &[Value], selected: &LogSelection) {
    let (count, data) = selected_text(rows, selected);
    if count == 0 || data.is_empty() {
        ctx.push_toast("warning", "请先选择日志", "");
        return;
    }
    let owner = ctx.clone();
    ctx.spawn_task(async move {
        use nsh_core::element::ClipboardWrite;
        for attempt in 0..3 {
            if attempt != 0 {
                nsh_core::element::timer(Duration::from_millis(60)).await;
            }
            match set_clipboard_text(data.clone()).await {
                ClipboardWrite::Failed => continue,
                ClipboardWrite::Written => {
                    owner.push_toast("success", format!("已复制 {count} 条日志"), "")
                }
                ClipboardWrite::Requested => owner.push_toast("info", "已请求复制日志", ""),
            }
            return;
        }
        owner.push_toast("warning", "复制失败", "无法写入剪贴板, 请重试");
    });
}

fn log_header_cell(label: &str, width: f32, flex_grow: bool) -> AnyElement {
    view()
        .when(flex_grow, |v| v.flex_1().min_w(px(width)))
        .when(!flex_grow, |v| v.w(px(width)).flex_shrink_0())
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .into_element()
}

fn log_table_header() -> AnyElement {
    view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .w_full()
        .px_3()
        .py_1p5()
        .bg(pal::card_subtle())
        .border_b_1()
        .border_color(pal::BORDER)
        .gap_2()
        .child(log_header_cell("时间", 166.0, false))
        .child(
            view()
                .w(px(68.0))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .child(
                    text("级别")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_MUTED),
                ),
        )
        .child(log_header_cell("来源", 88.0, false))
        .child(log_header_cell("消息内容", 140.0, true))
        .into_element()
}

pub fn log_level_tone(level: &str) -> &'static str {
    match level.to_ascii_lowercase().as_str() {
        "error" | "danger" => "danger",
        "warn" | "warning" => "warning",
        "success" => "success",
        _ => "info",
    }
}

pub fn log_level_label(level: &str) -> &'static str {
    match level.to_ascii_lowercase().as_str() {
        "error" | "danger" => "错误",
        "warn" | "warning" => "警告",
        "success" => "成功",
        _ => "信息",
    }
}

pub fn log_source_label(src: &str) -> &str {
    match src.trim() {
        "" => "-",
        "rtlink" => "通信服务",
        "rtcode" => "代码生成",
        "rtscope" => "示波器",
        "connect" => "连接",
        "device" => "设备",
        "control" => "运动控制",
        "waveform" => "波形发生",
        "gravity" => "重力辨识",
        "sysid" => "系统辨识",
        "calibration" | "workflow" => "校准流程",
        "sdo" => "参数",
        "pdo" => "过程数据",
        "flash" | "update" => "固件烧录",
        "backup" => "备份",
        "sound" | "audio" | "acoustic" | "band" => "音效",
        "drive" => "驱动器",
        "debugger" => "调试器",
        "ethernet" => "以太网",
        "can" => "CAN",
        "serial" => "串口",
        other => other,
    }
}

fn log_message_summary(msg: &str) -> &str {
    msg.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
}

fn format_log_timestamp(entry: &Value) -> String {
    let date_s = entry["date"].as_str().unwrap_or("").trim();
    let ts_s = entry["timestamp"].as_str().unwrap_or("").trim();
    if !ts_s.is_empty() {
        if !date_s.is_empty() && !ts_s.starts_with(date_s) {
            return format!("{date_s} {ts_s}");
        }
        return ts_s.to_owned();
    }
    let t = entry["timeS"].as_f64().unwrap_or(0.0);
    if !date_s.is_empty() {
        format!("{date_s} {t:6.2} s")
    } else {
        format!("{t:6.2} s")
    }
}

fn row_index_at_y(spans: &[(f32, f32)], y: f32) -> Option<usize> {
    if spans.is_empty() {
        return None;
    }
    if y <= spans[0].0 {
        return Some(0);
    }
    for (i, &(top, bot)) in spans.iter().enumerate() {
        if y >= top && y <= bot {
            return Some(i);
        }
    }
    if y >= spans[spans.len() - 1].1 {
        return Some(spans.len() - 1);
    }
    spans
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = ((a.0 + a.1) * 0.5 - y).abs();
            let db = ((b.0 + b.1) * 0.5 - y).abs();
            da.total_cmp(&db)
        })
        .map(|(i, _)| i)
}

fn log_rows(
    logs: Rc<[Value]>,
    selection: Signal<LogSelection>,
    focus: ElementRef,
    ctx: &StudioCtx,
) -> AnyElement {
    if logs.is_empty() {
        return empty_state("logs", "暂无日志记录");
    }
    let shown_len = logs.len();
    let last_click: Rc<RefCell<Option<(usize, Instant)>>> = Rc::new(RefCell::new(None));
    let anchor_row: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));
    let drag_anchor: Rc<std::cell::Cell<Option<usize>>> = Rc::new(std::cell::Cell::new(None));
    let dragged_multi: Rc<std::cell::Cell<bool>> = Rc::new(std::cell::Cell::new(false));
    let row_spans: Rc<RefCell<Vec<(f32, f32)>>> =
        Rc::new(RefCell::new(vec![(0.0, 0.0); shown_len]));

    let da_list_mv = Rc::clone(&drag_anchor);
    let dm_list_mv = Rc::clone(&dragged_multi);
    let rs_list_mv = Rc::clone(&row_spans);
    let da_list_up = Rc::clone(&drag_anchor);

    let mut list = view()
        .flex()
        .flex_col()
        .w_full()
        .on_mouse_move(move |e: &MouseEvent| {
            if e.pressed_button == Some(MouseButton::Left) {
                if let Some(anc) = da_list_mv.get()
                    && let Some(hit) = row_index_at_y(&rs_list_mv.borrow(), e.position.y.0)
                {
                    if hit != anc {
                        dm_list_mv.set(true);
                    }
                    let next = LogSelection::Range(anc.min(hit), anc.max(hit));
                    if selection.get_untracked() != next {
                        selection.set(next);
                    }
                }
            } else if da_list_mv.get().is_some() {
                da_list_mv.set(None);
            }
        })
        .on_mouse_up(move |_: &MouseEvent| {
            da_list_up.set(None);
        });

    for (idx, entry) in logs.iter().enumerate() {
        let ts_txt = format_log_timestamp(entry);
        let lvl = entry["level"].as_str().unwrap_or("info");
        let src = entry["source"].as_str().unwrap_or("-");
        let msg = entry["message"].as_str().unwrap_or("");
        let msg_summary = log_message_summary(msg);
        let zebra = idx % 2 == 1;

        let click_track = Rc::clone(&last_click);
        let anc_down = Rc::clone(&anchor_row);
        let da_down = Rc::clone(&drag_anchor);
        let dm_down = Rc::clone(&dragged_multi);
        let da_enter = Rc::clone(&drag_anchor);
        let dm_enter = Rc::clone(&dragged_multi);
        let da_move = Rc::clone(&drag_anchor);
        let dm_move = Rc::clone(&dragged_multi);
        let da_press = Rc::clone(&drag_anchor);
        let dm_press = Rc::clone(&dragged_multi);
        let da_up = Rc::clone(&drag_anchor);
        let rs_lay = Rc::clone(&row_spans);
        let row_ctx = ctx.clone();
        let rows_for_copy = Rc::clone(&logs);

        list = list.child(
            view()
                .cursor(Cursor::Pointer)
                .on_layout(
                    move |b: &nsh_core::geometry::Bounds<nsh_core::geometry::Points>| {
                        if let Some(slot) = rs_lay.borrow_mut().get_mut(idx) {
                            *slot = (b.origin.y.0, b.origin.y.0 + b.size.height.0);
                        }
                    },
                )
                .on_press_down(move |e: &PressEvent| {
                    focus.focus();
                    dm_down.set(false);
                    if e.modifiers.shift {
                        da_down.set(None);
                        let anc = anc_down
                            .get()
                            .unwrap_or(idx)
                            .min(shown_len.saturating_sub(1));
                        selection.set(LogSelection::Range(anc.min(idx), anc.max(idx)));
                    } else if e.modifiers.ctrl || e.modifiers.cmd {
                        da_down.set(None);
                        let mut set = selection.get_untracked().to_set(shown_len);
                        if !set.remove(&idx) {
                            set.insert(idx);
                        }
                        anc_down.set(Some(idx));
                        if set.is_empty() {
                            selection.set(LogSelection::None);
                        } else {
                            selection.set(LogSelection::Set(set));
                        }
                    } else {
                        anc_down.set(Some(idx));
                        da_down.set(Some(idx));
                        selection.set(LogSelection::Range(idx, idx));
                    }
                })
                .on_mouse_enter(move |e: &MouseEvent| {
                    if e.pressed_button == Some(MouseButton::Left)
                        && let Some(anc) = da_enter.get()
                    {
                        if anc != idx {
                            dm_enter.set(true);
                        }
                        let next = LogSelection::Range(anc.min(idx), anc.max(idx));
                        if selection.get_untracked() != next {
                            selection.set(next);
                        }
                    }
                })
                .on_mouse_move(move |e: &MouseEvent| {
                    if e.pressed_button == Some(MouseButton::Left) {
                        if let Some(anc) = da_move.get() {
                            if anc != idx {
                                dm_move.set(true);
                            }
                            let next = LogSelection::Range(anc.min(idx), anc.max(idx));
                            if selection.get_untracked() != next {
                                selection.set(next);
                            }
                        }
                    } else if da_move.get().is_some() {
                        da_move.set(None);
                    }
                })
                .on_mouse_up(move |_: &MouseEvent| {
                    da_up.set(None);
                })
                .on_press(move |e: &PressEvent| {
                    da_press.set(None);
                    if dm_press.replace(false) {
                        *click_track.borrow_mut() = None;
                        return;
                    }
                    if e.modifiers.shift || e.modifiers.ctrl || e.modifiers.cmd {
                        *click_track.borrow_mut() = None;
                        return;
                    }
                    let now = Instant::now();
                    let double = {
                        let prev = click_track.borrow();
                        let same_row = prev.as_ref().is_none_or(|(i, _)| *i == idx);
                        (e.clicks >= 2 && same_row)
                            || prev.as_ref().is_some_and(|(i, at)| {
                                *i == idx && now.duration_since(*at) <= Duration::from_millis(400)
                            })
                    };
                    if double {
                        *click_track.borrow_mut() = None;
                        copy_logs(&row_ctx, &rows_for_copy, &LogSelection::Range(idx, idx));
                    } else {
                        *click_track.borrow_mut() = Some((idx, now));
                    }
                })
                .bg(move || {
                    if selection.get().contains(idx) {
                        pal::SUCCESS_SOFT
                    } else if zebra {
                        pal::TABLE_ZEBRA
                    } else {
                        AdaptiveColor::TRANSPARENT
                    }
                })
                .hover(move |h| {
                    h.bg(move || {
                        if selection.get().contains(idx) {
                            pal::SUCCESS_SOFT
                        } else {
                            pal::HOVER_WHISPER
                        }
                    })
                })
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .gap_2()
                .px_3()
                .py_1p5()
                .when(idx + 1 < shown_len, |v| {
                    v.border_b_1().border_color(pal::BORDER)
                })
                .child(
                    view().w(px(166.0)).flex_shrink_0().child(
                        text(ts_txt)
                            .whitespace_nowrap()
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_SECONDARY),
                    ),
                )
                .child(
                    view()
                        .w(px(68.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .child(status_badge(
                            log_level_label(lvl).to_owned(),
                            log_level_tone(lvl),
                        )),
                )
                .child(
                    view().w(px(88.0)).flex_shrink_0().child(
                        text(log_source_label(src).to_owned())
                            .truncate()
                            .text_xs()
                            .text_color(pal::TEXT_MUTED),
                    ),
                )
                .child(
                    view().flex_1().min_w(px(140.0)).child(
                        text(msg_summary.to_owned())
                            .text_xs()
                            .text_color(pal::TEXT_PRIMARY),
                    ),
                ),
        );
    }
    list.into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_uses_single_row_drag_range_disjoint_set_or_all_in_display_order() {
        let rows = [
            json!({"date":"2026-12-29","timestamp":"15:06:55.938","level":"info","source":"control","message":"已启动波形激励."}),
            json!({"date":"今天","timestamp":"15:51","level":"warn","source":"debugger","message":"中断"}),
            json!({"message":"启动 20 °C"}),
            json!({"timeS":12.5,"level":"info","source":"sdo","message":"完成"}),
        ];
        let line0 = "2026-12-29 15:06:55.938\t信息\t运动控制\t已启动波形激励.";
        let line1 = "今天 15:51\t警告\t调试器\t中断";
        let line2 = "0.00 s\t信息\t-\t启动 20 °C";
        let line3 = "12.50 s\t信息\t参数\t完成";
        assert_eq!(
            selected_text(&rows, &LogSelection::Range(0, 0)),
            (1, line0.to_owned())
        );
        assert_eq!(
            selected_text(&rows, &LogSelection::Range(0, 1)),
            (2, format!("{line0}\r\n{line1}"))
        );
        let set = std::collections::BTreeSet::from([1usize, 3usize]);
        assert_eq!(
            selected_text(&rows, &LogSelection::Set(set)),
            (2, format!("{line1}\r\n{line3}"))
        );
        assert_eq!(
            selected_text(&rows, &LogSelection::All),
            (4, format!("{line0}\r\n{line1}\r\n{line2}\r\n{line3}"))
        );
        assert_eq!(
            selected_text(&rows, &LogSelection::None),
            (0, String::new())
        );
        assert_eq!(
            log_line(
                &json!({"timeS":1.25,"level":"error","source":"sdo","message":"第一行\n\n详细原因"})
            ),
            "1.25 s\t错误\t参数\t第一行 详细原因"
        );
        assert_eq!(row_index_at_y(&[(0.0, 28.0), (28.0, 56.0)], -5.0), Some(0));
        assert_eq!(row_index_at_y(&[(0.0, 28.0), (28.0, 56.0)], 42.0), Some(1));
        assert_eq!(row_index_at_y(&[(0.0, 28.0), (28.0, 56.0)], 99.0), Some(1));
    }

    #[test]
    fn log_history_reuses_unchanged_rows_and_detects_edits_and_clear() {
        let mut previous = Rc::default();
        let mut input = [json!({"message":"first"}), json!({"message":"last"})];
        let first = log_snapshot(&mut previous, &input);
        assert!(Rc::ptr_eq(
            &first,
            &log_snapshot(&mut previous, &input.clone())
        ));
        input[1]["message"] = json!("replacement");
        let updated = log_snapshot(&mut previous, &input);
        assert_eq!(first[1]["message"], "last");
        assert_eq!(updated[1]["message"], "replacement");
        assert!(log_snapshot(&mut previous, &[]).is_empty());
    }

    #[test]
    fn log_timestamp_and_localization_follow_unified_style() {
        assert_eq!(
            format_log_timestamp(&json!({"date": "2026-12-21", "timestamp": "22:01:41.015"})),
            "2026-12-21 22:01:41.015"
        );
        assert_eq!(
            format_log_timestamp(
                &json!({"date": "2026-12-21", "timestamp": "2026-12-21 22:01:41"})
            ),
            "2026-12-21 22:01:41"
        );
        assert_eq!(format_log_timestamp(&json!({"timeS": 12.5})), " 12.50 s");
        assert_eq!(log_level_tone("info"), "info");
        assert_eq!(log_level_tone("warn"), "warning");
        assert_eq!(log_level_tone("error"), "danger");
        assert_eq!(log_level_tone("success"), "success");
        assert_eq!(log_level_label("warn"), "警告");
        assert_eq!(log_source_label("rtlink"), "通信服务");
    }
}
