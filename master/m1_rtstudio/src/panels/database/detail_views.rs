use super::{
    DatabaseState,
    store::{
        BackupRecord, CAPTURES_DIR, CalibrationRow, CaptureMediaKind, CaptureRecord, DbFileInfo,
        EventRow, SavedTestReport, ScopeLayoutRow, ScopeSessionRow, SessionRow, TestReportItem,
        distinct_report_groups, format_bytes, format_compact_count, snapshot_to_sdo_rows,
    },
};
use crate::ui::{
    renderer::render_sdo_snapshot_table,
    shell::capture,
    state::StudioCtx,
    theme::{icon_svg, pal},
    widgets::{
        BtnTone, action_btn, choice_bar_reactive, compact_btn, dropdown_select, empty_state,
        search_filter_box, section_card, status_badge,
    },
};
use nsh_base::button;
use nsh_core::{
    ResizeMode,
    element::{image, scroll},
    prelude::*,
};
use serde_json::{Value, json};
use std::{path::Path, rc::Rc};

fn static_section_card_fill(
    title: impl Into<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
) -> AnyElement {
    let label = title.into();
    let title_memo = computed(move || label.clone());
    reactive_section_card_fill(title_memo, header_right, body)
}

fn reactive_section_card_fill(
    title: Memo<String>,
    header_right: Option<AnyElement>,
    body: AnyElement,
) -> AnyElement {
    let mut hdr = view()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .flex_shrink_0()
        .gap_3()
        .px_3p5()
        .py_2()
        .bg(pal::card_bg())
        .border_b_1()
        .border_color(pal::BORDER)
        .child(dynamic(move || {
            text(title.get())
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_PRIMARY)
                .into_element()
        }));
    if let Some(r) = header_right {
        hdr = hdr.child(r);
    }
    let body_wrap = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .p_3()
        .gap_2p5()
        .overflow_hidden()
        .child(body);
    view()
        .app_class("shadow-2xs transition duration-150 ease-out")
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .rounded(px(12.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::control_border())
        .overflow_hidden()
        .child(hdr)
        .child(body_wrap)
        .into_element()
}

fn render_tests_section(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let content_memo = computed(move || {
        state.detail.get().map(|d| {
            Rc::new((
                d.model_name.clone(),
                d.dir.clone(),
                d.sn.clone(),
                d.test_reports.clone(),
                d.backups.clone(),
            ))
        })
    });
    let c_body = ctx.clone();

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .child(dynamic(move || {
            let Some(data) = content_memo.get() else {
                return empty_state("clipboard-check", "该编号暂无已保存的测试报告");
            };
            let (model_name, dir, sn, test_reports, backups) = data.as_ref();
            let current_project = c_body.code_state.get_untracked()["projectName"]
                .as_str()
                .unwrap_or("")
                .to_owned();
            let is_active_model = current_project == *model_name;
            let c_imp = c_body.clone();
            let m_imp = model_name.clone();
            let d_imp = dir.clone();
            let s_imp = sn.clone();
            let c_save = c_body.clone();
            let m_save = model_name.clone();
            let d_save = dir.clone();
            let s_save = sn.clone();

            let mut body = view()
                .flex()
                .flex_col()
                .flex_1()
                .size_full()
                .min_h(px(0.0))
                .gap_3()
                .overflow_hidden()
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .overflow_hidden()
                        .child(render_reports_card(
                            &c_body,
                            state,
                            model_name.clone(),
                            dir.clone(),
                            sn.clone(),
                            test_reports.clone(),
                            is_active_model,
                            move || {
                                state.import_report_dialog(
                                    &c_imp,
                                    m_imp.clone(),
                                    d_imp.clone(),
                                    s_imp.clone(),
                                );
                            },
                            move || {
                                state.save_live_test_to_unit(
                                    &c_save,
                                    m_save.clone(),
                                    d_save.clone(),
                                    s_save.clone(),
                                );
                            },
                        )),
                );
            if !backups.is_empty() {
                body = body.child(
                    view()
                        .flex_shrink_0()
                        .w_full()
                        .child(render_backups_card(backups)),
                );
            }
            body.into_element()
        }))
        .into_element()
}

#[allow(clippy::too_many_arguments)]
fn render_reports_card(
    _ctx: &StudioCtx,
    state: DatabaseState,
    model_name: String,
    unit_dir: std::path::PathBuf,
    sn: String,
    test_reports: Vec<SavedTestReport>,
    is_active_model: bool,
    on_import: impl Fn() + 'static,
    on_save_live: impl Fn() + 'static,
) -> AnyElement {
    let reports = Rc::new(test_reports);
    let reports_del = Rc::clone(&reports);
    let has_reports = !reports.is_empty();
    let header_right = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .when(is_active_model, |r| {
            r.child(action_btn(
                "保存当前测试页结果",
                Some("save"),
                BtnTone::Subtle,
                false,
                on_save_live,
            ))
        })
        .child(action_btn(
            "导入报告 JSON",
            Some("upload"),
            BtnTone::Outline,
            false,
            on_import,
        ))
        .when(has_reports, |r| {
            r.child(action_btn(
                "删除报告",
                Some("trash"),
                BtnTone::Danger,
                false,
                move || {
                    if reports_del.is_empty() {
                        return;
                    }
                    let idx = state
                        .selected_report_idx
                        .get_untracked()
                        .min(reports_del.len().saturating_sub(1));
                    let rep = &reports_del[idx];
                    state.request_delete_test_report(
                        model_name.clone(),
                        sn.clone(),
                        unit_dir.clone(),
                        rep.path.clone(),
                        rep.file_name.clone(),
                    );
                },
            ))
        })
        .into_element();

    let body = if reports.is_empty() {
        empty_state("clipboard-check", "该编号暂无已保存的测试报告")
    } else {
        let reports_sel = Rc::clone(&reports);
        let reports_view = Rc::clone(&reports);
        view()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_h(px(0.0))
            .gap_3()
            .overflow_hidden()
            .when(reports.len() > 1, |col| {
                col.child(view().flex_shrink_0().w_full().child(dynamic(move || {
                    let cur = state.selected_report_idx.get();
                    let mut strip = view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_1p5()
                        .w_full();
                    for (idx, rep) in reports_sel.iter().enumerate() {
                        let lbl = if !rep.suite_label.is_empty() {
                            format!(
                                "{} · {} · {}",
                                rep.formatted_time,
                                rep.suite_label,
                                verdict_label(&rep.verdict)
                            )
                        } else {
                            format!("{} · {}", rep.formatted_time, verdict_label(&rep.verdict))
                        };
                        strip = strip.child(compact_btn(lbl, cur == idx, move || {
                            state.selected_report_idx.set(idx);
                        }));
                    }
                    strip.into_element()
                })))
            })
            .child(
                view()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .w_full()
                    .min_h(px(0.0))
                    .overflow_hidden()
                    .child(dynamic(move || {
                        let idx = state
                            .selected_report_idx
                            .get()
                            .min(reports_view.len().saturating_sub(1));
                        render_single_report(state, &reports_view[idx])
                    })),
            )
            .into_element()
    };

    static_section_card_fill("测试报告", Some(header_right), body)
}

