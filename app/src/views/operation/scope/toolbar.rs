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
        let online = self.scope.history.opened.is_none() && self.sampling();
        let status = if online { "在线" } else { "离线" };
        let color = if online { success(ctx) } else { muted(ctx) };
        common::toolbar(ui, status, color, |ui, part| {
            if part == common::ToolbarPart::Controls {
                if w::icon_action(
                    ui,
                    crate::toolkit::IconName::Plus,
                    "新建子示波器",
                    Tone::Secondary,
                )
                .on_hover_text("在当前示波器中新增一个空的子示波器")
                .clicked()
                {
                    self.scope.signals.add_panel();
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
                .on_hover_text("清空当前波形, 保留历史记录")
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

    pub(super) fn scope_pages_bar(&mut self, ui: &mut gui::Ui) {
        let active = self.scope.active_page;
        let names: Vec<String> = self
            .scope
            .pages
            .iter()
            .map(|page| page.name.clone())
            .collect();
        let count = names.len();
        let mut switch_to = None;
        let mut close = None;
        let mut add = false;
        ui.container(
            crate::toolkit::Style::row()
                .w_fill()
                .h(30)
                .gap(4)
                .items_center(),
            false,
            |ui| {
                ui.scroll_x("scope-pages", |ui| {
                    for (index, name) in names.iter().enumerate() {
                        let selected = index == active;
                        let tone = if selected { Tone::Primary } else { Tone::Ghost };
                        let response = w::small_no_shrink(ui, name, tone)
                            .on_hover_text(format!("{name}\n双击重命名 · 中键或右键关闭"));
                        if response.clicked() && !selected {
                            switch_to = Some(index);
                        }
                        let dialog_id = ("scope-page-name", index);
                        if response.double_clicked() {
                            self.scope.editing_page = Some((index, name.clone()));
                            ui.native.open_dialog(dialog_id);
                        }
                        if response.native.middle_clicked() && count > 1 {
                            close = Some(index);
                        }
                        ui.native.context_menu(&response.native).children(|native| {
                            if native.menu_item("重命名").clicked() {
                                self.scope.editing_page = Some((index, name.clone()));
                                native.open_dialog(dialog_id);
                            }
                            if count > 1 && native.menu_item("关闭示波器").clicked() {
                                close = Some(index);
                            }
                        });
                        ui.native
                            .dialog(dialog_id)
                            .title("示波器名称")
                            .w(340)
                            .children(|native| {
                                let Some((page, mut current)) = self.scope.editing_page.take()
                                else {
                                    return;
                                };
                                if page != index {
                                    self.scope.editing_page = Some((page, current));
                                    return;
                                }
                                native
                                    .text_input(&mut current)
                                    .w_fill()
                                    .aria_label("示波器名称");
                                let mut action = None;
                                if native.key_pressed(crate::toolkit::Key::Escape) {
                                    action = Some(false);
                                }
                                native
                                    .row()
                                    .w_fill()
                                    .gap(8)
                                    .justify_end()
                                    .children(|native| {
                                        if native.button("取消").clicked() {
                                            action = Some(false);
                                        }
                                        if native.button("确定").primary().clicked()
                                            || native.key_pressed(crate::toolkit::Key::Enter)
                                        {
                                            action = Some(true);
                                        }
                                    });
                                match action {
                                    Some(true) => {
                                        let name: String = current
                                            .trim()
                                            .chars()
                                            .filter(|ch| !ch.is_control())
                                            .take(64)
                                            .collect();
                                        if !name.is_empty()
                                            && let Some(page) = self.scope.pages.get_mut(index)
                                        {
                                            page.name = name;
                                        }
                                        self.scope.editing_page = None;
                                        native.close_dialog(dialog_id);
                                    }
                                    Some(false) => {
                                        self.scope.editing_page = None;
                                        native.close_dialog(dialog_id);
                                    }
                                    None => self.scope.editing_page = Some((page, current)),
                                }
                            });
                    }
                });
                if w::icon_action(ui, crate::toolkit::IconName::Plus, "示波器", Tone::Ghost)
                    .on_hover_text("新建示波器页面")
                    .clicked()
                {
                    add = true;
                }
            },
        );
        if let Some(index) = switch_to {
            self.scope.switch_page(index);
        }
        if let Some(index) = close {
            self.scope.remove_page(index);
        }
        if add {
            self.scope.add_page();
        }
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
        if w::menu_item(
            ui,
            "返回实时采样",
            viewing_history || self.scope.frozen.is_some(),
        ) {
            self.scope.history.live();
            self.scope.clear_frozen();
            self.scope.view.set_mode(ScopeMode::Follow);
        }
    }
}
