use super::neofsa::{self, Firmware};
use crate::ethercat::{DataType, DeviceDescription, Entry, Layout};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Generic,
    Cia402,
    AbdFoc,
    FsaNeo,
}
#[derive(Clone, Copy, Debug)]
pub enum Action {
    Enable,
    Disable,
    ResetFault,
    Commission(crate::CommissioningAction),
    CalibrationReview(crate::CalibrationReviewOp),
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ControlMode {
    #[default]
    Velocity,
    Torque,
    Current,
    Pd,
    Pp,
    Pv,
    Pt,
    Hm,
    Csp,
    If,
    Vf,
    Asc,
}
impl ControlMode {
    pub fn from_runtime(mode: crate::ControlMode) -> Self {
        match mode {
            crate::ControlMode::Speed => Self::Velocity,
            crate::ControlMode::Current => Self::Current,
            crate::ControlMode::Pd => Self::Pd,
            crate::ControlMode::Pp => Self::Pp,
            crate::ControlMode::Pv => Self::Pv,
            crate::ControlMode::Pt => Self::Pt,
            crate::ControlMode::Hm => Self::Hm,
            crate::ControlMode::Csp => Self::Csp,
            crate::ControlMode::If => Self::If,
            crate::ControlMode::Vf => Self::Vf,
            crate::ControlMode::Asc => Self::Asc,
        }
    }
    pub fn runtime_mode(self) -> Option<crate::ControlMode> {
        crate::ControlMode::ALL
            .iter()
            .copied()
            .find(|m| Self::from_runtime(*m) == self)
    }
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
    let options = if matches!(kind, Kind::AbdFoc | Kind::FsaNeo) {
        crate::ControlMode::ALL
            .iter()
            .copied()
            .map(|mode| Control {
                mode: ControlMode::from_runtime(mode),
                label: mode.label(),
                unit: if mode.effort_target() {
                    "A / N·m(由标定表决定)"
                } else {
                    mode.target_unit(Default::default())
                },
                code: mode.code(),
                index: if kind == Kind::FsaNeo {
                    [0x2010, 0x2014, 0x2018][mode.target_slot()]
                } else {
                    0x2102 + mode.target_slot() as u16
                },
                bits: if kind == Kind::FsaNeo && mode.target_slot() != 0 {
                    16
                } else {
                    32
                },
                data_type: if kind == Kind::FsaNeo && mode.target_slot() != 0 {
                    DataType::Real16
                } else {
                    DataType::Real32
                },
                scale: if mode.speed_target() {
                    std::f64::consts::TAU / 60.0
                } else {
                    1.0
                },
            })
            .collect::<Vec<_>>()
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
    reset_started: Option<Instant>,
    commissioning: Option<crate::CommissioningAction>,
    cancel_calibration: bool,
    sequence: u32,
    control: Option<Control>,
    mode_deadline: Option<Instant>,
    runtime_managed: bool,
    sensorless: bool,
    was_enabled: bool,
    motion_trigger: crate::control_modes::SetpointTrigger,
    motion_target: f64,
    session: u32,
    firmware: Option<Firmware>,
    commissioning_started: bool,
    commissioning_until: Option<Instant>,
    review_op: Option<crate::CalibrationReviewOp>,
    review_until: Option<Instant>,
}
impl Profile {
    pub fn runtime_sensorless(&mut self, enabled: bool, inputs: &[u8]) -> Result<(), String> {
        if enabled
            && !crate::CommissioningCapabilities::from_word(self.capabilities(inputs))
                .supports_sensorless()
        {
            return Err("当前固件未配置无感运行".into());
        }
        if self.enable
            || self.statusword(inputs)? & 0x6f == 0x27
            || self.valid_flags(inputs)? & 16 != 0
        {
            return Err("请先失能并结束校准".into());
        }
        self.sensorless = enabled;
        Ok(())
    }
    pub fn runtime_sound(
        &mut self,
        tone: Option<crate::sound::Tone>,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if self.kind != Kind::AbdFoc
            || !crate::CommissioningCapabilities::from_word(self.capabilities(inputs))
                .supports_sound()
        {
            return Err("当前 EtherCAT 通信固件不支持 MIDI 播放".into());
        }
        if tone.is_some()
            && (!self.runtime_managed || !self.enable || self.statusword(inputs)? & 0x6f != 0x27)
        {
            return Err("执行器未使能".into());
        }
        let mut values = [0.0; 15];
        if let Some(tone) = tone {
            tone.write_values(&mut values)?;
        }
        let mut prepared = outputs.to_vec();
        for (index, value) in values.iter().enumerate().skip(10).take(5) {
            let mut entry = field(&self.rx, 0x2102 + index as u16, 32)
                .ok_or("设备缺少MIDI PDO 对象")?
                .clone();
            entry.data_type = DataType::Real32;
            entry.write(&mut prepared, &value.to_string())?;
        }
        outputs.copy_from_slice(&prepared);
        Ok(())
    }
    fn original(&self, inputs: &[u8]) -> bool {
        self.kind == Kind::FsaNeo && neofsa::firmware(&self.tx, inputs) == Firmware::Original
    }