fn render_single_report(state: DatabaseState, report: &SavedTestReport) -> AnyElement {
    let groups = distinct_report_groups(report);
    let meta = format!(
        "文件: {} · 时间: {} · MCU: {} · 传输: {}",
        report.file_name,
        report.formatted_time,
        if report.mcu.is_empty() {
            "—"
        } else {
            &report.mcu
        },
        if report.transport.is_empty() {
            "—"
        } else {
            &report.transport
        }
    );
    let items_rc = Rc::new(report.items.clone());
    let rows_body = dynamic(move || {
        let filter_val = state.test_status_filter.get();
        let filtered: Vec<&TestReportItem> = items_rc
            .iter()
            .filter(|it| filter_val == "all" || it.status == filter_val)
            .collect();
        let mut rows_col = view().flex().flex_col().w_full();

        if filtered.is_empty() {
            return empty_state("clipboard-check", "当前筛选状态下无测试项");
        }
        for (row_idx, item) in filtered.iter().enumerate() {
            let detail_text = if !item.detail.is_empty() && !item.metrics_summary.is_empty() {
                format!("{} ({})", item.detail, item.metrics_summary)
            } else if !item.detail.is_empty() {
                item.detail.clone()
            } else if !item.metrics_summary.is_empty() {
                item.metrics_summary.clone()
            } else {
                "-".into()
            };
            let dur = if item.seconds > 0.0 {
                format!("{:.2} s", item.seconds)
            } else {
                "-".into()
            };
            let title_sub = if item.optional {
                format!("{} · 选测", mode_label(&item.mode))
            } else {
                mode_label(&item.mode).to_owned()
            };
            let grp_label = group_label(&item.group).to_owned();

            rows_col = rows_col.child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .w_full()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .when(row_idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
                    .when(row_idx + 1 < filtered.len(), |v| {
                        v.border_b_1().border_color(pal::BORDER)
                    })
                    .child(
                        view()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(160.0))
                            .gap_0p5()
                            .child(
                                text(item.title.clone())
                                    .text_xs()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(pal::TEXT_PRIMARY),
                            )
                            .child(
                                text(format!("{} · {title_sub}", item.id))
                                    .text_xs()
                                    .text_color(pal::TEXT_FAINT),
                            ),
                    )
                    .child(
                        view()
                            .w(px(84.0))
                            .flex_shrink_0()
                            .child(text(grp_label).text_xs().text_color(pal::TEXT_SECONDARY)),
                    )
                    .child(
                        view()
                            .w(px(78.0))
                            .flex_shrink_0()
                            .flex()
                            .items_start()
                            .child(status_badge(
                                case_status_label(&item.status),
                                case_status_tone(&item.status),
                            )),
                    )
                    .child(
                        view().w(px(64.0)).flex_shrink_0().child(
                            text(dur)
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(pal::TEXT_MUTED),
                        ),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(180.0))
                            .child(text(detail_text).text_xs().text_color(pal::TEXT_SECONDARY)),
                    )
                    .child({
                        let mut note_col = view()
                            .flex()
                            .flex_col()
                            .w(px(160.0))
                            .flex_shrink_0()
                            .gap_1();
                        if !item.note.trim().is_empty() {
                            note_col = note_col.child(
                                text(item.note.trim().to_owned())
                                    .text_xs()
                                    .text_color(pal::TEXT_MUTED),
                            );
                        }
                        if !item.attachments.is_empty() {
                            let mut chips = view().flex().flex_row().flex_wrap().gap_1();
                            for att in &item.attachments {
                                let p = att.path.clone();
                                let name = att.file_name.clone();
                                let kind = att.kind.clone();
                                let ic = match kind.as_str() {
                                    "image" => "image",
                                    "video" => "video",
                                    _ => "file-text",
                                };
                                chips = chips.child(
                                    button()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .max_w(px(156.0))
                                        .px_1p5()
                                        .py_0p5()
                                        .gap_1()
                                        .rounded(px(5.0))
                                        .bg(pal::card_subtle())
                                        .border_1()
                                        .border_color(pal::BORDER)
                                        .cursor(Cursor::Pointer)
                                        .hover(|h| h.bg(pal::HOVER_SURFACE))
                                        .on_press(move || {
                                            if kind == "image" {
                                                super::image_viewer::open_image_preview_window(
                                                    p.clone(),
                                                    name.clone(),
                                                );
                                            } else {
                                                capture::open_file(&p);
                                            }
                                        })
                                        .child(
                                            icon_svg(ic, 11.0)
                                                .text_color(pal::brand_ink())
                                                .flex_shrink_0(),
                                        )
                                        .child(
                                            text(att.file_name.clone())
                                                .flex_shrink(1.0)
                                                .min_w(px(0.0))
                                                .truncate()
                                                .text_size(px(11.0))
                                                .text_color(pal::TEXT_PRIMARY),
                                        ),
                                );
                            }
                            note_col = note_col.child(chips);
                        }
                        if item.note.trim().is_empty() && item.attachments.is_empty() {
                            note_col =
                                note_col.child(text("—").text_xs().text_color(pal::TEXT_MUTED));
                        }
                        note_col
                    }),
            );
        }
        scroll()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .child(rows_col)
            .into_element()
    });

    let table = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(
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
                .child(header_cell("测试项", 200.0, true))
                .child(header_cell("分组", 84.0, false))
                .child(header_cell("状态", 78.0, false))
                .child(header_cell("耗时", 64.0, false))
                .child(header_cell("实测结果与指标", 240.0, true))
                .child(header_cell("备注", 160.0, false)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(rows_body),
        );

    let _ = groups;
    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .gap_2p5()
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .child(status_badge(
                            verdict_label(&report.verdict),
                            verdict_tone(&report.verdict),
                        ))
                        .when(!report.suite_label.is_empty(), |r| {
                            r.child(status_badge(report.suite_label.clone(), "info"))
                        })
                        .child(
                            text(format!(
                                "共 {} 项 · 通过 {} · 失败 {} · 跳过 {} · 待测 {}",
                                report.total,
                                report.passed,
                                report.failed,
                                report.skipped,
                                report.pending
                            ))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(text(meta).text_xs().text_color(pal::TEXT_MUTED)),
                )
                .child(choice_bar_reactive(
                    move || state.test_status_filter.get(),
                    &[
                        ("all", "全部"),
                        ("pass", "通过"),
                        ("fail", "失败"),
                        ("skip", "跳过"),
                        ("pending", "待测"),
                    ],
                    true,
                    false,
                    move |v| state.test_status_filter.set(v),
                )),
        )
        .child(table)
        .into_element()
}

