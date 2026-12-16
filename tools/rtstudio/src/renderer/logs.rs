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

    view()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .bg(pal::APP_BG)
        .child(
            scroll()
                .flex_1()
                .w_full()
                .child(dynamic(move || log_rows(&logs.get()))),
        )
        .into_element()
}

// The device sends the same log history on each fast telemetry tick.
// Keep one snapshot to avoid rebuilding text widgets for unrelated updates.
fn log_snapshot(previous: &mut Rc<[Value]>, rows: &[Value]) -> Rc<[Value]> {
    if previous.as_ref() != rows {
        *previous = Rc::from(rows);
    }
    Rc::clone(previous)
}

fn log_rows(logs: &[Value]) -> AnyElement {
    let mut list = view().flex().flex_col().w_full();
    let mut last_date = "";
    for entry in logs {
        let date_s = entry["date"].as_str().unwrap_or("").trim();
        if !date_s.is_empty() && date_s != last_date {
            last_date = date_s;
            list = list.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_1()
                    .bg(pal::CARD_SUBTLE)
                    .border_b_1()
                    .border_color(pal::BORDER)
                    .child(
                        text(last_date.to_owned())
                            .text_size(px(11.0))
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_FAINT),
                    )
                    .child(view().flex_1().h(px(1.0)).bg(pal::BORDER)),
            );
        }
        let ts_txt = entry["timestamp"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                let t = entry["timeS"].as_f64().unwrap_or(0.0);
                format!("{t:6.2}s")
            });
        let lvl = entry["level"].as_str().unwrap_or("info");
        let src = entry["source"].as_str().unwrap_or("-");
        let msg = entry["message"].as_str().unwrap_or("");
        let lvl_c = match lvl {
            "warn" => pal::WARNING,
            "error" | "danger" => pal::DANGER,
            _ => pal::TEXT_FAINT,
        };
        list = list.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .gap_2p5()
                .px_3()
                .py_1()
                .border_b_1()
                .border_color(pal::BORDER)
                .child(
                    text(ts_txt)
                        .w(px(86.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_FAINT),
                )
                .child(
                    text(src.to_owned())
                        .w(px(72.0))
                        .flex_shrink_0()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(lvl_c),
                )
                .child(
                    text(msg.to_owned())
                        .flex_1()
                        .text_xs()
                        .text_color(pal::TEXT_PRIMARY),
                ),
        );
    }
    list.into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
