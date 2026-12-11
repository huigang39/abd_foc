mod backup;
mod grouping {
    pub(super) const LAYERS: [&str; 3] = ["硬件", "算法", "应用"];

    pub(super) fn layer(group: &str) -> &'static str {
        match group {
            "执行器" | "电机" | "驱动板" | "驱动" | "编码器" | "输出轴编码器" | "力矩传感器" | "位置" => "硬件",
            "电流环" | "调制器" | "观测器" | "滤波器" | "补偿器" => "算法",
            _ => "应用",
        }
    }

    pub(super) fn path(id: u32, group: &str) -> (&str, Option<&str>) {
        if matches!(id, 0x5031 | 0x5032) { return ("校准", Some("负载力矩倍频")); }
        match group {
            "位置环" | "速度环" | "力矩环" | "PD 环" => ("控制环", Some(group)),
            "校准" | "电角度校准" | "编码器校准" if id == 0x5001 || id == 0x5002 =>
                ("校准", Some("电角度零位")),
            "弓望标定" | "非线性校准" | "摩擦辨识" | "摩擦" | "负载力矩倍频辨识" => ("校准", Some(group)),
            "摩擦补偿" | "负载力矩倍频" | "负载力矩动态惯量" | "动态惯量前馈" => ("补偿器", Some(group)),
            "温度低通" | "负载力矩低通" | "负载力矩跟踪陷波" => ("滤波器", Some(group)),
            "无感" | "磁链观测器" | "滑模观测器" => ("观测器", Some("无感")),
            "负载力矩扰动观测器" => ("观测器", Some(group)),
            "调制" => ("调制器", None),
            _ => (group, None),
        }
    }

    pub(super) fn order(group: &str) -> usize {
        ["执行器", "驱动板", "电流环", "调制器", "观测器", "滤波器", "补偿器", "控制环", "校准",
         "编码器", "输出轴编码器", "力矩传感器", "电机", "运行", "故障", "其他"]
            .iter().position(|name| *name == group).unwrap_or(10)
    }

    pub(super) fn section_order(group: &str) -> usize {
        ["位置环", "速度环", "力矩环", "PD 环", "电角度零位", "弓望标定", "非线性校准"]
            .iter().position(|name| *name == group).unwrap_or(8)
    }
}

