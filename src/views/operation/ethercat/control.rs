use crate::gui;
use crate::{app::Workbench, theme::*, widgets as w};
use rtlink::ethercat::{
    profile::{self, Action, Kind},
    session::Command,
};

impl Workbench {
    pub(in crate::views::operation) fn ethercat_drive(&mut self, ui: &mut gui::Ui) {
        let snapshot = &self.runtime.ethercat.snapshot;
        let word = snapshot
            .tx
            .entries
            .iter()
            .find(|e| e.index == 0x6041 && e.subindex == 0)
            .and_then(|e| e.read(&snapshot.inputs).ok())
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(0);
        let state = word & 0x6f;
        let valid = snapshot
            .tx
            .entries
            .iter()
            .find(|e| e.index == 0x2200 && e.subindex == 0)
            .and_then(|e| e.read(&snapshot.inputs).ok())
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(0);
        let calibrating = snapshot.profile == Kind::AbdFoc && valid & 16 != 0;
        let enabled = snapshot.running && state == 0x27;
        let fault = matches!(state, 8 | 15);
        let label = if !snapshot.running {
            "未启动通信"
        } else if fault {
            "设备故障"
        } else if calibrating {
            "校准中"
        } else if enabled {
            "使能"
        } else {
            "失能"
        };
        let mut controls = profile::controls(snapshot.profile, &snapshot.rx, &snapshot.tx);
        if !snapshot.running {
            controls.clear();
        } else if snapshot.profile == Kind::AbdFoc {
            let modes = rtlink::ethercat::device::report(snapshot).control_modes;
            controls.retain(|control| {
                control
                    .mode
                    .runtime_mode()
                    .is_some_and(|mode| modes.supports(mode))
            });
            for control in &mut controls {
                if control
                    .mode
                    .runtime_mode()
                    .is_some_and(|mode| mode.effort_target())
                {
                    control.unit = modes.effort_unit();
                }
            }
        }
        if !controls
            .iter()
            .any(|c| c.mode == self.runtime.ethercat.control_mode)
            && let Some(first) = controls.first()
        {
            self.runtime.ethercat.control_mode = first.mode;
        }
        let calibrated = snapshot.profile != Kind::AbdFoc || valid & 8 != 0;
        let idle = !self.busy() && snapshot.running;
        let supported = snapshot.profile != Kind::Generic && !controls.is_empty();
        w::card(ui, "指令", "", |ui| {
            ui.horizontal_wrapped(|ui| {
                let color = if fault {
                    error(ui.ctx())
                } else if enabled {
                    success(ui.ctx())
                } else {
                    muted(ui.ctx())
                };
                w::pill(ui, label, color);
                ui.add_enabled_ui(idle && !enabled && !calibrating, |ui| {
                    let modes: Vec<_> = controls.iter().map(|c| (c.mode, c.label)).collect();
                    if !modes.is_empty()
                        && w::segmented(ui, &mut self.runtime.ethercat.control_mode, &modes)
                    {
                        self.runtime.ethercat.target = 0.0;
                    }
                });
            });
            if let Some(control) = controls
                .iter()
                .find(|c| c.mode == self.runtime.ethercat.control_mode)
            {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("目标");
                    w::value(
                        ui,
                        &mut self.runtime.ethercat.target,
                        if control.unit == "A" { 0.01 } else { 1.0 },
                        control.unit,
                    );
                    ui.add_enabled_ui(idle && enabled, |ui| {
                        if w::secondary(ui, "发送").clicked() {
                            self.ethercat_command(Command::Target(self.runtime.ethercat.target));
                        }
                    });
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(
                    idle && supported && calibrated && !enabled && !fault && !calibrating,
                    |ui| {
                        if w::primary(ui, "使能").clicked() {
                            self.runtime.ethercat.target = 0.0;
                            self.ethercat_command(if controls.is_empty() {
                                Command::Drive(Action::Enable)
                            } else {
                                Command::EnableControl(self.runtime.ethercat.control_mode)
                            });
                        }
                    },
                );
                ui.add_enabled_ui(idle && supported, |ui| {
                    if w::secondary(ui, "失能").clicked() {
                        self.ethercat_command(Command::Drive(Action::Disable));
                    }
                    if fault && w::secondary(ui, "清除故障").clicked() {
                        self.ethercat_command(Command::Drive(Action::ResetFault));
                    }
                    if self.runtime.ethercat.snapshot.profile == Kind::AbdFoc {
                        let capabilities =
                            rtlink::ethercat::device::report(&self.runtime.ethercat.snapshot)
                                .commissioning;
                        ui.add_enabled_ui(!enabled && !calibrating, |ui| {
                            for action in capabilities.actions() {
                                if w::secondary(ui, action.label()).clicked() {
                                    self.ethercat_command(Command::Drive(Action::Commission(
                                        action,
                                    )));
                                }
                            }
                        });
                    }
                });
            });
            if !self.runtime.ethercat.snapshot.running {
                ui.label("在设备设置中启动通信");
            } else if !supported {
                ui.label("此设备使用 PDO 输出控制");
            }
        });
    }
}
