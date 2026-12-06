use super::{DataType, Entry, Layout, profile::Kind};
use rtcore::Sample;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Speed,
    Current,
    Voltage,
    Position,
    ElectromagneticTorque,
    LoadTorque,
    InverterTemperature,
    MotorTemperature,
    SpeedCommand,
    CurrentCommand,
    PositionCommand,
    TorqueCommand,
    CommandMode,
    CommandControlword,
    CommandSequence,
    CommandLive,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mapping {
    pub channel: Channel,
    pub index: u16,
    pub subindex: u8,
    pub scale: f64,
    pub offset: f64,
}

pub fn empty() -> Sample {
    Sample {
        iq_a: f64::NAN,
        speed_rpm: f64::NAN,
        target_rpm: f64::NAN,
        bus_v: f64::NAN,
        motor_position_rad: f64::NAN,
        output_position_rad: f64::NAN,
        ..Default::default()
    }
}

pub struct Decoder {
    kind: Kind,
    layout: Layout,
    mapped: Vec<(Mapping, Entry)>,
}

fn number(entry: &Entry, bytes: &[u8]) -> Option<f64> {
    if entry.data_type == DataType::Bytes || entry.bit_length > 64 {
        return None;
    }
    let text = entry.read(bytes).ok()?;
    let value = match text.as_str() {
        "true" => 1.0,
        "false" => 0.0,
        _ => text.parse::<f64>().ok()?,
    };
    value.is_finite().then_some(value)
}

fn integer(value: Option<f64>, min: f64, max: f64) -> Option<f64> {
    value.filter(|v| v.fract() == 0.0 && *v >= min && *v <= max)
}

impl Decoder {
    pub fn new(kind: Kind, layout: Layout, mappings: &[Mapping]) -> Result<Self, String> {
        let mut mapped = Vec::new();
        for mapping in mappings {
            if !mapping.scale.is_finite() || !mapping.offset.is_finite() {
                return Err("波形换算比例必须是有限数值。".into());
            }
            if mapped
                .iter()
                .any(|(m, _): &(Mapping, Entry)| m.channel == mapping.channel)
            {
                return Err("同一波形通道只能映射一个输入对象。".into());
            }
            let entry = layout
                .entries
                .iter()
                .find(|e| {
                    e.index != 0
                        && e.index == mapping.index
                        && e.subindex == mapping.subindex
                        && e.data_type != DataType::Bytes
                        && e.bit_length <= 64
                })
                .ok_or("波形对象不在输入 PDO 中，请重新选择。")?;
            mapped.push((mapping.clone(), entry.clone()));
        }
        Ok(Self {
            kind,
            layout,
            mapped,
        })
    }