use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use abd_core::{
    AppCommand, DeviceState, ParameterAction, ParameterKey,
    ParameterValue,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Editor {
    boot: u32,
    pub(crate) revision: u32,
    values: BTreeMap<ParameterKey, f64>,
    pub(crate) pending: Option<u64>,
    prior_error: Option<String>,
    pending_keys: Vec<ParameterKey>,
    backup_selection: Option<(u32, u32, u64)>,
}

impl Editor {
    pub(crate) fn sync(&mut self, snapshot: &abd_core::ParameterSnapshot) {
        if self.boot != snapshot.boot {
            *self = Editor {
                boot: snapshot.boot,
                revision: snapshot.revision,
                ..Editor::default()
            };
        }
        if self.pending
            .is_some_and(|operation| {
                !snapshot.busy
                    && (snapshot.operation >= operation
                        || snapshot.error != self.prior_error)
            })
        {
            self.pending = None;
            if snapshot.error.is_none() {
                for key in self.pending_keys.drain(..) { self.values.remove(&key); }
                self.revision = snapshot.revision;
            }
        }
        if self.values.is_empty() {
            self.revision = snapshot.revision;
        }
    }
    pub(crate) fn submitted(&mut self, snapshot: &abd_core::ParameterSnapshot, action: &ParameterAction) {
        self.pending_keys = match action {
            ParameterAction::Apply { changes, .. } => changes.iter().map(|(key, _)| *key).collect(),
            ParameterAction::Write { key, .. } => vec![*key],
            _ => Vec::new(),
        };
        self.pending = Some(snapshot.operation.wrapping_add(1));
        self.prior_error = snapshot.error.clone();
    }
}

impl Workbench {
    fn parameter_group_title(&self, group: &str) -> String {
        if group != "力矩传感器" { return group.to_owned(); }
        let sensor = &self.runtime.snapshot.driver_diagnostics.drivers[1];
        if sensor.present && (1..=4).contains(&sensor.model) {
            return sensor.name(1).to_owned();
        }
        let model = self.configuration.project.configuration.as_ref()
            .and_then(|c| c.parameters("hw-drivers")["torqueSensorModel"].as_str());
        match model {
            Some("MC_TOR_SENSOR_KW") => "坤维力矩传感器",
            Some("MC_TOR_SENSOR_XH") => "星汇力矩传感器",
            Some("MC_TOR_SENSOR_LD") => "蓝点力矩传感器",
            Some("MC_TOR_SENSOR_SMH") => "三木禾力矩传感器",
            _ => "力矩传感器",
        }.to_owned()
    }

    fn parameter_fields(&mut self, ui: &mut gui::Ui, parameters: &[&abd_core::Parameter], enabled: bool) {
        let ctx = ui.ctx().clone();
        let stacked = ui.available_width() < 440.0;
        let field_width = ui.available_width();
        for parameter in parameters.iter().filter(|p| p.key.id != 0x4020) {
        ui.push_id(parameter.key, |ui| {
            ui.container(if stacked {
                crate::toolkit::Style::column().w_fill().gap(4)
            } else {
                crate::toolkit::Style::row().w_fill().gap(8).items_center()
            }, false, |ui| {
                let mut v = self
                    .runtime
                    .parameter_editor
                    .values
                    .get(&parameter.key)
                    .copied()
                    .unwrap_or(parameter.value.number());
                let changed = !parameter.read_only && (v != parameter.value.number()
                    || parameter.value != parameter.saved);
                ui.add_sized(
                    [if stacked { field_width } else { 184.0 }, if stacked { 22.0 } else { CONTROL_HEIGHT }],
                    gui::Label::new(
                        RichText::new(if parameter.key.id == 0x5001 { "强拖电流" } else { &parameter.name }).color(if changed {
                            accent(&ctx)
                        } else {
                            ink(&ctx)
                        }),
                    )
                    .truncate(),
                );
                ui.container(crate::toolkit::Style::row().w_fill().gap(8).items_center(), false, |ui| {
                let unit = abd_core::units::display_label(&parameter.unit);
                let unit_width = (unit.chars().count() as f32 * 7.5).min(120.0);
                let input_width = if stacked {
                    (field_width - unit_width - 12.0).clamp(80.0, 240.0)
                } else { 125.0 };
                let response = ui
                    .add_enabled_ui(enabled && !parameter.read_only, |ui| {
                        if matches!(parameter.key.id, 0x6601 | 0x6602 | 0x6806 | 0x6908) {
                            let options = match parameter.key.id {
                                0x6601 => [(0., "强拖"), (1., "高频注入")],
                                0x6602 => [(1., "磁链"), (2., "滑模")],
                                _ => [(0., "PLL"), (1., "atan2")],
                            };
                            let before = v;
                            let selected = options.iter().find(|(n, _)| *n == v).map_or("—", |(_, label)| *label);
                            let mut response = w::combo(("parameter-enum", parameter.key)).width(input_width).selected_text(selected).show_ui(ui, |ui| {
                                for (value, label) in options {
                                    if value >= parameter.minimum && value <= parameter.maximum {
                                        ui.selectable_value(&mut v, value, label);
                                    }
                                }
                            }).response;
                            if v != before { response.mark_changed(); }
                            response
                        } else if let ParameterValue::Bool(_) = parameter.value {
                            let mut checked = v != 0.0;
                            let r = ui.checkbox(&mut checked, "");
                            v = f64::from(u8::from(checked));
                            r
                        } else {
                            let decimals = parameter_display_decimals(parameter.key.id, v);
                            ui.add_sized(
                                [input_width, 30.0],
                                w::input(
                                    gui::DragValue::new(&mut v)
                                        .range(
                                            parameter.minimum..=parameter.maximum,
                                        )
                                        .speed(if parameter.maximum <= 1.0 {
                                            0.001
                                        } else {
                                            0.01
                                        })
                                        .max_decimals(decimals),
                                ),
                            )
                        }
                    })
                    .inner
                    .on_disabled_hover_text(if parameter.read_only { "自动计算" } else { "正在处理参数" });
                if response.changed() {
                    if matches!(parameter.value, ParameterValue::Float(_)) {
                        v = f64::from(v as f32);
                    }
                    if v == parameter.value.number() {
                        self.runtime.parameter_editor.values.remove(&parameter.key);
                    } else {
                        self.runtime
                            .parameter_editor
                            .values
                            .insert(parameter.key, v);
                    }
                }
                ui.label(RichText::new(unit).color(muted(&ctx)));
                response.on_hover_text(format!(
                    "默认: {}{}{}{}",
                    parameter.default.number(),
                    if parameter.unit.is_empty() { "" } else { " " },
                    abd_core::units::display_label(&parameter.unit),
                    if parameter.disabled_only {
                        "; 失能后可应用"
                    } else {
                        ""
                    }
                ));
                });
            });
        });
        }
    }

    fn sensorless_parameter_fields(&mut self, ui: &mut gui::Ui, parameters: &[&abd_core::Parameter], enabled: bool) {
        let fields: Vec<_> = parameters.iter().copied()
            .filter(|p| !matches!(p.group.as_str(), "磁链观测器" | "滑模观测器")).collect();
        self.parameter_fields(ui, &fields, enabled);
        for (group, title) in [("磁链观测器", "磁链"), ("滑模观测器", "滑模")] {
            let fields: Vec<_> = parameters.iter().copied()
                .filter(|p| p.group == group && matches!(p.key.id, 0x6802 | 0x6901 | 0x6904)).collect();
            if fields.is_empty() { continue; }
            w::Disclosure::new(title).id_salt(("sensorless-live-parameters", group))
                .body_indent(12.0).default_open(true)
                .show(ui, |ui| self.parameter_fields(ui, &fields, enabled));
        }
    }

    pub(crate) fn parameters_view(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        let mut snapshot = self.runtime.snapshot.parameters.clone();
        snapshot
            .entries
            .retain(|parameter| !parameter.calibration_result);
        let connected = self.connected();
        if !connected {
            self.runtime.parameter_editor = Editor::default();
            w::card(ui, "SDO 参数", "", |ui| {
                ui.label(RichText::new("连接设备后读取 SDO 参数").color(muted(&ctx)));
            });
            return;
        }
        self.runtime.parameter_editor.sync(&snapshot);
        let changes: Vec<_> = snapshot
            .entries
            .iter()
            .filter_map(|parameter| {
                if parameter.read_only { return None; }
                let v = *self.runtime.parameter_editor.values.get(&parameter.key)?;
                let value = match parameter.value {
                    ParameterValue::Bool(_) => ParameterValue::Bool(v != 0.0),
                    ParameterValue::Float(_) => ParameterValue::Float(v as f32),
                };
                (value != parameter.value).then_some((parameter.key, value))
            })
            .collect();
        let unapplied = !changes.is_empty();
        let busy = snapshot.busy || self.runtime.parameter_editor.pending.is_some();
        let disabled = !matches!(
            self.runtime.snapshot.state,
            DeviceState::Enabled | DeviceState::Calibrating
        );
        let mut action = None;
        ui.scroll("device-parameters", None, |ui| {
            w::card(ui, "SDO 参数", "", |ui| {
                if let Some(error) = &snapshot.error {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new(error).color(warn(&ctx)));
                } else if !snapshot.available && !busy {
                    ui.add_space(SPACE_SM);
                    ui.label(RichText::new("当前连接未提供在线配参").color(muted(&ctx)));
                }
                if snapshot.storage_readonly {
                    ui.label(
                        RichText::new("Flash 格式较新, 当前固件不能覆盖保存").color(warn(&ctx)),
                    );
                } else if snapshot.available && !snapshot.storage_available {
                    ui.label(RichText::new("固件未提供 Flash 参数存储").color(muted(&ctx)));
                }
                if snapshot.rejected_saved_values {
                    ui.label(
                        RichText::new("部分保存值不适用于当前固件, 已使用默认值").color(warn(&ctx)),
                    );
                }
                if snapshot.available && snapshot.storage_available {
                    action = backup::show(ui, &self.runtime.snapshot.parameters,
                        &mut self.runtime.parameter_editor.backup_selection);
                }
            });
            let mut groups: Vec<_> = snapshot.entries.iter()
                .map(|p| grouping::path(p.key.id, &p.group).0)
                .collect();
            groups.sort_by_key(|group| (grouping::order(group), *group));
            groups.dedup();
            let columns = ((ui.available_width() + 14.0) / 364.0).floor().clamp(1.0, 3.0) as usize;
            gui::Grid::new("parameter-layers").num_columns(columns).show(ui, |ui| {
            for layer in grouping::LAYERS {
                let groups: Vec<_> = groups.iter().copied().filter(|group| grouping::layer(group) == layer).collect();
                if groups.is_empty() { continue; }
                ui.push_id(layer, |ui| w::card(ui, layer, "", |ui| {
                    for group in groups {
                    let heading = self.parameter_group_title(group);
                    w::Disclosure::new(RichText::new(&heading).size(15.0))
                        .id_salt(("parameter-module", layer, group)).body_indent(12.0).default_open(true).show(ui, |ui| {
                    let parameters: Vec<_> = snapshot.entries.iter()
                        .filter(|p| grouping::path(p.key.id, &p.group).0 == group).collect();
                    let mut sections: Vec<_> = parameters.iter()
                        .map(|p| grouping::path(p.key.id, &p.group).1).collect();
                    sections.sort_by_key(|section| (grouping::section_order(section.unwrap_or("")), *section));
                    sections.dedup();
                    for section in sections {
                        let fields: Vec<_> = parameters.iter().copied()
                            .filter(|p| grouping::path(p.key.id, &p.group).1 == section).collect();
                        if let Some(section) = section {
                            w::Disclosure::new(section)
                                .id_salt(("parameter-section", group, section))
                                .body_indent(12.0)
                                .default_open(true)
                                .show(ui, |ui| {
                                    if group == "观测器" && section == "无感" {
                                        self.sensorless_parameter_fields(ui, &fields, !busy && action.is_none());
                                    } else {
                                        self.parameter_fields(ui, &fields, !busy && action.is_none());
                                    }
                                });
                        } else {
                            self.parameter_fields(ui, &fields, !busy && action.is_none());
                        }
                    }
                    });
                    }
                }));
            }
            });
        });
        let theme = ui.native.theme();
        ui.add_space(SPACE_SM);
        ui.container(
            crate::toolkit::Style::column()
                .w_fill()
                .p(10)
                .bg(theme.surface)
                .border(1., theme.border)
                .rounded(8),
            false,
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let can_apply = disabled
                        || changes.iter().all(|(key, _)| {
                            snapshot
                                .entries
                                .iter()
                                .any(|p| p.key == *key && !p.disabled_only)
                        });
                    ui.add_enabled_ui(
                        !busy && snapshot.available && unapplied && can_apply,
                        |ui| {
                            if w::action(
                                ui,
                                crate::toolkit::IconName::CheckCheck,
                                "应用",
                                w::Tone::Primary,
                            )
                            .on_disabled_hover_text(if can_apply {
                                "修改参数后应用"
                            } else {
                                "部分参数需要先失能"
                            })
                            .clicked()
                            {
                                action = Some(ParameterAction::Apply {
                                    changes: changes.clone(),
                                    revision: self.runtime.parameter_editor.revision,
                                });
                            }
                        },
                    );
                    ui.add_enabled_ui(
                        !busy
                            && snapshot.available
                            && disabled
                            && snapshot.storage_available
                            && !snapshot.storage_readonly
                            && snapshot.dirty
                            && !unapplied,
                        |ui| {
                            if w::action(
                                ui,
                                crate::toolkit::IconName::Save,
                                "保存",
                                w::Tone::Secondary,
                            )
                            .on_disabled_hover_text(if unapplied {
                                "请先应用"
                            } else {
                                "失能后保存参数"
                            })
                            .clicked()
                            {
                                action = Some(ParameterAction::Save {
                                    revision: snapshot.revision,
                                });
                            }
                        },
                    );
                    ui.add_enabled_ui(!busy, |ui| {
                        if w::icon_action(ui, crate::toolkit::IconName::Refresh, "刷新", w::Tone::Ghost)
                            .clicked()
                        {
                            action = Some(ParameterAction::Refresh);
                        }
                    });
                    ui.add_enabled_ui(!busy && snapshot.available, |ui| {
                        if w::button(ui, "恢复已保存", w::Tone::Ghost).clicked() {
                            self.runtime.parameter_editor.values = snapshot
                                .entries
                                .iter()
                                .filter(|p| !p.read_only && p.saved != p.value)
                                .map(|p| (p.key, p.saved.number()))
                                .collect();
                            self.runtime.parameter_editor.revision = snapshot.revision;
                        }
                        if w::button(ui, "恢复默认", w::Tone::Ghost).clicked() {
                            self.runtime.parameter_editor.values = snapshot
                                .entries
                                .iter()
                                .filter(|p| !p.read_only && p.default != p.value)
                                .map(|p| (p.key, p.default.number()))
                                .collect();
                            self.runtime.parameter_editor.revision = snapshot.revision;
                        }
                    });
                    if busy {
                        ui.spinner();
                    } else if snapshot.available {
                        w::pill(
                            ui,
                            if unapplied {
                                "未应用"
                            } else if snapshot.dirty {
                                "未保存"
                            } else {
                                "已同步"
                            },
                            if unapplied || snapshot.dirty {
                                accent(&ctx)
                            } else {
                                muted(&ctx)
                            },
                        );
                    }
                });
            },
        );
        if let Some(action) = action {
            self.runtime.parameter_editor.submitted(&snapshot, &action);
            self.command(AppCommand::Parameters(action));
        }
    }
}

