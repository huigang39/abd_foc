use super::*;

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

    let selection = signal(LogSelection::None);
    let menu = signal(None::<Point<Points>>);
    let focus = element_ref();
    let panel = ctx.clone();
    let keyboard = ctx.clone();
    view()
        .element_ref(&focus)
        .focusable(true)
        .on_key_down(move |e: &KeyEvent| {
            if e.key.as_ref() == "Escape" {
                menu.set(None);
                selection.set(LogSelection::None);
            }
            if !(e.modifiers.ctrl || e.modifiers.cmd) || e.modifiers.alt || e.repeat {
                return;
            }
            if e.key.eq_ignore_ascii_case("a") {
                selection.set(LogSelection::All);
            } else if e.key.eq_ignore_ascii_case("c") {
                copy_logs(&keyboard, &logs.get_untracked(), &selection.get_untracked());
                menu.set(None);
            }
        })
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .min_h(px(0.0))
        .bg(pal::card_bg())
        .child(log_table_header())
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let items = logs.get();
                    if items.is_empty() {
                        return empty_state("logs", "暂无日志记录");
                    }
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(log_rows(items, selection, menu, focus))
                        .into_element()
                })),
        )
        .child(dynamic(move || {
            let Some(at) = menu.get() else {
                return view().into_element();
            };
            let target = panel.clone();
            let clipboard = panel.clone();
            overlay()
                .anchor_point(move || at)
                .placement(Placement::Bottom)
                .align(Align::Start)
                .margin(px(4.))
                .on_cancel(move || menu.set(None))
                .on_press_outside(move |_: &Point<Points>| menu.set(None))
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_1()
                        .w(px(116.))
                        .test_id("log-context-menu")
                        .rounded_md()
                        .bg(pal::POPOVER_BG)
                        .border_1()
                        .border_color(pal::BORDER)
                        .child(action_btn(
                            "复制",
                            Some("copy"),
                            BtnTone::Ghost,
                            false,
                            move || {
                                copy_logs(
                                    &clipboard,
                                    &logs.get_untracked(),
                                    &selection.get_untracked(),
                                );
                                menu.set(None);
                            },
                        ))
                        .child(action_btn(
                            "清空",
                            Some("trash"),
                            BtnTone::Danger,
                            false,
                            move || {
                                selection.set(LogSelection::None);
                                menu.set(None);
                                target.call_rtlink("logs.clear", json!({}), None);
                            },
                        )),
                )
                .into_element()
        }))
        .into_element()
}

fn log_snapshot(previous: &mut Rc<[Value]>, rows: &[Value]) -> Rc<[Value]> {
    if previous.as_ref() != rows {
        *previous = Rc::from(rows);
    }
    Rc::clone(previous)
}

#[derive(Clone, PartialEq)]
enum LogSelection {
    None,
    One(String),
    All,
}

fn log_line(row: &Value) -> String {
    ["date", "timestamp", "level", "source", "message"]
        .map(|k| row[k].as_str().unwrap_or_default())
        .join("\t")
}

fn selected_text(rows: &[Value], selected: &LogSelection) -> String {
    match selected {
        LogSelection::None => String::new(),
        LogSelection::One(line) => line.clone(),
        LogSelection::All => rows.iter().map(log_line).collect::<Vec<_>>().join("\r\n"),
    }
}

fn copy_logs(ctx: &StudioCtx, rows: &[Value], selected: &LogSelection) {
    let data = selected_text(rows, selected);
    if data.is_empty() {
        ctx.push_toast("warning", "请先选择日志", "");
        return;
    }
    let owner = ctx.clone();
    let count = if matches!(selected, LogSelection::All) {
        rows.len()
    } else {
        1
    };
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

fn log_level_tone(level: &str) -> &'static str {
    match level.to_ascii_lowercase().as_str() {
        "error" | "danger" => "danger",
        "warn" | "warning" => "warning",
        "success" => "success",
        _ => "info",
    }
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
        format!("{date_s} {t:6.2}s")
    } else {
        format!("{t:6.2}s")
    }
}

fn log_rows(
    logs: Rc<[Value]>,
    selection: Signal<LogSelection>,
    menu: Signal<Option<Point<Points>>>,
    focus: ElementRef,
) -> AnyElement {
    if logs.is_empty() {
        return empty_state("logs", "暂无日志记录");
    }
    let mut list = view().flex().flex_col().w_full();
    let shown_len = logs.len();
    for (idx, entry) in logs.iter().enumerate() {
        let ts_txt = format_log_timestamp(entry);
        let lvl = entry["level"].as_str().unwrap_or("info");
        let src = entry["source"].as_str().unwrap_or("-");
        let msg = entry["message"].as_str().unwrap_or("");
        let line = log_line(entry);
        let selected = line.clone();
        let context = line.clone();
        let zebra = idx % 2 == 1;
        list = list.child(
            view()
                .on_press(move |_: &PressEvent| {
                    focus.focus();
                    menu.set(None);
                    selection.set(LogSelection::One(line.clone()));
                })
                .on_context_menu(move |event: &ContextMenuEvent| {
                    focus.focus();
                    if selection.get_untracked() != LogSelection::All {
                        selection.set(LogSelection::One(context.clone()));
                    }
                    menu.set(Some(event.page_position));
                })
                .bg(move || match selection.get() {
                    LogSelection::All => pal::SUCCESS_SOFT,
                    LogSelection::One(row) if row == selected => pal::SUCCESS_SOFT,
                    _ if zebra => pal::TABLE_ZEBRA,
                    _ => AdaptiveColor::TRANSPARENT,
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
                        .child(status_badge(lvl.to_owned(), log_level_tone(lvl))),
                )
                .child(
                    view().w(px(88.0)).flex_shrink_0().child(
                        text(src.to_owned())
                            .truncate()
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_MUTED),
                    ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(140.0))
                        .child(text(msg.to_owned()).text_xs().text_color(pal::TEXT_PRIMARY)),
                ),
        );
    }
    list.into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_uses_the_clicked_row_or_the_entire_selection_in_display_order() {
        let rows = [
            json!({"date":"今天","timestamp":"15:51","level":"warn","source":"jlink","message":"中断"}),
            json!({"message":"启动 20 °C"}),
        ];
        let line = "今天\t15:51\twarn\tjlink\t中断";
        assert_eq!(
            selected_text(&rows, &LogSelection::One(log_line(&rows[0]))),
            line
        );
        assert_eq!(
            selected_text(&rows, &LogSelection::All),
            format!("{line}\r\n\t\t\t\t启动 20 °C")
        );
        assert!(selected_text(&rows, &LogSelection::None).is_empty());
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
    fn log_timestamp_combines_date_and_time_without_duplication() {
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
        assert_eq!(log_level_tone("info"), "info");
        assert_eq!(log_level_tone("warn"), "warning");
        assert_eq!(log_level_tone("error"), "danger");
        assert_eq!(log_level_tone("success"), "success");
    }
}
