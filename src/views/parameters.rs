use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui::{self, RichText};
use rtcore::{AppCommand, DeviceState, ParameterAction, ParameterKey, ParameterValue};
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Editor {
    boot: u32,
    revision: u32,
    values: BTreeMap<ParameterKey, f64>,
    pending: Option<u64>,
    prior_error: Option<String>,
}

impl Workbench {
    pub(crate) fn parameters_view(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let snapshot = self.snapshot.parameters.clone();
        let connected = self.connected();
        if !connected {
            self.parameter_editor = Editor::default();
            w::card(ui, "设备参数", "", |ui| {
                ui.label(RichText::new("连接设备后读取参数").color(muted(&ctx)));
            });
            return;
        }
        if self.parameter_editor.boot != snapshot.boot {
            self.parameter_editor = Editor {
                boot: snapshot.boot,
                revision: snapshot.revision,
                ..Editor::default()
            };
        }
        if self.parameter_editor.pending.is_some_and(|operation| {
            !snapshot.busy
                && (snapshot.operation >= operation
                    || snapshot.error != self.parameter_editor.prior_error)
        }) {
            self.parameter_editor.pending = None;
            if snapshot.error.is_none() {
                self.parameter_editor.values.clear();
            }
        }
        if self.parameter_editor.values.is_empty() {
            self.parameter_editor.revision = snapshot.revision;
        }
        let changes: Vec<_> = snapshot
            .entries
            .iter()
            .filter_map(|parameter| {
                let v = *self.parameter_editor.values.get(&parameter.key)?;
                let value = match parameter.value {
                    ParameterValue::Bool(_) => ParameterValue::Bool(v != 0.0),
                    ParameterValue::Float(_) => ParameterValue::Float(v as f32),
                };
                (value != parameter.value).then_some((parameter.key, value))
            })
            .collect();
        let unapplied = !changes.is_empty();
        let busy = snapshot.busy || self.parameter_editor.pending.is_some();
        let disabled = !matches!(
            self.snapshot.state,
            DeviceState::Enabled | DeviceState::Calibrating
        );
        let mut action = None;
        w::card(ui, "设备参数", "", |ui| {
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
                        if w::primary(ui, "应用到 RAM")
                            .on_disabled_hover_text(if can_apply {
                                "修改参数后应用"
                            } else {
                                "部分参数需要先失能"
                            })
                            .clicked()
                        {
                            action = Some(ParameterAction::Apply {
                                changes: changes.clone(),
                                revision: self.parameter_editor.revision,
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
                        if w::secondary(ui, "保存到 Flash")
                            .on_disabled_hover_text(if unapplied {
                                "请先应用到 RAM"
                            } else {
                                "失能后保存已生效的 RAM 参数"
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
                    if w::secondary(ui, "刷新").clicked() {
                        action = Some(ParameterAction::Refresh);
                    }
                });
                ui.add_enabled_ui(!busy && snapshot.available, |ui| {
                    if w::secondary(ui, "恢复已保存").clicked() {
                        self.parameter_editor.values = snapshot
                            .entries
                            .iter()
                            .filter(|p| p.saved != p.value)
                            .map(|p| (p.key, p.saved.number()))
                            .collect();
                        self.parameter_editor.revision = snapshot.revision;
                    }
                    if w::secondary(ui, "恢复默认").clicked() {
                        self.parameter_editor.values = snapshot
                            .entries
                            .iter()
                            .filter(|p| p.default != p.value)
                            .map(|p| (p.key, p.default.number()))
                            .collect();
                        self.parameter_editor.revision = snapshot.revision;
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
                            warn(&ctx)
                        } else {
                            muted(&ctx)
                        },
                    );
                }
            });
            if let Some(error) = &snapshot.error {
                ui.add_space(SPACE_SM);
                ui.label(RichText::new(error).color(warn(&ctx)));
            } else if !snapshot.available && !busy {
                ui.add_space(SPACE_SM);
                ui.label(RichText::new("当前连接未提供在线配参").color(muted(&ctx)));
            }
            if snapshot.storage_readonly {
                ui.label(RichText::new("Flash 格式较新，当前固件不能覆盖保存").color(warn(&ctx)));
            } else if snapshot.available && !snapshot.storage_available {
                ui.label(RichText::new("固件未提供 Flash 参数存储").color(muted(&ctx)));
            }
            if snapshot.rejected_saved_values {
                ui.label(
                    RichText::new("部分保存值不适用于当前固件，已使用默认值").color(warn(&ctx)),
                );
            }
        });
        let mut groups = Vec::<String>::new();
        for parameter in &snapshot.entries {
            if !groups.contains(&parameter.group) {
                groups.push(parameter.group.clone());
            }
        }
        for group in groups {
            ui.add_space(SPACE_MD);
            w::card(ui, &group, "", |ui| {
                for parameter in snapshot.entries.iter().filter(|p| p.group == group) {
                    ui.push_id(parameter.key, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized([180.0, 32.0], egui::Label::new(&parameter.name));
                            let enabled = !busy && action.is_none();
                            let mut v = self
                                .parameter_editor
                                .values
                                .get(&parameter.key)
                                .copied()
                                .unwrap_or(parameter.value.number());
                            let response = ui
                                .add_enabled_ui(enabled, |ui| {
                                    if let ParameterValue::Bool(_) = parameter.value {
                                        let mut checked = v != 0.0;
                                        let r = ui.checkbox(&mut checked, "");
                                        v = f64::from(u8::from(checked));
                                        r
                                    } else {
                                        ui.add_sized(
                                            [125.0, 30.0],
                                            egui::DragValue::new(&mut v)
                                                .range(parameter.minimum..=parameter.maximum)
                                                .speed(if parameter.maximum <= 1.0 {
                                                    0.001
                                                } else {
                                                    0.01
                                                })
                                                .max_decimals(6),
                                        )
                                    }
                                })
                                .inner
                                .on_disabled_hover_text("正在处理参数");
                            if response.changed() {
                                if matches!(parameter.value, ParameterValue::Float(_)) {
                                    v = f64::from(v as f32);
                                }
                                if v == parameter.value.number() {
                                    self.parameter_editor.values.remove(&parameter.key);
                                } else {
                                    self.parameter_editor.values.insert(parameter.key, v);
                                }
                            }
                            ui.label(RichText::new(&parameter.unit).color(muted(&ctx)));
                            if v != parameter.value.number() || parameter.value != parameter.saved {
                                w::dot(ui, warn(&ctx));
                            }
                            response.on_hover_text(format!(
                                "默认：{}{}{}{}",
                                parameter.default.number(),
                                if parameter.unit.is_empty() { "" } else { " " },
                                parameter.unit,
                                if parameter.disabled_only {
                                    "；失能后可应用"
                                } else {
                                    ""
                                }
                            ));
                        });
                    });
                }
            });
        }
        if let Some(action) = action {
            self.parameter_editor.pending = Some(snapshot.operation.wrapping_add(1));
            self.parameter_editor.prior_error = snapshot.error.clone();
            self.command(AppCommand::Parameters(action));
        }
    }
}
