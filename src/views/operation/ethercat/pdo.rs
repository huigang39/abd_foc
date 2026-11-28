use crate::{app::Workbench, widgets as w};
use eframe::egui::{self, RichText};
use rtlink::ethercat::session::Command;

impl Workbench {
    pub(crate) fn start_ethercat_communication(&mut self) {
        if let Some(slave) = self.selected_ethercat_slave() {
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
                .map(|(i, _)| i)
                .collect();
            if matches.len() == 1 {
                self.ethercat.profile = matches[0];
            }
        }
        let description = self.selected_ethercat_slave().and_then(|s| {
            self.ethercat
                .esi
                .devices
                .get(self.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
                .cloned()
        });
        if let Some(description) = description {
            self.ethercat.output_drafts.clear();
            self.ethercat_command(Command::Start {
                slave: self.ethercat.selected,
                description,
                cycle_us: self.ethercat.cycle_us,
                dc: self.ethercat.dc,
            });
        } else {
            self.open_ethercat_settings();
            self.runtime_message("请选择从站及匹配的 ESI。", true);
        }
    }
    pub(super) fn ethercat_pdo(&mut self, ui: &mut egui::Ui) {
        let idle = !self.busy();
        let running = self.ethercat.snapshot.running;
        let description = self.selected_ethercat_slave().and_then(|s| {
            self.ethercat
                .esi
                .devices
                .get(self.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
                .cloned()
        });
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(idle && !running, |ui| {
                ui.label("周期");
                ui.add(
                    egui::DragValue::new(&mut self.ethercat.cycle_us)
                        .range(250..=100_000)
                        .suffix(" μs"),
                );
                ui.checkbox(&mut self.ethercat.dc, "DC Sync0");
            });
            ui.add_enabled_ui(
                idle && self.ethercat.snapshot.connected && !running && description.is_some(),
                |ui| {
                    if w::primary(ui, "启动通信")
                        .on_hover_text("所有从站输出初始化为零；数值使用设备原始单位。")
                        .clicked()
                    {
                        self.start_ethercat_communication();
                    }
                },
            );
            ui.add_enabled_ui(idle && running, |ui| {
                if w::secondary(ui, "停止通信").clicked() {
                    self.ethercat_command(Command::Stop);
                }
            });
            if running {
                ui.label(format!("{} 帧", self.ethercat.snapshot.cycles));
            }
        });
        ui.add_space(10.0);
        self.ethercat_mapping(ui);
        if running && self.ethercat.snapshot.profile == rtlink::ethercat::profile::Kind::Cia402 {
            self.ethercat_drive(ui);
        }
        if !running
            && (self.ethercat.snapshot.selected != self.ethercat.selected
                || self.ethercat.snapshot.tx.entries.is_empty())
        {
            if let Some(description) = description {
                ui.label(format!(
                    "{} 组输出 PDO · {} 组输入 PDO",
                    description.rx.len(),
                    description.tx.len()
                ));
            }
            return;
        }
        let entries = self.ethercat.snapshot.rx.entries.clone();
        if self.ethercat.output_drafts.len() != entries.len() {
            self.ethercat.output_drafts = entries
                .iter()
                .map(|e| e.read(&self.ethercat.snapshot.outputs).unwrap_or_default())
                .collect();
            self.ethercat.output_baseline = self.ethercat.output_drafts.clone();
        }
        for (i, entry) in entries.iter().enumerate() {
            if self.ethercat.output_drafts[i] == self.ethercat.output_baseline[i] {
                let value = entry
                    .read(&self.ethercat.snapshot.outputs)
                    .unwrap_or_default();
                self.ethercat.output_drafts[i] = value.clone();
                self.ethercat.output_baseline[i] = value;
            }
        }
        w::card(
            ui,
            "输出",
            "设备原始单位；填写后点击“应用输出”。",
            |ui| {
                ui.add_enabled_ui(running && idle && !self.connected(), |ui| {
                    egui::Grid::new("ecat-output")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for (i, entry) in
                                entries.iter().enumerate().filter(|(_, e)| e.index != 0)
                            {
                                ui.label(&entry.name).on_hover_text(format!(
                                    "{:04X}:{:02X} · {} bit",
                                    entry.index, entry.subindex, entry.bit_length
                                ));
                                let managed = self.ethercat.snapshot.profile
                                    == rtlink::ethercat::profile::Kind::AbdFoc
                                    && entry.index == 0x2101;
                                ui.add_enabled_ui(!managed, |ui| {
                                    ui.text_edit_singleline(&mut self.ethercat.output_drafts[i]);
                                });
                                ui.end_row();
                            }
                        });
                    ui.add_space(8.0);
                    if w::primary(ui, "应用输出").clicked() {
                        let changes = self
                            .ethercat
                            .output_drafts
                            .iter()
                            .zip(&self.ethercat.output_baseline)
                            .enumerate()
                            .filter(|(i, (draft, base))| entries[*i].index != 0 && draft != base)
                            .map(|(i, (value, _))| (i, value.clone()))
                            .collect::<Vec<_>>();
                        if !changes.is_empty() {
                            self.ethercat_command(Command::Outputs(changes));
                        }
                    }
                });
            },
        );
        ui.add_space(10.0);
        w::card(ui, "输入", "", |ui| {
            egui::Grid::new("ecat-input")
                .num_columns(2)
                .striped(true)
                .show(ui, |ui| {
                    for entry in self
                        .ethercat
                        .snapshot
                        .tx
                        .entries
                        .iter()
                        .filter(|e| e.index != 0)
                    {
                        ui.label(&entry.name)
                            .on_hover_text(format!("{:04X}:{:02X}", entry.index, entry.subindex));
                        ui.label(
                            RichText::new(if self.ethercat.snapshot.connected {
                                entry
                                    .read(&self.ethercat.snapshot.inputs)
                                    .unwrap_or_else(|_| "—".into())
                            } else {
                                "—".into()
                            })
                            .monospace(),
                        );
                        ui.end_row();
                    }
                });
        });
    }
}
