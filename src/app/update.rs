use super::{Action, Workbench};
use crate::gui;
use crate::{
    updates::{self, Preferences, Status, Updater},
    widgets as w,
};

pub(super) struct AppUpdate {
    pub service: Updater,
    pub visible: bool,
    source: String,
    automatic: bool,
    installed: bool,
}

impl AppUpdate {
    pub fn new(automatic_allowed: bool) -> Self {
        let service = Updater::new(automatic_allowed);
        Self {
            source: service.preferences.source.clone(),
            automatic: service.preferences.automatic,
            service,
            visible: false,
            installed: updates::installed(),
        }
    }
}

impl Workbench {
    pub(super) fn poll_app_update(&mut self, ctx: &gui::Context) {
        let had_update = self.app_update.service.latest.is_some();
        self.app_update.service.poll();
        if !had_update && let Some(release) = &self.app_update.service.latest {
            self.message_in(
                self.mode,
                format!(
                    "发现 ABD-FOC {}，可在“帮助 → 检查更新”中下载。",
                    release.version
                ),
                false,
            );
        }
        if self.app_update.service.automatic_pending
            && self.started.elapsed().as_secs() >= 5
            && self.app_update_blocker().is_none()
        {
            self.app_update.service.automatic_pending = false;
            if self.app_update.service.preferences.automatic {
                self.app_update.service.check(ctx);
            }
        }
    }

    pub(super) fn app_update_menu(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let label = if self.app_update.service.latest.is_some() {
            "应用更新 · 有新版本"
        } else {
            "应用更新"
        };
        if ui.native.menu_item(label).icon(crate::toolkit::IconName::Download).clicked() {
            self.app_update.visible = true;
            if self.app_update.service.latest.is_none() && !self.app_update.service.busy() {
                self.app_update.service.check(ctx);
            }
        }

    }

