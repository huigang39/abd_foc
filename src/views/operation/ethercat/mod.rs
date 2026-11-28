mod control;
mod mapping;
mod ota;
mod pdo;
mod sdo;
use crate::{app::Workbench, theme::*, widgets as w};
use eframe::egui;
use rtlink::ethercat::{Slave, session::Command};

fn state_name(state: u16) -> &'static str {
    match state & 15 {
        1 => "INIT",
        2 => "PREOP",
        3 => "BOOT",
        4 => "SAFEOP",
        8 => "OP",
        _ => "未知",
    }
}
impl Workbench {
    pub(super) fn ethercat_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if !self.ethercat.adapters_checked && !self.busy() {
            self.ethercat.adapters_checked = true;
            if rtlink::ethercat::available() {
                self.refresh_network_adapters(ctx);
            }
        }
        self.ethercat_toolbar(ui, ctx);
        ui.add_space(12.0);
        self.ethercat_inventory(ui);
        ui.add_space(12.0);
        w::segmented(
            ui,
            &mut self.ethercat.tab,
            &[(0, "PDO 数据"), (1, "SDO 参数"), (2, "固件升级")],
        );
        ui.add_space(10.0);
        match self.ethercat.tab {
            0 => self.ethercat_pdo(ui),
            1 => self.ethercat_sdo(ui),
            _ => self.ethercat_ota(ui, ctx),
        }
    }
    fn ethercat_toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let idle = !self.busy() && !self.jlink_connected();
        let running = self.ethercat.snapshot.running;
        w::toolbar(ui, 760.0, |ui, region| match region {
            w::ToolbarRegion::Controls => {
                ui.add_enabled_ui(idle && !running, |ui| {
                    if w::secondary(ui, "导入 ESI").clicked() {
                        self.import_esi(ctx);
                    }
                    if w::secondary(ui, "刷新网卡").clicked() {
                        self.refresh_network_adapters(ctx);
                    }
                });
                ui.add_enabled_ui(idle && !self.ethercat.snapshot.connected, |ui| {
                    let name = self
                        .ethercat
                        .adapters
                        .iter()
                        .find(|a| a.name == self.ethercat.interface)
                        .map(|a| {
                            if a.description.is_empty() {
                                a.name.clone()
                            } else {
                                a.description.clone()
                            }
                        })
                        .unwrap_or_else(|| "选择网卡".into());
                    egui::ComboBox::from_id_salt("ecat-adapter")
                        .width(ui.available_width().min(280.0))
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for adapter in &self.ethercat.adapters {
                                ui.selectable_value(
                                    &mut self.ethercat.interface,
                                    adapter.name.clone(),
                                    if adapter.description.is_empty() {
                                        &adapter.name
                                    } else {
                                        &adapter.description
                                    },
                                );
                            }
                        });
                });
            }
            w::ToolbarRegion::Actions => {
                ui.add_enabled_ui(
                    idle && !running && !self.ethercat.interface.is_empty(),
                    |ui| {
                        if w::primary(ui, "扫描从站")
                            .on_hover_text("连接空闲链路，发现设备并进入 PREOP。")
                            .clicked()
                        {
                            self.ethercat_command(Command::Scan(self.ethercat.interface.clone()));
                        }
                    },
                );
                ui.add_enabled_ui(idle && self.ethercat.snapshot.connected, |ui| {
                    if w::secondary(ui, "断开").clicked() {
                        self.ethercat_command(Command::Disconnect);
                    }
                });
                if self.ethercat.snapshot.busy {
                    ui.spinner();
                }
            }
        });
        if self.jlink_connected() {
            w::note(ui, "请先断开 J-Link 连接。", warn(ui.ctx()));
        } else if !rtlink::ethercat::available() {
            w::note(ui, "请安装 Npcap 后重启程序。", warn(ui.ctx()));
        }
    }
    fn ethercat_inventory(&mut self, ui: &mut egui::Ui) {
        if self.ethercat.snapshot.slaves.is_empty() {
            ui.label("选择网卡，扫描设备。");
            return;
        }
        let old = self.ethercat.selected;
        ui.add_enabled_ui(!self.ethercat.snapshot.running && !self.busy(), |ui| {
            ui.horizontal_wrapped(|ui| {
                for slave in self.ethercat.snapshot.slaves.clone() {
                    ui.selectable_value(
                        &mut self.ethercat.selected,
                        slave.position,
                        format!("{} · {}", slave.position, slave.name),
                    );
                }
            });
        });
        if old != self.ethercat.selected {
            self.ethercat.output_drafts.clear();
        }
        let Some(slave) = self.selected_ethercat_slave() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            w::pill(
                ui,
                if self.ethercat.snapshot.running {
                    "OP"
                } else if self.ethercat.snapshot.connected {
                    state_name(slave.state)
                } else {
                    "未连接"
                },
                accent(ui.ctx()),
            );
            if slave.coe() {
                w::pill(ui, "CoE", muted(ui.ctx()));
            }
            if slave.foe() {
                w::pill(ui, "FoE", muted(ui.ctx()));
            }
            let matches: Vec<_> = self
                .ethercat
                .esi
                .devices
                .iter()
                .enumerate()
                .filter(|(_, d)| {
                    d.identity
                        .matches(slave.vendor, slave.product, slave.revision)
                })
                .map(|(i, d)| (i, d.name.clone()))
                .collect();
            if !matches.iter().any(|(i, _)| *i == self.ethercat.profile)
                && let Some((i, _)) = matches.first()
            {
                self.ethercat.profile = *i;
            }
            if matches.is_empty() {
                ui.label("请导入匹配的 ESI");
            } else {
                ui.add_enabled_ui(
                    !self.ethercat.snapshot.running && !self.ethercat.snapshot.busy,
                    |ui| {
                        egui::ComboBox::from_id_salt("ecat-profile")
                            .selected_text(
                                self.ethercat.esi.devices[self.ethercat.profile]
                                    .name
                                    .clone(),
                            )
                            .show_ui(ui, |ui| {
                                for (index, name) in matches {
                                    ui.selectable_value(&mut self.ethercat.profile, index, name);
                                }
                            });
                    },
                );
            }
        });
        crate::widgets::Disclosure::new("设备信息").show(ui, |ui| {
            ui.label(format!(
                "厂商 {:08X} · 产品 {:08X} · 版本 {:08X}",
                slave.vendor, slave.product, slave.revision
            ));
            ui.label(format!(
                "序列号 {} · 别名 {} · AL 状态 {:04X}",
                slave.serial, slave.alias, slave.al_code
            ));
            let stats = self.ethercat.snapshot.exchange_stats;
            if stats.frames > 0 {
                ui.label(format!(
                    "有效周期 {} · 未完整应答 {} · 重试恢复 {}",
                    self.ethercat.snapshot.cycles, stats.incomplete, stats.recovered
                ));
            }
        });
    }
    fn selected_ethercat_slave(&self) -> Option<Slave> {
        self.ethercat
            .snapshot
            .slaves
            .iter()
            .find(|s| s.position == self.ethercat.selected)
            .cloned()
    }
}
