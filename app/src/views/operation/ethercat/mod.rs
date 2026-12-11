mod control;
mod mapping;
mod ota;
mod pdo;
mod sdo;
mod station_alias;
use crate::gui;
use crate::{app::Workbench, theme::*, widgets as w};
use abd_core::ethercat::{Slave, session::Command};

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
    pub(super) fn ethercat_controls(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        if !self.runtime.ethercat.adapters_checked && !self.busy() {
            self.runtime.ethercat.adapters_checked = true;
            if abd_core::ethercat::available() {
                self.refresh_network_adapters(ctx);
            }
        }
        self.ethercat_toolbar(ui, ctx);
        let snapshot = &self.runtime.ethercat.snapshot;
        if snapshot.error && !snapshot.message.is_empty() {
            let normalized = abd_core::diagnostics::ascii_punctuation(&snapshot.message);
            ui.colored_label(
                error(ui.ctx()),
                abd_core::diagnostics::split(&normalized).0,
            )
            .on_hover_text(&normalized);
        }
        let mut open_pdo = false;
        let mut open_sdo = false;
        w::card_with_actions(
            ui,
            "EtherCAT 连接设置",
            "",
            |ui| {
                open_pdo = w::action(
                    ui,
                    crate::toolkit::IconName::ArrowLeftRight,
                    "PDO",
                    w::Tone::Secondary,
                )
                .clicked();
                open_sdo = w::action(
                    ui,
                    crate::toolkit::IconName::Database,
                    "SDO",
                    w::Tone::Secondary,
                )
                .clicked();
            },
            |ui| {
                self.ethercat_pdo_cycle_bar(ui);
                self.ethercat_inventory(ui);
            },
        );
        if open_pdo {
            self.open_pdo();
        }
        if open_sdo {
            self.open_sdo();
        }
        w::card(ui, "固件升级 (FoE)", "", |ui| {
            self.ethercat_ota(ui, ctx);
        });
    }
    fn ethercat_toolbar(&mut self, ui: &mut gui::Ui, ctx: &gui::Context) {
        let idle = !self.busy() && !self.jlink_connected();
        let running = self.runtime.ethercat.snapshot.running;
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
                ui.add_enabled_ui(idle && !self.runtime.ethercat.snapshot.connected, |ui| {
                    let name = self
                        .runtime
                        .ethercat
                        .adapters
                        .iter()
                        .find(|a| a.name == self.runtime.ethercat.interface)
                        .map(|a| {
                            if a.description.is_empty() {
                                a.name.clone()
                            } else {
                                a.description.clone()
                            }
                        })
                        .unwrap_or_else(|| "选择网卡".into());
                    gui::ComboBox::from_id_salt("ethercat-adapter")
                        .width(ui.available_width().min(280.0))
                        .selected_text(name)
                        .show_ui(ui, |ui| {
                            for adapter in &self.runtime.ethercat.adapters {
                                ui.selectable_value(
                                    &mut self.runtime.ethercat.interface,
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
                    idle && !running && !self.runtime.ethercat.interface.is_empty(),
                    |ui| {
                        if w::primary(ui, "扫描从站")
                            .on_hover_text("连接空闲链路, 发现设备并进入 PREOP")
                            .clicked()
                        {
                            self.ethercat_command(Command::Scan(
                                self.runtime.ethercat.interface.clone(),
                            ));
                        }
                    },
                );
                ui.add_enabled_ui(idle && self.runtime.ethercat.snapshot.connected, |ui| {
                    if w::secondary(ui, "断开").clicked() {
                        self.ethercat_command(Command::Disconnect);
                    }
                });
                if self.runtime.ethercat.snapshot.busy {
                    ui.spinner();
                }
            }
        });
        if self.jlink_connected() {
            w::note(ui, "请先断开 J-Link 连接", warn(ui.ctx()));
        } else if !abd_core::ethercat::available() {
            w::note(ui, "请安装 Npcap 后重启程序", warn(ui.ctx()));
        }
    }
    fn ethercat_inventory(&mut self, ui: &mut gui::Ui) {
        if self.runtime.ethercat.snapshot.slaves.is_empty() {
            ui.label("选择网卡, 扫描设备");
            return;
        }
        let old = self.runtime.ethercat.selected;
        ui.add_enabled_ui(
            !self.runtime.ethercat.snapshot.running && !self.busy(),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    for slave in self.runtime.ethercat.snapshot.slaves.clone() {
                        ui.selectable_value(
                            &mut self.runtime.ethercat.selected,
                            slave.position,
                            format!("{} · {}", slave.position, slave.name),
                        );
                    }
                });
            },
        );
        if old != self.runtime.ethercat.selected {
            self.runtime.ethercat.output_drafts.clear();
        }
        let Some(slave) = self.selected_ethercat_slave() else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            w::pill(
                ui,
                if self.runtime.ethercat.snapshot.running {
                    "OP"
                } else if self.runtime.ethercat.snapshot.connected {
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
                .runtime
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
            if !matches
                .iter()
                .any(|(i, _)| *i == self.runtime.ethercat.profile)
                && let Some((i, _)) = matches.first()
            {
                self.runtime.ethercat.profile = *i;
            }
            if matches.is_empty() {
                ui.label("请导入匹配的 ESI");
            } else {
                ui.add_enabled_ui(
                    !self.runtime.ethercat.snapshot.running && !self.runtime.ethercat.snapshot.busy,
                    |ui| {
                        gui::ComboBox::from_id_salt("ethercat-profile")
                            .width(200.0)
                            .selected_text(
                                self.runtime.ethercat.esi.devices[self.runtime.ethercat.profile]
                                    .name
                                    .clone(),
                            )
                            .show_ui(ui, |ui| {
                                for (index, name) in matches {
                                    ui.selectable_value(
                                        &mut self.runtime.ethercat.profile,
                                        index,
                                        name,
                                    );
                                }
                            });
                    },
                );
            }
        });
        self.ethercat_station_alias(ui, &slave);
        crate::widgets::Disclosure::new("设备信息").show(ui, |ui| {
            ui.label(format!(
                "厂商 {:08X} · 产品 {:08X} · 版本 {:08X}",
                slave.vendor, slave.product, slave.revision
            ));
            ui.label(format!(
                "序列号 {} · 别名 {} · AL 状态 {:04X}",
                slave.serial, slave.alias, slave.al_code
            ));
            let stats = self.runtime.ethercat.snapshot.exchange_stats;
            if stats.frames > 0 {
                ui.label(format!(
                    "有效周期 {} · 未完整应答 {} · 重试恢复 {}",
                    self.runtime.ethercat.snapshot.cycles, stats.incomplete, stats.recovered
                ));
            }
        });
    }
    pub(super) fn selected_ethercat_slave(&self) -> Option<Slave> {
        self.runtime
            .ethercat
            .snapshot
            .slaves
            .iter()
            .find(|s| s.position == self.runtime.ethercat.selected)
            .cloned()
    }
}