    fn bind_firmware(&mut self, inputs: &[u8]) -> Result<(), String> {
        if self.kind != Kind::FsaNeo {
            return Ok(());
        }
        let current = neofsa::firmware(&self.tx, inputs);
        if self.firmware.is_some_and(|previous| previous != current) {
            return Err("固件协议发生变化, 请重新连接".into());
        }
        self.firmware = Some(current);
        Ok(())
    }

    fn statusword(&self, inputs: &[u8]) -> Result<u32, String> {
        let raw = read(&self.tx, 0x6041, 16, inputs)?;
        Ok(if self.original(inputs) {
            u32::from(neofsa::statusword(raw as u16))
        } else {
            raw
        })
    }

    fn mode_confirmed(&self, control: Control, inputs: &[u8]) -> Result<bool, String> {
        Ok(read(&self.tx, 0x6061, 8, inputs)? as u8 as i8 == control.code)
    }

    fn available_controls(&self, inputs: &[u8]) -> Vec<Control> {
        let mut available = controls(self.kind, &self.rx, &self.tx);
        if self.original(inputs) {
            let modes = crate::ControlModes::from_word(neofsa::capabilities());
            available.retain(|control| {
                control
                    .mode
                    .runtime_mode()
                    .is_some_and(|mode| modes.supports(mode))
            });
            for control in &mut available {
                if matches!(control.mode, ControlMode::Current | ControlMode::Pt) {
                    control.index = 0x201a;
                    control.unit = "N·m";
                }
            }
        }
        available
    }

    fn shared_commit(&self, inputs: &[u8], outputs: &mut [u8]) -> Result<(), String> {
        if self.kind == Kind::FsaNeo && neofsa::firmware(&self.tx, inputs) == Firmware::SharedV2 {
            let crc = neofsa::output_checksum(&self.rx, outputs)?;
            write(&self.rx, 0x607a, 32, outputs, crc)?;
        }
        Ok(())
    }

    fn managed_profile(&self) -> bool {
        matches!(self.kind, Kind::AbdFoc | Kind::FsaNeo)
    }

    fn valid_flags(&self, inputs: &[u8]) -> Result<u32, String> {
        if self.kind == Kind::FsaNeo {
            if self.original(inputs) {
                return Ok(
                    if self.commissioning == Some(crate::CommissioningAction::OriginalEncoder)
                        && self.statusword(inputs)? & 0x6f == 0x27
                    {
                        16
                    } else {
                        0
                    },
                );
            }
            Ok(read(&self.tx, 0x2038, 32, inputs)? & 255)
        } else {
            read(&self.tx, 0x2200, 8, inputs)
        }
    }