impl Workbench {
    pub(crate) fn live_control_parameters(&mut self, ui: &mut gui::Ui) {
        let snapshot = self.runtime.snapshot.parameters.clone();
        if !snapshot.available { return; }
        self.runtime.parameter_editor.sync(&snapshot);
        let groups = tuning_groups(self.runtime.settings.mode);
        let mut action = None;
        for (title, ids) in groups {
            if title == "力矩环"
                && self.torque_closed_loop_supported()
                && !self.torque_closed_loop_enabled()
            {
                continue;
            }
            let parameters: Vec<_> = snapshot.entries.iter().filter(|p| ids.contains(&p.key.id) && !p.calibration_result).collect();
            if parameters.is_empty() { continue; }
            w::Disclosure::new(title).id_salt(("live-loop", title)).default_open(true).show(ui, |ui| {
                let busy = snapshot.busy || self.runtime.parameter_editor.pending.is_some() || self.busy() || self.runtime.snapshot.mode_switching;
                let compact = ui.available_width() < 500.0;
                ui.container(crate::toolkit::Style::row().w_fill().gap(8).items_stretch(), false, |ui| {
                ui.vertical(|ui| {
                for parameter in &parameters {
                    ui.push_id(("live-parameter", parameter.key), |ui| {
                        let editor = &mut self.runtime.parameter_editor;
                        let mut value = editor.values.get(&parameter.key).copied().unwrap_or(parameter.value.number());
                        let dirty = value != parameter.value.number();
                        let theme = ui.native.theme();
                        let label_color = if dirty { theme.accent } else { theme.foreground };
                        let (v_min, v_max) = live_parameter_visual_range(parameter, value);
                        let decimals = live_slider_decimals(value, v_max - v_min);
                        let disabled = busy || (parameter.disabled_only && self.runtime.snapshot.state == DeviceState::Enabled);
                        let mut input = |ui: &mut gui::Ui| ui.native.value_slider(&mut value, parameter.minimum..=parameter.maximum, v_min..=v_max).w_fill().h(36).decimals(decimals)
                            .trim_zeros().steppers_hidden().disabled(disabled).aria_label(format!("{title} {}", parameter.name))
                            .tooltip("左右拖动调节参数(按住 Shift 微调), 单击直接输入").response();
                        let response = if compact {
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    ui.native.text(&parameter.name).w(34).text_color(label_color);
                                    ui.native.text(abd_core::units::display_label(&parameter.unit)).w_fill().text_size(11).muted().truncate().tooltip(&parameter.unit);
                                });
                                input(ui)
                            }).inner
                        } else {
                            ui.horizontal(|ui| {
                                ui.native.text(&parameter.name).w(34).text_color(label_color);
                                let response = input(ui);
                                ui.native.text(abd_core::units::display_label(&parameter.unit)).text_size(11).muted().w(98).truncate().tooltip(&parameter.unit);
                                response
                            }).inner
                        };
                            if response.changed() {
                                value = f64::from(value as f32);
                                if value == parameter.value.number() { editor.values.remove(&parameter.key); }
                                else { editor.values.insert(parameter.key, value); }
                            }
                    });
                }
                });
                let changes: Vec<_> = parameters.iter().filter_map(|p| {
                    let value = self.runtime.parameter_editor.values.get(&p.key).copied()?;
                    (value != p.value.number()).then_some((p.key, ParameterValue::Float(value as f32)))
                }).collect();
                if ui.native.button("下发参数").primary().w(112).h(crate::toolkit::Sizing::Fit).disabled(busy || changes.is_empty() || action.is_some()).aria_label(format!("下发{title}参数")).clicked() {
                    action = Some(ParameterAction::Apply { changes, revision: self.runtime.parameter_editor.revision });
                }
                });
            });
        }
        if let Some(action) = action {
            self.runtime.parameter_editor.submitted(&snapshot, &action);
            self.command(AppCommand::Parameters(action));
        }
    }
}

