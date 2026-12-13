use super::*;

fn calibration_percent(pct: f64) -> String {
    format!("{pct:.1}%")
}

fn calibration_progress(fast: &Value) -> Option<(String, String, f64, u64)> {
    if fast["connected"] != true {
        return None;
    }
    let workflows = fast["workflows"].as_array()?;
    let wf = workflows.iter().find(|w| w["phase"] == "running")?;
    let mut title = wf["title"].as_str().unwrap_or("校准").to_owned();
    if let Some(label) = wf["activeVariantLabel"].as_str().filter(|v| !v.is_empty()) {
        title.push_str(" · ");
        title.push_str(label);
    }
    let stage = if wf["id"] == "encoder_joint" {
        match crate::state::calibration::encoder_stage(wf, fast) {
            0 => "等待编码器反馈",
            1..=8 => "电机轴标定中",
            9..=16 => "输出轴标定中",
            _ => "正在读取标定结果",
        }
    } else {
        "进行中"
    };
    let detail = match wf["scatterCount"].as_u64() {
        Some(n) if n > 0 => format!("{stage} · {n} 个采样点"),
        _ => stage.to_owned(),
    };
    Some((
        title,
        detail,
        wf["progressPct"].as_f64().unwrap_or(0.).clamp(0., 100.),
        wf["elapsedSeconds"].as_u64().unwrap_or_default(),
    ))
}

