use crate::ethercat::{DataType, DeviceDescription, Entry, Layout};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Generic,
    Cia402,
    AbdFoc,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Enable,
    Disable,
    ResetFault,
    Commission(rtcore::CommissioningAction),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlMode {
    #[default]
    Velocity,
    Torque,
    Current,
}
#[derive(Clone, Copy)]
pub struct Control {
    pub mode: ControlMode,
    pub label: &'static str,
    pub unit: &'static str,
    code: i8,
    index: u16,
    bits: usize,
    data_type: DataType,
    scale: f64,
}
pub fn controls(kind: Kind, rx: &Layout, tx: &Layout) -> Vec<Control> {
    if kind == Kind::Generic || field(rx, 0x6060, 8).is_none() || field(tx, 0x6061, 8).is_none() {
        return vec![];
    }
    let options = if kind == Kind::AbdFoc {
        vec![
            Control {
                mode: ControlMode::Velocity,
                label: "速度 · CSV",
                unit: "RPM",
                code: 9,
                index: 0x2103,
                bits: 32,
                data_type: DataType::Real32,
                scale: std::f64::consts::TAU / 60.0,
            },
            Control {
                mode: ControlMode::Current,
                label: "电流 · CST",
                unit: "A",
                code: -10,
                index: 0x2105,
                bits: 32,
                data_type: DataType::Real32,
                scale: 1.0,
            },
        ]
    } else {
        vec![
            Control {
                mode: ControlMode::Velocity,
                label: "速度 · CSV",
                unit: "原始单位",
                code: 9,
                index: 0x60ff,
                bits: 32,
                data_type: DataType::Signed,
                scale: 1.0,
            },
            Control {
                mode: ControlMode::Torque,
                label: "转矩 · CST",
                unit: "原始单位",
                code: 10,
                index: 0x6071,
                bits: 16,
                data_type: DataType::Signed,
                scale: 1.0,
            },
        ]
    };
    options
        .into_iter()
        .filter(|option| field(rx, option.index, option.bits).is_some())
        .collect()
}
pub struct Profile {
    pub kind: Kind,
    rx: Layout,
    tx: Layout,
    enable: bool,
    automatic: bool,
    reset: bool,
    commissioning: Option<rtcore::CommissioningAction>,
    cancel_calibration: bool,
    sequence: u32,
    control: Option<Control>,
    mode_deadline: Option<Instant>,
    runtime_managed: bool,
    was_enabled: bool,
}
impl Profile {
    pub(super) fn require_manual(&self) -> Result<(), String> {
        if self.runtime_managed {
            Err("运行控制已接管，请使用控制面板。".into())
        } else {
            Ok(())
        }
    }
    pub(super) fn runtime_mode(
        &mut self,
        mode: ControlMode,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if self.kind != Kind::AbdFoc {
            return Err("此设备尚未配置 RPM / A 控制换算，请使用设备设置中的 PDO 控制。".into());
        }
        if self.enable
            || read(&self.tx, 0x6041, 16, inputs)? & 0x6f == 0x27
            || read(&self.tx, 0x2200, 8, inputs)? & 16 != 0
        {
            return Err("请先失能并结束校准，再切换模式。".into());
        }
        let control = controls(self.kind, &self.rx, &self.tx)
            .into_iter()
            .find(|c| c.mode == mode)
            .ok_or("设备不支持此控制模式。")?;
        let mut prepared = outputs.to_vec();
        for c in controls(self.kind, &self.rx, &self.tx) {
            self.write_target(c, 0.0, &mut prepared)?;
        }
        let mut entry = field(&self.rx, 0x6060, 8).ok_or("缺少模式对象。")?.clone();
        entry.data_type = DataType::Signed;
        entry.write(&mut prepared, &control.code.to_string())?;
        write(&self.rx, 0x6040, 16, &mut prepared, 0)?;
        self.control = Some(control);
        self.automatic = true;
        self.runtime_managed = true;
        self.was_enabled = false;
        self.mode_deadline = None;
        outputs.copy_from_slice(&prepared);
        Ok(())
    }

