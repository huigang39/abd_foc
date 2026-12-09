use crate::{app::Workbench, gui, theme, widgets as w};
use abd_core::driver_diagnostics::{DriverDiagnostics, format_count, format_interval_us};

fn metric(ui: &mut gui::Ui, title: &str, value: &str, problem: bool) {
    let t = ui.native.theme();
    ui.container(
        crate::toolkit::Style::column()
            .w_fill()
            .p(10)
            .gap(6)
            .bg(t.background)
            .rounded(6),
        false,
        |ui| {
            ui.native.text(title).text_size(12).muted().w_fill();
            let display = value.parse::<u32>().map_or_else(|_| value.to_owned(), format_count);
            let response = ui.native
                .text(&display)
                .mono()
                .text_size(16)
                .w_fill()
                .text_color(if problem { t.danger } else { t.foreground })
                .response();
            if display != value { ui.native.tooltip(&response, value); }
        },
    );
}

fn details(ui: &mut gui::Ui, data: &DriverDiagnostics, fault: Option<&str>) {
    if let Some(fault) = fault {
        let summary = abd_core::diagnostics::split(fault).0;
        if summary.contains("编码器标定失败") || summary.contains("弓望标定失败") {
            w::note(ui, summary, theme::error(ui.ctx()));
        }
    }
    if let Some(error) = &data.error {
        w::note(ui, error, theme::error(ui.ctx()));
    }
    if data.updated.is_none() {
        if data.error.is_none() {
            ui.label("等待设备通信统计…");
        }
        return;
    }
    ui.horizontal(|ui| {
        w::pill(
            ui,
            if data.stale() {
                "统计未更新"
            } else {
                "实时统计"
            },
            if data.stale() {
                theme::warn(ui.ctx())
            } else {
                theme::success(ui.ctx())
            },
        );
        ui.native.spacer();
        let r = ui
            .native
            .button("统计说明")
            .icon(crate::toolkit::IconName::Info)
            .icon_only()
            .ghost()
            .small()
            .response();
        ui.native.tooltip(&r, "清除故障不清零，驱动重启后重新计数");
    });
    let height = (ui.native.window_size().1 - 210.).clamp(220., 560.);
    ui.scroll("fault-detail-content", Some(height), |ui| {
        if let Some(message) = data.sensorless.and_then(|state| state.error_message()) {
            w::note(ui, message, theme::error(ui.ctx()));
        }
        if let Some(timing) = &data.foc_timing {
            let t = ui.native.theme();
            ui.container(
                crate::toolkit::Style::column().w_fill().p(12).gap(12).border(1., t.border).rounded(8),
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.native.text("FOC 中断").font_semibold().w_fill();
                        if timing.period_us > 0 {
                            ui.native.text(format!("{} Hz", 1_000_000 / timing.period_us)).mono().muted();
                        }
                    });
                    let metrics = [
                        ("最近耗时", format!("{:.2} μs", timing.latest_us), timing.latest_us > timing.budget_us),
                        ("平均耗时 · 1 s", format!("{:.2} μs", f64::from(timing.average_ns) / 1000.), false),
                        ("最大耗时 · 1 s", format!("{:.2} μs", timing.window_max_us), timing.window_max_us > timing.budget_us),
                        ("历史最大耗时", format!("{:.2} μs", timing.maximum_us), timing.maximum_us > timing.budget_us),
                        ("中断预算", format!("{:.2} μs", timing.budget_us), false),
                        ("超时次数", timing.overruns.to_string(), timing.overruns > 0),
                    ];
                    let columns = if ui.available_width() < 500. { 2 } else { 3 };
                    for row in metrics.chunks(columns) {
                        ui.horizontal_top(|ui| {
                            for (title, value, problem) in row { metric(ui, title, value, *problem); }
                        });
                    }
                },
            );
        }
        for (mask, heading, warning) in [
            (data.faults, "当前故障", false),
            (data.warnings, "警告 / 无动作故障", true),
        ] {
            if warning && mask == 0 {
                continue;
            }
            let t = ui.native.theme();
            let color = if warning { t.warning } else { t.danger };
            ui.container(
                crate::toolkit::Style::column()
                    .w_fill()
                    .p(12)
                    .gap(8)
                    .border(
                        1.,
                        if mask == 0 {
                            t.border
                        } else {
                            color.alpha(0.25)
                        },
                    )
                    .rounded(8),
                false,
                |ui| {
                    ui.native.text(heading).font_semibold();
                    let mut found = false;
                    for (_, _, title) in abd_core::firmware_policy::FAULTS
                        .iter()
                        .filter(|(bit, _, _)| mask & bit != 0)
                    {
                        found = true;
                        ui.horizontal_top(|ui| {
                            w::dot(
                                ui,
                                if warning {
                                    theme::warn(ui.ctx())
                                } else {
                                    theme::error(ui.ctx())
                                },
                            );
                            ui.native.text(title).w_fill();
                        });
                    }
                    if !found {
                        ui.native.text("无").muted();
                    }
                },
            );
        }
        let mut present = false;
        for (index, d) in data.drivers.iter().enumerate().filter(|(_, d)| d.present) {
            present = true;
            let t = ui.native.theme();
            ui.push_id(("driver-fault", index), |ui| {
                ui.container(
                    crate::toolkit::Style::column()
                        .w_fill()
                        .p(12)
                        .gap(12)
                        .border(1., t.border)
                        .rounded(8),
                    false,
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.native.text(d.name(index)).font_semibold().w_fill();
                            let state = if d.valid {
                                "通信正常"
                            } else if d.last_valid_age_us.is_none() {
                                "尚无有效数据"
                            } else {
                                "反馈无效"
                            };
                            w::pill(
                                ui,
                                state,
                                if d.valid {
                                    theme::success(ui.ctx())
                                } else {
                                    theme::error(ui.ctx())
                                },
                            );
                        });
                        if d.sample_period_us > 0 {
                            ui.native
                                .text(format!(
                                    "上报频率  {} Hz",
                                    1_000_000u32 / d.sample_period_us
                                ))
                                .text_size(12)
                                .muted();
                        }
                        let metrics = [
                            ("有效帧数", d.valid_frames.to_string(), false),
                            (
                                "校验失败帧数",
                                d.checksum_failures.to_string(),
                                d.checksum_failures > 0,
                            ),
                            (
                                if d.estimated_loss {
                                    "丢帧数（估算）"
                                } else {
                                    "未响应请求数"
                                },
                                d.missing_responses
                                    .map_or("未提供".into(), |n| n.to_string()),
                                d.missing_responses.is_some_and(|n| n > 0),
                            ),
                            (
                                "通信超时次数",
                                d.timeout_events.to_string(),
                                d.timeout_events > 0,
                            ),
                            (
                                "UART 错误次数",
                                d.uart_errors.to_string(),
                                d.uart_errors > 0,
                            ),
                            (
                                "最近有效数据",
                                d.last_valid_age_us.map_or("从未收到".into(), |us| {
                                    format!("{} 前", format_interval_us(us))
                                }),
                                !d.valid,
                            ),
                        ];
                        let columns = if ui.available_width() < 500. { 2 } else { 3 };
                        for row in metrics.chunks(columns) {
                            ui.horizontal_top(|ui| {
                                for (title, value, problem) in row {
                                    metric(ui, title, value, *problem);
                                }
                            });
                        }
                        if let Some(message) = d.device_messages(index) {
                            ui.native.text("器件状态").font_semibold().text_size(12);
                            let color = if !d.status_received {
                                t.muted_foreground
                            } else if d.device_status == 0 {
                                t.foreground
                            } else if d.device_fault_mask(index) & data.faults != 0 {
                                t.danger
                            } else {
                                t.warning
                            };
                            ui.native.text(message).text_color(color).w_fill().selectable();
                        }
                    },
                );
            });
        }
        if !present {
            ui.label("当前固件未启用编码器或力矩传感器驱动。");
        }
    });
}

impl Workbench {
    pub(super) fn fault_details_button(&mut self, ui: &mut gui::Ui) {
        let id = gui::Id::new("runtime-fault-details-open");
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if w::small(
            ui,
            "故障",
            if self.runtime.snapshot.fault.is_some() {
                w::Tone::Danger
            } else {
                w::Tone::Secondary
            },
        )
        .clicked()
        {
            open = true;
        }
        if open
            && w::dialog(ui, "runtime-fault-details", "故障", 760., |ui| {
                details(
                    ui,
                    &self.runtime.snapshot.driver_diagnostics,
                    self.runtime.snapshot.fault.as_deref(),
                )
            })
        {
            open = false;
        }
        ui.data_mut(|d| d.insert_temp(id, open));
    }
}