fn render_calibration_runs_card(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let title = computed(move || {
        let total = state
            .detail
            .get()
            .map(|d| d.total_calibrations)
            .unwrap_or(0);
        format!("校准数据 ({total})")
    });
    let cal_memo = computed(move || {
        state.detail.get().map(|d| {
            Rc::new((
                d.calibrations.clone(),
                d.records_db_path.clone(),
                d.dir.clone(),
                d.sn.clone(),
            ))
        })
    });
    let c_tbl = ctx.clone();
    let table = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(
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
                .child(header_cell("记录时间", 150.0, false))
                .child(header_cell("校准项目", 160.0, false))
                .child(header_cell("采样点数", 90.0, false))
                .child(header_cell("曲线通道 / 辨识结果", 220.0, true))
                .child(header_cell("操作", 180.0, false)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let Some(data) = cal_memo.get() else {
                        return empty_state("target", "暂无校准数据");
                    };
                    let (rows, db_path, dir, sn) = data.as_ref();
                    if rows.is_empty() {
                        empty_state("target", "暂无校准数据")
                    } else {
                        scroll()
                            .flex_1()
                            .w_full()
                            .min_h(px(0.0))
                            .child(render_calibration_rows(
                                &c_tbl, state, rows, db_path, dir, sn,
                            ))
                            .into_element()
                    }
                })),
        );
    reactive_section_card_fill(title, None, table.into_element())
}

fn render_calibration_rows(
    ctx: &StudioCtx,
    state: DatabaseState,
    rows: &[CalibrationRow],
    db_path: &Path,
    dir: &Path,
    sn: &str,
) -> AnyElement {
    let mut table = view().flex().flex_col().w_full();

    for (idx, row) in rows.iter().enumerate() {
        let variant_suffix = row
            .variant
            .as_deref()
            .filter(|v| !v.is_empty())
            .map(|v| format!(" ({v})"))
            .unwrap_or_default();
        let summary = if let Some(fric) = &row.friction_summary {
            fric.clone()
        } else if !row.columns.is_empty() {
            row.columns.join(" · ")
        } else {
            format!("行区间 {}..{}", row.first_row, row.end_row)
        };
        let has_samples = row.samples > 1;
        let c_plot = ctx.clone();
        let db_plot = db_path.to_path_buf();
        let sn_plot = sn.to_owned();
        let c_exp = ctx.clone();
        let db_exp = db_path.to_path_buf();
        let dir_exp = dir.to_path_buf();
        let cal_id = row.id;

        table = table.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .w_full()
                .px_3()
                .py_2()
                .gap_2()
                .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
                .when(idx + 1 < rows.len(), |v| {
                    v.border_b_1().border_color(pal::BORDER)
                })
                .child(
                    view().w(px(150.0)).flex_shrink_0().child(
                        text(row.recorded_at.clone())
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_SECONDARY),
                    ),
                )
                .child(
                    view()
                        .w(px(160.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            text(format!("{}{variant_suffix}", row.title))
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(format!("ID {} · 会话 {}", row.id, row.session_id))
                                .text_xs()
                                .text_color(pal::TEXT_FAINT),
                        ),
                )
                .child(
                    view().w(px(90.0)).flex_shrink_0().child(
                        text(format!(
                            "{} 点",
                            format_compact_count(row.samples.max(0) as u64)
                        ))
                        .app_class("tabular-nums")
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_PRIMARY),
                    ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(160.0))
                        .child(text(summary).text_xs().text_color(pal::TEXT_SECONDARY)),
                )
                .child(
                    view()
                        .w(px(180.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .when(has_samples, |v| {
                            v.child(dynamic(move || {
                                let busy = state.busy_action.get();
                                let c = c_plot.clone();
                                let db = db_plot.clone();
                                let sn = sn_plot.clone();
                                action_btn(
                                    "波形",
                                    Some("scope"),
                                    BtnTone::Subtle,
                                    busy,
                                    move || {
                                        state.plot_calibration_waveform(
                                            &c,
                                            db.clone(),
                                            sn.clone(),
                                            cal_id,
                                        );
                                    },
                                )
                            }))
                        })
                        .child(dynamic(move || {
                            let busy = state.busy_action.get();
                            let c = c_exp.clone();
                            let db = db_exp.clone();
                            let d = dir_exp.clone();
                            action_btn("导出曲线", None, BtnTone::Outline, busy, move || {
                                state.export_record(
                                    &c,
                                    db.clone(),
                                    d.clone(),
                                    "--calibration",
                                    cal_id,
                                );
                            })
                        })),
                ),
        );
    }

    table.into_element()
}

fn render_backups_card(backups: &[BackupRecord]) -> AnyElement {
    let mut list = view()
        .flex()
        .flex_col()
        .w_full()
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden();

    for (idx, item) in backups.iter().enumerate() {
        list = list.child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .px_3()
                .py_2()
                .gap_3()
                .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
                .when(idx + 1 < backups.len(), |v| {
                    v.border_b_1().border_color(pal::BORDER)
                })
                .child(
                    view()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            text(item.name.clone())
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            text(item.summary.clone())
                                .text_xs()
                                .text_color(pal::TEXT_MUTED),
                        ),
                )
                .child(
                    text(format!(
                        "{} 个文件 · {}",
                        item.file_count,
                        format_bytes(item.total_bytes)
                    ))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY),
                ),
        );
    }

    section_card(
        format!("Flash 备份与验证 ({})", backups.len()),
        "",
        None,
        scroll()
            .w_full()
            .max_h(px(140.0))
            .child(list)
            .into_element(),
    )
}

pub(super) fn render_database_tab(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c_sub = ctx.clone();
    let load_errors_memo = computed(move || {
        state
            .detail
            .get()
            .map(|d| d.load_errors.clone())
            .unwrap_or_default()
    });
    let db_files_memo = computed(move || {
        state
            .detail
            .get()
            .map(|d| d.db_files.clone())
            .unwrap_or_default()
    });

    view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .gap_3()
        .overflow_hidden()
        .child(view().flex_shrink_0().w_full().child(dynamic(move || {
            let errors = load_errors_memo.get();
            if errors.is_empty() {
                return view().into_element();
            }
            view()
                .flex()
                .flex_col()
                .w_full()
                .px_3()
                .py_2()
                .rounded_md()
                .bg(pal::WARNING_SOFT)
                .border_1()
                .border_color(pal::WARNING_BORDER)
                .gap_1()
                .child(
                    text("部分数据库读取提示")
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::WARNING),
                )
                .child(
                    text(errors.join("; "))
                        .text_xs()
                        .text_color(pal::TEXT_SECONDARY),
                )
                .into_element()
        })))
        .child(view().flex_shrink_0().w_full().child(dynamic(move || {
            let files = db_files_memo.get();
            let mut file_strip = view().flex().flex_row().flex_wrap().w_full().gap_2();
            for info in &files {
                file_strip = file_strip.child(render_db_file_card(state, info));
            }
            file_strip.into_element()
        })))
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || match state.db_subtab.get().as_str() {
                    "tests" => render_tests_section(&c_sub, state),
                    "captures" => render_captures_section(&c_sub, state),
                    "parameters" => render_parameters_section(&c_sub, state),
                    "calibrations" => render_calibration_runs_card(&c_sub, state),
                    "scope" => render_scope_section(&c_sub, state),
                    _ => render_logs_section(&c_sub, state),
                })),
        )
        .into_element()
}

fn db_card_icon(key: &str) -> &'static str {
    match key {
        "tests" => "clipboard-check",
        "captures" => "camera",
        "parameters" => "sdo",
        "calibrations" => "target",
        "logs" => "logs",
        "scope" => "scope",
        _ => "database",
    }
}

