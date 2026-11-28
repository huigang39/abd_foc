use crate::{app::Workbench, widgets as w};
use eframe::egui;
use rtlink::ethercat::{
    DataType,
    session::Command,
    telemetry::{Channel, Mapping},
};
use rtscope::Signal;

const CHANNELS: [(Channel, Signal); 14] = [
    (Channel::Speed, Signal::MotorSpeed),
    (Channel::Current, Signal::QCurrent),
    (Channel::Voltage, Signal::BusVoltage),
    (Channel::Position, Signal::Position),
    (
        Channel::ElectromagneticTorque,
        Signal::ElectromagneticTorque,
    ),
    (Channel::LoadTorque, Signal::LoadTorque),
    (Channel::InverterTemperature, Signal::InverterTemperature),
    (Channel::MotorTemperature, Signal::MotorTemperature),
    (Channel::SpeedCommand, Signal::SpeedTarget),
    (Channel::CurrentCommand, Signal::CurrentTarget),
    (Channel::CommandMode, Signal::CommandMode),
    (Channel::CommandControlword, Signal::CommandControlword),
    (Channel::CommandSequence, Signal::CommandSequence),
    (Channel::CommandLive, Signal::CommandLive),
];

impl Workbench {
    pub(super) fn ethercat_mapping(&mut self, ui: &mut egui::Ui) {
        if !self.ethercat.snapshot.running {
            return;
        }
        crate::widgets::Disclosure::new("波形映射").show(ui, |ui| {
            ui.label("显示值 = 输入 × 比例 + 偏移").on_hover_text("只读取从站 TxPDO。请按厂商文档填写单位换算；指令通道必须选择设备回传的实际指令对象。");
            let entries: Vec<_> = self.ethercat.snapshot.tx.entries.iter()
                .filter(|e| e.index != 0 && e.data_type != DataType::Bytes && e.bit_length <= 64)
                .cloned().collect();
            ui.add_enabled_ui(!self.busy(), |ui| {
                egui::Grid::new("ecat-wave-mapping").num_columns(4).show(ui, |ui| {
                    for heading in ["通道", "输入对象", "比例", "偏移"] {
                        ui.label(heading);
                    }
                    ui.end_row();
                    for (channel, signal) in CHANNELS {
                        let current = self.ethercat.mappings.iter().find(|m| m.channel == channel).cloned();
                        let mut selected = current.as_ref().map(|m| (m.index, m.subindex));
                        ui.label(format!("{} · {}", signal.label(), signal.unit()));
                        let label = selected.and_then(|key| entries.iter().find(|e| (e.index, e.subindex) == key))
                            .map(|e| format!("{:04X}:{:02X} {}", e.index, e.subindex, e.name))
                            .unwrap_or_else(|| "自动／未映射".into());
                        egui::ComboBox::from_id_salt(("ecat-wave-channel", signal)).width(200.0)
                            .selected_text(label).show_ui(ui, |ui| {
                                ui.selectable_value(&mut selected, None, "自动／未映射");
                                for entry in &entries {
                                    ui.selectable_value(&mut selected, Some((entry.index, entry.subindex)),
                                        format!("{:04X}:{:02X} {}", entry.index, entry.subindex, entry.name));
                                }
                            });
                        let mut scale = current.as_ref().map_or(1.0, |m| m.scale);
                        let mut offset = current.as_ref().map_or(0.0, |m| m.offset);
                        ui.add_enabled(selected.is_some(), egui::DragValue::new(&mut scale).speed(0.001)).on_hover_text("比例");
                        ui.add_enabled(selected.is_some(), egui::DragValue::new(&mut offset).speed(0.01)).on_hover_text("偏移");
                        self.ethercat.mappings.retain(|m| m.channel != channel);
                        if let Some((index, subindex)) = selected {
                            self.ethercat.mappings.push(Mapping { channel, index, subindex, scale, offset });
                        }
                        ui.end_row();
                    }
                });
                if w::secondary(ui, "应用映射").clicked() {
                    self.ethercat_command(Command::SetTelemetry(self.ethercat.mappings.clone()));
                }
            });
        });
    }
}
