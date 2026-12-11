use super::{Action, Workbench};
use crate::{
    gui::{self, Ui},
    navigation::{ConfigPage, Mode, nav_groups, page_for_issue},
    widgets as w,
};
use abd_core::*;
use std::collections::HashMap;
impl Workbench {
    pub(super) fn toolbar(&mut self, ui: &mut Ui) {
        let theme = ui.native.theme();
        ui.container(
            crate::toolkit::Style::row()
                .w_fill()
                .h(48)
                .px(12)
                .gap(8)
                .items_center()
                .bg(theme.surface)
                .border(1, theme.border)
                .rounded(8),
            false,
            |ui| {
                self.main_menu(ui);
                ui.native
                    .row()
                    .px(6)
                    .items_center()
                    .children(|native| {
                        native
                            .column()
                            .w(1)
                            .h(18)
                            .bg(theme.border)
                            .children(|_| {});
                    });
                ui.native
                    .text(&self.configuration.project.name)
                    .text_size(15)
                    .font_semibold()
                    .text_color(theme.foreground)
                    .truncate()
                    .w_fill();
                {
                    let compact = ui.available_width() < 1100.0;
                    let id = ui.id.with("device-connection");
                    let context = ui.ctx().clone();
                    ui.native.key(id, |native| {
                        native.row().gap(8).items_center().children(|native| {
                            self.connection_controls(
                                &mut Ui {
                                    native,
                                    ctx: context,
                                    id,
                                },
                                compact,
                            );
                        });
                    });
                }
                ui.native
                    .column()
                    .w(1)
                    .h(20)
                    .bg(theme.border)
                    .children(|_| {});
                let now = self.started.elapsed().as_secs_f64();
                match self.mode {
                    Mode::Configure => self.notifications.bell(ui, now),
                    Mode::Operate => self.runtime_notifications.bell(ui, now),
                    Mode::Simulate => self.simulation_notifications.bell(ui, now),
                }
            },
        );
    }
    pub(super) fn mode_navigation(&mut self, ui: &mut Ui, compact: bool) {
        let before = self.mode;
        ui.container(crate::toolkit::Style::column().w_fill().p(8).gap(2), false, |ui| {
            for (mode, label, icon) in [
                (Mode::Configure, "配置", crate::toolkit::IconName::Settings),
                (Mode::Operate, "运行", crate::toolkit::IconName::Monitor),
            ] {
                ui.native
                    .sidebar_item(&mut self.mode, mode, label)
                    .icon(icon)
                    .h(34)
                    .text_size(14)
                    .font_semibold()
                    .when(compact, |item| item.icon_only().tooltip(label))
                    .response();
            }
        });
        if self.mode != before {
            ui.native.request_repaint();
        }
    }
    fn connection_controls(&mut self, ui: &mut Ui, compact: bool) {
        if compact {
            let response = ui
                .native
                .button("设备连接")
                .icon(crate::toolkit::IconName::Link)
                .h(32)
                .response();
            let trigger = gui::Response::new(response, ui.ctx());
            let ctx = ui.ctx().clone();
            let id = ui.id().with(trigger.id);
            ui.native
                .dropdown_menu(&trigger.native)
                .align(crate::toolkit::Align::End)
                .w(232)
                .children(|native| {
                    let ui = &mut Ui { native, ctx, id };
                    self.transport_menu(ui);
                    ui.native.menu_separator();
                    self.runtime_connection_menu(ui);
                });
        } else {
            self.transport_selector(ui);
            self.runtime_connection_toolbar(ui);
        }
    }
    fn main_menu(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let context = ctx.clone();
        let id = ui.id().with("main-menu");
        ui.native.menu_bar().inline().children(|native| {
            for (title, menu) in [("工程", 0), ("构建", 1), ("窗口", 2), ("外观", 3), ("帮助", 4)] {
                native.menu(title).children(|native| {
                    let ui = &mut Ui {
                        native,
                        ctx: context.clone(),
                        id: id.with(menu),
                    };
                    match menu {
                        0 => self.file_menu(ui, &ctx),
                        1 => self.build_menu(ui, &ctx),
                        2 => self.window_menu(ui),
                        3 => self.appearance_menu(ui),
                        _ => self.help_menu(ui, &ctx),
                    }
                });
            }
        });
    }
    pub(super) fn transport_selector(&mut self, ui: &mut gui::Ui) {
        let capabilities = abd_core::capabilities();
        let options: Vec<_> = capabilities.iter().map(|c| (c.kind, c.name)).collect();
        let mut selected = self.runtime.transport;
        ui.add_enabled_ui(
            !self.connected() && !self.runtime.ethercat.snapshot.connected && !self.busy(),
            |ui| w::segmented(ui, &mut selected, &options),
        )
        .response
        .on_disabled_hover_text("断开设备后可切换通信方式");
        self.change_runtime_transport(selected);
    }