fn tuning_groups(mode: abd_core::ControlMode) -> Vec<(&'static str, &'static [u32])> {
    use abd_core::ControlMode;
    let position = ("位置环", &[0x4201][..]);
    let speed = ("速度环", &[0x4001, 0x4002, 0x4011, 0x4012][..]);
    let torque = ("力矩环", &[0x6001, 0x6002, 0x6003][..]);
    let pd = ("PD 环", &[0x4301, 0x4302, 0x4311, 0x4312][..]);
    match mode {
        ControlMode::Pp | ControlMode::Csp => vec![position, speed, torque],
        ControlMode::Speed | ControlMode::Pv => vec![speed, torque],
        ControlMode::Pd => vec![pd, torque],
        ControlMode::Current | ControlMode::Pt => vec![torque],
        _ => Vec::new(),
    }
}

fn nice_parameter_span(raw: f64) -> f64 {
    let v = raw.abs().max(1e-4);
    let exp = 10.0_f64.powf(v.log10().floor());
    let norm = v / exp;
    let mult = if norm <= 1.0 {
        1.0
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 5.0 {
        5.0
    } else {
        10.0
    };
    mult * exp
}

fn live_parameter_visual_range(parameter: &abd_core::Parameter, current: f64) -> (f64, f64) {
    let min = parameter.minimum;
    let max = parameter.maximum;
    let anchor = parameter
        .value
        .number()
        .abs()
        .max(parameter.saved.number().abs())
        .max(parameter.default.number().abs());
    let eff_anchor = if anchor > 1e-7 {
        anchor
    } else {
        match parameter.key.id {
            0x6002 => 0.01,
            0x6001 => 2.0,
            0x6003 | 0x4302 | 0x4312 => 2.0,
            0x4001 | 0x4011 => 2.0,
            0x4002 | 0x4012 => 20.0,
            0x4201 | 0x4301 | 0x4311 => 50.0,
            _ => 10.0,
        }
    };
    let full = max - min;
    if full.is_finite() && full > 0.0 && full <= (eff_anchor * 12.0).max(5.0) {
        return (min, max);
    }
    let span = nice_parameter_span((eff_anchor * 2.5).max(current.abs() * 1.25));
    let v_max = span.clamp(min.max(1e-4), max);
    let v_min = if min >= 0.0 { min } else { (-span).max(min) };
    (v_min, v_max.max(v_min + 1e-6))
}

fn live_slider_decimals(value: f64, span: f64) -> usize {
    let by_span = if span.is_finite() && span > 0.0 {
        (4.0 - span.log10().floor()).clamp(2.0, 6.0) as usize
    } else {
        4
    };
    if value != 0.0 && value.is_finite() && value.abs() < 0.01 {
        by_span.max(6)
    } else {
        by_span
    }
}

fn parameter_decimals(value: f64) -> usize {
    if value == 0.0 || !value.is_finite() {
        6
    } else {
        (5.0 - value.abs().log10().floor()).clamp(0.0, 15.0) as usize
    }
}

fn parameter_display_decimals(id: u32, value: f64) -> usize {
    if matches!(id, 0x6301 | 0x6302) && value != 0.0 && value.is_finite() {
        (3.0 - value.abs().log10().floor()).clamp(0.0, 15.0) as usize
    } else {
        parameter_decimals(value)
    }
}

fn bytes(value: u32) -> String {
    if value < 1024 {
        format!("{value} B")
    } else {
        format!("{:.1} KiB", f64::from(value) / 1024.0)
    }
}
