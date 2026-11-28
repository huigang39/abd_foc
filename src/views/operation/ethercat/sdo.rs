use crate::{app::Workbench, widgets as w};
use eframe::egui;
use rtlink::ethercat::{
    process::{number, parse_hex},
    session::Command,
};

impl Workbench {
    pub(super) fn ethercat_sdo(&mut self, ui: &mut egui::Ui) {
        let allowed = !self.busy()
            && self.ethercat.snapshot.connected
            && !self.ethercat.snapshot.running
            && self.selected_ethercat_slave().is_some_and(|s| s.coe());
        if let Some(description) = self.selected_ethercat_slave().and_then(|s| {
            self.ethercat
                .esi
                .devices
                .get(self.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
        }) {
            egui::ComboBox::from_id_salt("ecat-objects")
                .selected_text("选择 ESI 对象")
                .show_ui(ui, |ui| {
                    for object in &description.objects {
                        if ui
                            .selectable_label(
                                false,
                                format!(
                                    "{:04X}:{:02X} · {}",
                                    object.index, object.subindex, object.name
                                ),
                            )
                            .clicked()
                        {
                            self.ethercat.sdo_index = format!("0x{:04X}", object.index);
                            self.ethercat.sdo_sub = object.subindex.to_string();
                        }
                    }
                });
        }
        ui.add_enabled_ui(allowed, |ui| {
            egui::Grid::new("ecat-sdo").num_columns(2).show(ui, |ui| {
                ui.label("索引");
                ui.text_edit_singleline(&mut self.ethercat.sdo_index);
                ui.end_row();
                ui.label("子索引");
                ui.text_edit_singleline(&mut self.ethercat.sdo_sub);
                ui.end_row();
                ui.label("数据（十六进制）");
                ui.text_edit_singleline(&mut self.ethercat.sdo_data);
                ui.end_row();
            });
            ui.horizontal(|ui| {
                let read = w::secondary(ui, "读取").clicked();
                let write = w::secondary(ui, "写入").clicked();
                if read || write {
                    let address = number(&self.ethercat.sdo_index)
                        .and_then(|v| u16::try_from(v).ok())
                        .zip(number(&self.ethercat.sdo_sub).and_then(|v| u8::try_from(v).ok()));
                    if let Some((index, sub)) = address {
                        let slave = self.ethercat.selected;
                        if read {
                            self.ethercat_command(Command::Read { slave, index, sub });
                        } else {
                            match parse_hex(&self.ethercat.sdo_data) {
                                Ok(data) => self.ethercat_command(Command::Write {
                                    slave,
                                    index,
                                    sub,
                                    data,
                                }),
                                Err(e) => self.runtime_message(e, true),
                            }
                        }
                    } else {
                        self.runtime_message("索引或子索引无效。", true);
                    }
                }
            });
        });
        if self.ethercat.snapshot.running {
            ui.label("停止周期通信后可读写 SDO。");
        }
    }
}