    pub(super) fn transport_menu(&mut self, ui: &mut gui::Ui) {
        let enabled =
            !self.connected() && !self.runtime.ethercat.snapshot.connected && !self.busy();
        let mut selected = self.runtime.transport;
        ui.native.menu_label("通信方式");
        for capability in abd_core::capabilities() {
            let response = ui
                .native
                .menu_item(capability.name)
                .selected(selected == capability.kind)
                .disabled(!enabled)
                .response();
            if !enabled {
                ui.native.tooltip(&response, "断开设备后可切换通信方式");
            }
            if response.clicked() {
                selected = capability.kind;
            }
        }
        self.change_runtime_transport(selected);
    }

    fn file_menu(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        if w::menu_item(ui, abd_core::tr!("project.new"), idle) {
            self.request_action(Action::New, ctx);
        }
        if w::menu_item(ui, abd_core::tr!("project.open"), idle) {
            self.request_action(Action::Open, ctx);
        }
        ui.separator();
        if w::menu_item(ui, abd_core::tr!("project.save"), idle) {
            self.save(ctx);
        }
        ui.separator();
        ui.native.menu_label("最近工程");
        if self.recent_projects.is_empty() {
            ui.native.menu_item("暂无最近工程").disabled(true);
        } else {
            let current = self.configuration.path.clone();
            let recent = self.recent_projects.clone();
            let mut open_target = None;
            for path in &recent {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let name = stem.strip_suffix(".foc").unwrap_or(&stem);
                let is_current = current.as_deref().is_some_and(|cur| {
                    if cfg!(windows) {
                        cur.to_string_lossy()
                            .eq_ignore_ascii_case(&path.to_string_lossy())
                    } else {
                        cur == path.as_path()
                    }
                });
                let response = ui
                    .native
                    .menu_item(name)
                    .selected(is_current)
                    .disabled(!idle)
                    .truncate()
                    .response();
                ui.native.tooltip(&response, path.display());
                if response.clicked() && !is_current {
                    open_target = Some(path.clone());
                }
            }
            if let Some(target) = open_target {
                self.request_action(Action::OpenRecent(target), ctx);
            }
            if w::menu_item(ui, "清空最近工程", idle)
                && let Ok(cleared) =
                    crate::store::clear_recent_projects(self.configuration.path.as_deref())
            {
                self.recent_projects = cleared;
            }
        }
    }

    fn build_menu(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy();
        let errors = self.error_count();
        if w::menu_item(ui, abd_core::tr!("build.recheck"), true) {
            self.configuration.issues = validate(&self.configuration.project);
            let errors = self.error_count();
            self.message(
                abd_core::tr!("build.checks_completed", errors = errors),
                errors > 0,
            );
        }
        if w::menu_item(ui, abd_core::tr!("build.export_bundle"), idle && errors == 0) {
            self.export_bundle(ctx);
        }
        ui.separator();
        if w::menu_item(ui, abd_core::tr!("build.generate_firmware"), idle) {
            self.start_firmware_build(ctx, true);
        }
        if w::menu_item(ui, abd_core::tr!("build.compile_firmware"), idle) {
            self.start_firmware_build(ctx, false);
        }
        if w::menu_item(ui, abd_core::tr!("operation.flash_firmware"), true) {
            self.goto_page(ConfigPage::Build);
        }
    }

