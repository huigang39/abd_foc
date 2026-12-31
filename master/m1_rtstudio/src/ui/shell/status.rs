use super::*;

fn workflow_percent(pct: f64) -> String {
    format!("{pct:.1}%")
}

fn diagnostic_summary(diagnostics: &Value, card_id: &str) -> String {
    let cards = diagnostics["cards"].as_array();
    let direct = cards.and_then(|list| list.iter().find(|card| card["id"] == card_id));
    let (card, prefer_tone) = match (direct, card_id) {
        (Some(card), "faults") => (Some(card), Some("danger")),
        (Some(card), _) => (Some(card), None),
        (None, "warnings") => (
            cards.and_then(|list| list.iter().find(|card| card["id"] == "faults")),
            Some("warning"),
        ),
        _ => (None, None),
    };
    let items = card
        .and_then(|card| card["items"].as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let extract = |tone_filter: Option<&str>| {
        items
            .iter()
            .filter(|item| tone_filter.is_none_or(|t| item["tone"].as_str() == Some(t)))
            .filter_map(|item| item["text"].as_str())
            .filter(|name| !name.is_empty() && !name.starts_with("故障位 0x"))
            .collect::<Vec<_>>()
    };
    let mut names = extract(prefer_tone);
    if names.is_empty() && card_id == "faults" {
        names = extract(None);
    }
    if names.is_empty() {
        "请查看设备状态".into()
    } else {
        names.join(" · ")
    }
}

fn workflow_progress(fast: &Value, full: &Value) -> Option<(String, String, f64, u64)> {
    if fast["connected"] != true {
        return None;
    }
    let workflows = fast["workflows"].as_array()?;
    let wf = workflows.iter().find(|w| w["phase"] == "running")?;
    let mut title = wf["title"].as_str().unwrap_or("流程").to_owned();
    if let Some(label) = wf["activeVariantLabel"].as_str().filter(|v| !v.is_empty()) {
        title.push_str(" · ");
        title.push_str(label);
    }
    let detail = crate::ui::state::workflow::stage_description(wf, full);
    Some((
        title,
        detail,
        wf["progressPct"].as_f64().unwrap_or(0.).clamp(0., 100.),
        wf["elapsedSeconds"].as_u64().unwrap_or_default(),
    ))
}

pub(super) fn status_notice<'a>(
    _history: &'a [ToastItem],
    visible: &'a BTreeMap<u64, ToastItem>,
) -> Option<(u8, &'a ToastItem)> {
    visible
        .values()
        .filter(|item| item.tone == "success" && item.progress == Some(1.))
        .map(|item| (1, item))
        .max_by_key(|(rank, item)| (*rank, item.created_at))
}

fn pulse_period(tone: &str, busy: bool, thinking: bool) -> u32 {
    match tone {
        "danger" => 900,
        "warning" => 2400,
        "neutral" | "accent" if thinking && !busy => 3600,
        _ => 0,
    }
}

#[derive(Clone, PartialEq)]
struct StatusMain {
    tone: &'static str,
    head: String,
    summary: String,
    jump_page: Option<String>,
    jump_ws: String,
    detail_id: Option<u64>,
    sdo_reboot: Option<&'static str>,
    quota: String,
    db_path: String,
    period: u32,
    ai_pulse: bool,
    has_fraction: bool,
    has_right: bool,
}

#[derive(Clone, PartialEq)]
struct StatusRight {
    fraction: Option<f32>,
    right_badge: String,
    elapsed_seconds: Option<u64>,
}

const STATUS_DANGER_PEAK: u32 = 0xFF1A1A;
const STATUS_WARNING_PEAK: u32 = 0xFFE000;

fn status_palette(tone: &str) -> (AdaptiveColor, AdaptiveColor, AdaptiveColor, AdaptiveColor) {
    match tone {
        "danger" => (
            AdaptiveColor::rgb(STATUS_DANGER_PEAK, STATUS_DANGER_PEAK),
            pal::DANGER,
            AdaptiveColor::rgb(0x1A0000, 0x1A0000),
            AdaptiveColor::rgb(0x380000, 0x380000),
        ),
        "warning" => (
            AdaptiveColor::rgb(STATUS_WARNING_PEAK, STATUS_WARNING_PEAK),
            pal::WARNING,
            AdaptiveColor::rgb(0x1F1600, 0x1F1600),
            AdaptiveColor::rgb(0x3D2C00, 0x3D2C00),
        ),
        "success" | "accent" => (
            pal::primary(),
            pal::primary_border(),
            pal::primary_fg(),
            pal::primary_fg(),
        ),
        _ => (
            pal::card_bg(),
            pal::control_border(),
            pal::TEXT_SECONDARY,
            pal::TEXT_MUTED,
        ),
    }
}

fn runtime_bar_tone(raw_tone: &str) -> &'static str {
    match raw_tone {
        "danger" => "danger",
        "warning" => "warning",
        "success" => "success",
        _ => "neutral",
    }
}