    pub(super) fn runtime_output(
        &mut self,
        settings: rtcore::RuntimeSettings,
        enabled: bool,
        target: f64,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if !target.is_finite() || target.abs() > f32::MAX as f64 {
            return Err("目标值必须是可表示的有限数值。".into());
        }
        if !enabled && target == 0.0 {
            self.action(Action::Disable, inputs)?;
            for control in controls(self.kind, &self.rx, &self.tx) {
                self.write_target(control, 0.0, outputs)?;
            }
            write(&self.rx, 0x6040, 16, outputs, 0)?;
            return Ok(());
        }
        let control = self.control.ok_or("请先确认控制模式。")?;
        let expected = match settings.mode {
            rtcore::ControlMode::Speed => ControlMode::Velocity,
            rtcore::ControlMode::Current => ControlMode::Current,
        };
        if self.kind != Kind::AbdFoc
            || control.mode != expected
            || read(&self.tx, 0x6061, 8, inputs)? as u8 as i8 != control.code
        {
            return Err("设备未确认控制模式，指令未发送。".into());
        }
        if enabled && read(&self.tx, 0x2200, 8, inputs)? & 24 != 8 {
            return Err("请先完成校准。".into());
        }
        let mut prepared = outputs.to_vec();
        self.write_target(control, target, &mut prepared)?;
        self.action(
            if enabled {
                Action::Enable
            } else {
                Action::Disable
            },
            inputs,
        )?;
        if !enabled {
            write(&self.rx, 0x6040, 16, &mut prepared, 0)?;
        }
        outputs.copy_from_slice(&prepared);
        Ok(())
    }
    pub fn new(device: &DeviceDescription, rx: Layout, tx: Layout) -> Self {
        let control = field(&rx, 0x6040, 16).is_some() && field(&tx, 0x6041, 16).is_some();
        let abd = device.identity.vendor == 0x46494946
            && device.identity.product == 0x41424431
            && matches!(device.identity.revision, Some(6 | 7))
            && field(&rx, 0x2101, 32).is_some()
            && field(&rx, 0x2100, 8).is_some()
            && field(&tx, 0x2200, 8).is_some();
        Self {
            kind: if control && abd {
                Kind::AbdFoc
            } else if control {
                Kind::Cia402
            } else {
                Kind::Generic
            },
            rx,
            tx,
            enable: false,
            automatic: false,
            reset: false,
            commissioning: None,
            cancel_calibration: false,
            sequence: 0,
            control: None,
            mode_deadline: None,
            runtime_managed: false,
            was_enabled: false,
        }
    }
    pub fn initialize(&self, outputs: &mut [u8]) -> Result<(), String> {
        if self.kind == Kind::AbdFoc {
            let mut mode = field(&self.rx, 0x6060, 8)
                .ok_or("ABD-FOC 缺少模式对象。")?
                .clone();
            mode.data_type = DataType::Signed;
            mode.write(outputs, "-10")?;
        }
        Ok(())
    }
    pub fn manual(&mut self) {
        self.runtime_managed = false;
        self.was_enabled = false;
        self.automatic = false;
        self.enable = false;
        self.commissioning = None;
        self.cancel_calibration = false;
        self.reset = false;
        self.control = None;
        self.mode_deadline = None;
    }
    pub fn enable_control(
        &mut self,
        mode: ControlMode,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if read(&self.tx, 0x6041, 16, inputs)? & 0x6f == 0x27 {
            return Err("请先停止输出再切换模式。".into());
        }
        let control = controls(self.kind, &self.rx, &self.tx)
            .into_iter()
            .find(|c| c.mode == mode)
            .ok_or("当前 PDO 未映射此控制模式所需对象。")?;
        let mut prepared = outputs.to_vec();
        self.write_target(control, 0.0, &mut prepared)?;
        let mut entry = field(&self.rx, 0x6060, 8)
            .ok_or("缺少运行模式对象。")?
            .clone();
        entry.data_type = DataType::Signed;
        entry.write(&mut prepared, &control.code.to_string())?;
        write(&self.rx, 0x6040, 16, &mut prepared, 0)?;
        self.action(Action::Enable, inputs)?;
        self.control = Some(control);
        self.mode_deadline = Some(Instant::now() + Duration::from_secs(2));
        outputs.copy_from_slice(&prepared);
        Ok(())
    }
    fn write_target(&self, control: Control, value: f64, outputs: &mut [u8]) -> Result<(), String> {
        let value = value * control.scale;
        if !value.is_finite() {
            return Err("目标值必须是有限数值。".into());
        }
        if control.data_type == DataType::Signed && value.fract() != 0.0 {
            return Err("此模式的目标值必须为整数。".into());
        }
        let mut entry = field(&self.rx, control.index, control.bits)
            .ok_or("缺少目标值对象。")?
            .clone();
        entry.data_type = control.data_type;
        entry.write(outputs, &value.to_string())
    }
    pub fn set_target(
        &mut self,
        value: f64,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if !self.enable || read(&self.tx, 0x6041, 16, inputs)? & 0x6f != 0x27 {
            return Err("请先启用输出。".into());
        }
        let control = self.control.ok_or("请先在控制区选择模式并启用输出。")?;
        if read(&self.tx, 0x6061, 8, inputs)? as u8 as i8 != control.code {
            return Err("设备未确认运行模式，目标值未发送。".into());
        }
        self.write_target(control, value, outputs)
    }
    pub fn action(&mut self, action: Action, inputs: &[u8]) -> Result<(), String> {
        if self.kind == Kind::Generic {
            return Err("设备未映射 CiA402 控制字和状态字。".into());
        }
        match action {
            Action::Enable => {
                if self.kind == Kind::AbdFoc && read(&self.tx, 0x2200, 8, inputs)? & 8 == 0 {
                    return Err("请先完成校准。".into());
                }
                if read(&self.tx, 0x6041, 16, inputs)? & 0x6f == 8 {
                    return Err("请先清除设备故障。".into());
                }
                self.enable = true;
            }
            Action::Disable => {
                self.was_enabled = false;
                self.enable = false;
                self.commissioning = None;
                self.cancel_calibration = self.kind == Kind::AbdFoc;
                self.mode_deadline = None;
            }
            Action::ResetFault => {
                self.enable = false;
                self.reset = true;
                self.commissioning = None;
            }
            Action::Commission(action) => {
                if self.kind != Kind::AbdFoc {
                    return Err("校准方式由设备厂商定义，请使用对应对象。".into());
                }
                let capabilities = if read(&self.tx, 0x2300, 32, inputs).ok() == Some(0x3144_4d43) {
                    rtcore::CommissioningCapabilities::from_word(
                        read(&self.tx, 0x2309, 32, inputs).unwrap_or(0),
                    )
                } else {
                    rtcore::CommissioningCapabilities::default()
                };
                if !capabilities.supports(action) {
                    return Err(format!("当前固件未启用{}。", action.label()));
                }
                if self.enable
                    || read(&self.tx, 0x6041, 16, inputs)? & 0x6f == 0x27
                    || read(&self.tx, 0x2200, 8, inputs)? & 16 != 0
                {
                    return Err("请先失能并结束当前校准。".into());
                }
                self.enable = false;
                self.commissioning = Some(action);
                self.cancel_calibration = false;
            }
        }
        self.automatic = true;
        Ok(())
    }
    pub fn update(&mut self, inputs: &[u8], outputs: &mut [u8]) -> Result<(), String> {
        if self.kind == Kind::AbdFoc {
            self.sequence = self.sequence.wrapping_add(1);
            if self.sequence == 0 {
                self.sequence = 1;
            }
            write(&self.rx, 0x2101, 32, outputs, self.sequence)?;
        }
        if !self.automatic || self.kind == Kind::Generic {
            return Ok(());
        }
        let state = read(&self.tx, 0x6041, 16, inputs)? as u16 & 0x6f;
        if self.runtime_managed && self.enable && self.was_enabled && state != 0x27 {
            self.enable = false;
            for control in controls(self.kind, &self.rx, &self.tx) {
                self.write_target(control, 0.0, outputs)?;
            }
        }
        self.was_enabled = self.enable && state == 0x27;
        if matches!(state, 8 | 15) {
            self.enable = false;
            self.mode_deadline = None;
        }
        let mut mode_ready = true;
        if self.enable
            && let Some(control) = self.control
        {
            mode_ready = read(&self.tx, 0x6061, 8, inputs)? as u8 as i8 == control.code;
            if mode_ready {
                self.mode_deadline = None;
            } else if self
                .mode_deadline
                .is_none_or(|deadline| Instant::now() >= deadline)
            {
                self.enable = false;
                return Err("设备未确认控制模式，通信已停止。请核对设备支持的模式。".into());
            }
        }
        let word = if self.reset {
            self.reset = false;
            0x80
        } else if self.enable && mode_ready {
            match state {
                0x40 => 6,
                0x21 => 7,
                0x23 | 0x27 => 15,
                _ => 0,
            }
        } else {
            0
        };
        write(&self.rx, 0x6040, 16, outputs, word)?;
        if self.kind == Kind::AbdFoc {
            write(
                &self.rx,
                0x2100,
                8,
                outputs,
                self.commissioning
                    .map_or(0, |action| u32::from(action.request_flag()))
                    | (u32::from(self.cancel_calibration) << 1),
            )?;
            self.commissioning = None;
            self.cancel_calibration = false;
        }
        Ok(())
    }
}
fn field(layout: &Layout, index: u16, bits: usize) -> Option<&Entry> {
    layout
        .entries
        .iter()
        .find(|e| e.index == index && e.subindex == 0 && e.bit_length == bits)
}
fn read(layout: &Layout, index: u16, bits: usize, data: &[u8]) -> Result<u32, String> {
    let mut entry = field(layout, index, bits)
        .ok_or("设备缺少所需 PDO 对象。")?
        .clone();
    entry.data_type = DataType::Unsigned;
    entry
        .read(data)?
        .parse()
        .map_err(|_| "PDO 数值无效。".into())
}
fn write(
    layout: &Layout,
    index: u16,
    bits: usize,
    data: &mut [u8],
    value: u32,
) -> Result<(), String> {
    let mut entry = field(layout, index, bits)
        .ok_or("设备缺少所需 PDO 对象。")?
        .clone();
    entry.data_type = DataType::Unsigned;
    entry.write(data, &value.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_runtime_can_stage_targets_before_calibration_without_enabling() {
        let description = crate::ethercat::Esi::parse(&codeforge::generator::ethercat::esi())
            .unwrap()
            .devices
            .remove(0);
        let mut profile = Profile::new(
            &description,
            description.layout(true).unwrap(),
            description.layout(false).unwrap(),
        );
        let mut inputs = vec![0; profile.tx.bytes()];
        let mut outputs = vec![0; profile.rx.bytes()];
        write(&profile.tx, 0x6041, 16, &mut inputs, 0x40).unwrap();
        for (wire, mode, code, target, index, expected) in [
            (
                ControlMode::Current,
                rtcore::ControlMode::Current,
                246,
                2.5,
                0x2105,
                2.5,
            ),
            (
                ControlMode::Velocity,
                rtcore::ControlMode::Speed,
                9,
                1500.0,
                0x2103,
                50.0 * std::f64::consts::PI,
            ),
        ] {
            profile.runtime_mode(wire, &inputs, &mut outputs).unwrap();
            write(&profile.tx, 0x6061, 8, &mut inputs, code).unwrap();
            let settings = rtcore::RuntimeSettings { mode };
            profile
                .runtime_output(settings, false, target, &inputs, &mut outputs)
                .unwrap();
            profile.update(&inputs, &mut outputs).unwrap();
            assert_eq!(read(&profile.rx, 0x6040, 16, &outputs).unwrap(), 0);
            let actual: f64 = field(&profile.rx, index, 32)
                .unwrap()
                .read(&outputs)
                .unwrap()
                .parse()
                .unwrap();
            assert!((actual - expected).abs() < 1e-4);
            let staged = outputs.clone();
            assert!(
                profile
                    .runtime_output(settings, true, target, &inputs, &mut outputs)
                    .is_err()
            );
            assert_eq!(outputs, staged);
        }
    }

    #[test]
    fn commissioning_uses_advertised_actions_and_distinct_request_flags() {
        use rtcore::{COMMISSIONING_CAPABILITIES_V1, CommissioningAction};
        let description = crate::ethercat::Esi::parse(&codeforge::generator::ethercat::esi())
            .unwrap()
            .devices
            .remove(0);
        let mut profile = Profile::new(
            &description,
            description.layout(true).unwrap(),
            description.layout(false).unwrap(),
        );
        let mut inputs = vec![0; profile.tx.bytes()];
        let mut outputs = vec![0; profile.rx.bytes()];
        write(&profile.tx, 0x2300, 32, &mut inputs, 0x3144_4d43).unwrap();
        write(&profile.tx, 0x6041, 16, &mut inputs, 0x40).unwrap();
        for action in CommissioningAction::ALL {
            assert!(profile.action(Action::Commission(action), &inputs).is_err());
            write(
                &profile.tx,
                0x2309,
                32,
                &mut inputs,
                COMMISSIONING_CAPABILITIES_V1 | action.capability_bit(),
            )
            .unwrap();
            let report = crate::ethercat::device::report(&crate::ethercat::session::Snapshot {
                tx: profile.tx.clone(),
                inputs: inputs.clone(),
                ..Default::default()
            });
            assert_eq!(
                report.commissioning.actions().collect::<Vec<_>>(),
                vec![action]
            );
            profile.action(Action::Commission(action), &inputs).unwrap();
            profile.update(&inputs, &mut outputs).unwrap();
            assert_eq!(
                read(&profile.rx, 0x2100, 8, &outputs).unwrap(),
                u32::from(action.request_flag())
            );
            assert_eq!(read(&profile.rx, 0x6040, 16, &outputs).unwrap(), 0);
            profile.update(&inputs, &mut outputs).unwrap();
            assert_eq!(read(&profile.rx, 0x2100, 8, &outputs).unwrap(), 0);
            write(&profile.tx, 0x6041, 16, &mut inputs, 0x27).unwrap();
            assert!(profile.action(Action::Commission(action), &inputs).is_err());
            write(&profile.tx, 0x6041, 16, &mut inputs, 0x40).unwrap();
            write(&profile.tx, 0x2309, 32, &mut inputs, 1).unwrap();
        }
    }

    fn controlled_profile() -> Profile {
        let xml = r##"<EtherCATInfo><Vendor><Id>1</Id></Vendor><Descriptions><Devices><Device><Type ProductCode="2"/><RxPdo Sm="2"><Index>#x1600</Index><Entry><Index>#x6040</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>UINT</DataType></Entry><Entry><Index>#x6060</Index><SubIndex>0</SubIndex><BitLen>8</BitLen><DataType>SINT</DataType></Entry><Entry><Index>#x60FF</Index><SubIndex>0</SubIndex><BitLen>32</BitLen><DataType>DINT</DataType></Entry><Entry><Index>#x6071</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>INT</DataType></Entry></RxPdo><TxPdo Sm="3"><Index>#x1a00</Index><Entry><Index>#x6041</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>UINT</DataType></Entry><Entry><Index>#x6061</Index><SubIndex>0</SubIndex><BitLen>8</BitLen><DataType>SINT</DataType></Entry></TxPdo></Device></Devices></Descriptions></EtherCATInfo>"##;
        let d = &crate::ethercat::Esi::parse(xml).unwrap().devices[0];
        Profile::new(d, d.layout(true).unwrap(), d.layout(false).unwrap())
    }
    #[test]
    fn mode_must_be_confirmed_before_output_is_enabled() {
        let mut profile = controlled_profile();
        let mut outputs = [0xff; 9];
        profile
            .enable_control(ControlMode::Velocity, &[0x40, 0, 0], &mut outputs)
            .unwrap();
        assert_eq!(outputs[2], 9);
        assert_eq!(&outputs[3..7], &[0; 4]);
        profile.update(&[0x40, 0, 0], &mut outputs).unwrap();
        assert_eq!(&outputs[..2], &[0, 0]);
        for (state, word) in [(0x40, 6), (0x21, 7), (0x23, 15), (0x27, 15)] {
            profile.update(&[state, 0, 9], &mut outputs).unwrap();
            assert_eq!(outputs[0], word);
        }
        profile
            .set_target(-123.0, &[0x27, 0, 9], &mut outputs)
            .unwrap();
        assert_eq!(&outputs[3..7], &(-123i32).to_le_bytes());
        assert!(profile.update(&[0x27, 0, 10], &mut outputs).is_err());
        assert!(!profile.enable);
    }
    #[test]
    fn missing_mode_ack_times_out_without_enabling() {
        let mut profile = controlled_profile();
        let mut outputs = [0; 9];
        profile
            .enable_control(ControlMode::Torque, &[0x40, 0, 0], &mut outputs)
            .unwrap();
        profile.mode_deadline = Some(Instant::now() - Duration::from_millis(1));
        assert!(profile.update(&[0x40, 0, 0], &mut outputs).is_err());
        assert_eq!(&outputs[..2], &[0, 0]);
    }
    #[test]
    fn invalid_targets_and_live_mode_changes_leave_outputs_unchanged() {
        let mut profile = controlled_profile();
        let mut outputs = [0; 9];
        profile
            .enable_control(ControlMode::Torque, &[0x40, 0, 0], &mut outputs)
            .unwrap();
        profile.update(&[0x27, 0, 10], &mut outputs).unwrap();
        profile
            .set_target(-20.0, &[0x27, 0, 10], &mut outputs)
            .unwrap();
        assert_eq!(&outputs[7..9], &(-20i16).to_le_bytes());
        let before = outputs;
        for target in [32768.0, -32769.0, 0.5, f64::NAN, f64::INFINITY] {
            assert!(
                profile
                    .set_target(target, &[0x27, 0, 10], &mut outputs)
                    .is_err()
            );
            assert_eq!(outputs, before);
        }
        assert!(
            profile
                .enable_control(ControlMode::Velocity, &[0x27, 0, 10], &mut outputs)
                .is_err()
        );
        assert_eq!(outputs, before);
        profile.update(&[8, 0, 10], &mut outputs).unwrap();
        assert!(
            profile
                .set_target(10.0, &[0x27, 0, 10], &mut outputs)
                .is_err()
        );
    }
    #[test]
    fn cia402_requires_explicit_enable_and_does_not_resume_after_fault() {
        let xml = r##"<EtherCATInfo><Vendor><Id>1</Id></Vendor><Descriptions><Devices><Device><Type ProductCode="2"/><RxPdo Sm="2"><Index>#x1600</Index><Entry><Index>#x6040</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>UINT</DataType></Entry></RxPdo><TxPdo Sm="3"><Index>#x1a00</Index><Entry><Index>#x6041</Index><SubIndex>0</SubIndex><BitLen>16</BitLen><DataType>UINT</DataType></Entry></TxPdo></Device></Devices></Descriptions></EtherCATInfo>"##;
        let d = &crate::ethercat::Esi::parse(xml).unwrap().devices[0];
        let mut p = Profile::new(d, d.layout(true).unwrap(), d.layout(false).unwrap());
        let mut outputs = [0; 2];
        p.update(&0x40u16.to_le_bytes(), &mut outputs).unwrap();
        assert_eq!(outputs, [0, 0]);
        p.action(Action::Enable, &0x40u16.to_le_bytes()).unwrap();
        for (state, word) in [
            (0x40u16, 6u16),
            (0x21, 7),
            (0x23, 15),
            (0x27, 15),
            (8, 0),
            (0x40, 0),
        ] {
            p.update(&state.to_le_bytes(), &mut outputs).unwrap();
            assert_eq!(u16::from_le_bytes(outputs), word);
        }
    }
}