fn render_db_file_card(state: DatabaseState, info: &DbFileInfo) -> AnyElement {
    let key = info.key;
    let label = info.label;
    let rel = info.rel_path;
    let exists = info.exists;
    let bytes_text = if exists {
        format_bytes(info.bytes)
    } else if matches!(key, "tests" | "captures") {
        "暂无".into()
    } else {
        "未生成".into()
    };
    let summary = info.summary.clone();

    button()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(148.0))
        .p_2p5()
        .gap_1()
        .rounded(px(10.0))
        .cursor(Cursor::Pointer)
        .bg(move || {
            if state.db_subtab.get() == key {
                pal::brand_soft()
            } else {
                pal::card_bg()
            }
        })
        .border_1()
        .border_color(move || {
            if state.db_subtab.get() == key {
                pal::brand_border()
            } else {
                pal::BORDER
            }
        })
        .hover(|h| h.border_color(pal::BORDER_STRONG))
        .on_press(move || state.db_subtab.set(key.to_owned()))
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .w_full()
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(icon_svg(db_card_icon(key), 13.0).text_color(if exists {
                            pal::brand_ink()
                        } else {
                            pal::TEXT_FAINT
                        }))
                        .child(
                            text(label)
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(pal::TEXT_PRIMARY),
                        ),
                )
                .child(
                    text(bytes_text)
                        .app_class("tabular-nums")
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_MUTED),
                ),
        )
        .child(
            text(summary)
                .app_class("tabular-nums")
                .text_xs()
                .text_color(pal::TEXT_PRIMARY),
        )
        .child(
            text(rel)
                .text_xs()
                .font_family(pal::FONT_MONO)
                .text_color(pal::TEXT_FAINT),
        )
        .into_element()
}

fn render_logs_section(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    view()
        .flex()
        .flex_row()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .items_stretch()
        .gap_3()
        .overflow_hidden()
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(360.0))
                .h_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(render_sessions_section(ctx, state)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(400.0))
                .h_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(render_events_section(state)),
        )
        .into_element()
}

fn render_sessions_section(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let c_rows = ctx.clone();
    let title = computed(move || {
        let total = state.detail.get().map(|d| d.total_sessions).unwrap_or(0);
        format!("连接会话 ({total})")
    });
    let sessions_memo = computed(move || {
        state.detail.get().map(|d| {
            Rc::new((
                d.model_name.clone(),
                d.sn.clone(),
                d.dir.clone(),
                d.records_db_path.clone(),
                d.sessions.clone(),
            ))
        })
    });

    let header_right = view()
        .flex()
        .items_center()
        .h(px(24.0))
        .child(dynamic(move || {
            if state.selected_log_session.get().is_none() {
                return view().into_element();
            }
            compact_btn("全部会话", false, move || {
                state.selected_log_session.set(None);
            })
        }))
        .into_element();

    let table = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(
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
                .child(header_cell("开始时间", 142.0, false))
                .child(header_cell("结束时间", 142.0, false))
                .child(header_cell("传输", 62.0, false))
                .child(header_cell("状态", 88.0, true))
                .child(header_cell("操作", 32.0, false)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let Some(data) = sessions_memo.get() else {
                        return empty_state("database", "暂无连接会话记录");
                    };
                    let (model_name, sn, unit_dir, db_path, sessions) = data.as_ref();
                    if sessions.is_empty() {
                        return empty_state("database", "暂无连接会话记录");
                    }
                    let selected = state.selected_log_session.get();
                    let mut rows_col = view().flex().flex_col().w_full();
                    for (idx, row) in sessions.iter().enumerate() {
                        rows_col = rows_col.child(render_session_row(
                            &c_rows,
                            state,
                            model_name,
                            sn,
                            unit_dir,
                            db_path,
                            row,
                            idx,
                            sessions.len(),
                            selected == Some(row.id),
                        ));
                    }
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(rows_col)
                        .into_element()
                })),
        );

    reactive_section_card_fill(title, Some(header_right), table.into_element())
}