    fn help_menu(&mut self, ui: &mut Ui, ctx: &gui::Context) {
        ui.native.menu_label(format!(
            "ABD-FOC v{}",
            crate::updates::manifest::CURRENT_VERSION
        ));
        ui.native.menu_separator();
        self.app_update_menu(ui, ctx);
        self.recording_menu(ui);
    }

    fn appearance_menu(&mut self, ui: &mut Ui) {
        ui.native.menu_label("主题");
        for (theme, title) in [
            (gui::ThemePreference::System, "跟随系统"),
            (gui::ThemePreference::Light, "浅色"),
            (gui::ThemePreference::Dark, "深色"),
        ] {
            ui.selectable_value(&mut self.theme, theme, title);
        }
        ui.separator();
        ui.native.menu_label("语言");
        for (locale, title) in [("zh-CN", "简体中文"), ("en-US", "English")] {
            if w::menu_item(ui, title, true) {
                abd_core::i18n::set_locale(locale);
                let _ = crate::store::save_ui_locale(locale);
            }
        }
    }
    pub(super) fn status_bar_animating(&self) -> bool {
        use crate::views::operation::RuntimeBarTone;
        if self.jobs.progress().is_some_and(|p| p.fraction().is_none()) {
            return true;
        }
        if self.jobs.progress().is_some() {
            return false;
        }
        if let Some((_, _, fraction)) = self.calibration_progress() {
            return fraction.is_none();
        }
        let runtime_tone = self.runtime_bar_status().tone;
        if matches!(
            runtime_tone,
            Some(RuntimeBarTone::Fault | RuntimeBarTone::Warning)
        ) {
            return true;
        }
        if self.mode == Mode::Configure {
            if self.build.last_error.is_some()
                || self.error_count() > 0
                || !crate::views::form::live_errors(&self.gui).is_empty()
                || self.warning_count() > 0
            {
                return true;
            }
            let bootloader_blocker = self
                .configuration
                .project
                .configuration
                .as_ref()
                .and_then(|c| abd_core::bootloader::build_blocker(&c.0));
            let env_missing = self
                .build
                .environment_checks
                .as_ref()
                .is_some_and(|checks| checks.iter().any(|(_, ready, _)| !*ready));
            let flash_mismatch = self
                .build
                .flash
                .built_digest
                .as_deref()
                .is_some_and(|digest| {
                    digest != crate::store::firmware::fingerprint(&self.configuration.project)
                });
            if bootloader_blocker.is_some() || env_missing || flash_mismatch {
                return true;
            }
        }
        false
    }

    fn calibration_progress(&self) -> Option<(&'static str, String, Option<f32>)> {
        let snapshot = &self.runtime.snapshot;
        if snapshot.gravity.identifying {
            let step = (snapshot.gravity.id_waypoint + 1)
                .min(snapshot.gravity.id_total_waypoints.max(1));
            let total = snapshot.gravity.id_total_waypoints.max(1);
            return Some((
                "重力辨识",
                format!("采样 {step}/{total}"),
                Some(snapshot.gravity.id_progress.clamp(0.0, 1.0)),
            ));
        }
        if snapshot.state != abd_core::DeviceState::Calibrating {
            return None;
        }
        let action = snapshot.active_calibration;
        let title = action.map_or("校准", abd_core::CommissioningAction::label);
        let original = action == Some(abd_core::CommissioningAction::OriginalEncoder);
        if !snapshot.calibration_started {
            return Some((title, "等待设备启动".into(), None));
        }
        let fraction = (!original).then(|| snapshot.calibration_progress.clamp(0.0, 1.0));
        Some((title, "进行中".into(), fraction))
    }

    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        use crate::views::operation::RuntimeBarTone;
        #[derive(Clone, Copy)]
        enum BarStyle {
            Neutral,
            Steady(crate::toolkit::Color),
            SlowWarning,
            FastDanger,
        }

