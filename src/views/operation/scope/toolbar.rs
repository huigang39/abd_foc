use super::common;
use crate::gui;
use crate::{
    app::{Workbench, scope::ScopeMode},
    theme::*,
    widgets::{self as w, Tone},
};

impl Workbench {
    pub(super) fn scope_toolbar(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let paused = self.scope.frozen.is_some();
        let status = if self.scope.history.opened.is_some() {
            "历史"
        } else if paused {
            "已暂停"
        } else if self.sampling() {
            "实时"
        } else {
            "未连接"
        };
        let color = if paused {
            warn(ctx)
        } else if self.sampling() {
            success(ctx)
        } else {
            muted(ctx)
        };
        common::toolbar(ui, status, color, |ui, part| {
            if part == common::ToolbarPart::Controls {
                let live = self.available_live_signals();
                for (signal, selected) in common::channels(
                    ui,
                    &self.scope.signals,
                    || {
                        let catalog = if self.scope.history.use_disk {
                            self.scope.history.available.clone()
                        } else if self.scope.frozen.is_some() {
                            self.scope.frozen_signals.clone()
                        } else {
                            self.scope.buffer.available_signals()
                        };
                        crate::app::scope::available_scope_signals(
                            &catalog,
                            &self.scope.signals,
                            live,
                        )
                    },
                    &mut self.scope.view,
                ) {
                    if selected {
                        self.add_scope_signal(signal, None, false);
                    } else {
                        self.scope.signals.remove(signal);
                    }
                }
                self.sampling_frequency_control(ui);
                return;
            }
            if part == common::ToolbarPart::View {
                common::view_controls(ui, &mut self.scope.view);
                return;
            }
            if common::navigation_actions(ui, &mut self.scope.view, paused) {
                self.toggle_scope_pause();
            }
            if w::icon_action(ui, crate::toolkit::IconName::Trash, "清空波形", Tone::Ghost)
                .on_hover_text("清空当前波形，保留历史记录")
                .clicked()
            {
                self.scope.clear_display();
            }
            ui.add_enabled_ui(!self.visible_samples().is_empty() && !self.busy(), |ui| {
                if w::icon_action(ui, crate::toolkit::IconName::Download, "导出", Tone::Ghost)
                    .on_hover_text("导出当前视野")
                    .clicked()
                {
                    self.export_csv(ctx);
                }
            });
            w::icon_menu(ui, crate::toolkit::IconName::Eye, "显示", |ui| {
                self.scope_display_menu(ui)
            });
            common::frequency_action(ui, &mut self.scope.view);
            common::statistics_action(ui, &mut self.scope.view);
        });
    }

    fn scope_display_menu(&mut self, ui: &mut gui::Ui) {
        if common::display(ui, &mut self.scope.view)
            && let Err(error) = crate::store::save_fft_points(self.scope.view.fft_points)
        {
            self.runtime_message(error, true);
        }
        ui.separator();
        let viewing_history = self.scope.history.opened.is_some();
        let ctx = ui.ctx().clone();
        if w::menu_item(ui, "打开历史波形...", true) {
            let directory = self.scope.history.directory.clone();
            self.jobs.spawn(
                crate::navigation::Mode::Operate,
                &ctx,
                "打开历史波形",
                None,
                None,
                move || {
                    let Some(path) = rfd::FileDialog::new()
                        .set_directory(&directory)
                        .add_filter("波形历史", &["scope"])
                        .pick_file()
                    else {
                        return crate::app::Outcome::Cancelled;
                    };
                    crate::app::Outcome::HistoryOpened(path)
                },
            );
        }
        if w::menu_item(ui, "返回实时采样", viewing_history || self.scope.frozen.is_some()) {
            self.scope.history.live();
            self.scope.clear_frozen();
            self.scope.view.set_mode(ScopeMode::Follow);
        }
    }
}