#[allow(clippy::too_many_arguments)]
fn render_session_row(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: &str,
    sn: &str,
    unit_dir: &Path,
    db_path: &Path,
    row: &SessionRow,
    idx: usize,
    total: usize,
    selected: bool,
) -> AnyElement {
    let (badge_lbl, badge_tone) = if row.recording_error.is_some() {
        ("记录异常", "danger")
    } else if row.ended_at.is_none() {
        ("未结束", "warning")
    } else {
        ("正常", "success")
    };
    let sid = row.id;
    let c_del = ctx.clone();
    let m_del = model_name.to_owned();
    let sn_del = sn.to_owned();
    let dir_del = unit_dir.to_path_buf();
    let db_del = db_path.to_path_buf();
    let started_del = row.started_at.clone();
    let ended_del = row.ended_at.clone();

    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .px_3()
        .py_2()
        .gap_2()
        .bg(if selected {
            pal::brand_soft()
        } else if idx % 2 == 1 {
            pal::TABLE_ZEBRA
        } else {
            pal::HOVER_CLEAR
        })
        .hover(move |h| {
            if selected {
                h
            } else {
                h.bg(pal::HOVER_WHISPER)
            }
        })
        .when(idx + 1 < total, |v| {
            v.border_b_1().border_color(pal::BORDER)
        })
        .child(
            button()
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .gap_2()
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    if state.selected_log_session.get_untracked() == Some(sid) {
                        state.selected_log_session.set(None);
                    } else {
                        state.selected_log_session.set(Some(sid));
                    }
                })
                .child(
                    view()
                        .w(px(142.0))
                        .flex_shrink_0()
                        .flex()
                        .flex_col()
                        .gap_0p5()
                        .child(
                            text(row.started_at.clone())
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .text_color(if selected {
                                    pal::brand_ink()
                                } else {
                                    pal::TEXT_PRIMARY
                                }),
                        )
                        .child(
                            text(match row.uploaded_by.as_deref().filter(|s| !s.is_empty()) {
                                Some(u) => format!("ID {} · @{u}", row.id),
                                None => format!("ID {}", row.id),
                            })
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_FAINT),
                        ),
                )
                .child(
                    view().w(px(142.0)).flex_shrink_0().child(
                        text(row.ended_at.clone().unwrap_or_else(|| "-".into()))
                            .app_class("tabular-nums")
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_SECONDARY),
                    ),
                )
                .child(
                    view().w(px(62.0)).flex_shrink_0().child(
                        text(row.transport.clone())
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(pal::TEXT_SECONDARY),
                    ),
                )
                .child(
                    view()
                        .flex_1()
                        .min_w(px(80.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .overflow_hidden()
                        .child(status_badge(badge_lbl, badge_tone))
                        .when_some(row.recording_error.clone(), |v, err| {
                            v.child(
                                text(err)
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_xs()
                                    .text_color(pal::DANGER),
                            )
                        }),
                ),
        )
        .child(
            view()
                .w(px(32.0))
                .flex_shrink_0()
                .flex()
                .justify_end()
                .child(
                    button()
                        .accessibility_label("删除会话")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor(Cursor::Pointer)
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .hover(|h| h.opacity(0.85))
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class("shadow-md")
                                .child(
                                    text("删除会话")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .on_press(move || {
                            state.request_delete_session(
                                &c_del,
                                m_del.clone(),
                                sn_del.clone(),
                                dir_del.clone(),
                                db_del.clone(),
                                sid,
                                started_del.clone(),
                                ended_del.clone(),
                            );
                        })
                        .child(icon_svg("trash", 12.5).text_color(pal::DANGER)),
                ),
        )
        .into_element()
}

fn render_events_section(state: DatabaseState) -> AnyElement {
    let title = computed(move || {
        let (total, faults) = state
            .detail
            .get()
            .map(|d| (d.total_events, d.total_error_events))
            .unwrap_or((0, 0));
        format!("事件与故障日志 (共 {total} 条, 故障 {faults} 条)")
    });
    let events_memo = computed(move || {
        state
            .detail
            .get()
            .map(|d| Rc::new(d.events.clone()))
            .unwrap_or_default()
    });

    let header_right = view()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(dynamic(move || {
            let sid = state.selected_log_session.get();
            let label = match sid {
                Some(id) => format!("会话 {id} ×"),
                None => "全部会话".to_owned(),
            };
            crate::ui::widgets::compact_btn_stateful(
                Some(88.0),
                label,
                None,
                sid.is_some(),
                sid.is_none(),
                move || {
                    state.selected_log_session.set(None);
                },
            )
        }))
        .child(dynamic(move || {
            let fault_only = state.event_errors_only.get();
            compact_btn("仅显示故障", fault_only, move || {
                state.event_errors_only.set(!fault_only);
            })
        }))
        .child(view().w(px(180.0)).child(search_filter_box(
            state.event_search,
            "过滤日志内容...",
            26.0,
            "database_events",
            None,
        )))
        .into_element();

    let table = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(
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
                .child(header_cell("时间", 142.0, false))
                .child(
                    view()
                        .w(px(64.0))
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
                .child(header_cell("来源", 72.0, false))
                .child(header_cell("消息内容", 180.0, true)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let events = events_memo.get();
                    if events.is_empty() {
                        return empty_state("logs", "暂无运行事件记录");
                    }
                    let sel_session = state.selected_log_session.get();
                    let fault_only = state.event_errors_only.get();
                    let q = state.event_search.get().trim().to_lowercase();
                    let filtered: Vec<&EventRow> = events
                        .iter()
                        .filter(|ev| {
                            if let Some(sid) = sel_session
                                && ev.session_id != sid
                            {
                                return false;
                            }
                            if fault_only && !is_fault_level(&ev.level) {
                                return false;
                            }
                            if q.is_empty() {
                                return true;
                            }
                            ev.message.to_lowercase().contains(&q)
                                || ev.source.to_lowercase().contains(&q)
                                || ev.level.to_lowercase().contains(&q)
                        })
                        .collect();

                    if filtered.is_empty() {
                        return empty_state("logs", "没有匹配的日志记录");
                    }

                    let mut rows_col = view().flex().flex_col().w_full();
                    let shown_len = filtered.len();
                    for (idx, ev) in filtered.iter().enumerate() {
                        rows_col = rows_col.child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .w_full()
                                .px_3()
                                .py_1p5()
                                .gap_2()
                                .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
                                .when(idx + 1 < shown_len, |v| {
                                    v.border_b_1().border_color(pal::BORDER)
                                })
                                .child(
                                    view().w(px(142.0)).flex_shrink_0().child(
                                        text(ev.recorded_at.clone())
                                            .app_class("tabular-nums")
                                            .text_xs()
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_SECONDARY),
                                    ),
                                )
                                .child(
                                    view()
                                        .w(px(64.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_center()
                                        .child(status_badge(
                                            ev.level.clone(),
                                            event_level_tone(&ev.level),
                                        )),
                                )
                                .child(
                                    view().w(px(72.0)).flex_shrink_0().child(
                                        text(ev.source.clone())
                                            .text_xs()
                                            .font_family(pal::FONT_MONO)
                                            .text_color(pal::TEXT_MUTED),
                                    ),
                                )
                                .child(
                                    view().flex_1().min_w(px(140.0)).child(
                                        text(ev.message.clone())
                                            .text_xs()
                                            .text_color(pal::TEXT_PRIMARY),
                                    ),
                                ),
                        );
                    }
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(rows_col)
                        .into_element()
                })),
        );

    reactive_section_card_fill(title, Some(header_right), table.into_element())
}

fn render_parameters_section(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let snaps_memo = computed(move || {
        state
            .detail
            .get()
            .map(|d| Rc::new(d.param_snapshots.clone()))
            .unwrap_or_default()
    });
    let total_snaps = computed(move || {
        state
            .detail
            .get()
            .map(|d| d.total_param_snapshots)
            .unwrap_or(0)
    });
    let has_snaps = computed(move || !snaps_memo.get().is_empty());
    let entries: Memo<Rc<Vec<Value>>> = computed(move || {
        let snaps = snaps_memo.get();
        if snaps.is_empty() {
            return Rc::new(Vec::new());
        }
        let idx = state
            .selected_snapshot_idx
            .get()
            .min(snaps.len().saturating_sub(1));
        Rc::new(snapshot_to_sdo_rows(&snaps[idx]))
    });

    let c_sdo = ctx.clone();
    dynamic(move || {
        if !has_snaps.get() {
            return static_section_card_fill(
                "SDO 参数快照",
                None,
                empty_state("sdo", "暂无参数快照"),
            );
        }
        let snap_picker = view()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .flex_shrink_0()
            .child(dynamic(move || {
                let snaps = snaps_memo.get();
                if snaps.is_empty() {
                    return view().into_element();
                }
                let idx = state
                    .selected_snapshot_idx
                    .get()
                    .min(snaps.len().saturating_sub(1));
                let options: Vec<Value> = snaps
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let latest = if i == 0 { " · 最新" } else { "" };
                        json!({
                            "value": i,
                            "label": format!("#{} · {}{}", s.id, s.recorded_at, latest),
                            "note": format!("{} · {} 项", s.action, s.entries.len())
                        })
                    })
                    .collect();
                let current = json!(idx);
                view()
                    .w(px(280.0))
                    .flex_shrink_0()
                    .child(dropdown_select(
                        &current,
                        &options,
                        "选择快照",
                        280.0,
                        move |v| {
                            if let Some(next) = v.as_u64() {
                                state.selected_snapshot_idx.set(next as usize);
                            }
                        },
                    ))
                    .into_element()
            }))
            .child(dynamic(move || {
                text(format!("共 {} 份", total_snaps.get()))
                    .app_class("tabular-nums")
                    .text_xs()
                    .text_color(pal::TEXT_FAINT)
                    .into_element()
            }))
            .into_element();

        view()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_h(px(0.0))
            .rounded(px(12.0))
            .bg(pal::card_bg())
            .border_1()
            .border_color(pal::control_border())
            .app_class("shadow-2xs")
            .overflow_hidden()
            .child(render_sdo_snapshot_table(
                &c_sdo,
                entries,
                state.param_group,
                state.param_search,
                Some(snap_picker),
            ))
            .into_element()
    })
    .into_element()
}