pub(super) fn render_status_bar(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let contents = ctx.toast_contents;
    let notices = computed(move || {
        contents
            .get()
            .values()
            .filter_map(|item| {
                let priority = match item.tone.as_str() {
                    "danger" | "error" => 3,
                    "warning" | "warn" => 2,
                    "success" if item.progress == Some(1.) => 1,
                    _ => return None,
                };
                Some((priority, item))
            })
            .max_by_key(|(rank, item)| (*rank, item.created_at))
            .map(|(rank, item)| {
                (
                    rank,
                    item.title.clone(),
                    item.summary(),
                    item.id,
                    item.has_details(),
                )
            })
    });
    let period_ms = signal(0_u32);
    let pulse = signal(0.0_f32);
    effect(move || {
        let period = period_ms.get();
        if period == 0 {
            return;
        }
        pulse.set(1.);
        let started = std::time::Instant::now();
        spawn(async move {
            loop {
                nsh_core::element::next_frame().await;
                if period_ms.get_untracked() != period {
                    break;
                }
                pulse.set(intensity(started.elapsed().as_secs_f32(), period));
            }
        });
    });
    dynamic(move || {
        let wb = c.workbench.get();
        let cur_ws = c.active_workspace.get();
        let job = c
            .active_job
            .get()
            .or_else(|| c.booting.get().then(|| "正在加载工程".to_owned()));
        let code = c.code_state.get();
        let fast = c.link_fast.get();
        let lf = c.link_full.get();
        let sc = c.scope_frame.get_untracked();
        let ui = c.ui_state.get_untracked();
        let dc = DataContext {
            code: &code,
            link_full: &lf,
            link_fast: &fast,
            scope: &sc,
            ui: &ui,
            aliases: &wb["aliases"],
        };

        let sb = &wb["statusBar"];
        let is_dock_ws = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&cur_ws)))
            .is_some_and(|w| w["kind"].as_str() == Some("dock_area"));

        let running_wf = calibration_progress(&fast);

        let mut jump_page: Option<String> = None;
        let mut right_badge = String::new();
        let mut elapsed_seconds = None;

        let progress = c.job_progress.get();
        let mut fraction = progress.as_ref().map(|p| p.percent as f32 / 100.);
        let busy = job.is_some() || running_wf.is_some();
        let (mut tone, mut head, mut summary) = if let Some(job_title) = job {
            if let Some(p) = &progress {
                right_badge = format!("{}%", p.percent);
                elapsed_seconds = Some(p.seconds);
                ("accent", job_title, p.detail.clone())
            } else {
                let proj = dc
                    .resolve(
                        sb["projectNamePath"]
                            .as_str()
                            .unwrap_or("$code/projectName"),
                    )
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                ("accent", job_title, proj)
            }
        } else if let Some((title, detail, pct, seconds)) = running_wf {
            fraction = Some(pct as f32 / 100.);
            right_badge = calibration_percent(pct);
            elapsed_seconds = Some(seconds);
            ("success", title, detail)
        } else if !is_dock_ws {
            let errs = dc
                .resolve(
                    sb["errorsPath"]
                        .as_str()
                        .unwrap_or("$code/validation/totalErrors"),
                )
                .as_u64()
                .unwrap_or(0);
            let warns = dc
                .resolve(
                    sb["warningsPath"]
                        .as_str()
                        .unwrap_or("$code/validation/totalWarnings"),
                )
                .as_u64()
                .unwrap_or(0);
            let dirty = dc
                .resolve(sb["dirtyPath"].as_str().unwrap_or("$code/dirty"))
                .as_bool()
                == Some(true);
            let proj = dc
                .resolve(
                    sb["projectNamePath"]
                        .as_str()
                        .unwrap_or("$code/projectName"),
                )
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mcu = dc
                .resolve(sb["mcuPath"].as_str().unwrap_or("$code/v3/board/mcu"))
                .as_str()
                .unwrap_or("")
                .to_owned();

            let mut parts: Vec<String> = Vec::new();
            let (t, h) = if errs > 0 {
                let first_err = dc
                    .resolve("$code/validation/firstErrorMessage")
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let err_pg = dc
                    .resolve("$code/validation/firstErrorPage")
                    .as_str()
                    .unwrap_or("overview")
                    .to_owned();
                jump_page = Some(err_pg);
                if !first_err.is_empty() {
                    if errs > 1 {
                        parts.push(format!("{first_err} (共 {errs} 项)"));
                    } else {
                        parts.push(first_err);
                    }
                } else {
                    parts.push(format!("{errs} 项需要修正"));
                }
                ("danger", "配置错误".to_owned())
            } else if warns > 0 {
                let first_w = dc
                    .resolve("$code/validation/firstWarningMessage")
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .to_owned();
                let warn_pg = dc
                    .resolve("$code/validation/firstWarningPage")
                    .as_str()
                    .unwrap_or("overview")
                    .to_owned();
                jump_page = Some(warn_pg);
                if !first_w.is_empty() {
                    parts.push(first_w);
                }
                ("warning", "配置警告".to_owned())
            } else if dirty {
                ("accent", "未保存".to_owned())
            } else {
                ("neutral", "就绪".to_owned())
            };

            if dirty && h != "未保存" {
                parts.push("未保存".into());
            }
            if !proj.is_empty() {
                parts.push(proj);
            }
            if !mcu.is_empty() {
                parts.push(mcu);
            }
            if let Some(last_bld) = dc.resolve("$code/lastBuildStatus").as_str()
                && !last_bld.is_empty()
                && errs == 0
            {
                parts.push(last_bld.to_owned());
            }
            (t, h, parts.join(" · "))
        } else {
            let st_sum = dc.resolve(
                sb["runtimeStatusPath"]
                    .as_str()
                    .unwrap_or("$link/statusSummary"),
            );
            let short_lbl = st_sum["shortLabel"]
                .as_str()
                .or_else(|| st_sum["label"].as_str())
                .unwrap_or("未连接")
                .to_owned();
            let raw_tone = st_sum["tone"].as_str().unwrap_or("neutral");
            let bar_tone = match raw_tone {
                "danger" => "danger",
                "warning" => "warning",
                "success" => "success",
                "info" => "accent",
                _ => "neutral",
            };
            let conn_sum = dc
                .resolve(
                    sb["connectionSummaryPath"]
                        .as_str()
                        .unwrap_or("$link/connectionSummary"),
                )
                .as_str()
                .unwrap_or("")
                .to_owned();
            let mut parts = Vec::new();
            if raw_tone == "danger"
                && let Some(full_lbl) = st_sum["label"].as_str()
                && full_lbl != short_lbl
            {
                parts.push(full_lbl.to_owned());
            }
            if !conn_sum.is_empty() {
                parts.push(conn_sum);
            }
            if dc.resolve("$code/dirty").as_bool() == Some(true) {
                parts.push("工程未保存".into());
            }
            let actual_hz = dc.resolve("$link/actualSampleHz").as_f64().unwrap_or(0.0);
            if dc.resolve("$link/connected").as_bool() == Some(true) {
                right_badge = if actual_hz >= 1000.0 {
                    format!("{:.2} KHz", actual_hz / 1000.0)
                } else {
                    format!("{:.0} Hz", actual_hz.max(0.0))
                };
            }
            (bar_tone, short_lbl, parts.join(" · "))
        };

        let mut detail_id = None;
        if let Some((rank, title, brief, id, has_details)) = notices.get()
            && (rank == 3
                || (rank == 2 && tone != "danger")
                || (rank == 1 && !busy && !matches!(tone, "danger" | "warning")))
        {
            tone = match rank {
                3 => "danger",
                2 => "warning",
                _ => "success",
            };
            head = title;
            summary = brief;
            jump_page = None;
            detail_id = has_details.then_some(id);
            if !busy {
                right_badge.clear();
                if rank == 1 {
                    fraction = Some(1.);
                    right_badge = "100%".into();
                }
            }
        }
        if fast["connected"] == true {
            let status = &fast["statusSummary"];
            let alert = match status["tone"].as_str() {
                Some("danger" | "error") => Some(("danger", "故障", "faultBits")),
                Some("warning") if tone != "danger" => Some(("warning", "警告", "warningBits")),
                _ => None,
            };
            if let Some((level, text, key)) = alert {
                tone = level;
                head = text.into();
                summary = status[key]
                    .as_u64()
                    .filter(|n| *n != 0)
                    .map(|bits| format!("0x{bits:05X}"))
                    .unwrap_or_default();
                detail_id = None;
                jump_page = None;
            }
        }
        let period = match tone {
            "danger" => 900,
            "warning" => 2400,
            _ => 0,
        };
        if period_ms.get_untracked() != period {
            period_ms.set(period);
        }
        let peak = if tone == "danger" { 0xFF6565 } else { 0xFACC15 };
        let (bg_c, border_c, head_c, sub_c) = match tone {
            "danger" => (
                pal::CARD_BG,
                AdaptiveColor::rgb(0xED3131, 0xED3131),
                AdaptiveColor::rgb(0x390505, 0x390505),
                AdaptiveColor::rgb(0x390505, 0x390505),
            ),
            "warning" => (
                pal::CARD_BG,
                AdaptiveColor::rgb(0xEAB308, 0xCA8A04),
                AdaptiveColor::rgb(0x281A02, 0x281A02),
                AdaptiveColor::rgb(0x422006, 0x422006),
            ),
            "success" => (
                AdaptiveColor::rgb(0x16A34A, 0x15803D),
                AdaptiveColor::rgb(0x15803D, 0x22C55E),
                AdaptiveColor::rgb(0xFFFFFF, 0xFFFFFF),
                AdaptiveColor::rgb(0xDCFCE7, 0xDCFCE7),
            ),
            "accent" => (
                pal::PRIMARY,
                pal::PRIMARY_BORDER,
                pal::PRIMARY_FG,
                pal::PRIMARY_FG,
            ),
            _ => (
                pal::CARD_BG,
                pal::CONTROL_BORDER,
                pal::TEXT_SECONDARY,
                pal::TEXT_MUTED,
            ),
        };

        let c_jump = c.clone();
        let ws_for_jump = cur_ws.clone();
        let selected = c.notification_detail;
        let left_head = if let Some(dest) = jump_page {
            button()
                .flex()
                .flex_row()
                .items_center()
                .cursor(Cursor::Pointer)
                .on_press(move || {
                    c_jump.navigate_page(Some(&ws_for_jump), &dest);
                })
                .child(
                    text(format!("● {head}"))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(head_c),
                )
                .into_element()
        } else {
            text(format!("● {head}"))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(head_c)
                .into_element()
        };

        view()
            .app_class("shadow-2xs")
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .h(px(28.0))
            .px_3()
            .gap_2p5()
            .flex_shrink_0()
            .rounded(px(10.0))
            .bg(move || {
                if period == 0 {
                    return bg_c;
                }
                let rgb = breathing_rgb(peak, pulse.get());
                AdaptiveColor::rgb(rgb, rgb)
            })
            .border_1()
            .border_color(border_c)
            .overflow_hidden()
            .child(
                view()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2p5()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .child(left_head)
                    .when(!summary.is_empty(), |r| {
                        r.child(
                            text(summary)
                                .text_xs()
                                .text_color(sub_c)
                                .flex_1()
                                .min_w(px(0.))
                                .truncate(),
                        )
                    }),
            )
            .when_some(detail_id, |r, id| {
                r.child(
                    button()
                        .cursor(Cursor::Pointer)
                        .on_press(move || {
                            if let Some(item) = contents.get_untracked().get(&id) {
                                selected.set(Some(item.clone()));
                            }
                        })
                        .child(
                            text("查看详情")
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(head_c),
                        ),
                )
            })
            .when_some(fraction, |r, value| {
                r.child(
                    view()
                        .w(relative(0.24))
                        .max_w(px(300.))
                        .flex_shrink_0()
                        .h(px(7.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(head_c.opacity(0.19))
                        .child(
                            view()
                                .h_full()
                                .w(relative(value.clamp(0., 1.)))
                                .rounded_full()
                                .bg(head_c),
                        ),
                )
            })
            .when(!right_badge.is_empty(), |r| {
                r.child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .flex_shrink_0()
                        .when(fraction.is_some(), |slot| slot.w(px(48.)))
                        .child(
                            text(right_badge)
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(head_c),
                        ),
                )
            })
            .when_some(elapsed_seconds, |r, seconds| {
                r.child(text("·").text_xs().text_color(head_c)).child(
                    view()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_end()
                        .flex_shrink_0()
                        .w(px(48.))
                        .child(
                            text(format!("{seconds} s"))
                                .app_class("tabular-nums")
                                .text_xs()
                                .font_family(pal::FONT_MONO)
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(head_c),
                        ),
                )
            })
            .into_element()
    })
    .into_element()
}

