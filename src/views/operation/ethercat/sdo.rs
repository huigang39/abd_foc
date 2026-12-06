use crate::gui;
use crate::{app::Workbench, widgets as w};
use rtlink::ethercat::{
    process::{number, parse_hex},
    session::Command,
};

impl Workbench {
    pub(super) fn ethercat_sdo(&mut self, ui: &mut gui::Ui) {
        let allowed = !self.busy()
            && self.runtime.ethercat.snapshot.connected
            && !self.runtime.ethercat.snapshot.running
            && self.selected_ethercat_slave().is_some_and(|s| s.coe());
        if let Some(description) = self.selected_ethercat_slave().and_then(|s| {
            self.runtime
                .ethercat
                .esi
                .devices
                .get(self.runtime.ethercat.profile)
                .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
        }) {
            gui::ComboBox::from_id_salt("ethercat-objects")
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
                            self.runtime.ethercat.sdo_index = format!("0x{:04X}", object.index);
                            self.runtime.ethercat.sdo_sub = object.subindex.to_string();
                        }
                    }
                });
        }
        ui.add_enabled_ui(allowed, |ui| {
            gui::Grid::new("ethercat-sdo")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label("索引");
                    ui.add(w::input(gui::TextEdit::singleline(
                        &mut self.runtime.ethercat.sdo_index,
                    )));
                    ui.label("子索引");
                    ui.add(w::input(gui::TextEdit::singleline(
                        &mut self.runtime.ethercat.sdo_sub,
                    )));
                    ui.label("数据（十六进制）");
                    ui.add(w::input(gui::TextEdit::singleline(
                        &mut self.runtime.ethercat.sdo_data,
                    )));
                });
            ui.horizontal(|ui| {
                let read = w::secondary(ui, "读取").clicked();
                let write = w::secondary(ui, "写入").clicked();
                if read || write {
                    let address = number(&self.runtime.ethercat.sdo_index)
                        .and_then(|v| u16::try_from(v).ok())
                        .zip(
                            number(&self.runtime.ethercat.sdo_sub)
                                .and_then(|v| u8::try_from(v).ok()),
                        );
                    if let Some((index, sub)) = address {
                        let slave = self.runtime.ethercat.selected;
                        if read {
                            self.ethercat_command(Command::Read { slave, index, sub });
                        } else {
                            match parse_hex(&self.runtime.ethercat.sdo_data) {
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
        if self.runtime.ethercat.snapshot.running {
            ui.label("停止周期通信后可读写 SDO。");
        }
    }
}