fn render_scope_section(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let title = computed(move || {
        let (blocks, samples, layouts) = state
            .detail
            .get()
            .map(|d| {
                (
                    d.total_scope_blocks,
                    d.total_scope_samples,
                    d.scope_layouts.len(),
                )
            })
            .unwrap_or((0, 0, 0));
        format!(
            "示波器录波 (共 {} 块 · {} 采样点 · {} 种通道布局)",
            blocks,
            format_compact_count(samples),
            layouts
        )
    });
    let scope_memo = computed(move || {
        state.detail.get().map(|d| {
            Rc::new((
                d.model_name.clone(),
                d.scope_sessions.clone(),
                d.scope_layouts.clone(),
                d.records_db_path.clone(),
                d.dir.clone(),
                d.sn.clone(),
            ))
        })
    });
    let c_body = ctx.clone();

    let table = view()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(0.0))
        .rounded_md()
        .border_1()
        .border_color(pal::BORDER)
        .overflow_hidden()
        .child(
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
                .child(header_cell("会话 / 时间", 160.0, false))
                .child(header_cell("块数", 68.0, false))
                .child(header_cell("采样点数", 92.0, false))
                .child(header_cell("时长", 76.0, false))
                .child(header_cell("通道列表", 200.0, true))
                .child(header_cell("操作", 214.0, false)),
        )
        .child(
            view()
                .flex()
                .flex_col()
                .flex_1()
                .w_full()
                .min_h(px(0.0))
                .overflow_hidden()
                .child(dynamic(move || {
                    let Some(data) = scope_memo.get() else {
                        return empty_state("scope", "暂无示波器录波块");
                    };
                    let (model_name, sessions, layouts, db_path, dir, sn) = data.as_ref();
                    if sessions.is_empty() {
                        return empty_state("scope", "暂无示波器录波块");
                    }
                    let mut rows_col = view().flex().flex_col().w_full();
                    let total_rows = sessions.len();
                    for (idx, row) in sessions.iter().enumerate() {
                        rows_col = rows_col.child(render_scope_session_row(
                            &c_body, state, model_name, db_path, dir, sn, row, idx, total_rows,
                        ));
                    }
                    if !layouts.is_empty() {
                        rows_col = rows_col.child(
                            view()
                                .w_full()
                                .p_3()
                                .border_t_1()
                                .border_color(pal::BORDER)
                                .child(render_layouts_summary(layouts)),
                        );
                    }
                    scroll()
                        .flex_1()
                        .w_full()
                        .min_h(px(0.0))
                        .child(rows_col)
                        .into_element()
                })),
        );

    reactive_section_card_fill(title, None, table.into_element())
}

#[allow(clippy::too_many_arguments)]
fn render_scope_session_row(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: &str,
    db_path: &Path,
    dir: &Path,
    sn: &str,
    row: &ScopeSessionRow,
    idx: usize,
    total_rows: usize,
) -> AnyElement {
    let dur = row
        .duration_s
        .map(|d| format!("{d:.2} s"))
        .unwrap_or_else(|| "-".into());
    let remote_only = !row.blocks_local_cached && row.blocks_remote_ready;
    let ch_preview = if row.channels.is_empty() && remote_only {
        "云端按需拉取".to_owned()
    } else if row.channels.len() <= 5 {
        row.channels.join(", ")
    } else {
        format!(
            "{} 等 {} 个通道",
            row.channels[..4].join(", "),
            row.channels.len()
        )
    };
    let c_plot = ctx.clone();
    let db_plot = db_path.to_path_buf();
    let sn_plot = sn.to_owned();
    let sid = row.session_id;
    let c_csv = ctx.clone();
    let db_csv = db_path.to_path_buf();
    let dir_csv = dir.to_path_buf();
    let c_del = ctx.clone();
    let m_del = model_name.to_owned();
    let sn_del = sn.to_owned();
    let dir_del = dir.to_path_buf();
    let db_del = db_path.to_path_buf();
    let started_del = row.started_at.clone();
    let id_sub = match row.uploaded_by.as_deref().filter(|s| !s.is_empty()) {
        Some(u) if remote_only => format!("ID {} · 云端 · @{u}", row.session_id),
        Some(u) => format!("ID {} · @{u}", row.session_id),
        None if remote_only => format!("ID {} · 云端", row.session_id),
        None => format!("ID {}", row.session_id),
    };

    view()
        .flex()
        .flex_row()
        .items_center()
        .w_full()
        .px_3()
        .py_2()
        .gap_2()
        .when(idx % 2 == 1, |v| v.bg(pal::TABLE_ZEBRA))
        .when(idx + 1 < total_rows, |v| {
            v.border_b_1().border_color(pal::BORDER)
        })
        .child(
            view()
                .w(px(160.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    text(if row.started_at.is_empty() {
                        format!("会话 {}", row.session_id)
                    } else {
                        row.started_at.clone()
                    })
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_PRIMARY),
                )
                .child(
                    text(id_sub)
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_FAINT),
                ),
        )
        .child(
            view().w(px(68.0)).flex_shrink_0().child(
                text(row.blocks.to_string())
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY),
            ),
        )
        .child(
            view().w(px(92.0)).flex_shrink_0().child(
                text(format_compact_count(row.samples.max(0) as u64))
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_PRIMARY),
            ),
        )
        .child(
            view().w(px(76.0)).flex_shrink_0().child(
                text(dur)
                    .app_class("tabular-nums")
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_SECONDARY),
            ),
        )
        .child(
            view().flex_1().min_w(px(160.0)).child(
                text(ch_preview)
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .text_color(pal::TEXT_MUTED),
            ),
        )
        .child(
            view()
                .w(px(214.0))
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_1p5()
                .child({
                    let wave_btn_w = crate::ui::widgets::estimate_action_btn_width(
                        &["拉取波形", "波形"],
                        true,
                        false,
                    );
                    dynamic(move || {
                        let busy = state.busy_action.get();
                        let c = c_plot.clone();
                        let db = db_plot.clone();
                        let sn = sn_plot.clone();
                        let lbl = if remote_only {
                            "拉取波形"
                        } else {
                            "波形"
                        };
                        let icon = if remote_only { "download" } else { "scope" };
                        crate::ui::widgets::action_btn_fixed(
                            wave_btn_w,
                            lbl,
                            Some(icon),
                            BtnTone::Subtle,
                            busy,
                            move || {
                                state.plot_session_waveform(&c, db.clone(), sn.clone(), sid);
                            },
                        )
                    })
                })
                .child(dynamic(move || {
                    let busy = state.busy_action.get();
                    let c = c_csv.clone();
                    let db = db_csv.clone();
                    let dir = dir_csv.clone();
                    action_btn("导出 CSV", None, BtnTone::Outline, busy, move || {
                        state.export_record(&c, db.clone(), dir.clone(), "--session", sid);
                    })
                }))
                .child(
                    button()
                        .accessibility_label("删除会话")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor(Cursor::Pointer)
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .hover(|h| h.opacity(0.85))
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class("shadow-md")
                                .child(
                                    text("删除会话")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .on_press(move || {
                            state.request_delete_session(
                                &c_del,
                                m_del.clone(),
                                sn_del.clone(),
                                dir_del.clone(),
                                db_del.clone(),
                                sid,
                                started_del.clone(),
                                None,
                            );
                        })
                        .child(icon_svg("trash", 12.5).text_color(pal::DANGER)),
                ),
        )
        .into_element()
}

