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

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        let mut layout = Layout::default();
        for (index, subindex, bit_length, data_type) in [
            (0, 0, 3, DataType::Unsigned),
            (0x6000, 1, 16, DataType::Signed),
            (0x6001, 0, 32, DataType::Real32),
        ] {
            layout
                .append(Entry {
                    index,
                    subindex,
                    name: String::new(),
                    bit_offset: 0,
                    bit_length,
                    data_type,
                })
                .unwrap();
        }
        layout
    }

    #[test]
    fn generic_units_are_explicit_and_commands_only_use_mapped_inputs() {
        let layout = layout();
        let mut bytes = vec![0; layout.bytes()];
        layout.entries[1].write(&mut bytes, "-300").unwrap();
        layout.entries[2].write(&mut bytes, "0.8").unwrap();
        let sample = Decoder::new(Kind::Cia402, layout.clone(), &[])
            .unwrap()
            .decode(&bytes)
            .unwrap();
        assert!(sample.speed_rpm.is_nan());
        assert!(sample.iq_a.is_nan());
        assert!(sample.command_iq_a.is_none());
        let mappings = [
            Mapping {
                channel: Channel::Speed,
                index: 0x6000,
                subindex: 1,
                scale: 0.5,
                offset: 10.0,
            },
            Mapping {
                channel: Channel::CurrentCommand,
                index: 0x6001,
                subindex: 0,
                scale: 1.0,
                offset: 0.0,
            },
        ];
        let decoder = Decoder::new(Kind::Cia402, layout.clone(), &mappings).unwrap();
        let sample = decoder.decode(&bytes).unwrap();
        assert_eq!(sample.speed_rpm, -140.0);
        assert!((sample.command_iq_a.unwrap() - 0.8).abs() < 1e-6);
        assert!(sample.command_speed_rpm.is_none());
        assert!(sample.command_controlword.is_none());
        assert!(decoder.decode(&bytes[..1]).is_err());
        let mut bad = mappings.to_vec();
        bad[0].index = 0x60ff;
        assert!(Decoder::new(Kind::Cia402, layout.clone(), &bad).is_err());
        bad[0] = mappings[0].clone();
        bad[0].scale = f64::NAN;
        assert!(Decoder::new(Kind::Cia402, layout, &bad).is_err());
    }

    #[test]
    fn neo_validity_flags_gate_feedback_and_nan_is_never_plotted() {
        let mut layout = Layout::default();
        for (index, bit_length, data_type) in [
            (0x2200, 8, DataType::Unsigned),
            (0x2207, 32, DataType::Real32),
            (0x2206, 32, DataType::Real32),
            (0x220c, 32, DataType::Real32),
        ] {
            layout
                .append(Entry {
                    index,
                    subindex: 0,
                    name: String::new(),
                    bit_offset: 0,
                    bit_length,
                    data_type,
                })
                .unwrap();
        }
        let mut bytes = vec![0; layout.bytes()];
        for (entry, value) in layout.entries.iter().zip(["34", "0.1", "1.2", "36.5"]) {
            entry.write(&mut bytes, value).unwrap();
        }
        let decoder = Decoder::new(Kind::AbdFoc, layout, &[]).unwrap();
        let sample = decoder.decode(&bytes).unwrap();
        assert!((sample.speed_rpm - 0.1 * 60.0 / std::f64::consts::TAU).abs() < 1e-6);
        assert!((sample.position_rad.unwrap() - 1.2).abs() < 1e-6);
        assert_eq!(sample.inverter_temperature_c, Some(36.5));
        assert!(sample.motor_temperature_c.is_none());
        assert!(sample.command_speed_rpm.is_none());
        bytes[0] = 1;
        let sample = decoder.decode(&bytes).unwrap();
        assert!(sample.speed_rpm.is_finite());
        assert!(sample.position_rad.is_none());
        bytes[1..5].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decoder.decode(&bytes).unwrap().speed_rpm.is_nan());
        bytes[0] = 0;
        let sample = decoder.decode(&bytes).unwrap();
        assert!(sample.position_rad.is_none());
        assert!(sample.inverter_temperature_c.is_none());
    }

    #[test]
    fn temperature_warnings_decode_with_their_device_capabilities() {
        let device = super::super::Esi::parse(&codeforge::generator::ethercat::esi())
            .unwrap()
            .devices
            .remove(0);
        let layout = device.layout(false).unwrap();
        let decoder = Decoder::new(Kind::AbdFoc, layout.clone(), &[]).unwrap();
        let mut bytes = vec![0; layout.bytes()];
        for (index, value) in [(0x2309, 0x4341_0600u32), (0x6041, 0xc0a7)] {
            layout
                .entries
                .iter()
                .find(|e| e.index == index)
                .unwrap()
                .write(&mut bytes, &value.to_string())
                .unwrap();
        }
        let sample = decoder.decode(&bytes).unwrap();
        assert_eq!(
            sample.temperature_protection,
            rtcore::temperature::MOTOR_FAULT | rtcore::temperature::INVERTER_FAULT
        );
        assert_eq!(sample.temperature_warnings, sample.temperature_protection);
        layout
            .entries
            .iter()
            .find(|e| e.index == 0x2309)
            .unwrap()
            .write(&mut bytes, "0")
            .unwrap();
        assert_eq!(decoder.decode(&bytes).unwrap().temperature_warnings, 0);
    }

    #[test]
    fn command_echo_requires_device_acceptance_and_preserves_expired_values() {
        let device = super::super::Esi::parse(&codeforge::generator::ethercat::esi())
            .unwrap()
            .devices
            .remove(0);
        let layout = device.layout(false).unwrap();
        let decoder = Decoder::new(Kind::AbdFoc, layout.clone(), &[]).unwrap();
        let mut bytes = vec![0; layout.bytes()];
        let write = |bytes: &mut [u8], index, value: &str| {
            layout
                .entries
                .iter()
                .find(|e| e.index == index)
                .unwrap()
                .write(bytes, value)
                .unwrap();
        };
        for (index, value) in [
            (0x2300, "826559811"),
            (0x2301, "8"),
            (0x2304, "0.1"),
            (0x2305, "1.2"),
            (0x2306, "15"),
            (0x2307, "-10"),
        ] {
            write(&mut bytes, index, value);
        }
        let sample = decoder.decode(&bytes).unwrap();
        assert!(sample.command_speed_rpm.is_none());
        assert!(sample.command_sequence.is_none());
        assert!(sample.command_live.is_none());
        write(&mut bytes, 0x2303, "1");
        let sample = decoder.decode(&bytes).unwrap();
        assert!(
            (sample.command_speed_rpm.unwrap() - 0.1 * 60.0 / std::f64::consts::TAU).abs() < 1e-6
        );
        assert!((sample.command_iq_a.unwrap() - 1.2).abs() < 1e-6);
        assert_eq!(sample.command_mode, Some(-10));
        assert_eq!(sample.command_controlword, Some(15));
        assert_eq!(sample.command_sequence, Some(8));
        assert_eq!(sample.command_live, Some(false));
        write(&mut bytes, 0x2303, "3");
        assert_eq!(decoder.decode(&bytes).unwrap().command_live, Some(true));
        let speed_offset = layout
            .entries
            .iter()
            .find(|e| e.index == 0x2304)
            .unwrap()
            .bit_offset
            / 8;
        bytes[speed_offset..speed_offset + 4].copy_from_slice(&f32::NAN.to_le_bytes());
        let sample = decoder.decode(&bytes).unwrap();
        assert!(sample.command_speed_rpm.is_none());
        assert!(sample.target_rpm.is_nan());
        write(&mut bytes, 0x2300, "0");
        let sample = decoder.decode(&bytes).unwrap();
        assert!(sample.command_iq_a.is_none());
        assert!(sample.command_mode.is_none());
        assert!(sample.command_controlword.is_none());
        assert!(sample.command_live.is_none());
    }

    #[test]
    fn mapped_command_metadata_rejects_fractional_and_out_of_range_values() {
        for (channel, valid, invalid) in [
            (Channel::CommandMode, -10.0, 128.0),
            (Channel::CommandControlword, 15.0, -1.0),
            (Channel::CommandSequence, 42.0, u32::MAX as f64 + 1.0),
            (Channel::CommandLive, 1.0, 2.0),
        ] {
            for (offset, expected) in [(valid, Some(valid)), (invalid, None), (0.5, None)] {
                let layout = layout();
                let bytes = vec![0; layout.bytes()];
                let mapping = Mapping {
                    channel,
                    index: 0x6001,
                    subindex: 0,
                    scale: 1.0,
                    offset,
                };
                let sample = Decoder::new(Kind::Generic, layout, &[mapping])
                    .unwrap()
                    .decode(&bytes)
                    .unwrap();
                let actual = match channel {
                    Channel::CommandMode => sample.command_mode.map(f64::from),
                    Channel::CommandControlword => sample.command_controlword.map(f64::from),
                    Channel::CommandSequence => sample.command_sequence.map(f64::from),
                    Channel::CommandLive => sample.command_live.map(|v| if v { 1.0 } else { 0.0 }),
                    _ => unreachable!(),
                };
                assert_eq!(actual, expected, "{channel:?}: {offset}");
            }
        }
    }
}