fn intensity(seconds: f32, period_ms: u32) -> f32 {
    (1. + (std::f32::consts::TAU * seconds * 1000. / period_ms as f32).cos()) * 0.5
}

fn breathing_rgb(peak: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let end = (peak >> shift) & 255;
        (255. - (255 - end) as f32 * amount).round() as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn calibration_percentage_keeps_the_decimal_place_at_whole_values() {
        for (pct, label) in [
            (0., "0.0%"),
            (9.9, "9.9%"),
            (10., "10.0%"),
            (52.9, "52.9%"),
            (53., "53.0%"),
            (99.9, "99.9%"),
            (100., "100.0%"),
        ] {
            assert_eq!(calibration_percent(pct), label);
        }
    }

    #[test]
    fn calibration_progress_tracks_the_running_operation_and_disconnect() {
        let mut fast = json!({"connected":true,"workflows":[{"title":"电角度零位校准","phase":"running","progressPct":74,"elapsedSeconds":43,"scatterCount":256}]});
        assert_eq!(
            calibration_progress(&fast),
            Some((
                "电角度零位校准".into(),
                "进行中 · 256 个采样点".into(),
                74.,
                43
            ))
        );
        fast["workflows"][0] = json!({"id":"encoder_joint","title":"编码器标定","stage":5,"phase":"running","progressPct":27.5});
        assert_eq!(
            calibration_progress(&fast),
            Some(("编码器标定".into(), "电机轴标定中".into(), 27.5, 0))
        );
        fast["workflows"][0] =
            json!({"id":"encoder_joint","title":"编码器标定","phase":"running","progressPct":66});
        assert_eq!(
            calibration_progress(&fast),
            Some(("编码器标定".into(), "输出轴标定中".into(), 66., 0))
        );
        for phase in [
            "idle",
            "pending_confirm",
            "committed",
            "failed",
            "discarded",
        ] {
            fast["workflows"][0]["phase"] = json!(phase);
            assert!(calibration_progress(&fast).is_none());
        }
        fast["workflows"][0]["phase"] = json!("running");
        fast["connected"] = json!(false);
        assert!(calibration_progress(&fast).is_none());
    }

    #[test]
    fn breathing_passes_through_intermediate_shades() {
        for (peak, period) in [(0xFF6565, 900), (0xFACC15, 2400)] {
            let sample =
                |part: f32| breathing_rgb(peak, intensity(part * period as f32 / 1000., period));
            assert_eq!(sample(0.), peak);
            assert_ne!(sample(0.25), peak);
            assert_ne!(sample(0.25), 0xffffff);
            assert_eq!(sample(0.5), 0xffffff);
            assert!((intensity(period as f32 * 0.00075, period) - 0.5).abs() < 1e-5);
            assert_eq!(sample(1.), peak);
        }
    }
}