fn render_layouts_summary(layouts: &[ScopeLayoutRow]) -> AnyElement {
    let mut wrap = view().flex().flex_col().w_full().gap_1p5().pt_1().child(
        text("通道布局定义 (layouts)")
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(pal::TEXT_MUTED),
    );
    for layout in layouts {
        wrap = wrap.child(
            view()
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .px_2p5()
                .py_1p5()
                .rounded_md()
                .bg(pal::card_subtle())
                .border_1()
                .border_color(pal::BORDER)
                .child(
                    text(format!(
                        "Layout #{} ({} 通道)",
                        layout.id,
                        layout.channels.len()
                    ))
                    .text_xs()
                    .font_family(pal::FONT_MONO)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_PRIMARY)
                    .flex_shrink_0(),
                )
                .child(
                    text(layout.channels.join(", "))
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_MUTED)
                        .flex_1(),
                ),
        );
    }
    wrap.into_element()
}

fn header_cell(label: &str, width: f32, flex_grow: bool) -> AnyElement {
    view()
        .when(flex_grow, |v| v.flex_1().min_w(px(width * 0.7)))
        .when(!flex_grow, |v| v.w(px(width)).flex_shrink_0())
        .child(
            text(label.to_owned())
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pal::TEXT_MUTED),
        )
        .into_element()
}

pub(super) fn verdict_label(verdict: &str) -> &'static str {
    match verdict {
        "pass" => "通过",
        "fail" => "失败",
        _ => "未完成",
    }
}

pub(super) fn verdict_tone(verdict: &str) -> &'static str {
    match verdict {
        "pass" => "success",
        "fail" => "danger",
        _ => "warning",
    }
}

fn case_status_label(status: &str) -> &'static str {
    match status {
        "pass" => "通过",
        "fail" => "失败",
        "skip" => "跳过",
        "running" => "运行中",
        "waiting_judge" => "待判定",
        _ => "待测",
    }
}

fn case_status_tone(status: &str) -> &'static str {
    match status {
        "pass" => "success",
        "fail" => "danger",
        "skip" => "neutral",
        "waiting_judge" => "warning",
        "running" => "info",
        _ => "neutral",
    }
}

fn mode_label(mode: &str) -> &str {
    match mode {
        "auto" => "自动",
        "manual" => "人工",
        other => other,
    }
}

fn group_label(group: &str) -> &str {
    match group {
        "board" => "驱动板",
        "actuator" => "执行器",
        "algo-current" => "电流环",
        "algo-control" => "控制环",
        "algo-modulation" => "调制器",
        "algo-observer" => "观测器",
        "algo-compensator" => "补偿器",
        "algo-filter" => "滤波器",
        "algo-calibration" => "校准",
        "app-scheduler" => "调度器",
        "app-state" => "状态机",
        "app-communication" => "通信",
        "app-fault" => "故障",
        "build" => "构建",
        "characteristic" => "特性测试",
        "thermal" => "温升特性",
        "speed" => "转速特性",
        "torque" => "转矩特性",
        "startup_current" => "启动电流",
        "collision" => "碰撞检测",
        "zero_force_drag" => "零力拖动",
        "constant_force" => "恒力施加",
        "hardware" => "硬件",
        "comm" => "通信",
        "calibration" => "校准",
        "control" => "控制",
        "performance" => "性能",
        "safety" => "安全",
        "storage" => "存储",
        "host" => "上位机",
        other => other,
    }
}

fn is_fault_level(level: &str) -> bool {
    matches!(level.to_ascii_lowercase().as_str(), "error" | "danger")
}

fn event_level_tone(level: &str) -> &'static str {
    match level.to_ascii_lowercase().as_str() {
        "error" | "danger" => "danger",
        "warn" | "warning" => "warning",
        "success" => "success",
        _ => "info",
    }
}

fn render_captures_section(ctx: &StudioCtx, state: DatabaseState) -> AnyElement {
    let captures_memo = computed(move || {
        state.detail.get().map(|d| {
            Rc::new((
                d.model_name.clone(),
                d.dir.clone(),
                d.sn.clone(),
                d.captures.clone(),
            ))
        })
    });
    let c_tab = ctx.clone();
    dynamic(move || {
        let Some(data) = captures_memo.get() else {
            return empty_state("camera", "该样品暂无截屏或录屏");
        };
        let (model_name, dir, sn, captures) = data.as_ref();
        render_captures_section_inner(&c_tab, state, model_name, dir, sn, captures)
    })
    .into_element()
}

fn render_captures_section_inner(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: &str,
    dir: &Path,
    sn: &str,
    captures: &[CaptureRecord],
) -> AnyElement {
    let c_shot = ctx.clone();
    let c_rec = ctx.clone();
    let rec_sig = ctx.screen_recording;
    let c_imp = ctx.clone();
    let m_imp = model_name.to_owned();
    let dir_imp = dir.to_path_buf();
    let sn_imp = sn.to_owned();
    let captures_dir = dir.join(CAPTURES_DIR);
    let open_dir = if captures_dir.is_dir() {
        captures_dir
    } else {
        dir.to_path_buf()
    };

    let header_actions = view()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_1p5()
        .child(action_btn(
            "截屏",
            Some("camera"),
            BtnTone::Subtle,
            false,
            move || capture::take_screenshot(&c_shot),
        ))
        .child({
            let rec_btn_w = crate::ui::widgets::estimate_action_btn_width(
                &["录屏", "停止录屏 (00:00)", "正在保存..."],
                true,
                false,
            );
            dynamic(move || {
                let phase = rec_sig.get();
                let c_toggle = c_rec.clone();
                match phase {
                    capture::ScreenRecordingPhase::Recording { elapsed_secs, .. } => {
                        crate::ui::widgets::action_btn_fixed(
                            rec_btn_w,
                            format!("停止录屏 ({})", capture::format_elapsed(elapsed_secs)),
                            Some("stop"),
                            BtnTone::Danger,
                            false,
                            move || capture::toggle_recording(&c_toggle),
                        )
                    }
                    capture::ScreenRecordingPhase::Saving => crate::ui::widgets::action_btn_fixed(
                        rec_btn_w,
                        "正在保存...",
                        Some("loader-circle"),
                        BtnTone::Subtle,
                        true,
                        || {},
                    ),
                    capture::ScreenRecordingPhase::Idle => crate::ui::widgets::action_btn_fixed(
                        rec_btn_w,
                        "录屏",
                        Some("video"),
                        BtnTone::Subtle,
                        false,
                        move || capture::toggle_recording(&c_toggle),
                    ),
                }
            })
        })
        .child(action_btn(
            "导入媒体",
            Some("upload"),
            BtnTone::Outline,
            false,
            move || {
                state.import_capture_dialog(&c_imp, m_imp.clone(), dir_imp.clone(), sn_imp.clone());
            },
        ))
        .child(action_btn(
            "打开目录",
            Some("folder"),
            BtnTone::Ghost,
            false,
            move || capture::reveal_file(&open_dir),
        ))
        .into_element();

    let c_list = ctx.clone();
    let list_data = Rc::new((
        model_name.to_owned(),
        dir.to_path_buf(),
        sn.to_owned(),
        captures.to_vec(),
    ));
    let list_count = Rc::clone(&list_data);
    let filter_bar = view()
        .flex()
        .flex_row()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .w_full()
        .gap_2()
        .child(choice_bar_reactive(
            move || state.capture_filter.get(),
            &[
                ("all", "全部"),
                ("screenshot", "截屏"),
                ("recording", "录屏"),
            ],
            false,
            false,
            move |v| state.capture_filter.set(v),
        ))
        .child(
            text(move || {
                let filter = state.capture_filter.get();
                let count = list_count
                    .3
                    .iter()
                    .filter(|c| match filter.as_str() {
                        "screenshot" => c.kind == CaptureMediaKind::Screenshot,
                        "recording" => c.kind == CaptureMediaKind::Recording,
                        _ => true,
                    })
                    .count();
                format!("共 {count} 项")
            })
            .app_class("tabular-nums")
            .text_xs()
            .text_color(pal::TEXT_FAINT),
        );

    let grid_body = dynamic(move || {
        let (model_name, dir, sn, items) = list_data.as_ref();
        let filter = state.capture_filter.get();
        let filtered: Vec<&CaptureRecord> = items
            .iter()
            .filter(|c| match filter.as_str() {
                "screenshot" => c.kind == CaptureMediaKind::Screenshot,
                "recording" => c.kind == CaptureMediaKind::Recording,
                _ => true,
            })
            .collect();

        if filtered.is_empty() {
            return empty_state(
                "camera",
                if items.is_empty() {
                    "该样品暂无截屏或录屏"
                } else {
                    "当前筛选条件下没有媒体文件"
                },
            );
        }

        let mut grid = view().flex().flex_row().flex_wrap().w_full().gap_3();
        for rec in filtered {
            grid = grid.child(render_capture_card(
                &c_list, state, model_name, dir, sn, rec,
            ));
        }
        scroll()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .child(grid)
            .into_element()
    });

    let gallery = view()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h(px(0.0))
        .gap_3()
        .overflow_hidden()
        .child(filter_bar)
        .child(grid_body)
        .into_element();

    static_section_card_fill("截屏与录屏", Some(header_actions), gallery)
}

