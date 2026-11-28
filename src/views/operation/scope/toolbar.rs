use super::common;
use crate::{
    app::{Workbench, scope::ScopeMode},
    theme::*,
    widgets::{self as w, Tone},
};
use eframe::egui;

impl Workbench {
    pub(super) fn scope_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let paused = self.frozen.is_some();
        let status = if self.history.opened.is_some() {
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
        common::toolbar(ui, status, color, |ui| {
            let available = self.available_scope_signals();
            for (signal, selected) in
                common::channels(ui, &self.scope_signals, &available, self.scope_view.units)
            {
                if selected {
                    self.add_scope_signal(signal, None, false);
                } else {
                    self.scope_signals.remove(signal);
                }
            }
            self.sampling_controls(ui);
            if common::navigation(ui, &mut self.scope_view, paused) {
                self.toggle_scope_pause();
            }
            ui.add_enabled_ui(!self.visible_samples().is_empty() && !self.busy(), |ui| {
                if w::secondary(ui, "导出")
                    .on_hover_text("导出当前视野")
                    .clicked()
                {
                    self.export_csv(ctx);
                }
            });
            w::menu(ui, "显示", Tone::Secondary, |ui| {
                self.scope_display_menu(ui)
            });
        });
    }

    fn scope_display_menu(&mut self, ui: &mut egui::Ui) {
        if common::display(ui, &mut self.scope_view)
            && let Err(error) = rtstore::save_fft_points(self.scope_view.fft_points)
        {
            self.runtime_message(error, true);
        }
        ui.separator();
        if w::menu_item(ui, "打开历史", true)
            && let Some(path) = rfd::FileDialog::new()
                .set_directory(&self.history.directory)
                .add_filter("波形历史", &["scope"])
                .pick_file()
        {
            match self.history.open(path) {
                Ok(()) => self.frozen = None,
                Err(error) => self.runtime_message(error, true),
            }
        }
        if w::menu_item(ui, "回到实时", true) {
            self.history.live();
            self.frozen = None;
            self.scope_view.set_mode(ScopeMode::Follow);
        }
    }
}
