use crate::gui::{self, RichText};
use crate::{app::Workbench, theme::*, widgets as w};
use abd_core::ethercat::{
    process::{hex, number, parse_hex},
    session::Command,
};

fn decode_sdo_preview(bytes: &[u8]) -> Option<String> {
    match bytes.len() {
        0 => None,
        1 => {
            let u = bytes[0];
            let i = u as i8;
            Some(format!("u8: {u} · i8: {i} · 0x{u:02X}"))
        }
        2 => {
            let b = [bytes[0], bytes[1]];
            let u = u16::from_le_bytes(b);
            let i = i16::from_le_bytes(b);
            Some(format!("u16: {u} · i16: {i} · 0x{u:04X}"))
        }
        4 => {
            let b = [bytes[0], bytes[1], bytes[2], bytes[3]];
            let u = u32::from_le_bytes(b);
            let i = i32::from_le_bytes(b);
            let f = f32::from_le_bytes(b);
            if f.is_finite() && (f == 0.0 || (1e-6..1e7).contains(&f.abs())) {
                Some(format!("u32: {u} · i32: {i} · f32: {f:.6}"))
            } else {
                Some(format!("u32: {u} · i32: {i} · 0x{u:08X}"))
            }
        }
        _ => std::str::from_utf8(bytes)
            .ok()
            .map(|s| s.trim_end_matches('\0').trim())
            .filter(|s| !s.is_empty() && s.chars().all(|c| !c.is_control()))
            .map(|s| format!("ASCII: \"{s}\" ({} B)", bytes.len()))
            .or_else(|| Some(format!("{} 字节", bytes.len()))),
    }
}

impl Workbench {
    pub(in crate::views::operation) fn ethercat_sdo(&mut self, ui: &mut gui::Ui) {
        let ctx = ui.ctx().clone();
        let slave = self.selected_ethercat_slave();
        let coe_supported = slave.as_ref().is_some_and(|s| s.coe());
        let allowed = !self.busy()
            && !self.runtime.ethercat.snapshot.busy
            && self.runtime.ethercat.snapshot.connected
            && coe_supported;
        let subtitle = slave
            .as_ref()
            .map(|s| format!("从站 {} · {}", s.position, s.name))
            .unwrap_or_default();

        w::card(ui, "CoE SDO 参数", &subtitle, |ui| {
            if slave.is_some() && !coe_supported {
                ui.label(RichText::new("当前从站未声明支持 CoE SDO").color(warn(&ctx)));
                return;
            }
            let mut auto_read: Option<(u16, u8)> = None;
            if let Some(description) = slave.as_ref().and_then(|s| {
                self.runtime
                    .ethercat
                    .esi
                    .devices
                    .get(self.runtime.ethercat.profile)
                    .filter(|d| d.identity.matches(s.vendor, s.product, s.revision))
            }) && !description.objects.is_empty()
            {
                let current_addr = number(&self.runtime.ethercat.sdo_index)
                    .and_then(|v| u16::try_from(v).ok())
                    .zip(
                        number(&self.runtime.ethercat.sdo_sub)
                            .and_then(|v| u8::try_from(v).ok()),
                    );
                let selected_label = current_addr
                    .and_then(|(idx, sub)| {
                        description
                            .objects
                            .iter()
                            .find(|o| o.index == idx && o.subindex == sub)
                    })
                    .map(|o| format!("0x{:04X}:{:02X} · {}", o.index, o.subindex, o.name))
                    .unwrap_or_else(|| "选择 ESI 对象字典条目".into());
                ui.horizontal_wrapped(|ui| {
                    ui.label("对象字典");
                    gui::ComboBox::from_id_salt("ethercat-objects")
                        .width(ui.available_width().min(360.0))
                        .selected_text(selected_label)
                        .show_ui(ui, |ui| {
                            for object in &description.objects {
                                let is_cur = current_addr == Some((object.index, object.subindex));
                                if ui
                                    .selectable_label(
                                        is_cur,
                                        format!(
                                            "0x{:04X}:{:02X} · {}",
                                            object.index, object.subindex, object.name
                                        ),
                                    )
                                    .clicked()
                                {
                                    self.runtime.ethercat.sdo_index =
                                        format!("0x{:04X}", object.index);
                                    self.runtime.ethercat.sdo_sub = object.subindex.to_string();
                                    if allowed {
                                        auto_read = Some((object.index, object.subindex));
                                    }
                                }
                            }
                        });
                });
                ui.add_space(SPACE_SM);
            }

            ui.add_enabled_ui(allowed, |ui| {
                gui::Grid::new("ethercat-sdo")
                    .num_columns(2)
                    .show(ui, |ui| {
                        ui.label("索引 (Index)");
                        ui.add(w::input(gui::TextEdit::singleline(
                            &mut self.runtime.ethercat.sdo_index,
                        )));
                        ui.label("子索引 (SubIndex)");
                        ui.add(w::input(gui::TextEdit::singleline(
                            &mut self.runtime.ethercat.sdo_sub,
                        )));
                        ui.label("数据 (十六进制 LE)");
                        ui.add(w::input(gui::TextEdit::singleline(
                            &mut self.runtime.ethercat.sdo_data,
                        )));
                    });
                ui.add_space(SPACE_SM);
                ui.horizontal_wrapped(|ui| {
                    let read = w::action(
                        ui,
                        crate::toolkit::IconName::Refresh,
                        "读取 SDO",
                        w::Tone::Secondary,
                    )
                    .clicked();
                    let write = w::action(
                        ui,
                        crate::toolkit::IconName::CheckCheck,
                        "写入 SDO",
                        w::Tone::Primary,
                    )
                    .clicked();
                    if let Some((index, sub)) = auto_read {
                        let slave_pos = self.runtime.ethercat.selected;
                        self.ethercat_command(Command::Read {
                            slave: slave_pos,
                            index,
                            sub,
                        });
                    } else if read || write {
                        let address = number(&self.runtime.ethercat.sdo_index)
                            .and_then(|v| u16::try_from(v).ok())
                            .zip(
                                number(&self.runtime.ethercat.sdo_sub)
                                    .and_then(|v| u8::try_from(v).ok()),
                            );
                        if let Some((index, sub)) = address {
                            let slave_pos = self.runtime.ethercat.selected;
                            if read {
                                self.ethercat_command(Command::Read {
                                    slave: slave_pos,
                                    index,
                                    sub,
                                });
                            } else {
                                match parse_hex(&self.runtime.ethercat.sdo_data) {
                                    Ok(data) => self.ethercat_command(Command::Write {
                                        slave: slave_pos,
                                        index,
                                        sub,
                                        data,
                                    }),
                                    Err(e) => self.runtime_message(e, true),
                                }
                            }
                        } else {
                            self.runtime_message("索引或子索引无效", true);
                        }
                    }
                    if self.runtime.ethercat.snapshot.busy {
                        ui.spinner();
                    }
                });
            });

            if !self.runtime.ethercat.snapshot.sdo_value.is_empty() {
                ui.add_space(SPACE_SM);
                let raw_hex = hex(&self.runtime.ethercat.snapshot.sdo_value);
                ui.label(
                    RichText::new(format!("最近读取/写入原始字节: {raw_hex}"))
                        .monospace()
                        .color(muted(&ctx)),
                );
                if let Some(decoded) = decode_sdo_preview(&self.runtime.ethercat.snapshot.sdo_value)
                {
                    ui.label(RichText::new(format!("数值解析: {decoded}")).monospace());
                }
            }
        });
    }
}
