use crate::gui::{self, RichText};
use crate::{app::Workbench, widgets as w};
use abd_core::ethercat::session::Command;

impl Workbench {
    pub(crate) fn start_ethercat_communication(&mut self) {
        if let Some(slave) = self.selected_ethercat_slave() {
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
                .map(|(i, _)| i)
                .collect();
            if matches.len() == 1 {
                self.runtime.ethercat.profile = matches[0];
            }
        }
        let description = self.selected_ethercat_slave().and_then(|s| {
            self.runtime
                .ethercat
                .esi
                .devices
                .get(self.runtime.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
                .cloned()
        });
        if let Some(description) = description {
            self.runtime.ethercat.output_drafts.clear();
            self.ethercat_command(Command::Start {
                slave: self.runtime.ethercat.selected,
                description,
                cycle_us: self.runtime.ethercat.cycle_us,
                dc: self.runtime.ethercat.dc,
            });
        } else {
            self.open_ethercat_settings();
            self.runtime_message("请选择从站及匹配的 ESI", true);
        }
    }
    pub(in crate::views::operation) fn ethercat_pdo_cycle_bar(&mut self, ui: &mut gui::Ui) {
        let idle = !self.busy();
        let running = self.runtime.ethercat.snapshot.running;
        let description = self.selected_ethercat_slave().and_then(|s| {
            self.runtime
                .ethercat
                .esi
                .devices
                .get(self.runtime.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
                .cloned()
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(idle && !running, |ui| {
                ui.label("PDO 频率");
                let mut hz = self.ethercat_frequency_hz();
                if ui
                    .add(w::input(
                        gui::DragValue::new(&mut hz)
                            .range(10.0..=10_000.0)
                            .speed(1.0)
                            .max_decimals(1)
                            .suffix(" Hz"),
                    ))
                    .changed()
                {
                    self.set_ethercat_frequency_hz(hz);
                }
                if ui
                    .checkbox(&mut self.runtime.ethercat.dc, "DC Sync0")
                    .changed()
                {
                    self.save_ethercat_preferences();
                }
            });
            ui.add_enabled_ui(
                idle && self.runtime.ethercat.snapshot.connected
                    && !running
                    && description.is_some(),
                |ui| {
                    if w::primary(ui, "启动 PDO")
                        .on_hover_text("所有从站输出初始化为零; 数值使用设备原始单位")
                        .clicked()
                    {
                        self.start_ethercat_communication();
                    }
                },
            );
            ui.add_enabled_ui(idle && running, |ui| {
                if w::secondary(ui, "停止 PDO").clicked() {
                    self.ethercat_command(Command::Stop);
                }
            });
            if running {
                let stats = self.runtime.ethercat.snapshot.cycle_stats;
                ui.label(format!(
                    "{:.1} Hz · 超期 {}",
                    stats.actual_hz, stats.missed_deadlines
                ))
                .on_hover_text(format!(
                    "有效周期 {}\n最长收发 {} μs\n最长周期间隔 {} μs\n最大启动延迟 {} μs",
                    self.runtime.ethercat.snapshot.cycles,
                    stats.max_exchange_us,
                    stats.max_interval_us,
                    stats.max_lateness_us
                ));
            }
        });
    }

    pub(in crate::views::operation) fn ethercat_raw_pdo_section(
        &mut self,
        ui: &mut gui::Ui,
        show_commands: bool,
        default_open: bool,
    ) {
        let idle = !self.busy();
        let running = self.runtime.ethercat.snapshot.running;
        let description = self.selected_ethercat_slave().and_then(|s| {
            self.runtime
                .ethercat
                .esi
                .devices
                .get(self.runtime.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
                .cloned()
        });
        if !running
            && (self.runtime.ethercat.snapshot.selected != self.runtime.ethercat.selected
                || self.runtime.ethercat.snapshot.tx.entries.is_empty())
        {
            if let Some(description) = description {
                ui.label(format!(
                    "{} 组 RxPDO · {} 组 TxPDO (启动 PDO 后收发周期数据)",
                    description.rx.len(),
                    description.tx.len()
                ));
            }
            return;
        }
        if !show_commands {
            self.ethercat_mapping(ui);
            w::Disclosure::new("原始 TxPDO 对象")
                .id_salt("ethercat-raw-txpdo")
                .default_open(default_open)
                .show(ui, |ui| {
                    gui::Grid::new("ethercat-input")
                        .num_columns(2)
                        .show(ui, |ui| {
                            for entry in self
                                .runtime
                                .ethercat
                                .snapshot
                                .tx
                                .entries
                                .iter()
                                .filter(|e| e.index != 0)
                            {
                                ui.label(&entry.name).on_hover_text(format!(
                                    "{:04X}:{:02X}",
                                    entry.index, entry.subindex
                                ));
                                ui.label(
                                    RichText::new(if self.runtime.ethercat.snapshot.connected {
                                        entry
                                            .read(&self.runtime.ethercat.snapshot.inputs)
                                            .unwrap_or_else(|_| "—".into())
                                    } else {
                                        "—".into()
                                    })
                                    .monospace(),
                                );
                            }
                        });
                });
            return;
        }

        if running
            && self.runtime.ethercat.snapshot.profile == abd_core::ethercat::profile::Kind::Cia402
        {
            self.ethercat_drive(ui);
            ui.add_space(8.0);
        }
        let entries = self.runtime.ethercat.snapshot.rx.entries.clone();
        if self.runtime.ethercat.output_drafts.len() != entries.len() {
            self.runtime.ethercat.output_drafts = entries
                .iter()
                .map(|e| {
                    e.read(&self.runtime.ethercat.snapshot.outputs)
                        .unwrap_or_default()
                })
                .collect();
            self.runtime.ethercat.output_baseline = self.runtime.ethercat.output_drafts.clone();
        }
        for (i, entry) in entries.iter().enumerate() {
            if self.runtime.ethercat.output_drafts[i] == self.runtime.ethercat.output_baseline[i] {
                let value = entry
                    .read(&self.runtime.ethercat.snapshot.outputs)
                    .unwrap_or_default();
                self.runtime.ethercat.output_drafts[i] = value.clone();
                self.runtime.ethercat.output_baseline[i] = value;
            }
        }
        w::Disclosure::new("原始 RxPDO 输出")
            .id_salt("ethercat-raw-rxpdo")
            .default_open(default_open)
            .show(ui, |ui| {
                ui.add_enabled_ui(running && idle && !self.connected(), |ui| {
                    gui::Grid::new("ethercat-output")
                        .num_columns(2)
                        .show(ui, |ui| {
                            for (i, entry) in
                                entries.iter().enumerate().filter(|(_, e)| e.index != 0)
                            {
                                ui.label(&entry.name).on_hover_text(format!(
                                    "{:04X}:{:02X} · {} bit",
                                    entry.index, entry.subindex, entry.bit_length
                                ));
                                let managed = self.runtime.ethercat.snapshot.profile
                                    == abd_core::ethercat::profile::Kind::AbdFoc
                                    && entry.index == 0x2101;
                                ui.add_enabled_ui(!managed, |ui| {
                                    ui.add(w::input(gui::TextEdit::singleline(
                                        &mut self.runtime.ethercat.output_drafts[i],
                                    )));
                                });
                            }
                        });
                    ui.add_space(8.0);
                    if w::primary(ui, "应用输出").clicked() {
                        let changes = self
                            .runtime
                            .ethercat
                            .output_drafts
                            .iter()
                            .zip(&self.runtime.ethercat.output_baseline)
                            .enumerate()
                            .filter(|(i, (draft, base))| entries[*i].index != 0 && draft != base)
                            .map(|(i, (value, _))| (i, value.clone()))
                            .collect::<Vec<_>>();
                        if !changes.is_empty() {
                            self.ethercat_command(Command::Outputs(changes));
                        }
                    }
                });
            });
    }
}