fn render_unit_switcher(
    ctx: &StudioCtx,
    open: Signal<bool>,
    head_c: Memo<AdaptiveColor>,
) -> AnyElement {
    let units_sig = ctx.display_units;
    let c_pick = ctx.clone();
    popover()
        .open(move || open.get())
        .placement(Placement::Top)
        .align(Align::End)
        .offset(px(6.0))
        .on_open_change(move |ev: &PopoverEvent| {
            if let PopoverEvent::OpenChange(next, _) = ev {
                open.set(*next);
            }
        })
        .trigger(
            view()
                .test_id("status-unit-switcher")
                .focusable(true)
                .role(AccessibilityRole::Button)
                .app_class("transition-all duration-150 ease-out active:scale-[0.97]")
                .flex()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .h(px(20.0))
                .px_2()
                .gap_1()
                .rounded(px(6.0))
                .cursor(Cursor::Pointer)
                .bg(move || head_c.get().opacity(0.08))
                .border_1()
                .border_color(move || head_c.get().opacity(0.18))
                .hover(move |h| h.bg(move || head_c.get().opacity(0.16)))
                .child(
                    icon_svg("sliders", 11.0)
                        .flex_shrink_0()
                        .text_color(move || head_c.get()),
                )
                .child(dynamic(move || {
                    text(units_sig.get().summary_label())
                        .app_class("tabular-nums")
                        .font_family(pal::FONT_MONO)
                        .text_size(px(11.0))
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || head_c.get())
                        .into_element()
                }))
                .child(
                    icon_svg("chevron-down", 10.0)
                        .flex_shrink_0()
                        .text_color(move || head_c.get().opacity(0.75)),
                ),
        )
        .child(dynamic(move || {
            let current = units_sig.get();
            let mut list = view()
                .app_class(crate::ui::theme::POPOVER_CLASS)
                .flex()
                .flex_col()
                .w(px(224.0))
                .p(px(6.0))
                .gap(px(2.0))
                .rounded(px(10.0))
                .bg(pal::POPOVER_BG)
                .border_1()
                .border_color(pal::control_border());
            for option in crate::ui::state::DisplayUnits::ALL {
                let selected = current == option;
                let owner = c_pick.clone();
                list = list.child(
                    button()
                        .selected(selected)
                        .app_class("transition-colors duration-100 ease-out")
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .w_full()
                        .px_2()
                        .py_1p5()
                        .gap_2()
                        .rounded(px(6.5))
                        .cursor(Cursor::Pointer)
                        .bg(if selected {
                            pal::brand_soft()
                        } else {
                            AdaptiveColor::TRANSPARENT
                        })
                        .hover(move |h| {
                            h.bg(if selected {
                                pal::brand_soft()
                            } else {
                                pal::HOVER_SURFACE
                            })
                        })
                        .on_press(move || {
                            owner.set_display_units(option);
                            open.set(false);
                        })
                        .child(
                            text(option.title())
                                .text_xs()
                                .font_weight(if selected {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(pal::TEXT_PRIMARY),
                        )
                        .child(
                            view()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(
                                    text(option.summary_label())
                                        .font_family(pal::FONT_MONO)
                                        .text_size(px(11.0))
                                        .text_color(if selected {
                                            pal::brand_ink()
                                        } else {
                                            pal::TEXT_MUTED
                                        }),
                                )
                                .child(
                                    view()
                                        .w(px(14.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .when(selected, |v| {
                                            v.child(
                                                icon_svg("check", 12.0)
                                                    .text_color(pal::brand_ink()),
                                            )
                                        }),
                                ),
                        ),
                );
            }
            list.into_element()
        }))
        .into_element()
}

pub(super) fn render_status_bar(ctx: &StudioCtx) -> AnyElement {
    let c = ctx.clone();
    let unit_pop_open = signal(false);
    let contents = ctx.toast_contents;
    let history = ctx.notifications;
    let notices = computed(move || {
        history.with(|items| {
            contents.with(|visible| {
                status_notice(items, visible).map(|(rank, item)| {
                    (
                        rank,
                        item.title.clone(),
                        item.summary(),
                        item.id,
                        item.has_details(),
                        item.key.as_deref() == Some(crate::ui::state::REBUILD_NOTICE_KEY),
                    )
                })
            })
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
    let startup_sig = c.startup;
    let startup_pending =
        computed(move || startup_sig.get() != crate::ui::cli_client::StartupStage::Ready);
    let startup_elapsed = signal(0_u64);
    let startup_started = std::time::Instant::now();
    effect(move || {
        if !startup_pending.get() {
            return;
        }
        spawn(async move {
            loop {
                let secs = startup_started.elapsed().as_secs();
                if startup_elapsed.get_untracked() != secs {
                    startup_elapsed.set(secs);
                }
                if !startup_pending.get_untracked() {
                    break;
                }
                nsh_core::element::timer(std::time::Duration::from_millis(250)).await;
            }
        });
    });
    let c_state = c.clone();
    let state = computed(move || {
        let c = &c_state;
        let wb = c.workbench.get();
        let cur_ws = c.active_workspace.get();
        let job = c
            .active_job
            .get()
            .or_else(|| c.startup_label().map(str::to_owned));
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
        let is_sidebar_ws = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&cur_ws)))
            .is_some_and(|w| w["kind"].as_str() == Some("sidebar_pages"));
        let is_dock_ws = wb["workspaces"]
            .as_array()
            .and_then(|arr| arr.iter().find(|w| w["id"].as_str() == Some(&cur_ws)))
            .is_some_and(|w| w["kind"].as_str() == Some("dock_area"));

        let running_wf = workflow_progress(&fast, &lf);

        let mut jump_page: Option<String> = None;
        let mut right_badge = String::new();
        let mut elapsed_seconds = None;

        let progress = c.job_progress.get();
        let mut fraction = progress.as_ref().map(|p| p.percent as f32 / 100.);
        let has_job = job.is_some();
        let busy = has_job || running_wf.is_some();
        let sdo_reboot = (!busy)
            .then(|| sdo_reboot_notice(fast["connected"] == true, &lf))
            .flatten();
        let (mut tone, mut head, mut summary) = if let Some(job_title) = job {
            if let Some(p) = &progress {
                right_badge = format!("{}%", p.percent);
                elapsed_seconds = Some(p.seconds);
                ("neutral", job_title, p.detail.clone())
            } else if c.startup.get() != crate::ui::cli_client::StartupStage::Ready {
                let sp = c.startup_progress.get();
                fraction = Some(sp.percent as f32 / 100.0);
                right_badge = format!("{}%", sp.percent);
                elapsed_seconds = Some(startup_elapsed.get());
                ("neutral", job_title, sp.detail)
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
                ("neutral", job_title, proj)
            }
        } else if let Some((title, detail, pct, seconds)) = running_wf {
            fraction = Some(pct as f32 / 100.);
            right_badge = workflow_percent(pct);
            elapsed_seconds = Some(seconds);
            ("success", title, detail)
        } else if is_sidebar_ws {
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
                .resolve(sb["mcuPath"].as_str().unwrap_or("$code/project/board/mcu"))
                .as_str()
                .unwrap_or("")
                .to_owned();

            let mut parts: Vec<String> = Vec::new();
            let (t, h) = if dirty {
                ("neutral", "未保存".to_owned())
            } else {
                ("neutral", "就绪".to_owned())
            };

            if !proj.is_empty() {
                parts.push(proj);
            }
            if !mcu.is_empty() {
                parts.push(mcu);
            }
            if let Some(last_bld) = dc.resolve("$code/lastBuildStatus").as_str()
                && !last_bld.is_empty()
            {
                parts.push(last_bld.to_owned());
            }
            (t, h, parts.join(" · "))
        } else if !is_dock_ws && cur_ws != "test" && fast["connected"] != true {
            let proj = dc
                .resolve(
                    sb["projectNamePath"]
                        .as_str()
                        .unwrap_or("$code/projectName"),
                )
                .as_str()
                .unwrap_or("")
                .to_owned();
            ("neutral", "就绪".to_owned(), proj)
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
            let bar_tone = if fast["connected"] == true {
                runtime_bar_tone(raw_tone)
            } else {
                "neutral"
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
            if !conn_sum.is_empty() {
                parts.push(conn_sum);
            }
            if dc.resolve("$code/dirty").as_bool() == Some(true) {
                parts.push("工程未保存".into());
            }
            (bar_tone, short_lbl, parts.join(" · "))
        };

        let mut detail_id = None;
        if let Some((rank, title, brief, id, has_details, rebuild)) = notices.get()
            && !rebuild
            && rank == 1
            && !busy
            && tone == "neutral"
        {
            head = title;
            summary = brief;
            jump_page = None;
            detail_id = has_details.then_some(id);
            fraction = Some(1.);
            right_badge = "100%".into();
        }
        if !has_job && fast["connected"] == true {
            let status = &fast["statusSummary"];
            let alert = match status["tone"].as_str() {
                Some("danger" | "error") => Some(("danger", "故障", "faults")),
                Some("warning") if tone != "danger" => Some(("warning", "警告", "warnings")),
                _ => None,
            };
            if let Some((level, text, card_id)) = alert {
                tone = level;
                head = text.into();
                summary = diagnostic_summary(&c.device_diagnostics.get(), card_id);
                detail_id = None;
                jump_page = None;
            }
        }
        let thinking = c.assistant_thinking.get();
        let quota = if cur_ws == "assistant" {
            c.assistant_quota.get()
        } else {
            String::new()
        };
        let db_path = if cur_ws == "database" {
            c.database_db_path.get()
        } else {
            String::new()
        };
        let period = pulse_period(tone, busy, thinking);
        let ai_pulse = period != 0 && !matches!(tone, "danger" | "warning");
        if ai_pulse {
            tone = "accent";
        }
        (
            StatusMain {
                tone,
                head,
                summary,
                jump_page,
                jump_ws: cur_ws,
                detail_id,
                sdo_reboot,
                quota,
                db_path,
                period,
                ai_pulse,
                has_fraction: fraction.is_some(),
                has_right: !right_badge.is_empty() || elapsed_seconds.is_some(),
            },
            StatusRight {
                fraction,
                right_badge,
                elapsed_seconds,
            },
        )
    });
    let main_memo = computed(move || state.get().0);
    let right_memo = computed(move || state.get().1);
    effect(move || {
        let period = main_memo.get().period;
        if period_ms.get_untracked() != period {
            period_ms.set(period);
        }
    });
    let tone_memo = computed(move || main_memo.with(|m| (m.tone, m.period, m.ai_pulse)));
    let head_c_memo = computed(move || status_palette(tone_memo.get().0).2);
    let c_bar = c.clone();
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
            let (tone, period, ai_pulse) = tone_memo.get();
            let bg_c = status_palette(tone).0;
            if period == 0 {
                return bg_c;
            }
            if ai_pulse {
                return thinking_color(bg_c, pulse.get());
            }
            let peak = if tone == "danger" {
                STATUS_DANGER_PEAK
            } else {
                STATUS_WARNING_PEAK
            };
            let rgb = breathing_rgb(0xFFFFFF, peak, pulse.get());
            AdaptiveColor::rgb(rgb, rgb)
        })
        .border_1()
        .border_color(move || status_palette(tone_memo.get().0).1)
        .child(dynamic(move || {
            let StatusMain {
                tone,
                head,
                summary,
                jump_page,
                jump_ws,
                detail_id,
                sdo_reboot,
                quota,
                db_path,
                has_fraction,
                has_right,
                ..
            } = main_memo.get();
            let (_, _, head_c, sub_c) = status_palette(tone);
            let right_c = head_c;
            let c_jump = c_bar.clone();
            let selected = c_bar.notification_detail;
            let left_head = if let Some(dest) = jump_page {
                button()
                    .flex()
                    .flex_row()
                    .items_center()
                    .cursor(Cursor::Pointer)
                    .on_press(move || {
                        c_jump.navigate_page(Some(&jump_ws), &dest);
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
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .flex_1()
                .min_w(px(0.0))
                .gap_2p5()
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
                .when(!quota.is_empty(), |r| {
                    r.child(
                        text(quota)
                            .text_xs()
                            .app_class("tabular-nums")
                            .text_color(sub_c)
                            .max_w(relative(0.28))
                            .truncate(),
                    )
                })
                .when(!db_path.is_empty(), |r| {
                    r.child(
                        text(db_path)
                            .text_xs()
                            .font_family(pal::FONT_MONO)
                            .text_color(sub_c)
                            .max_w(relative(0.45))
                            .truncate(),
                    )
                })
                .when_some(sdo_reboot, |r, notice| {
                    let (pill_bg, pill_bd, warn_c) = match tone {
                        "warning" => (
                            AdaptiveColor::rgb(0x1F1600, 0x1F1600).opacity(0.10),
                            AdaptiveColor::rgb(0x3D2C00, 0x3D2C00).opacity(0.28),
                            AdaptiveColor::rgb(0x1F1600, 0x1F1600),
                        ),
                        "neutral" | "info" => {
                            (pal::WARNING_SOFT, pal::WARNING_BORDER, pal::WARNING)
                        }
                        _ => (
                            AdaptiveColor::rgb(0xFFF6D6, 0x332604),
                            AdaptiveColor::rgb(0xE6B800, 0xC49400),
                            AdaptiveColor::rgb(0x9E6B00, 0xFFD426),
                        ),
                    };
                    r.child(
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_shrink_0()
                            .max_w(relative(0.65))
                            .h(px(20.0))
                            .px_2()
                            .gap_1p5()
                            .rounded(px(6.0))
                            .bg(pill_bg)
                            .border_1()
                            .border_color(pill_bd)
                            .child(
                                icon_svg("triangle-alert", 13.)
                                    .text_color(warn_c)
                                    .flex_shrink_0(),
                            )
                            .child(
                                text(notice)
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(warn_c)
                                    .min_w(px(0.))
                                    .truncate(),
                            ),
                    )
                })
                .when_some(detail_id, |r, id| {
                    r.child(
                        button()
                            .cursor(Cursor::Pointer)
                            .on_press(move || {
                                let item = history
                                    .get_untracked()
                                    .into_iter()
                                    .find(|item| item.id == id)
                                    .or_else(|| contents.get_untracked().get(&id).cloned());
                                if item.is_some() {
                                    selected.set(item);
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
                .when(has_fraction, |r| {
                    r.child(
                        view()
                            .w(relative(0.24))
                            .max_w(px(300.))
                            .flex_shrink_0()
                            .h(px(7.))
                            .rounded_full()
                            .overflow_hidden()
                            .bg(right_c.opacity(0.19))
                            .child(dynamic(move || {
                                let value = right_memo.get().fraction.unwrap_or(0.);
                                view()
                                    .app_class("transition-all duration-200 ease-out")
                                    .h_full()
                                    .w(relative(value.clamp(0., 1.)))
                                    .rounded_full()
                                    .bg(right_c)
                                    .into_element()
                            })),
                    )
                })
                .when(has_right, |r| {
                    r.child(dynamic(move || {
                        let StatusRight {
                            fraction,
                            right_badge,
                            elapsed_seconds,
                        } = right_memo.get();
                        view()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2p5()
                            .flex_shrink_0()
                            .when(!right_badge.is_empty(), |r| {
                                r.child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_end()
                                        .flex_shrink_0()
                                        .when(fraction.is_some(), |slot| slot.min_w(px(48.)))
                                        .child(
                                            text(right_badge)
                                                .app_class("tabular-nums")
                                                .text_xs()
                                                .font_family(pal::FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(right_c),
                                        ),
                                )
                            })
                            .when_some(elapsed_seconds, |r, seconds| {
                                r.child(text("·").text_xs().text_color(right_c)).child(
                                    view()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_end()
                                        .flex_shrink_0()
                                        .min_w(px(48.))
                                        .child(
                                            text(format!("{seconds} s"))
                                                .app_class("tabular-nums")
                                                .text_xs()
                                                .font_family(pal::FONT_MONO)
                                                .font_weight(FontWeight::SEMIBOLD)
                                                .text_color(right_c),
                                        ),
                                )
                            })
                            .into_element()
                    }))
                })
                .into_element()
        }))
        .child(render_unit_switcher(&c, unit_pop_open, head_c_memo))
        .into_element()
}

fn intensity(seconds: f32, period_ms: u32) -> f32 {
    (1. + (std::f32::consts::TAU * seconds * 1000. / period_ms as f32).cos()) * 0.5
}

fn thinking_color(mut base: AdaptiveColor, amount: f32) -> AdaptiveColor {
    let mix = ((amount - 0.04) / 0.92).clamp(0., 1.);
    if mix >= 1. {
        return base;
    }
    base.light.l = 1. - (1. - base.light.l) * mix;
    base.light.a = 1.;
    let dark_floor = 0.14_f32;
    base.dark.l = dark_floor + (base.dark.l - dark_floor) * mix;
    base.dark.a = 1.;
    base
}

fn breathing_rgb(base: u32, peak: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let start = ((base >> shift) & 255) as f32;
        let end = ((peak >> shift) & 255) as f32;
        (start + (end - start) * amount).round().clamp(0., 255.) as u32
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn sdo_value_f64(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_bool().map(|b| if b { 1.0 } else { 0.0 }))
}

fn sdo_values_equal(a: &Value, b: &Value) -> bool {
    match (sdo_value_f64(a), sdo_value_f64(b)) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-5 * x.abs().max(y.abs()).max(1.0),
        _ => a == b,
    }
}

fn is_tuning_sdo(entry: &Value) -> bool {
    matches!(
        entry["sdoId"].as_u64(),
        Some(
            0x4202
                | 0x4203
                | 0x4204
                | 0x4205
                | 0x420C
                | 0x420D
                | 0x420E
                | 0x420F
                | 0x4210
                | 0x3104
                | 0x4302
                | 0x4303
                | 0x4304
                | 0x4305
                | 0x4402
                | 0x4403
                | 0x4440
                | 0x4404
                | 0x4405
                | 0x4470
                | 0x4503
                | 0x4530
                | 0x4540
                | 0x9302
        )
    )
}

fn sdo_reboot_notice(connected: bool, full: &Value) -> Option<&'static str> {
    if !connected
        || full["connected"] != true
        || !matches!(full["sdoSource"].as_str(), Some("firmware" | "coe"))
    {
        return None;
    }
    let entries = full["sdoEntries"].as_array()?;
    let mut has_staged = false;
    let mut has_saved_pending = false;
    for entry in entries {
        if entry["writable"] != true
            || entry["readback"] == true
            || entry["preview"] == true
            || entry["activeValue"].is_null()
        {
            continue;
        }
        let active = &entry["activeValue"];
        let reboot_param = entry["requiresReboot"]
            .as_bool()
            .unwrap_or_else(|| !is_tuning_sdo(entry));
        if !reboot_param {
            continue;
        }
        if entry["modified"] == true && !sdo_values_equal(&entry["value"], active) {
            has_staged = true;
        } else if !entry["savedValue"].is_null() && !sdo_values_equal(&entry["savedValue"], active)
        {
            has_saved_pending = true;
        }
    }
    if has_staged {
        Some("SDO 需保存并重启生效")
    } else if has_saved_pending {
        Some("SDO 已保存, 重启后生效")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_status_bar_only_turns_primary_green_when_enabled() {
        let mut disabled = json!({
            "transport": "ethernet",
            "statusSummary": { "state": "disabled" }
        });
        crate::diagnostics::decorate(&mut disabled);
        let disabled_tone = runtime_bar_tone(
            disabled["statusSummary"]["tone"]
                .as_str()
                .unwrap_or("neutral"),
        );
        assert_eq!(disabled_tone, "neutral");
        assert_eq!(status_palette(disabled_tone).0, pal::card_bg());

        let mut enabled = json!({
            "transport": "ethernet",
            "statusSummary": { "state": "enabled" }
        });
        crate::diagnostics::decorate(&mut enabled);
        let enabled_tone = runtime_bar_tone(
            enabled["statusSummary"]["tone"]
                .as_str()
                .unwrap_or("neutral"),
        );
        assert_eq!(enabled_tone, "success");
        assert_eq!(
            status_palette(enabled_tone),
            (
                pal::primary(),
                pal::primary_border(),
                pal::primary_fg(),
                pal::primary_fg(),
            )
        );
    }

    #[test]
    fn ai_pulse_preserves_alerts_and_other_tasks() {
        let base = pal::primary();
        let trough = thinking_color(base, intensity(1.8, 3600));
        assert_eq!(trough.light.l, 1.);
        assert!(trough.dark.l < 0.25);
        assert_eq!(thinking_color(base, intensity(0., 3600)), base);
        assert_eq!(pulse_period("neutral", false, true), 3600);
        assert_eq!(pulse_period("neutral", false, false), 0);
        assert_eq!(pulse_period("accent", true, true), 0);
        assert_eq!(pulse_period("success", false, true), 0);
        assert_eq!(pulse_period("warning", false, true), 2400);
        assert_eq!(pulse_period("danger", false, true), 900);
    }
    #[test]
    fn status_notice_ignores_host_errors_and_warnings_and_only_surfaces_completed_jobs() {
        let failure = ToastItem {
            id: 7,
            key: None,
            tone: "danger".into(),
            resolved: false,
            title: "启动流程失败".into(),
            detail: "请先失能, 再启动辨识.".into(),
            progress: None,
            created_at: std::time::Instant::now(),
        };
        let success = ToastItem {
            id: 8,
            tone: "success".into(),
            title: "增量编译完成".into(),
            progress: Some(1.),
            ..failure.clone()
        };
        let warning = ToastItem {
            id: 9,
            key: None,
            tone: "warning".into(),
            title: "请先断开设备连接".into(),
            detail: String::new(),
            ..failure.clone()
        };
        let mut visible = BTreeMap::from([
            (failure.id, failure.clone()),
            (warning.id, warning.clone()),
            (success.id, success.clone()),
        ]);
        let history = vec![failure.clone(), warning, success.clone()];
        let (rank, item) = status_notice(&history, &visible).unwrap();
        assert_eq!(rank, 1);
        assert_eq!(item.id, 8);
        visible.remove(&success.id);
        assert!(status_notice(&history, &visible).is_none());
        visible.clear();
        assert!(status_notice(&history, &visible).is_none());
    }

    #[test]
    fn status_bar_uses_decoded_faults_and_warnings_from_the_active_profile() {
        let fast = json!({"diagnostics":{"cards":[
            {"id":"warnings","items":[{"text":"电机温度过高"}]},
            {"id":"faults","meta":"0x00000810","items":[
                {"text":"指令超时或无效"}, {"text":"电角度零位未校准"}
            ]}
        ]}});
        assert_eq!(
            diagnostic_summary(&fast["diagnostics"], "faults"),
            "指令超时或无效 · 电角度零位未校准"
        );
        assert_eq!(
            diagnostic_summary(&fast["diagnostics"], "warnings"),
            "电机温度过高"
        );
        let merged = json!({"diagnostics":{"cards":[
            {"id":"faults","items":[
                {"text":"电压 · 母线过压","tone":"danger"},
                {"text":"温度 · 驱动板过温","tone":"warning"}
            ]}
        ]}});
        assert_eq!(
            diagnostic_summary(&merged["diagnostics"], "faults"),
            "电压 · 母线过压"
        );
        assert_eq!(
            diagnostic_summary(&merged["diagnostics"], "warnings"),
            "温度 · 驱动板过温"
        );
        let unknown = json!({"diagnostics":{"cards":[
            {"id":"faults","items":[{"text":"故障位 0x80000000"}]}
        ]}});
        assert_eq!(
            diagnostic_summary(&unknown["diagnostics"], "faults"),
            "请查看设备状态"
        );
        assert_eq!(
            diagnostic_summary(&Value::Null, "warnings"),
            "请查看设备状态"
        );
    }

    #[test]
    fn workflow_percentage_keeps_the_decimal_place_at_whole_values() {
        for (pct, label) in [
            (0., "0.0%"),
            (9.9, "9.9%"),
            (10., "10.0%"),
            (52.9, "52.9%"),
            (53., "53.0%"),
            (99.9, "99.9%"),
            (100., "100.0%"),
        ] {
            assert_eq!(workflow_percent(pct), label);
        }
    }

    #[test]
    fn bottom_bar_reports_the_running_phase_with_the_active_velocity_limit() {
        let full = json!({"sdoEntries":[{"id":"sdo.9302","value":0.5,"activeValue":2.0}]});
        let mut fast = json!({"connected":true,"workflows":[{
            "phase":"running","title":"摩擦辨识","id":"friction_id",
            "progressView":{"levelsRadS":[0.02,0.05,0.10,0.20,0.50,1,2,3.5,5],"preloadTrials":2},
            "stage":83,"progressPct":18.9
        }]});
        let detail = |fast: &Value| workflow_progress(fast, &full).unwrap().1;
        assert_eq!(detail(&fast), "反向静摩擦启动 · 第 3/3 次 · 等待静止");
        fast["workflows"][0]["stage"] = json!(82);
        fast["workflows"][0]["progressPct"] = json!(94.5);
        assert_eq!(
            detail(&fast),
            "第 2/2 轮 · 第 7/7 档 · 反向 2.00 rad/s · 采集电流"
        );
        fast["workflows"][0] =
            json!({"phase":"running","id":"harmonic_reducer_torque_ripple","stage":2});
        assert_eq!(detail(&fast), "减速至静止, 准备反转");
        fast["workflows"][0] = json!({"phase":"running","id":"load_torque_zero",
            "stage":5,"progressPct":91.6,"progressView":{"warmupCycles":3,"pairs":3}});
        assert_eq!(detail(&fast), "第 3/3 组 · 反向回位 · 采集静态力矩");
        fast["workflows"][0] = json!({"phase":"running","id":"electrical_zero","stage":2,
            "progressView":{"firstStage":1,"labels":["强拖对齐","正向扫角","反向扫角"]}});
        assert_eq!(detail(&fast), "正向扫角");
    }

    #[test]
    fn workflow_progress_tracks_the_running_operation_and_disconnect() {
        let mut fast = json!({"connected":true,"workflows":[{"title":"电角度零位校准","phase":"running","progressPct":0,"elapsedSeconds":4,"feedbackSeen":false,"scatterCount":256}]});
        assert_eq!(
            workflow_progress(&fast, &Value::Null),
            Some(("电角度零位校准".into(), "等待设备响应".into(), 0., 4))
        );
        fast["workflows"][0] = json!({"title":"电角度零位校准","phase":"running","progressPct":74,"elapsedSeconds":43,"scatterCount":256});
        assert_eq!(
            workflow_progress(&fast, &Value::Null),
            Some(("电角度零位校准".into(), "进行中".into(), 74., 43))
        );
        fast["workflows"][0] = json!({
            "id":"test","title":"检测","phase":"running","stage":5,"progressPct":27.5,
            "progressView":{"type":"segments","perRow":8,"stepPercent":6,
                "rows":[{"status":"采集中"},{"status":"检查中"}]}
        });
        assert_eq!(
            workflow_progress(&fast, &Value::Null),
            Some(("检测".into(), "采集中".into(), 27.5, 0))
        );
        fast["workflows"][0]["stage"] = json!(0);
        fast["workflows"][0]["progressPct"] = json!(66);
        assert_eq!(
            workflow_progress(&fast, &Value::Null),
            Some(("检测".into(), "检查中".into(), 66., 0))
        );
        for phase in [
            "idle",
            "pending_confirm",
            "committed",
            "failed",
            "discarded",
        ] {
            fast["workflows"][0]["phase"] = json!(phase);
            assert!(workflow_progress(&fast, &Value::Null).is_none());
        }
        fast["workflows"][0]["phase"] = json!("running");
        fast["connected"] = json!(false);
        assert!(workflow_progress(&fast, &Value::Null).is_none());
    }

    #[test]
    fn breathing_passes_through_intermediate_shades() {
        let base = 0xFFFFFF;
        for (peak, period) in [(STATUS_DANGER_PEAK, 900), (STATUS_WARNING_PEAK, 2400)] {
            let sample = |part: f32| {
                breathing_rgb(base, peak, intensity(part * period as f32 / 1000., period))
            };
            assert_eq!(sample(0.), peak);
            assert_ne!(sample(0.25), peak);
            assert_ne!(sample(0.25), base);
            assert_eq!(sample(0.5), base);
            assert!((intensity(period as f32 * 0.00075, period) - 0.5).abs() < 1e-5);
            assert_eq!(sample(1.), peak);
        }
    }

    #[test]
    fn sdo_reboot_notice_tracks_staged_and_saved_pending_reboot_only() {
        let mut full = json!({
            "connected": true,
            "sdoSource": "firmware",
            "sdoEntries": [
                {
                    "id": "sdo.6102",
                    "sdoId": 0x6102,
                    "writable": true,
                    "preview": false,
                    "value": 1.0,
                    "savedValue": 0.0,
                    "activeValue": 0.0,
                    "modified": true
                }
            ]
        });
        assert_eq!(sdo_reboot_notice(true, &full), Some("SDO 需保存并重启生效"));
        full["sdoEntries"][0]["savedValue"] = json!(1.0);
        full["sdoEntries"][0]["modified"] = json!(false);
        assert_eq!(
            sdo_reboot_notice(true, &full),
            Some("SDO 已保存, 重启后生效")
        );
        full["sdoEntries"][0]["activeValue"] = json!(1.0);
        assert_eq!(sdo_reboot_notice(true, &full), None);

        let tuning_only = json!({
            "connected": true,
            "sdoSource": "firmware",
            "sdoEntries": [
                {
                    "id": "sdo.4203",
                    "sdoId": 0x4203,
                    "writable": true,
                    "preview": false,
                    "value": 1.0,
                    "savedValue": 1.0,
                    "activeValue": 0.0,
                    "modified": false
                },
                {
                    "id": "sdo.7201",
                    "sdoId": 0x7201,
                    "writable": true,
                    "preview": false,
                    "requiresReboot": false,
                    "value": 0.85,
                    "savedValue": 0.85,
                    "activeValue": 0.5,
                    "modified": false
                }
            ]
        });
        assert_eq!(sdo_reboot_notice(true, &tuning_only), None);
        assert_eq!(sdo_reboot_notice(false, &full), None);
    }

    #[test]
    fn status_bar_stays_neutral_while_building_after_build_and_when_unsaved() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, PressEvent, element::Root};

        thread_local! {
            static STEP: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
        }
        STEP.with(|s| s.set(0));

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct StatusBarProbeProps {}

        #[component]
        fn StatusBarProbe(_props: StatusBarProbeProps, _cx: Scope<NoEvent>) -> impl IntoElement {
            let wb = json!({
                "workspaces": [
                    { "id": "configure", "kind": "sidebar_pages", "groups": [] }
                ]
            });
            let ctx = StudioCtx::new_headless(wb, true);
            ctx.code_state.set(Rc::new(json!({
                "dirty": true,
                "projectName": "NEO_75H_KW",
                "validation": { "totalErrors": 0, "totalWarnings": 0 }
            })));
            let c_act = ctx.clone();
            view()
                .test_id("status-probe-driver")
                .on_press(move || match STEP.with(|s| s.get()) {
                    1 => {
                        let _ =
                            c_act.start_job("project.build", "job:build", "正在增量编译固件...");
                    }
                    2 => {
                        c_act.finish_job("job:build", "success", "增量编译完成", "D:/out");
                    }
                    _ => {}
                })
                .child(render_status_bar(&ctx))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.), px(60.)));
        core.mount_root(&Root::new::<StatusBarProbe>(StatusBarProbeProps::default));
        let mounted = core.commit().unwrap();
        let driver_id = mounted
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("status-probe-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();
        let primary_light = nsh_core::Color::from(pal::primary().light);
        let primary_dark = nsh_core::Color::from(pal::primary().dark);
        let assert_no_green_bar = |batch: &nsh_core::MountBatch, label: &str| {
            for item in &batch.items {
                if let MountItem::ViewStyle { style, .. } = item {
                    assert_ne!(
                        style.background_color, primary_light,
                        "status bar must not use light primary green background in {label}"
                    );
                    assert_ne!(
                        style.background_color, primary_dark,
                        "status bar must not use dark primary green background in {label}"
                    );
                }
            }
        };
        assert_no_green_bar(&mounted, "unsaved state");
        assert!(mounted.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 未保存"
        )));

        STEP.with(|s| s.set(1));
        core.component_event(
            driver_id,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::Press(PressEvent::default()),
        );
        let building = core.commit().expect("building update");
        assert_no_green_bar(&building, "building state");
        assert!(building.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 正在增量编译固件..."
        )));

        STEP.with(|s| s.set(2));
        core.component_event(
            driver_id,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::Press(PressEvent::default()),
        );
        let finished = core.commit().expect("build finished update");
        assert_no_green_bar(&finished, "post-build completion state");
        assert!(finished.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 增量编译完成"
        )));
    }

    #[test]
    fn host_errors_and_warnings_leave_status_bar_unchanged_while_device_alerts_flash() {
        use nsh_core::{ApproxTextEngine, Core, MountItem, PressEvent, element::Root};

        thread_local! {
            static ALERT_STEP: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
        }
        ALERT_STEP.with(|s| s.set(0));

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Props)]
        struct HostVsDeviceStatusProps {}

        #[component]
        fn HostVsDeviceStatusProbe(
            _props: HostVsDeviceStatusProps,
            _cx: Scope<NoEvent>,
        ) -> impl IntoElement {
            let wb = json!({
                "workspaces": [
                    { "id": "configure", "kind": "sidebar_pages", "groups": [] },
                    { "id": "operate", "kind": "dock_area", "panels": [] }
                ]
            });
            let ctx = StudioCtx::new_headless(wb, true);
            ctx.code_state.set(Rc::new(json!({
                "dirty": false,
                "projectName": "FSANeo",
                "validation": {
                    "totalErrors": 1,
                    "totalWarnings": 1,
                    "firstErrorMessage": "极对数无效"
                }
            })));
            let c_act = ctx.clone();
            view()
                .test_id("host-vs-device-driver")
                .on_press(move || match ALERT_STEP.with(|s| s.get()) {
                    1 => {
                        c_act.active_workspace.set("operate".into());
                        c_act.link_fast.set(Rc::new(json!({
                            "connected": true,
                            "transport": "ethernet",
                            "recordingError": "磁盘空间不足",
                            "statusSummary": {
                                "state": "enabled",
                                "shortLabel": "使能",
                                "tone": "success"
                            }
                        })));
                    }
                    2 => {
                        c_act.push_toast("warning", "请先断开设备连接", "断开后可切换通信方式");
                        c_act.push_toast("danger", "启动流程失败", "请先失能, 再启动辨识.");
                    }
                    3 => {
                        c_act.link_fast.set(Rc::new(json!({
                            "connected": true,
                            "statusSummary": {
                                "state": "warning",
                                "shortLabel": "警告",
                                "tone": "warning"
                            }
                        })));
                    }
                    4 => {
                        c_act.link_fast.set(Rc::new(json!({
                            "connected": true,
                            "statusSummary": {
                                "state": "fault",
                                "shortLabel": "故障",
                                "tone": "danger"
                            }
                        })));
                    }
                    _ => {}
                })
                .child(render_status_bar(&ctx))
        }

        let mut core = Core::new(ApproxTextEngine, Size::new(px(900.), px(60.)));
        core.mount_root(&Root::new::<HostVsDeviceStatusProbe>(
            HostVsDeviceStatusProps::default,
        ));
        let mounted = core.commit().unwrap();
        let driver_id = mounted
            .items
            .iter()
            .find_map(|item| match item {
                MountItem::ViewProps { id, props }
                    if props.test_id.as_deref() == Some("host-vs-device-driver") =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .unwrap();

        let danger_peak =
            nsh_core::Color::from(AdaptiveColor::rgb(STATUS_DANGER_PEAK, STATUS_DANGER_PEAK).light);
        let warning_peak = nsh_core::Color::from(
            AdaptiveColor::rgb(STATUS_WARNING_PEAK, STATUS_WARNING_PEAK).light,
        );
        let primary_light = nsh_core::Color::from(pal::primary().light);
        let has_bg = |batch: &nsh_core::MountBatch, target: nsh_core::Color| {
            batch.items.iter().any(|item| {
                matches!(item, MountItem::ViewStyle { style, .. } if style.background_color == target)
            })
        };

        assert!(!has_bg(&mounted, danger_peak));
        assert!(!has_bg(&mounted, warning_peak));
        assert!(mounted.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 就绪"
        )));

        ALERT_STEP.with(|s| s.set(1));
        core.component_event(
            driver_id,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::Press(PressEvent::default()),
        );
        let enabled = core.commit().expect("enabled update");
        assert!(has_bg(&enabled, primary_light));
        assert!(enabled.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 使能"
        )));

        ALERT_STEP.with(|s| s.set(2));
        core.component_event(
            driver_id,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::Press(PressEvent::default()),
        );
        if let Some(batch) = core.commit() {
            assert!(!has_bg(&batch, danger_peak) && !has_bg(&batch, warning_peak));
            assert!(!batch.items.iter().any(|item| matches!(
                item,
                MountItem::Text { text, .. }
                    if text.text.contains("启动流程失败") || text.text.contains("请先断开")
            )));
        }

        ALERT_STEP.with(|s| s.set(3));
        core.component_event(
            driver_id,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::Press(PressEvent::default()),
        );
        let dev_warn = core.commit().expect("device warning update");
        assert!(has_bg(&dev_warn, warning_peak));
        assert!(dev_warn.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 警告"
        )));

        ALERT_STEP.with(|s| s.set(4));
        core.component_event(
            driver_id,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::Press(PressEvent::default()),
        );
        let dev_fault = core.commit().expect("device fault update");
        assert!(has_bg(&dev_fault, danger_peak));
        assert!(dev_fault.items.iter().any(|item| matches!(
            item,
            MountItem::Text { text, .. } if text.text == "● 故障"
        )));
    }
}