fn render_capture_card(
    ctx: &StudioCtx,
    state: DatabaseState,
    model_name: &str,
    dir: &Path,
    sn: &str,
    rec: &CaptureRecord,
) -> AnyElement {
    let is_video = rec.kind == CaptureMediaKind::Recording;
    let open_path = rec.path.clone();
    let preview_title = rec.file_name.clone();
    let copy_path = rec.path.clone();
    let reveal_path = rec.path.clone();
    let del_path = rec.path.clone();
    let c_copy = ctx.clone();
    let c_del = ctx.clone();
    let m_del = model_name.to_owned();
    let dir_del = dir.to_path_buf();
    let sn_del = sn.to_owned();

    let ext_badge = rec
        .path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or(if is_video { "MP4" } else { "PNG" })
        .to_ascii_uppercase();

    let preview_area = if is_video {
        let play_path = open_path.clone();
        button()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .w_full()
            .h(px(192.0))
            .gap_2()
            .rounded_md()
            .bg(pal::card_subtle())
            .border_1()
            .border_color(pal::BORDER)
            .cursor(Cursor::Pointer)
            .hover(|h| h.bg(pal::HOVER_SURFACE))
            .on_press(move || capture::open_file(&play_path))
            .child(
                view()
                    .size(px(40.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(pal::brand_soft())
                    .border_1()
                    .border_color(pal::brand_border())
                    .child(icon_svg("play", 18.0).text_color(pal::brand_ink())),
            )
            .child(
                text(format!("点击播放 {ext_badge} 录屏"))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(pal::TEXT_SECONDARY),
            )
            .into_element()
    } else {
        let preview_path = open_path.clone();
        let src: SharedString = rec.path.to_string_lossy().into_owned().into();
        button()
            .w_full()
            .h(px(192.0))
            .rounded_md()
            .overflow_hidden()
            .bg(pal::card_subtle())
            .border_1()
            .border_color(pal::BORDER)
            .cursor(Cursor::Pointer)
            .on_press(move || state.preview_screenshot(preview_path.clone(), preview_title.clone()))
            .child(image(src).size_full().object_fit(ResizeMode::Contain))
            .into_element()
    };

    view()
        .flex()
        .flex_col()
        .w(px(340.0))
        .flex_shrink_0()
        .p_2p5()
        .gap_2()
        .rounded(px(10.0))
        .bg(pal::card_bg())
        .border_1()
        .border_color(pal::control_border())
        .child(preview_area)
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    text(rec.file_name.clone())
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(pal::TEXT_PRIMARY),
                )
                .child(status_badge(
                    ext_badge,
                    if is_video { "info" } else { "neutral" },
                )),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(rec.formatted_time.clone())
                        .app_class("tabular-nums")
                        .text_xs()
                        .text_color(pal::TEXT_FAINT),
                )
                .child(
                    text(format_bytes(rec.bytes))
                        .app_class("tabular-nums")
                        .text_xs()
                        .font_family(pal::FONT_MONO)
                        .text_color(pal::TEXT_MUTED),
                ),
        )
        .child(
            view()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_1p5()
                .pt_1p5()
                .border_t_1()
                .border_color(pal::BORDER)
                .child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1p5()
                        .child(compact_btn(
                            if is_video { "播放" } else { "预览" },
                            false,
                            move || {
                                if is_video {
                                    capture::open_file(&open_path);
                                } else {
                                    state.preview_screenshot(
                                        open_path.clone(),
                                        open_path
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or("截屏")
                                            .to_owned(),
                                    );
                                }
                            },
                        ))
                        .child(compact_btn("复制", false, move || {
                            state.copy_capture(&c_copy, copy_path.clone(), is_video);
                        }))
                        .child(compact_btn("目录", false, move || {
                            capture::reveal_file(&reveal_path);
                        })),
                )
                .child(
                    button()
                        .accessibility_label("删除")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(26.0))
                        .rounded(px(6.0))
                        .cursor(Cursor::Pointer)
                        .bg(pal::DANGER_SOFT)
                        .border_1()
                        .border_color(pal::DANGER_BORDER)
                        .hover(|h| h.opacity(0.85))
                        .tooltip(
                            view()
                                .px_2()
                                .py_1()
                                .rounded(px(5.5))
                                .bg(pal::POPOVER_BG)
                                .border_1()
                                .border_color(pal::control_border())
                                .app_class("shadow-md")
                                .child(
                                    text("删除")
                                        .text_xs()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(pal::TEXT_PRIMARY),
                                ),
                        )
                        .on_press(move || {
                            state.delete_capture_file(
                                &c_del,
                                m_del.clone(),
                                dir_del.clone(),
                                sn_del.clone(),
                                del_path.clone(),
                            );
                        })
                        .child(icon_svg("trash", 13.5).text_color(pal::DANGER)),
                ),
        )
        .into_element()
}
