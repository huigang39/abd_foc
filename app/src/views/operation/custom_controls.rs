use super::control_card;
use crate::app::gui_bridge::GuiControlEntry;
use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use rtscope::gui_bridge::{GuiControlWidgetKind, value_to_short_text};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

fn slider_decimals(step: Option<f64>, span: f64) -> usize {
    if let Some(st) = step
        && st > 0.0
    {
        if st >= 1.0 && (st - st.round()).abs() < 1e-9 {
            return 0;
        }
        let d = (-st.log10()).ceil();
        return (d.max(0.0) as usize).min(6);
    }
    if span <= 0.0 {
        return 3;
    }
    (4.0 - span.abs().max(1e-6).log10().floor()).clamp(0.0, 5.0) as usize
}

impl Workbench {
    pub(super) fn gui_bridge_pane_actions(&mut self, ui: &mut gui::Ui) {
        let dialog_id = "gui-bridge-add-control";
        if w::small_no_shrink(ui, "+ 控件", w::Tone::Secondary)
            .on_hover_text("添加通用自定义控制项 (开关 / 滑块 / 下拉框 / 输入框)")
            .clicked()
        {
            if self.runtime.gui_bridge.draft.key.is_empty()
                && let Some(first_var) = self.runtime.gui_bridge.variables.first()
            {
                self.runtime.gui_bridge.draft.key = first_var.name.clone();
            }
            self.runtime.gui_bridge.draft.error = None;
            ui.native.open_dialog(dialog_id);
        }
        if self.runtime.gui_bridge.online
            && w::small_no_shrink(ui, "断开", w::Tone::Ghost)
                .on_hover_text("结束当前外部推流连接 (保留已采集波形)")
                .clicked()
        {
            self.disconnect_gui_bridge();
        }
    }