    pub fn decode(&self, bytes: &[u8]) -> Result<Sample, String> {
        if bytes.len() != self.layout.bytes() {
            return Err("输入 PDO 长度变化，通信已停止。".into());
        }
        let read = |index| {
            self.layout
                .entries
                .iter()
                .find(|e| e.index == index && e.subindex == 0)
                .and_then(|e| number(e, bytes))
        };
        let mut sample = empty();
        if self.kind == Kind::FsaNeo {
            let original = super::neofsa::firmware(&self.layout, bytes) == super::neofsa::Firmware::Original;
            let valid = if original { 0xef } else { read(0x2038).unwrap_or(0.0) as u32 as u8 };
            let half = |index| self.layout.entries.iter().find(|entry| entry.index == index && entry.subindex == 0)
                .and_then(|entry| {
                    let mut entry = entry.clone();
                    entry.data_type = DataType::Real16;
                    number(&entry, bytes)
                });
            let gated = |index, bit| (valid & bit != 0).then(|| half(index)).flatten();
            sample.position_rad = (valid & 3 != 0).then(|| read(0x2000)).flatten();
            sample.output_position_rad = sample.position_rad.unwrap_or(f64::NAN);
            sample.speed_rpm = gated(0x2004, 3).map_or(f64::NAN, |v| v * 60.0 / std::f64::consts::TAU);
            sample.iq_a = half(0x2006).unwrap_or(f64::NAN);
            sample.load_torque_nm = gated(0x2008, 4);
            sample.electromagnetic_torque_nm = gated(0x200a, 128);
            sample.bus_v = half(0x202e).unwrap_or(f64::NAN);
            sample.inverter_temperature_c = gated(0x202a, 32);
            sample.motor_temperature_c = gated(0x202c, 64);
            if !original {
                sample.device_sequence = read(0x2044).unwrap_or(0.0) as u32;
                sample.device_time_us = read(0x2048).unwrap_or(0.0) as u32;
                let echo = read(0x2034).unwrap_or(0.0) as u32;
                sample.command_controlword = Some(echo as u16);
                sample.command_mode = Some((echo >> 16) as u8 as i8);
                sample.command_live = Some(echo & (2 << 24) != 0);
            }
        }
        if self.kind == Kind::AbdFoc {
            let valid = read(0x2200).unwrap_or(0.0) as u8;
            let gated = |index, bit| (valid & bit != 0).then(|| read(index)).flatten();
            sample.speed_rpm =
                gated(0x2207, 3).map_or(f64::NAN, |v| v * 60.0 / std::f64::consts::TAU);
            sample.iq_a = read(0x2208).unwrap_or(f64::NAN);
            sample.bus_v = read(0x220b).unwrap_or(f64::NAN);
            sample.motor_position_rad = gated(0x2204, 1).unwrap_or(f64::NAN);
            sample.position_rad = gated(0x2206, 2);
            sample.output_position_rad = sample.position_rad.unwrap_or(f64::NAN);
            sample.electromagnetic_torque_nm = gated(0x2209, 128);
            sample.load_torque_nm = gated(0x220a, 4);
            sample.inverter_temperature_c = gated(0x220c, 32);
            sample.motor_temperature_c = gated(0x220d, 64);
            sample.temperature_protection = rtcore::temperature::protection_mask(
                integer(read(0x2309), 0.0, u32::MAX as f64).unwrap_or(0.0) as u32,
            );
            sample.temperature_warnings = rtcore::temperature::warning_mask(
                integer(read(0x6041), 0.0, u16::MAX as f64).unwrap_or(0.0) as u16,
                sample.temperature_protection,
            );
            sample.device_sequence = read(0x2202).unwrap_or(0.0) as u32;
            sample.device_time_us = read(0x2203).unwrap_or(0.0) as u32;
            let flags = integer(read(0x2303), 0.0, u32::MAX as f64).map(|v| v as u32);
            if read(0x2300) == Some(0x3144_4d43u32 as f64)
                && let Some(flags) = flags.filter(|flags| flags & 1 != 0)
            {
                sample.command_speed_rpm = read(0x2304).map(|v| v * 60.0 / std::f64::consts::TAU);
                sample.target_rpm = sample.command_speed_rpm.unwrap_or(f64::NAN);
                sample.command_iq_a = read(0x2305);
                sample.command_position_rad = read(0x230a);
                sample.command_torque_nm = read(0x230b);
                sample.command_mode =
                    integer(read(0x2307), i8::MIN as f64, i8::MAX as f64).map(|v| v as i8);
                sample.command_controlword =
                    integer(read(0x2306), 0.0, u16::MAX as f64).map(|v| v as u16);
                sample.command_sequence =
                    integer(read(0x2301), 0.0, u32::MAX as f64).map(|v| v as u32);
                sample.command_live = Some(flags & 2 != 0);
            }
        }
        for (mapping, entry) in &self.mapped {
            let value = number(entry, bytes)
                .map(|v| v * mapping.scale + mapping.offset)
                .filter(|v| v.is_finite());
            match mapping.channel {
                Channel::Speed => sample.speed_rpm = value.unwrap_or(f64::NAN),
                Channel::Current => sample.iq_a = value.unwrap_or(f64::NAN),
                Channel::Voltage => sample.bus_v = value.unwrap_or(f64::NAN),
                Channel::Position => {
                    sample.position_rad = value;
                    sample.output_position_rad = value.unwrap_or(f64::NAN);
                }
                Channel::ElectromagneticTorque => sample.electromagnetic_torque_nm = value,
                Channel::LoadTorque => sample.load_torque_nm = value,
                Channel::InverterTemperature => sample.inverter_temperature_c = value,
                Channel::MotorTemperature => sample.motor_temperature_c = value,
                Channel::SpeedCommand => {
                    sample.command_speed_rpm = value;
                    sample.target_rpm = value.unwrap_or(f64::NAN);
                }
                Channel::CurrentCommand => sample.command_iq_a = value,
                Channel::PositionCommand => sample.command_position_rad = value,
                Channel::TorqueCommand => sample.command_torque_nm = value,
                Channel::CommandMode => {
                    sample.command_mode =
                        integer(value, i8::MIN as f64, i8::MAX as f64).map(|v| v as i8)
                }
                Channel::CommandControlword => {
                    sample.command_controlword =
                        integer(value, 0.0, u16::MAX as f64).map(|v| v as u16)
                }
                Channel::CommandSequence => {
                    sample.command_sequence = integer(value, 0.0, u32::MAX as f64).map(|v| v as u32)
                }
                Channel::CommandLive => {
                    sample.command_live = integer(value, 0.0, 1.0).map(|v| v != 0.0)
                }
            }
        }
        Ok(sample)
    }
}