    fn capabilities(&self, inputs: &[u8]) -> u32 {
        if self.kind == Kind::FsaNeo {
            if self.original(inputs) {
                return neofsa::capabilities();
            }
            if self.valid_flags(inputs).is_ok() {
                read(&self.tx, 0x203c, 32, inputs).unwrap_or(0)
            } else {
                0
            }
        } else if read(&self.tx, 0x2300, 32, inputs).ok() == Some(0x31444d43) {
            read(&self.tx, 0x2309, 32, inputs).unwrap_or(0)
        } else {
            0
        }
    }
    pub(super) fn require_manual(&self) -> Result<(), String> {
        if self.runtime_managed {
            Err("运行控制已接管, 请使用控制面板".into())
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
        self.bind_firmware(inputs)?;
        if !self.managed_profile() {
            return Err("此设备尚未配置 rpm / A 控制换算, 请使用设备设置中的 PDO 控制".into());
        }
        if self.enable
            || self.statusword(inputs)? & 0x6f == 0x27
            || self.valid_flags(inputs)? & 16 != 0
        {
            return Err("请先失能并结束校准, 再切换模式".into());
        }
        let control = self
            .available_controls(inputs)
            .into_iter()
            .find(|c| c.mode == mode)
            .ok_or("设备不支持此控制模式")?;
        if self.kind == Kind::FsaNeo
            && !crate::ControlModes::from_word(self.capabilities(inputs))
                .supports(mode.runtime_mode().ok_or("控制模式无效")?)
        {
            return Err("CM7 配置未启用此控制模式".into());
        }
        let mut prepared = outputs.to_vec();
        if self.kind == Kind::FsaNeo {
            for index in [0x2016, 0x2018, 0x201a, 0x201c, 0x201e] {
                write(&self.rx, index, 16, &mut prepared, 0)?;
            }
        }
        for c in self.available_controls(inputs) {
            self.write_target(c, 0.0, &mut prepared)?;
        }
        let mut entry = field(&self.rx, 0x6060, 8).ok_or("缺少模式对象")?.clone();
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

    pub(super) fn runtime_output_with_feedforward(
        &mut self,
        settings: crate::RuntimeSettings,
        enabled: bool,
        target: f64,
        feedforward: crate::MotionFeedforward,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        feedforward.validate(settings.mode)?;
        if !target.is_finite() || target.abs() > f32::MAX as f64 {
            return Err("目标值必须是可表示的有限数值".into());
        }
        if !enabled && target == 0.0 {
            self.action(Action::Disable, inputs)?;
            for control in self.available_controls(inputs) {
                self.write_target(control, 0.0, outputs)?;
            }
            write(&self.rx, 0x6040, 16, outputs, 0)?;
            return Ok(());
        }
        let control = self.control.ok_or("请先确认控制模式")?;
        let expected = ControlMode::from_runtime(settings.mode);
        if !self.managed_profile()
            || control.mode != expected
            || !self.mode_confirmed(control, inputs)?
        {
            return Err("设备未确认控制模式, 指令未发送".into());
        }
        if enabled && !self.original(inputs) && self.valid_flags(inputs)? & 24 != 8 {
            return Err("请先完成校准".into());
        }
        let mut prepared = outputs.to_vec();
        for channel in self.available_controls(inputs) {
            self.write_target(channel, 0.0, &mut prepared)?;
        }
        self.write_target(control, target, &mut prepared)?;
        let native_fields =
            self.kind == Kind::FsaNeo && neofsa::firmware(&self.tx, inputs) != Firmware::SharedV1;
        if native_fields {
            let set_half = |data: &mut [u8], index, value: f64| -> Result<(), String> {
                let mut entry = field(&self.rx, index, 16).ok_or("缺少前馈对象")?.clone();
                entry.data_type = DataType::Real16;
                entry.write(data, &value.to_string())
            };
            set_half(
                &mut prepared,
                0x201c,
                feedforward.velocity_rpm * std::f64::consts::TAU / 60.0,
            )?;
            let torque = self.capabilities(inputs) & crate::ControlModes::TORQUE_UNITS_BIT != 0;
            set_half(
                &mut prepared,
                0x2016,
                if torque { feedforward.effort } else { 0.0 },
            )?;
            set_half(
                &mut prepared,
                0x201e,
                if torque { 0.0 } else { feedforward.effort },
            )?;
        }
        for (mode, value, used) in [
            (
                ControlMode::Velocity,
                feedforward.velocity_rpm,
                matches!(
                    settings.mode,
                    crate::ControlMode::Pp | crate::ControlMode::Csp | crate::ControlMode::Pd
                ),
            ),
            (
                ControlMode::Current,
                feedforward.effort,
                matches!(
                    settings.mode,
                    crate::ControlMode::Pp
                        | crate::ControlMode::Csp
                        | crate::ControlMode::Pd
                        | crate::ControlMode::Speed
                        | crate::ControlMode::Pv
                ),
            ),
        ] {
            if used && !native_fields {
                let channel = self
                    .available_controls(inputs)
                    .into_iter()
                    .find(|c| c.mode == mode);
                if let Some(channel) = channel {
                    self.write_target(channel, value, &mut prepared)?;
                } else if value != 0.0 {
                    return Err("设备未提供所需的前馈通道".into());
                }
            }
        }
        self.motion_target = target;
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
            && matches!(device.identity.revision, Some(6..=11))
            && field(&rx, 0x2101, 32).is_some()
            && field(&rx, 0x2100, 8).is_some()
            && field(&tx, 0x2200, 8).is_some();
        Self {
            kind: if control && abd {
                Kind::AbdFoc
            } else if control
                && device.identity.vendor == 0x46494946
                && device.identity.product == 0x41434341
                && field(&rx, 0x2014, 16).is_some()
                && field(&rx, 0x2080, 8).is_some()
                && field(&tx, 0x2040, 32).is_some()
            {
                Kind::FsaNeo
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
            reset_started: None,
            commissioning: None,
            cancel_calibration: false,
            sequence: 0,
            control: None,
            mode_deadline: None,
            runtime_managed: false,
            sensorless: false,
            was_enabled: false,
            motion_trigger: Default::default(),
            motion_target: 0.0,
            session: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(1, |time| time.subsec_nanos() | 1),
            firmware: None,
            commissioning_started: false,
            commissioning_until: None,
            review_op: None,
            review_until: None,
        }
    }
    pub fn initialize(&self, outputs: &mut [u8]) -> Result<(), String> {
        if self.managed_profile() {
            let mut mode = field(&self.rx, 0x6060, 8)
                .ok_or("ABD-FOC 缺少模式对象")?
                .clone();
            mode.data_type = DataType::Signed;
            mode.write(outputs, "10")?;
        }
        Ok(())
    }
    pub fn manual(&mut self) {
        self.runtime_managed = false;
        self.was_enabled = false;
        self.automatic = false;
        self.enable = false;
        self.commissioning = None;
        self.review_op = None;
        self.review_until = None;
        self.cancel_calibration = false;
        self.reset = false;
        self.reset_started = None;
        self.control = None;
        self.mode_deadline = None;
    }
    pub fn enable_control(
        &mut self,
        mode: ControlMode,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if self.statusword(inputs)? & 0x6f == 0x27 {
            return Err("请先失能再切换模式".into());
        }
        let control = self
            .available_controls(inputs)
            .into_iter()
            .find(|c| c.mode == mode)
            .ok_or("当前 PDO 未映射此控制模式所需对象")?;
        let mut prepared = outputs.to_vec();
        self.write_target(control, 0.0, &mut prepared)?;
        let mut entry = field(&self.rx, 0x6060, 8)
            .ok_or("缺少运行模式对象")?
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
            return Err("目标值必须是有限数值".into());
        }
        if control.data_type == DataType::Signed && value.fract() != 0.0 {
            return Err("此模式的目标值必须为整数".into());
        }
        let mut entry = field(&self.rx, control.index, control.bits)
            .ok_or("缺少目标值对象")?
            .clone();
        entry.data_type = control.data_type;
        entry.write(outputs, &value.to_string())?;
        if self.kind == Kind::FsaNeo && control.index == 0x2018 && control.code != -10 {
            entry = field(&self.rx, 0x201a, 16)
                .ok_or("缺少力矩目标对象")?
                .clone();
            entry.data_type = DataType::Real16;
            entry.write(outputs, &value.to_string())?;
        }
        Ok(())
    }
    pub fn set_target(
        &mut self,
        value: f64,
        inputs: &[u8],
        outputs: &mut [u8],
    ) -> Result<(), String> {
        if !self.enable || self.statusword(inputs)? & 0x6f != 0x27 {
            return Err("请先启用输出".into());
        }
        let control = self.control.ok_or("请先在控制区选择模式并启用输出")?;
        if !self.mode_confirmed(control, inputs)? {
            return Err("设备未确认运行模式, 目标值未发送".into());
        }
        self.motion_target = value;
        self.write_target(control, value, outputs)
    }
    pub fn action(&mut self, action: Action, inputs: &[u8]) -> Result<(), String> {
        self.bind_firmware(inputs)?;
        if self.kind == Kind::Generic {
            return Err("设备未映射 CiA402 控制字和状态字".into());
        }
        match action {
            Action::Enable => {
                if self.managed_profile()
                    && !self.original(inputs)
                    && self.valid_flags(inputs)? & 8 == 0
                {
                    return Err("请先完成校准".into());
                }
                if self.statusword(inputs)? & 0x6f == 8 {
                    return Err("请先清除设备故障".into());
                }
                self.enable = true;
            }
            Action::Disable => {
                self.motion_target = 0.0;
                self.motion_trigger = Default::default();
                self.was_enabled = false;
                self.enable = false;
                self.commissioning = None;
                self.review_op = None;
                self.review_until = None;
                self.cancel_calibration = self.managed_profile();
                self.mode_deadline = None;
            }
            Action::ResetFault => {
                self.enable = false;
                self.reset = true;
                self.reset_started = None;
                self.commissioning = None;
                self.review_op = None;
                self.review_until = None;
                self.cancel_calibration = false;
            }
            Action::Commission(action) => {
                if action == crate::CommissioningAction::OriginalEncoder && !self.original(inputs) {
                    return Err("请使用当前固件提供的独立校准操作".into());
                }
                if !self.managed_profile() {
                    return Err("校准方式由设备厂商定义, 请使用对应对象".into());
                }
                let capabilities =
                    crate::CommissioningCapabilities::from_word(self.capabilities(inputs));
                if !capabilities.supports(action) {
                    return Err(format!("当前固件未启用{}", action.label()));
                }
                if self.enable
                    || self.statusword(inputs)? & 0x6f == 0x27
                    || self.valid_flags(inputs)? & 16 != 0
                {
                    return Err("请先失能并结束当前校准".into());
                }
                self.enable = false;
                self.review_op = None;
                self.review_until = None;
                self.commissioning = Some(action);
                self.commissioning_started = false;
                self.commissioning_until = (self.original(inputs) && !action.is_calibration())
                    .then(|| Instant::now() + Duration::from_millis(100));
                self.cancel_calibration = false;
            }
            Action::CalibrationReview(op) => {
                if !self.managed_profile()
                    || self.original(inputs)
                    || (self.kind == Kind::FsaNeo
                        && neofsa::firmware(&self.tx, inputs) == Firmware::SharedV1)
                {
                    return if op == crate::CalibrationReviewOp::Hold {
                        Ok(())
                    } else {
                        Err("当前固件不支持校准暂存写入/废弃".into())
                    };
                }
                if self.enable
                    || self.statusword(inputs)? & 0x6f == 0x27
                    || self.valid_flags(inputs)? & 16 != 0
                {
                    return Err("请先失能并结束当前校准".into());
                }
                self.review_op = Some(op);
                self.review_until = Some(Instant::now() + Duration::from_millis(60));
            }
        }
        self.automatic = true;
        Ok(())
    }
    pub fn update(&mut self, inputs: &[u8], outputs: &mut [u8]) -> Result<(), String> {
        if self.firmware.is_some() {
            self.bind_firmware(inputs)?;
        }
        if self.kind == Kind::FsaNeo && !self.original(inputs) {
            self.sequence = self.sequence.wrapping_add(1).max(1);
            if neofsa::firmware(&self.tx, inputs) == Firmware::SharedV1 {
                write(&self.rx, 0x607a, 32, outputs, self.session)?;
            }
            write(&self.rx, 0x60ff, 32, outputs, self.sequence)?;
            write(&self.rx, 0x2080, 8, outputs, 0)?;
        }
        if self.kind == Kind::AbdFoc {
            self.sequence = self.sequence.wrapping_add(1);
            if self.sequence == 0 {
                self.sequence = 1;
            }
            write(&self.rx, 0x2101, 32, outputs, self.sequence)?;
        }
        if !self.automatic || self.kind == Kind::Generic {
            return self.shared_commit(inputs, outputs);
        }
        let status = self.statusword(inputs)? as u16;
        let state = status & 0x6f;
        if self.runtime_managed && self.enable && self.was_enabled && state != 0x27 {
            self.enable = false;
            for control in self.available_controls(inputs) {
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
            mode_ready = self.mode_confirmed(control, inputs)?;
            if mode_ready {
                self.mode_deadline = None;
            } else if self
                .mode_deadline
                .is_none_or(|deadline| Instant::now() >= deadline)
            {
                self.enable = false;
                return Err("设备未确认控制模式, 通信已停止. 请核对设备支持的模式".into());
            }
        }
        let mut word = if self.reset {
            let elapsed = self
                .reset_started
                .get_or_insert_with(Instant::now)
                .elapsed();
            if elapsed < Duration::from_millis(20) {
                0
            } else if elapsed < Duration::from_millis(80)
                || (elapsed < Duration::from_millis(200) && matches!(state, 8 | 15))
            {
                0x80
            } else {
                self.reset = false;
                self.reset_started = None;
                0
            }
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
        if self.managed_profile()
            && let Some(control) = self.control
        {
            let mode = control.mode.runtime_mode().ok_or("控制模式无效")?;
            let echo = if self.original(inputs) {
                Some((
                    read(&self.tx, 0x6061, 8, inputs)? as u8 as i8,
                    read(&self.rx, 0x6040, 16, outputs)? as u16,
                    status,
                ))
            } else if self.kind == Kind::FsaNeo {
                read(&self.tx, 0x2034, 32, inputs)
                    .ok()
                    .map(|echo| ((echo >> 16) as u8 as i8, echo as u16, status))
            } else {
                read(&self.tx, 0x2306, 16, inputs)
                    .ok()
                    .zip(read(&self.tx, 0x2307, 8, inputs).ok())
                    .map(|(w, m)| (m as u8 as i8, w as u16, status))
            };
            let (bits, target) =
                self.motion_trigger
                    .apply(mode, word == 15, self.motion_target, echo);
            word |= u32::from(bits);
            if matches!(mode, crate::ControlMode::Pp | crate::ControlMode::Hm) {
                self.write_target(control, target, outputs)?;
            }
        }
        if self.sensorless {
            word |= 0x0800;
        }
        write(&self.rx, 0x6040, 16, outputs, word)?;
        if self.kind == Kind::FsaNeo {
            let firmware = neofsa::firmware(&self.tx, inputs);
            if firmware == Firmware::SharedV1 {
                let action = if self.cancel_calibration {
                    3
                } else {
                    match self.commissioning {
                        Some(crate::CommissioningAction::ElectricalZero) => 1,
                        Some(crate::CommissioningAction::LoadTorqueZero) => 2,
                        Some(crate::CommissioningAction::OutputZero) => 4,
                        Some(crate::CommissioningAction::EncoderMotor) => 5,
                        Some(crate::CommissioningAction::EncoderOutput) => 6,
                        Some(
                            crate::CommissioningAction::Gongwang
                            | crate::CommissioningAction::Jingang,
                        ) => 7,
                        _ => 0,
                    }
                };
                write(
                    &self.rx,
                    0x2080,
                    8,
                    outputs,
                    ((self.sequence & 31) << 3) | action,
                )?;
                self.commissioning = None;
            } else {
                if self
                    .commissioning
                    .is_some_and(|action| action.requires_completion())
                {
                    let active = self.valid_flags(inputs)? & 16 != 0;
                    if self.commissioning_started && !active {
                        self.commissioning = None;
                    }
                    self.commissioning_started |= active;
                }
                let action = match self.commissioning {
                    Some(action) if firmware == Firmware::Original => {
                        neofsa::original_command(action).ok_or("原版固件不支持此校准指令")?
                    }
                    Some(action) => neofsa::command(action),
                    None => self
                        .review_op
                        .filter(|_| firmware == Firmware::SharedV2)
                        .map_or(0, crate::CalibrationReviewOp::neo_special),
                };
                write(&self.rx, 0x2080, 8, outputs, u32::from(action))?;
                if self.commissioning.is_none()
                    && self
                        .review_until
                        .is_some_and(|until| Instant::now() >= until)
                {
                    self.review_op = None;
                    self.review_until = None;
                }
                if self.commissioning.is_some_and(|action| {
                    if firmware == Firmware::SharedV2 {
                        !action.requires_completion()
                    } else {
                        !action.is_calibration()
                    }
                }) && self
                    .commissioning_until
                    .is_none_or(|until| Instant::now() >= until)
                {
                    self.commissioning = None;
                }
            }
            self.cancel_calibration = false;
        }
        if self.kind == Kind::AbdFoc {
            let flag = if self.commissioning.is_some() || self.cancel_calibration {
                self.commissioning
                    .map_or(0, |action| u32::from(action.request_flag()))
                    | (u32::from(self.cancel_calibration) << 1)
            } else if let Some(op) = self.review_op.take() {
                self.review_until = None;
                u32::from(op.request_flag())
            } else {
                0
            };
            write(&self.rx, 0x2100, 8, outputs, flag)?;
            self.commissioning = None;
            self.cancel_calibration = false;
        }
        self.shared_commit(inputs, outputs)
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
        .ok_or("设备缺少所需 PDO 对象")?
        .clone();
    entry.data_type = DataType::Unsigned;
    entry.read(data)?.parse().map_err(|_| "PDO 数值无效".into())
}
fn write(
    layout: &Layout,
    index: u16,
    bits: usize,
    data: &mut [u8],
    value: u32,
) -> Result<(), String> {
    let mut entry = field(layout, index, bits)
        .ok_or("设备缺少所需 PDO 对象")?
        .clone();
    entry.data_type = DataType::Unsigned;
    entry.write(data, &value.to_string())
}