    fn gui_bridge_add_control_dialog(&mut self, ui: &mut gui::Ui, dialog_id: &'static str) {
        let known_channels: Vec<String> = self
            .runtime
            .gui_bridge
            .variables
            .iter()
            .map(|v| v.name.clone())
            .collect();
        let mut created = None;
        let ctx = ui.ctx().clone();
        let base_id = ui.id().with(dialog_id);
        ui.native
            .dialog(dialog_id)
            .title("添加自定义控制控件")
            .w(520)
            .children(|native| {
                let mut dui = gui::Ui {
                    native,
                    ctx: ctx.clone(),
                    id: base_id,
                };
                let draft = &mut self.runtime.gui_bridge.draft;
                dui.container(crate::toolkit::Style::column().w_fill().gap(10), false, |ui| {
                    w::field(ui, "变量 / 对象键", |ui| {
                        ui.horizontal(|ui| {
                            ui.native
                                .text_input(&mut draft.key)
                                .w_fill()
                                .aria_label("目标变量或对象键");
                            if !known_channels.is_empty() {
                                w::menu(ui, "选通道", w::Tone::Secondary, |ui| {
                                    for ch in &known_channels {
                                        if w::menu_item(ui, ch, true) {
                                            draft.key = ch.clone();
                                        }
                                    }
                                });
                            }
                        });
                    });
                    w::field(ui, "显示名称", |ui| {
                        ui.native
                            .text_input(&mut draft.label)
                            .w_fill()
                            .aria_label("显示名称");
                    });
                    w::field(ui, "控件样式", |ui| {
                        w::segmented_fill(
                            ui,
                            &mut draft.kind,
                            &[
                                (GuiControlWidgetKind::Switch, "开关"),
                                (GuiControlWidgetKind::Slider, "滑块"),
                                (GuiControlWidgetKind::Select, "下拉框"),
                                (GuiControlWidgetKind::Number, "输入框"),
                            ],
                        );
                    });
                    match draft.kind {
                        GuiControlWidgetKind::Switch => {
                            w::field(ui, "关闭值 (Off)", |ui| {
                                ui.native.text_input(&mut draft.off_text).w_fill();
                            });
                            w::field(ui, "开启值 (On)", |ui| {
                                ui.native.text_input(&mut draft.on_text).w_fill();
                            });
                        }
                        GuiControlWidgetKind::Slider => {
                            w::field(ui, "最小值", |ui| {
                                ui.native.text_input(&mut draft.min_text).w_fill();
                            });
                            w::field(ui, "最大值", |ui| {
                                ui.native.text_input(&mut draft.max_text).w_fill();
                            });
                            w::field(ui, "步进", |ui| {
                                ui.native.text_input(&mut draft.step_text).w_fill();
                            });
                        }
                        GuiControlWidgetKind::Select => {
                            w::field(ui, "枚举项", |ui| {
                                ui.native
                                    .text_input(&mut draft.options_text)
                                    .w_fill()
                                    .aria_label("枚举项 0=关, 1=开");
                            });
                        }
                        GuiControlWidgetKind::Number => {}
                    }
                    w::field(ui, "单位 (可选)", |ui| {
                        ui.native.text_input(&mut draft.unit).w_fill();
                    });
                    if let Some(err) = &draft.error {
                        ui.colored_label(error(ui.ctx()), err);
                    }
                    ui.native
                        .row()
                        .w_fill()
                        .gap(8)
                        .justify_end()
                        .children(|native| {
                            if native.button("取消").clicked() {
                                native.close_dialog(dialog_id);
                            }
                            if native.button("添加").primary().clicked() {
                                match draft.build() {
                                    Ok(spec) => {
                                        created = Some(spec);
                                        draft.key.clear();
                                        draft.label.clear();
                                        draft.error = None;
                                        native.close_dialog(dialog_id);
                                    }
                                    Err(e) => {
                                        draft.error = Some(e);
                                    }
                                }
                            }
                        });
                });
            });
        if let Some(spec) = created {
            if let Some(u) = &spec.unit
                && !u.is_empty()
            {
                self.runtime
                    .gui_bridge
                    .channel_units
                    .insert(spec.key.clone(), u.clone());
            }
            if let Some(existing) = self
                .runtime
                .gui_bridge
                .controls
                .iter_mut()
                .find(|c| c.spec.key == spec.key)
            {
                *existing = GuiControlEntry::from_spec(spec);
            } else {
                self.runtime
                    .gui_bridge
                    .controls
                    .push(GuiControlEntry::from_spec(spec));
            }
            self.sync_gui_bridge_control_keys();
        }
    }

