use crate::gui;
use crate::{app::Workbench, widgets as w};
use rtlink::ethercat::{
    DataType,
    session::Command,
    telemetry::{Channel, Mapping},
};
use abd_core::scope::Signal;

const CHANNELS: [(Channel, Signal); 16] = [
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
    (Channel::PositionCommand, Signal::PositionTarget),
    (Channel::TorqueCommand, Signal::TorqueTarget),
    (Channel::CommandMode, Signal::CommandMode),
    (Channel::CommandControlword, Signal::CommandControlword),
    (Channel::CommandSequence, Signal::CommandSequence),
    (Channel::CommandLive, Signal::CommandLive),
];

impl Workbench {
    pub(super) fn ethercat_mapping(&mut self, ui: &mut gui::Ui) {
        if !self.runtime.ethercat.snapshot.running {
            return;
        }
        crate::widgets::Disclosure::new("波形映射").show(ui, |ui| {
            crate::widgets::info(ui,"显示值 = 输入 × 比例 + 偏移。只读取从站 TxPDO；指令通道选择设备回传的实际指令对象。");
            let entries: Vec<_> = self.runtime.ethercat.snapshot.tx.entries.iter()
                .filter(|e| e.index != 0 && e.data_type != DataType::Bytes && e.bit_length <= 64)
                .cloned().collect();
            ui.add_enabled_ui(!self.busy(), |ui| {
                gui::Grid::new("ethercat-wave-mapping").num_columns(4).show(ui, |ui| {
                    for heading in ["通道", "输入对象", "比例", "偏移"] {
                        ui.label(heading);
                    }
                    for (channel, signal) in CHANNELS {
                        let current = self.runtime.ethercat.mappings.iter().find(|m| m.channel == channel).cloned();
                        let mut selected = current.as_ref().map(|m| (m.index, m.subindex));
                        ui.label(format!("{} · {}", signal.label(), signal.unit()));
                        let label = selected.and_then(|key| entries.iter().find(|e| (e.index, e.subindex) == key))
                            .map(|e| format!("{:04X}:{:02X} {}", e.index, e.subindex, e.name))
                            .unwrap_or_else(|| "自动／未映射".into());
                        gui::ComboBox::from_id_salt(("ethercat-wave-channel", signal)).width(200.0)
                            .selected_text(label).show_ui(ui, |ui| {
                                ui.selectable_value(&mut selected, None, "自动／未映射");
                                for entry in &entries {
                                    ui.selectable_value(&mut selected, Some((entry.index, entry.subindex)),
                                        format!("{:04X}:{:02X} {}", entry.index, entry.subindex, entry.name));
                                }
                            });
                        let mut scale = current.as_ref().map_or(1.0, |m| m.scale);
                        let mut offset = current.as_ref().map_or(0.0, |m| m.offset);
                        ui.add_enabled(selected.is_some(), w::input(gui::DragValue::new(&mut scale).speed(0.001))).on_hover_text("比例");
                        ui.add_enabled(selected.is_some(), w::input(gui::DragValue::new(&mut offset).speed(0.01))).on_hover_text("偏移");
                        self.runtime.ethercat.mappings.retain(|m| m.channel != channel);
                        if let Some((index, subindex)) = selected {
                            self.runtime.ethercat.mappings.push(Mapping { channel, index, subindex, scale, offset });
                        }
                    }
                });
                if w::secondary(ui, "应用映射").clicked() {
                    self.ethercat_command(Command::SetTelemetry(self.runtime.ethercat.mappings.clone()));
                }
            });
        });
    }
}