    fn app_update_blocker(&self) -> Option<&'static str> {
        install_blocker(
            self.connected()
                || self.runtime.ethercat.snapshot.connected
                || self.runtime.ethercat.snapshot.running,
            self.busy(),
            self.simulation.running || self.simulation.pending,
        )
    }

    pub(super) fn install_app_update(&mut self, ctx: &gui::Context) {
        if let Some(reason) = self.app_update_blocker() {
            self.app_update.visible = true;
            self.message_in(self.mode, reason, false);
            return;
        }
        match self.app_update.service.install() {
            Ok(()) => {
                self.save_workspace();
                self.close_confirmed = true;
                ctx.quit();
            }
            Err(error) => {
                self.app_update.service.downloaded = None;
                self.app_update.service.status = Status::Error(error);
                self.app_update.visible = true;
            }
        }
    }

    pub(super) fn app_update_window(&mut self, ui: &mut gui::Ui) {
        let context = ui.ctx().clone();
        let ctx = &context;
        if !self.app_update.visible {
            return;
        }
        let blocker = self.app_update_blocker();
        let confirm_pending = self.pending.is_some();
        let panel = &mut self.app_update;
        let mut install = false;
        let busy = panel.service.busy();
        let downloaded = panel.service.downloaded.is_some();
        let downloading = matches!(panel.service.status, Status::Downloading(_));
        let available = panel.service.latest.is_some();
        let installed = panel.installed;
        let mut action = 0;
        let dismissed = w::dialog_with_actions(ui, "app-update", "应用更新", 600.0, |ui| {
            let theme = ui.native.theme();
            ui.container(crate::toolkit::Style::row().w_fill().gap(12).items_center(), false, |ui| {
                ui.container(crate::toolkit::Style::row().w(48).h(48).items_center().justify_center().rounded(10).bg(theme.accent.alpha(0.12)), false, |ui| {
                    ui.native.icon(crate::toolkit::IconName::Download).size(24).text_color(theme.accent);
                });
                ui.container(crate::toolkit::Style::column().gap(4), false, |ui| {
                    ui.native.text("ABD-FOC").text_size(20).font_semibold();
                    let version = panel.service.latest.as_ref().map_or_else(
                        || format!("v{}", updates::manifest::CURRENT_VERSION),
                        |release| format!("v{} → v{}", updates::manifest::CURRENT_VERSION, release.version));
                    ui.native.text(version).muted();
                });
            });
            ui.container(crate::toolkit::Style::column().w_fill().p(14).gap(8).rounded(8).bg(theme.muted.alpha(0.55)), false, |ui| {
                match &panel.service.status {
                    Status::Idle => { ui.native.text("等待检查"); }
                    Status::Checking => { ui.horizontal(|ui| { ui.spinner(); ui.native.text("正在检查更新"); }); }
                    Status::Current => { ui.native.text("已是最新版本").text_color(theme.success); }
                    Status::Available => { ui.native.text("有可用更新").text_color(theme.accent); }
                    Status::Downloading(bytes) => {
                        let total = panel.service.latest.as_ref().map_or(1, |r| r.artifact.size).max(1);
                        ui.native.text(format!("下载中  {:.1} / {:.1} MB", *bytes as f64 / 1_048_576.0, total as f64 / 1_048_576.0));
                        ui.add(gui::ProgressBar::new((*bytes as f64 / total as f64) as f32).show_percentage());
                    }
                    Status::Ready => { ui.native.text("可以安装").text_color(theme.success); }
                    Status::Cancelled => { ui.native.text("已取消下载"); }
                    Status::Error(error) => {
                        ui.native.text("检查更新失败").text_color(theme.danger).font_semibold();
                        w::Disclosure::new("错误详情").id_salt("app-update-error").show(ui, |ui| { ui.label(error); });
                    }
                }
                if let Some(release) = &panel.service.latest {
                    if !release.notes.is_empty() {
                        gui::ScrollArea::vertical().id_salt("app-update-notes").max_height(160.0).show(ui, |ui| { ui.label(&release.notes); });
                    }
                }
            });
            w::Disclosure::new("更新设置").id_salt("update-preferences").show(ui, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    w::field(ui, "启动时检查更新", |ui| { ui.native.toggle(&mut panel.automatic, ""); });
                    w::text(ui, "更新地址", &mut panel.source);
                    ui.horizontal_actions(|ui| {
                        if w::secondary(ui, "保存设置").clicked() {
                            let settings = Preferences { source: panel.source.trim().to_owned(), automatic: panel.automatic };
                            match settings.save() {
                                Ok(()) => {
                                    panel.service.preferences = settings;
                                    panel.service.latest = None;
                                    panel.service.downloaded = None;
                                    panel.service.status = Status::Idle;
                                }
                                Err(error) => panel.service.status = Status::Error(error),
                            }
                        }
                    });
                });
            });
            if downloaded && let Some(reason) = blocker { ui.native.text(reason).text_color(theme.warning); }
        }, |ui| {
            if w::secondary(ui, "关闭").clicked() { w::close_dialog(ui, "app-update"); action = 1; }
            if downloading {
                if w::secondary(ui, "取消下载").clicked() { action = 2; }
            } else if downloaded {
                if ui.native.button(if installed { "安装并重启" } else { "退出并安装" }).primary()
                    .disabled(blocker.is_some() || confirm_pending || !cfg!(all(windows, target_arch = "x86_64"))).clicked() { action = 3; }
            } else if available {
                if ui.native.button("下载更新").icon(crate::toolkit::IconName::Download).primary().disabled(busy).clicked() { action = 4; }
            } else if ui.native.button("检查更新").icon(crate::toolkit::IconName::Refresh).primary().disabled(busy).clicked() { action = 5; }
        });
        match action {
            2 => panel.service.cancel(),
            3 => install = true,
            4 => panel.service.download(ctx),
            5 => panel.service.check(ctx),
            _ => {}
        }

        panel.visible = !dismissed && action != 1;
        if install {
            self.configuration.refresh_dirty();
            self.request_action(Action::InstallUpdate, ctx);
        }
    }
}

fn install_blocker(connected: bool, busy: bool, simulation: bool) -> Option<&'static str> {
    if connected {
        Some("请先失能并断开设备，再安装更新。")
    } else if busy {
        Some("请等待当前任务完成后再安装更新。")
    } else if simulation {
        Some("请先停止仿真，再安装更新。")
    } else {
        None
    }
}