    pub(super) fn gui_bridge_control_panel(&mut self, ui: &mut gui::Ui) {
        self.gui_bridge_add_control_dialog(ui, "gui-bridge-add-control");
        let theme = ui.native.theme();
        if let Some(fault) = self.runtime.gui_bridge.fault.clone() {
            ui.container(
                crate::toolkit::Style::column()
                    .w_fill()
                    .p(12)
                    .gap(6)
                    .bg(theme.danger.alpha(0.04))
                    .border(1., theme.danger.alpha(0.25))
                    .rounded(8),
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.native
                            .icon(crate::toolkit::IconName::Shield)
                            .text_color(theme.danger);
                        ui.native
                            .text("当前故障")
                            .text_color(theme.danger)
                            .font_semibold();
                        ui.native.spacer();
                        if ui.native.button("清除").small().clicked() {
                            self.runtime.gui_bridge.fault = None;
                        }
                    });
                    ui.native.text(&fault).w_fill().text_size(13).selectable();
                },
            );
            ui.add_space(SPACE_SM);
        }
        if let Some(warning) = self.runtime.gui_bridge.warning.clone() {
            ui.container(
                crate::toolkit::Style::column()
                    .w_fill()
                    .p(10)
                    .gap(4)
                    .bg(theme.warning.alpha(0.05))
                    .border(1., theme.warning.alpha(0.25))
                    .rounded(8),
                false,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.native
                            .text("当前警告")
                            .text_color(theme.warning)
                            .font_semibold();
                        ui.native.spacer();
                        if ui.native.button("清除").small().clicked() {
                            self.runtime.gui_bridge.warning = None;
                        }
                    });
                    ui.native.text(&warning).w_fill().text_size(13).selectable();
                },
            );
            ui.add_space(SPACE_SM);
        }

        if self.runtime.gui_bridge.controls.is_empty() {
            control_card(ui, "自定义控制", "", |ui| {
                ui.container(
                    crate::toolkit::Style::column()
                        .w_fill()
                        .p(14)
                        .gap(10)
                        .bg(theme.surface)
                        .border(1., theme.border)
                        .rounded(8),
                    false,
                    |ui| {
                        ui.native
                            .text("点击右上角 \"+ 控件\" 添加开关, 滑块, 下拉框或输入框写入项, 或在命令行通过 --widget / --profile 自动注入.")
                            .text_size(12)
                            .muted()
                            .w_fill();
                        if !self.runtime.gui_bridge.variables.is_empty() {
                            ui.native.text("快捷添加已采集通道为滑块控件:").text_size(12).muted();
                            let names: Vec<String> = self
                                .runtime
                                .gui_bridge
                                .variables
                                .iter()
                                .take(8)
                                .map(|v| v.name.clone())
                                .collect();
                            ui.horizontal_wrapped(|ui| {
                                for name in names {
                                    if w::small(ui, &format!("+ {name}"), w::Tone::Secondary).clicked() {
                                        let cur = self
                                            .runtime
                                            .gui_bridge
                                            .latest_values
                                            .get(&name)
                                            .copied()
                                            .filter(|v| v.is_finite())
                                            .unwrap_or(0.0);
                                        let span = cur.abs().max(10.0) * 2.0;
                                        let spec = rtscope::gui_bridge::GuiControlSpec {
                                            key: name.clone(),
                                            label: name,
                                            group: None,
                                            unit: None,
                                            kind: GuiControlWidgetKind::Slider,
                                            value: Some(json!(cur)),
                                            min: Some(-span),
                                            max: Some(span),
                                            step: Some((span / 100.0).max(0.01)),
                                            off: json!(false),
                                            on: json!(true),
                                            options: Vec::new(),
                                        };
                                        self.runtime
                                            .gui_bridge
                                            .controls
                                            .push(GuiControlEntry::from_spec(spec));
                                        self.sync_gui_bridge_control_keys();
                                    }
                                }
                            });
                        }
                    },
                );
            });
            return;
        }

        let online = self.runtime.gui_bridge.online;
        let pointer_down = ui.native.input().down;
        let pointer_released = ui.native.input().released;
        let mut pending_writes: Vec<(usize, Value)> = Vec::new();
        let mut remove_idx: Option<usize> = None;

        let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
        for (idx, ctrl) in self.runtime.gui_bridge.controls.iter().enumerate() {
            let g_name = ctrl
                .spec
                .group
                .as_deref()
                .unwrap_or("通用控制")
                .to_owned();
            if let Some((_, list)) = groups.iter_mut().find(|(n, _)| *n == g_name) {
                list.push(idx);
            } else {
                groups.push((g_name, vec![idx]));
            }
        }

        ui.scroll("gui-bridge-controls", None, |ui| {
            for (g_idx, (group_title, indices)) in groups.iter().enumerate() {
                if g_idx > 0 {
                    ui.add_space(SPACE_MD);
                }
                let heading = if groups.len() == 1 && group_title == "通用控制" {
                    ""
                } else {
                    group_title.as_str()
                };
                control_card(ui, heading, "", |ui| {
                    ui.container(
                        crate::toolkit::Style::column()
                            .w_fill()
                            .p(10)
                            .gap(10)
                            .bg(theme.surface)
                            .border(1., theme.border)
                            .rounded(8),
                        false,
                        |ui| {
                            for (pos, &idx) in indices.iter().enumerate() {
                                if pos > 0 {
                                    ui.native.container(
                                        crate::toolkit::Style::column()
                                            .w_fill()
                                            .h(1)
                                            .bg(theme.border.alpha(0.5)),
                                    );
                                }
                                let entry = &mut self.runtime.gui_bridge.controls[idx];
                                ui.push_id(("gui-ctrl", idx, entry.spec.key.clone()), |ui| {
                                    let header_resp = ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&entry.spec.label)
                                                .size(BODY_SIZE)
                                                .strong(),
                                        )
                                        .on_hover_text(format!("目标键: {}", entry.spec.key));
                                        if entry.spec.label != entry.spec.key {
                                            ui.native
                                                .text(&entry.spec.key)
                                                .mono()
                                                .text_size(11)
                                                .muted()
                                                .truncate();
                                        }
                                        ui.native.spacer();
                                        if let Some(u) = &entry.spec.unit
                                            && !u.is_empty()
                                        {
                                            ui.native.text(u).text_size(11).muted();
                                        }
                                        if entry.pending_seq.is_some() {
                                            ui.native
                                                .text("写入中")
                                                .text_size(11)
                                                .text_color(theme.accent);
                                        }
                                    });
                                    ui.native
                                        .context_menu(&header_resp.response.native)
                                        .children(|native| {
                                            if native.menu_item("移除该控件").clicked() {
                                                remove_idx = Some(idx);
                                            }
                                        });

                                    ui.add_enabled_ui(online, |ui| match entry.spec.kind {
                                        GuiControlWidgetKind::Switch => {
                                            let state_txt = if entry.bool_val {
                                                format!("开启 ({})", value_to_short_text(&entry.spec.on))
                                            } else {
                                                format!("关闭 ({})", value_to_short_text(&entry.spec.off))
                                            };
                                            if ui
                                                .native
                                                .toggle(&mut entry.bool_val, state_txt)
                                                .changed()
                                            {
                                                let target = if entry.bool_val {
                                                    entry.spec.on.clone()
                                                } else {
                                                    entry.spec.off.clone()
                                                };
                                                pending_writes.push((idx, target));
                                            }
                                        }
                                        GuiControlWidgetKind::Slider => {
                                            let lo = entry.spec.min.unwrap_or(0.0);
                                            let hi = entry.spec.max.unwrap_or(lo + 10.0).max(lo + 1e-6);
                                            let decimals =
                                                slider_decimals(entry.spec.step, hi - lo);
                                            let changed = ui
                                                .native
                                                .value_slider(&mut entry.num_val, lo..=hi, lo..=hi)
                                                .w_fill()
                                                .h(34)
                                                .decimals(decimals)
                                                .trim_zeros()
                                                .tooltip("左右拖动实时写入, 单击直接输入数值")
                                                .changed();
                                            if changed {
                                                if let Some(st) = entry.spec.step
                                                    && st > 0.0
                                                    && pointer_down
                                                {
                                                    let steps = ((entry.num_val - lo) / st).round();
                                                    entry.num_val = (lo + steps * st).clamp(lo, hi);
                                                }
                                                let due = entry.last_sent.is_none_or(|t| {
                                                    t.elapsed() >= Duration::from_millis(45)
                                                });
                                                if !pointer_down || due {
                                                    entry.dragging_dirty = false;
                                                    pending_writes.push((idx, json!(entry.num_val)));
                                                } else {
                                                    entry.dragging_dirty = true;
                                                }
                                            } else if entry.dragging_dirty && (!pointer_down || pointer_released) {
                                                entry.dragging_dirty = false;
                                                pending_writes.push((idx, json!(entry.num_val)));
                                            }
                                        }
                                        GuiControlWidgetKind::Select => {
                                            let cur_label = entry
                                                .spec
                                                .options
                                                .get(entry.selected_idx)
                                                .map(|o| o.label.clone())
                                                .unwrap_or_else(|| "请选择".into());
                                            let mut chosen = None;
                                            w::combo(("gui-bridge-combo", idx))
                                                .selected_text(&cur_label)
                                                .show_ui(ui, |ui| {
                                                    for (o_idx, opt) in
                                                        entry.spec.options.iter().enumerate()
                                                    {
                                                        let val_str =
                                                            value_to_short_text(&opt.value);
                                                        let clicked = ui
                                                            .native
                                                            .stack()
                                                            .w_fill()
                                                            .h(30)
                                                            .children(|native| {
                                                                let r = native
                                                                    .menu_item("")
                                                                    .aria_label(&opt.label)
                                                                    .selected(
                                                                        entry.selected_idx == o_idx,
                                                                    )
                                                                    .response();
                                                                native
                                                                    .row()
                                                                    .fill()
                                                                    .px(10)
                                                                    .gap(8)
                                                                    .items_center()
                                                                    .children(|native| {
                                                                        native.text(&opt.label);
                                                                        native.spacer();
                                                                        if opt.label != val_str {
                                                                            native
                                                                                .text(&val_str)
                                                                                .mono()
                                                                                .text_size(11)
                                                                                .muted();
                                                                        }
                                                                    });
                                                                r.clicked()
                                                            });
                                                        if clicked {
                                                            chosen = Some(o_idx);
                                                        }
                                                    }
                                                });
                                            if let Some(o_idx) = chosen
                                                && entry.selected_idx != o_idx
                                            {
                                                entry.selected_idx = o_idx;
                                                if let Some(opt) = entry.spec.options.get(o_idx) {
                                                    pending_writes.push((idx, opt.value.clone()));
                                                }
                                            }
                                        }
                                        GuiControlWidgetKind::Number => {
                                            let lo = entry.spec.min;
                                            let hi = entry.spec.max;
                                            ui.horizontal(|ui| {
                                                let resp = ui
                                                    .native
                                                    .text_input(&mut entry.input_text)
                                                    .w_fill()
                                                    .h(34)
                                                    .aria_label(&entry.spec.label)
                                                    .tooltip("输入目标值后按 Enter 回车或点击右侧写入")
                                                    .response();
                                                if resp.changed() {
                                                    entry.input_dirty = true;
                                                }
                                                let focused_now = resp.focused();
                                                let submitted_by_blur =
                                                    entry.was_focused && !focused_now && entry.input_dirty;
                                                entry.was_focused = focused_now;
                                                let click_send =
                                                    w::small_no_shrink(ui, "写入", w::Tone::Secondary)
                                                        .clicked();
                                                if click_send || submitted_by_blur {
                                                    let trimmed = entry.input_text.trim().to_owned();
                                                    if !trimmed.is_empty() {
                                                        entry.input_dirty = false;
                                                        if let Ok(mut num) = trimmed.parse::<f64>()
                                                            && num.is_finite()
                                                        {
                                                            if let Some(min_v) = lo {
                                                                num = num.max(min_v);
                                                            }
                                                            if let Some(max_v) = hi {
                                                                num = num.min(max_v);
                                                            }
                                                            entry.num_val = num;
                                                            pending_writes.push((idx, json!(num)));
                                                        } else {
                                                            pending_writes.push((idx, json!(trimmed)));
                                                        }
                                                    }
                                                }
                                            });
                                        }
                                    });

                                    if let Some(err) = &entry.last_error {
                                        ui.colored_label(error(ui.ctx()), err);
                                    }
                                });
                            }
                        },
                    );
                });
            }
        });

        if let Some(r_idx) = remove_idx
            && r_idx < self.runtime.gui_bridge.controls.len()
        {
            self.runtime.gui_bridge.controls.remove(r_idx);
            self.sync_gui_bridge_control_keys();
        }
        for (idx, val) in pending_writes {
            let _ = Instant::now();
            self.send_gui_control_write(idx, val);
        }
    }
}