        let theme = ui.native.theme();
        let warn_yellow = crate::toolkit::Color::hex(0xf5be38);
        let active_title = self.jobs.title(self.mode);
        let progress_snapshot = self
            .jobs
            .progress()
            .map(|progress| {
                (
                    progress.title,
                    progress.label.clone(),
                    progress.fraction(),
                )
            })
            .or_else(|| self.calibration_progress());
        let runtime_status = self.runtime_bar_status();
        let mut active_error_messages: Vec<(String, Option<ConfigPage>)> = Vec::new();
        let mut active_warning_messages: Vec<(String, Option<ConfigPage>)> = Vec::new();
        if self.mode == Mode::Configure {
            for current_first in [true, false] {
                for issue in &self.configuration.issues {
                    let page = page_for_issue(issue.section, issue.field);
                    if (page == self.page) != current_first {
                        continue;
                    }
                    let msg = issue.message.trim_end_matches(['.', '\u{3002}']).to_owned();
                    let dest = Some(if page == self.page {
                        ConfigPage::Overview
                    } else {
                        page
                    });
                    if issue.severity == Severity::Error {
                        if !active_error_messages.iter().any(|(m, _)| m == &msg) {
                            active_error_messages.push((msg, dest));
                        }
                    } else if !active_warning_messages.iter().any(|(m, _)| m == &msg) {
                        active_warning_messages.push((msg, dest));
                    }
                }
            }
            for live in crate::views::form::live_errors(ui.ctx()) {
                let msg = live.trim_end_matches(['.', '\u{3002}']).to_owned();
                if !active_error_messages.iter().any(|(m, _)| m == &msg) {
                    active_error_messages.insert(0, (msg, None));
                }
            }
        }
        let config_errors = active_error_messages.len().max(self.error_count());
        let config_warnings = active_warning_messages.len().max(self.warning_count());
        let bootloader_blocker = (self.mode == Mode::Configure)
            .then(|| {
                self.configuration
                    .project
                    .configuration
                    .as_ref()
                    .and_then(|c| abd_core::bootloader::build_blocker(&c.0))
            })
            .flatten();
        let env_missing: Vec<String> = if self.mode == Mode::Configure {
            self.build
                .environment_checks
                .as_ref()
                .map(|checks| {
                    checks
                        .iter()
                        .filter(|(_, ready, _)| !*ready)
                        .map(|(name, _, _)| name.clone())
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let flash_mismatch = self.mode == Mode::Configure
            && self
                .build
                .flash
                .built_digest
                .as_deref()
                .is_some_and(|digest| {
                    digest != crate::store::firmware::fingerprint(&self.configuration.project)
                });
        let build_error = if self.mode == Mode::Configure {
            self.build.last_error.clone()
        } else {
            None
        };

        let runtime_style = match runtime_status.tone {
            None => BarStyle::Neutral,
            Some(RuntimeBarTone::Disabled) => BarStyle::Steady(theme.accent),
            Some(RuntimeBarTone::Enabled) => BarStyle::Steady(theme.success),
            Some(RuntimeBarTone::Warning) => BarStyle::SlowWarning,
            Some(RuntimeBarTone::Fault) => BarStyle::FastDanger,
        };
        let enabled_progress = self.jobs.progress().is_none() && progress_snapshot.is_some();
        let bar_style = if enabled_progress {
            BarStyle::Steady(theme.success)
        } else if progress_snapshot.is_some() {
            BarStyle::Neutral
        } else if self.mode == Mode::Configure {
            if runtime_status.tone == Some(RuntimeBarTone::Fault)
                || build_error.is_some()
                || config_errors > 0
            {
                BarStyle::FastDanger
            } else if runtime_status.tone == Some(RuntimeBarTone::Warning)
                || config_warnings > 0
                || bootloader_blocker.is_some()
                || !env_missing.is_empty()
            {
                BarStyle::SlowWarning
            } else if self.configuration.dirty {
                BarStyle::Steady(theme.accent)
            } else if flash_mismatch {
                BarStyle::SlowWarning
            } else {
                runtime_style
            }
        } else if matches!(runtime_style, BarStyle::Neutral) && self.configuration.dirty {
            BarStyle::Steady(theme.accent)
        } else {
            runtime_style
        };

        let default_bg = if theme.is_dark() {
            theme.surface
        } else {
            crate::toolkit::Color::hex(0xffffff)
        };
        let elapsed = self.started.elapsed().as_secs_f32();
        let colored = !matches!(bar_style, BarStyle::Neutral);
        let (bar_bg, bar_border, fg_primary, fg_secondary) = match bar_style {
            BarStyle::Neutral => (
                default_bg,
                theme.border,
                theme.foreground,
                theme.muted_foreground,
            ),
            BarStyle::Steady(fill) => {
                let lum = 0.2126 * fill.r + 0.7152 * fill.g + 0.0722 * fill.b;
                let (fg1, fg2) = if lum > 0.56 {
                    let dark = crate::toolkit::Color::hex(0x201a08);
                    (dark, dark.alpha(0.76))
                } else {
                    let light = crate::toolkit::Color::hex(0xffffff);
                    (light, light.alpha(0.86))
                };
                (fill, fill.mix(theme.border, 0.25), fg1, fg2)
            }
            BarStyle::SlowWarning => {
                let pulse = 0.5 - 0.5 * (elapsed * std::f32::consts::TAU / 2.8).cos();
                let low = if theme.is_dark() {
                    crate::toolkit::Color::hex(0x9a6510)
                } else {
                    default_bg.mix(warn_yellow, 0.24)
                };
                let fill = low.mix(warn_yellow, pulse);
                let border = fill.mix(warn_yellow, 0.55);
                let dark = crate::toolkit::Color::hex(0x201a08);
                (fill, border, dark, dark.alpha(0.76))
            }
            BarStyle::FastDanger => {
                let pulse = 0.5 - 0.5 * (elapsed * std::f32::consts::TAU / 0.60).cos();
                let low = crate::toolkit::Color::hex(0x991b1b);
                let high = crate::toolkit::Color::hex(0xf43f5e);
                let fill = low.mix(high, pulse);
                let border = fill.mix(high, 0.5);
                let light = crate::toolkit::Color::hex(0xffffff);
                (fill, border, light, light.alpha(0.88))
            }
        };

        let bar_id = ui.id().with("status-bar");
        let ctx = ui.ctx().clone();
        ui.native
            .container(
                crate::toolkit::Style::stack()
                    .w_fill()
                    .h(28)
                    .bg(bar_bg)
                    .border(1, bar_border)
                    .rounded(8)
                    .overflow_hidden(),
            )
            .children(|native| {
                if let Some((_, ref label, fraction)) = progress_snapshot {
                    let (fill_color, edge_color, sweep_color) = if enabled_progress {
                        let white = crate::toolkit::Color::hex(0xffffff);
                        (white.alpha(0.22), white.alpha(0.75), white.alpha(0.22))
                    } else {
                        (theme.accent.alpha(0.22), theme.accent.alpha(0.72), theme.accent.alpha(0.20))
                    };
                    native
                        .canvas(crate::toolkit::Sizing::FILL, 28.0)
                        .aria_label(label)
                        .paint(move |painter| {
                            let (width, height) = painter.size();
                            if let Some(fraction) = fraction {
                                let clamped = fraction.clamp(0.0, 1.0);
                                let filled = width * clamped;
                                if filled > 0.5 {
                                    painter.rect(
                                        crate::toolkit::Rect::new(0.0, 0.0, filled, height),
                                        fill_color,
                                    );
                                }
                                if clamped > 0.005 && clamped < 0.995 {
                                    painter.rect(
                                        crate::toolkit::Rect::new(
                                            (filled - 2.0).max(0.0),
                                            0.0,
                                            2.0,
                                            height,
                                        ),
                                        edge_color,
                                    );
                                }
                            } else {
                                let phase =
                                    1.0 - ((elapsed.rem_euclid(1.8) - 0.9).abs() / 0.9);
                                let band = (width * 0.24).max(48.0);
                                let x = phase * (width - band).max(0.0);
                                painter.rounded(
                                    crate::toolkit::Rect::new(x, 0.0, band, height),
                                    4.0,
                                    sweep_color,
                                );
                            }
                        });
                }
                native
                    .row()
                    .fill()
                    .px(12)
                    .gap(8)
                    .items_center()
                    .overflow_hidden()
                    .children(|native| {
                        let ui = &mut Ui {
                            native,
                            ctx,
                            id: bar_id,
                        };
                        if let Some((job_title, detail, fraction)) = &progress_snapshot {
                            let title = active_title.unwrap_or(job_title);
                            let single_detail = detail
                                .lines()
                                .map(str::trim)
                                .find(|line| !line.is_empty())
                                .unwrap_or("");
                            ui.native
                                .text(format!("● {title}"))
                                .text_size(12)
                                .font_semibold()
                                .text_color(fg_primary);
                            if !single_detail.is_empty() && single_detail != title {
                                ui.container(
                                    crate::toolkit::Style::row()
                                        .w_fill()
                                        .min_w(0)
                                        .h(20)
                                        .items_center()
                                        .overflow_hidden(),
                                    false,
                                    |ui| {
                                        ui.native
                                            .text(single_detail)
                                            .text_size(12)
                                            .text_color(fg_secondary)
                                            .truncate()
                                            .w_fill();
                                    },
                                );
                            } else {
                                ui.native.spacer();
                            }
                            if let Some(fraction) = fraction {
                                ui.native
                                    .text(format!("{:.0}%", fraction * 100.0))
                                    .text_size(12)
                                    .mono()
                                    .font_semibold()
                                    .text_color(if colored { fg_primary } else { theme.accent });
                            }
                        } else if self.mode == Mode::Configure {
                            let project_name = self.configuration.project.name.trim();
                            let mcu = self.configuration.project.document()["target"]["mcu"]
                                .as_str()
                                .unwrap_or("")
                                .trim()
                                .to_owned();
                            let mut parts: Vec<String> = Vec::new();
                            let mut target_page: Option<ConfigPage> = None;
                            let mut hover_tip: Option<String> = None;
                            let head: &str = if runtime_status.tone == Some(RuntimeBarTone::Fault) {
                                if !runtime_status.detail.is_empty() {
                                    parts.push(runtime_status.detail.clone());
                                }
                                parts.push(runtime_status.summary.clone());
                                "故障"
                            } else if let Some(err) = &build_error {
                                let summary = abd_core::diagnostics::split(err).0;
                                let single = summary
                                    .lines()
                                    .map(str::trim)
                                    .find(|l| !l.is_empty())
                                    .unwrap_or("操作失败");
                                parts.push(single.trim_end_matches(['.', '\u{3002}']).to_owned());
                                hover_tip = Some(err.clone());
                                target_page = Some(ConfigPage::Build);
                                "构建失败"
                            } else if config_errors > 0 {
                                if let Some((first, page)) = active_error_messages.first() {
                                    if config_errors > 1 {
                                        parts.push(format!("{first} (共 {config_errors} 项)"));
                                    } else {
                                        parts.push(first.clone());
                                    }
                                    target_page = *page;
                                    hover_tip = Some(
                                        active_error_messages
                                            .iter()
                                            .map(|(m, _)| m.as_str())
                                            .collect::<Vec<_>>()
                                            .join("\n"),
                                    );
                                } else {
                                    parts.push(format!("{config_errors} 项需要修正"));
                                    target_page = Some(ConfigPage::Overview);
                                }
                                "配置错误"
                            } else if runtime_status.tone == Some(RuntimeBarTone::Warning) {
                                if !runtime_status.detail.is_empty() {
                                    parts.push(runtime_status.detail.clone());
                                }
                                parts.push(runtime_status.summary.clone());
                                "警告"
                            } else if config_warnings > 0 {
                                if let Some((first, page)) = active_warning_messages.first() {
                                    if config_warnings > 1 {
                                        parts.push(format!("{first} (共 {config_warnings} 项)"));
                                    } else {
                                        parts.push(first.clone());
                                    }
                                    target_page = *page;
                                    hover_tip = Some(
                                        active_warning_messages
                                            .iter()
                                            .map(|(m, _)| m.as_str())
                                            .collect::<Vec<_>>()
                                            .join("\n"),
                                    );
                                } else {
                                    parts.push(format!("{config_warnings} 项需要核对"));
                                    target_page = Some(ConfigPage::Overview);
                                }
                                "配置警告"
                            } else if let Some(blocker) = bootloader_blocker {
                                parts.push(blocker.trim_end_matches(['.', '\u{3002}']).to_owned());
                                target_page = Some(ConfigPage::Build);
                                "配置提示"
                            } else if !env_missing.is_empty() {
                                parts.push(env_missing.join(" / "));
                                target_page = Some(ConfigPage::Build);
                                "环境缺少"
                            } else if flash_mismatch {
                                parts.push("所选烧录固件与当前工程配置不一致".into());
                                target_page = Some(ConfigPage::Build);
                                "固件提示"
                            } else if runtime_status.tone.is_some() {
                                parts.push(runtime_status.summary.clone());
                                runtime_status.label
                            } else if self.configuration.dirty {
                                "未保存"
                            } else {
                                "就绪"
                            };

                            if config_errors > 0 && head != "配置错误" {
                                parts.insert(0, format!("{config_errors} 项配置错误"));
                            }
                            if self.configuration.dirty && head != "未保存" {
                                parts.push("未保存".into());
                            }
                            if !project_name.is_empty() {
                                parts.push(project_name.to_owned());
                            }
                            if !mcu.is_empty() && runtime_status.tone.is_none() {
                                parts.push(mcu);
                            }
                            if let Some(title) = active_title {
                                parts.push(title.to_owned());
                            }

                            let head_color = if colored {
                                fg_primary
                            } else if self.configuration.dirty {
                                theme.accent
                            } else {
                                theme.muted_foreground
                            };
                            let (_, click_resp) = ui
                                .native
                                .container(crate::toolkit::Style::row().items_center())
                                .interactive()
                                .children_with_response(|native| {
                                    native
                                        .text(format!("● {head}"))
                                        .text_size(12)
                                        .font_semibold()
                                        .text_color(head_color);
                                });
                            if let Some(tip) = &hover_tip {
                                ui.native.tooltip(&click_resp, tip);
                            }
                            if let Some(dest) = target_page
                                && click_resp.clicked()
                            {
                                self.goto_page(dest);
                            }

                            let summary_line = parts.join(" · ");
                            if !summary_line.is_empty() {
                                ui.container(
                                    crate::toolkit::Style::row()
                                        .w_fill()
                                        .min_w(0)
                                        .h(20)
                                        .items_center()
                                        .overflow_hidden(),
                                    false,
                                    |ui| {
                                        let t = ui
                                            .native
                                            .text(&summary_line)
                                            .text_size(12)
                                            .text_color(fg_secondary)
                                            .truncate()
                                            .w_fill();
                                        if let Some(tip) = &hover_tip {
                                            t.tooltip(tip);
                                        }
                                    },
                                );
                            } else {
                                ui.native.spacer();
                            }
                        } else {
                            let head_color = if colored {
                                fg_primary
                            } else {
                                theme.muted_foreground
                            };
                            ui.native
                                .text(format!("● {}", runtime_status.label))
                                .text_size(12)
                                .font_semibold()
                                .text_color(head_color)
                                .tooltip(&runtime_status.summary);
                            let mut parts = Vec::new();
                            if !runtime_status.detail.is_empty() {
                                parts.push(runtime_status.detail);
                            }
                            if !runtime_status.summary.is_empty() {
                                parts.push(runtime_status.summary);
                            }
                            if let Some(title) = active_title {
                                parts.push(title.to_owned());
                            }
                            let summary_line = parts.join(" · ");
                            if !summary_line.is_empty() {
                                ui.container(
                                    crate::toolkit::Style::row()
                                        .w_fill()
                                        .min_w(0)
                                        .h(20)
                                        .items_center()
                                        .overflow_hidden(),
                                    false,
                                    |ui| {
                                        ui.native
                                            .text(&summary_line)
                                            .text_size(12)
                                            .text_color(fg_secondary)
                                            .truncate()
                                            .w_fill();
                                    },
                                );
                            } else {
                                ui.native.spacer();
                            }
                        }
                        ui.container(
                            crate::toolkit::Style::row().w(76).justify_end(),
                            false,
                            |ui| {
                                ui.native
                                    .text(format!(
                                        "{:.1} FPS",
                                        self.frame_rate.fps().unwrap_or(0.0)
                                    ))
                                    .text_size(12)
                                    .text_color(fg_secondary);
                            },
                        );
                    });
            });
    }
    pub(super) fn configuration_content(&mut self, ui: &mut Ui) {
        w::begin_outline(ui.ctx(), (self.mode, self.page));
        let ctx = ui.ctx().clone();
        let anchor = w::outline_entry(ui, ("page", self.page), self.page.title());
        w::outline_children(ui, anchor, |ui| self.configuration_view(ui, &ctx));
    }
    pub(super) fn config_nav(&mut self, ui: &mut Ui) {
        let counts = self.page_issue_counts();
        ui.scroll_spaced("configuration-pages", None, 2.0, |ui| {
            for (title, pages) in nav_groups() {
                let is_group = matches!(
                    pages.first(),
                    Some(ConfigPage::Module(_) | ConfigPage::Actuator)
                );
                if is_group {
                    ui.add_space(12.0);
                    ui.container(
                        crate::toolkit::Style::row().w_fill().px(4).pb(2),
                        false,
                        |ui| {
                            ui.native
                                .text(if pages.first() == Some(&ConfigPage::Actuator) {
                                    "硬件"
                                } else {
                                    title
                                })
                                .text_size(14)
                                .font_semibold();
                        },
                    );
                }
                ui.container(
                    if is_group {
                        crate::toolkit::Style::column().w_fill().pl(6).gap(2)
                    } else {
                        crate::toolkit::Style::column().w_fill().gap(2)
                    },
                    false,
                    |ui| {
                        for page in pages {
                            let count = counts.get(&page).copied().unwrap_or(0);
                            if w::nav_item(ui, page.title(), self.page == page, count, page.icon())
                                .on_hover_text(page.description())
                                .clicked()
                            {
                                self.page = page;
                            }
                        }
                    },
                );
            }
        });
    }
    fn page_issue_counts(&self) -> HashMap<ConfigPage, usize> {
        let mut counts = HashMap::new();
        for issue in self
            .configuration
            .issues
            .iter()
            .filter(|issue| issue.severity == Severity::Error)
        {
            *counts
                .entry(page_for_issue(issue.section, issue.field))
                .or_insert(0) += 1;
        }
        counts
    }

    pub(super) fn dialogs(&mut self, ui: &mut Ui) {
        self.app_update_window(ui);
        if self.mode == Mode::Operate {
            self.waveform_settings_window(ui);
        }
        if self.pending.is_some() {
            self.confirmation(ui);
        }
    }
    fn confirmation(&mut self, ui: &mut Ui) {
        let Some(action) = self.pending.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let mut choice = None;
        let save_label = if matches!(action, Action::Quit) {
            "保存并退出"
        } else {
            "保存并继续"
        };
        let close = w::dialog_with_actions(
            ui,
            "unsaved-project",
            "工程尚未保存",
            460.0,
            |ui| {
                ui.label("是否保存当前工程的修改?");
            },
            |ui| {
                if w::secondary(ui, "取消").clicked() {
                    choice = Some(2);
                }
                if w::danger(ui, "不保存").clicked() {
                    choice = Some(1);
                }
                if w::primary(ui, save_label).clicked() {
                    choice = Some(0);
                }
            },
        );
        if close {
            choice = Some(2);
        }
        if choice.is_some() {
            ui.native.close_dialog(gui::Id::new("unsaved-project"));
            ui.data_mut(|d| d.remove::<bool>(gui::Id::new("unsaved-project").with("dialog-open")));
        }
        match choice {
            Some(0) => {
                self.pending = None;
                self.after_save = Some(action);
                self.save(&ctx);
            }
            Some(1) => {
                self.pending = None;
                self.perform(action, &ctx);
            }
            Some(2) => self.pending = None,
            _ => {}
        }
    }
}
impl Workbench {
    pub fn goto_page(&mut self, page: ConfigPage) {
        self.mode = Mode::Configure;
        self.page = page;
    }

    pub fn goto_section(&mut self, section: Section) {
        match section {
            Section::Debug | Section::Scope => self.mode = Mode::Operate,
            _ => self.goto_page(page_for_issue(section, "")),
        }
    }

    pub fn goto_issue(&mut self, issue: &Issue) {
        self.goto_page(page_for_issue(issue.section, issue.field));
    }
}
