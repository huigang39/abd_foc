use super::{
    profile::{Action, ControlMode as WireMode, Kind},
    session::{Command, Controller, Snapshot},
};
use crate::{ControlMode, DevicePort, DeviceReport, RuntimeSettings, Sample};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

pub enum Request {
    Sound(Option<crate::sound::Tone>),
    Sensorless(bool),
    Restart,
    Mode(WireMode),
    Output {
        settings: RuntimeSettings,
        enabled: bool,
        target: f64,
        feedforward: crate::MotionFeedforward,
    },
    Action(Action),
}

pub struct EthercatDevice {
    diagnostics: crate::driver_diagnostics::DriverDiagnostics,
    diagnostics_timestamp: Option<u32>,
    controller: Arc<Controller>,
    settings: RuntimeSettings,
    feedforward: crate::MotionFeedforward,
    sound_sequence: u32,
    sensorless: bool,
    latest: Snapshot,
    error: Option<String>,
    attached: bool,
    after_cycle: u64,
    restart_plan: Option<Arc<super::session::ConnectionPlan>>,
}

fn wire_mode(mode: ControlMode) -> WireMode {
    WireMode::from_runtime(mode)
}

pub fn report(snapshot: &Snapshot) -> DeviceReport {
    let read = |index| {
        snapshot
            .tx
            .entries
            .iter()
            .find(|e| e.index == index && e.subindex == 0)
            .and_then(|e| e.read(&snapshot.inputs).ok())
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0)
    };
    let neo = snapshot.profile == Kind::FsaNeo
        && matches!(
            read(0x2040) as u32,
            super::neofsa::SHARED_V1 | super::neofsa::SHARED_V2
        );
    if snapshot.profile == Kind::FsaNeo && !neo {
        let raw = read(0x6041) as u16;
        let special = super::neofsa::word(&snapshot.rx, &snapshot.outputs, 0x2080).unwrap_or(0);
        let statusword = super::neofsa::statusword(raw);
        let mut valid = 0;
        if snapshot.telemetry.position_rad.is_some_and(f64::is_finite) {
            valid |= 3;
        }
        if snapshot.telemetry.load_torque_nm.is_some() {
            valid |= 4;
        }
        if snapshot.telemetry.inverter_temperature_c.is_some() {
            valid |= 32;
        }
        if snapshot.telemetry.motor_temperature_c.is_some() {
            valid |= 64;
        }
        if snapshot.telemetry.electromagnetic_torque_nm.is_some() {
            valid |= 128;
        }
        return DeviceReport {
            commissioning: crate::CommissioningCapabilities::from_word(
                super::neofsa::capabilities(),
            ),
            control_modes: crate::ControlModes::from_word(super::neofsa::capabilities()),
            faults: super::neofsa::faults(
                raw,
                [
                    read(0x2030) as u32,
                    read(0x2034) as u32,
                    read(0x2038) as u32,
                    read(0x203c) as u32,
                ],
            ),
            statusword,
            mode: read(0x6061) as i8,
            valid,
            calibrating: special == 3 && statusword & 0x6f == 0x27,
            calibrated: read(0x2038) & (1 << 4) == 0,
            calibration_progress: 0.0,
            calibration_error: 0,
        };
    }
    let packed = read(0x2038) as u32;
    let valid = if neo {
        packed as u8
    } else {
        read(0x2200) as u8
    };
    let calibration = if neo {
        ((packed >> 8) & 0xffff) | (packed & 0xff000000)
    } else {
        read(0x220e) as u32
    };
    let capabilities = if neo {
        read(0x203c) as u32
    } else if read(0x2300) == 0x31444d43 {
        read(0x2309) as u32
    } else {
        0
    };
    DeviceReport {
        commissioning: crate::CommissioningCapabilities::from_word(capabilities),
        control_modes: crate::ControlModes::from_word(capabilities),
        faults: read(if neo { 0x2030 } else { 0x2201 }) as u32,
        statusword: read(0x6041) as u16,
        mode: read(0x6061) as i8,
        valid,
        calibrating: valid & 16 != 0,
        calibrated: valid & 8 != 0,
        calibration_progress: (calibration & 0xffff).min(1000) as f32 / 1000.0,
        calibration_error: (calibration >> 24) as u8,
    }
}

impl EthercatDevice {
    fn original_firmware(&self) -> bool {
        self.latest.profile == Kind::FsaNeo
            && super::neofsa::firmware(&self.latest.tx, &self.latest.inputs)
                == super::neofsa::Firmware::Original
    }
    pub fn new(controller: Arc<Controller>) -> Self {
        Self {
            diagnostics: crate::driver_diagnostics::DriverDiagnostics::default(),
            diagnostics_timestamp: None,
            controller,
            settings: RuntimeSettings::default(),
            feedforward: Default::default(),
            sound_sequence: 0,
            sensorless: false,
            latest: Snapshot::default(),
            error: None,
            attached: false,
            after_cycle: 0,
            restart_plan: None,
        }
    }

    fn send(&mut self, request: Request) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.controller.snapshot().busy {
            if Instant::now() >= deadline {
                return Err("EtherCAT 操作等待超时".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.controller.send(Command::Runtime(request, tx))?;
        self.after_cycle = rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "EtherCAT 控制未应答".to_owned())??;
        Ok(())
    }

    fn wait_command(&self, command: Command) -> Result<Snapshot, String> {
        self.controller.send(command)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let snapshot = self.controller.snapshot();
            if !snapshot.busy {
                return if snapshot.error {
                    Err(snapshot.message)
                } else {
                    Ok(snapshot)
                };
            }
            if Instant::now() >= deadline {
                return Err("等待 EtherCAT 恢复通信超时".into());
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn resume_after_restart(&mut self) -> Result<(), String> {
        let Some(plan) = self.restart_plan.clone() else {
            return Ok(());
        };
        let snapshot = self.wait_command(Command::Scan(plan.interface.clone()))?;
        if !snapshot
            .slaves
            .iter()
            .any(|slave| slave.same_device(&plan.expected))
        {
            return Err("重新扫描的从站与重启前不一致".into());
        }
        self.wait_command(Command::Start {
            slave: plan.expected.position,
            description: plan.description.clone(),
            cycle_us: plan.cycle_us,
            dc: plan.dc,
        })?;
        Ok(())
    }

    fn confirm_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        self.send(Request::Mode(wire_mode(mode)))?;
        let expected = mode.code();
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            self.latest = self.controller.snapshot();
            if !self.latest.running {
                return Err("EtherCAT 通信已停止".into());
            }
            if self.latest.cycles > self.after_cycle && report(&self.latest).mode == expected {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("设备未确认控制模式, 请检查固件支持的模式".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl DevicePort for EthercatDevice {
    fn sensorless_supported(&self) -> bool {
        self.attached && report(&self.latest).commissioning.supports_sensorless()
    }
    fn sensorless(&self) -> bool {
        self.attached && self.sensorless
    }
    fn set_sensorless(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && !self.sensorless_supported() {
            return Err("当前固件未配置无感运行".into());
        }
        self.send(Request::Sensorless(enabled))?;
        self.sensorless = enabled;
        Ok(())
    }
    fn sound_synthesis_supported(&self) -> bool {
        self.sound_supported()
            && report(&self.latest)
                .commissioning
                .supports_sound_synthesis()
    }
    fn sound_options_supported(&self) -> bool {
        self.sound_supported() && report(&self.latest).commissioning.supports_sound_options()
    }
    fn sound_supported(&self) -> bool {
        self.attached
            && self.latest.profile == Kind::AbdFoc
            && report(&self.latest).commissioning.supports_sound()
    }
    fn set_sound(&mut self, tone: Option<crate::sound::Tone>) -> Result<(), String> {
        if !self.sound_supported() {
            return if tone.is_none() {
                Ok(())
            } else {
                Err("当前 EtherCAT 通信固件不支持 MIDI 播放".into())
            };
        }
        let tone = if let Some(mut tone) = tone {
            if tone.injection.code() != 0 && !self.sound_options_supported() {
                return Err("当前固件仅支持 d 轴正弦注入".into());
            }
            if (tone.polyphonic || tone.synthesis.is_some()) && !self.sound_synthesis_supported() {
                return Err("当前固件不支持多声部合成".into());
            }
            tone.validate()?;
            self.sound_sequence = self.sound_sequence % 16_777_215 + 1;
            tone.sequence = self.sound_sequence;
            Some(tone)
        } else {
            None
        };
        self.send(Request::Sound(tone))
    }
    fn calibration_status_supported(&self) -> bool {
        !self.original_firmware()
    }
    fn driver_diagnostics(&self) -> crate::driver_diagnostics::DriverDiagnostics {
        self.diagnostics.clone()
    }
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.diagnostics = crate::driver_diagnostics::DriverDiagnostics::default();
        self.diagnostics_timestamp = None;
        if !self.controller.snapshot().running {
            self.resume_after_restart()?;
        }
        self.latest = self.controller.snapshot();
        if !self.latest.running {
            return Err("请先在连接设置中选择从站并启动通信".into());
        }
        if !matches!(self.latest.profile, Kind::AbdFoc | Kind::FsaNeo) {
            return Err("此设备尚未配置 rpm / A 控制换算, 请使用 PDO 控制".into());
        }
        self.settings = *settings;
        let modes = report(&self.latest).control_modes;
        if !modes.supports(self.settings.mode)
            && let Some(mode) = modes.modes().next()
        {
            self.settings.mode = mode;
        }
        self.error = None;
        self.attached = true;
        if let Err(error) = self.confirm_mode(self.settings.mode) {
            self.disconnect();
            return Err(error);
        }
        self.restart_plan = None;
        Ok(())
    }
    fn session_identity(&self) -> Option<crate::session_share::SessionIdentity> {
        let snap = self.controller.snapshot();
        let plan = snap.reconnect.as_ref().or(self.restart_plan.as_ref())?;
        Some(crate::session_share::SessionIdentity::ethercat(
            &plan.interface,
            snap.selected.max(1),
            plan.cycle_us,
        ))
    }
    fn read_sdo(&self, slave: u16, index: u16, sub: u8) -> Result<Vec<u8>, String> {
        self.controller.shared_sdo_read(slave, index, sub)
    }
    fn write_sdo(&self, slave: u16, index: u16, sub: u8, bytes: &[u8]) -> Result<(), String> {
        self.controller.shared_sdo_write(slave, index, sub, bytes)
    }

    fn disconnect(&mut self) {
        if self.attached {
            if self.controller.snapshot().running {
                let _ = self.send(Request::Output {
                    settings: self.settings,
                    enabled: false,
                    target: 0.0,
                    feedforward: Default::default(),
                });
            }
            let deadline = Instant::now() + Duration::from_secs(2);
            while self.controller.snapshot().busy && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(2));
            }
            let _ = self.controller.send(Command::Disconnect);
        }
        self.attached = false;
    }
    fn reset_target(&mut self) -> Result<(), String> {
        if !self.attached || !self.controller.snapshot().running {
            return Err("请先连接设备".into());
        }
        if self.controller.snapshot().profile != Kind::AbdFoc {
            return Err("当前通信固件未提供重启指令, 可使用 J-Link 复位".into());
        }
        self.send(Request::Output {
            settings: self.settings,
            enabled: false,
            target: 0.0,
            feedforward: Default::default(),
        })?;
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            self.latest = self.controller.snapshot();
            if !self.latest.running {
                return Err("EtherCAT 通信已停止, 未发送重启指令".into());
            }
            let report = report(&self.latest);
            if self.latest.cycles > self.after_cycle
                && !report.calibrating
                && matches!(report.statusword & 0x6f, 0x40 | 0x21 | 0x23 | 8)
            {
                break;
            }
            if Instant::now() >= deadline {
                return Err("设备未确认关闭功率输出, 已取消重启".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
        let plan = self.controller.snapshot().reconnect;
        self.send(Request::Restart)?;
        self.restart_plan = plan;
        Ok(())
    }
    fn set_feedforward(
        &mut self,
        mode: ControlMode,
        value: crate::MotionFeedforward,
    ) -> Result<(), String> {
        value.validate(mode)?;
        self.feedforward = value;
        Ok(())
    }

    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        if !enabled {
            self.feedforward = Default::default();
        }
        if !self.attached {
            return;
        }
        let settings = RuntimeSettings { mode };
        if let Err(error) = self.send(Request::Output {
            settings,
            enabled,
            target,
            feedforward: self.feedforward,
        }) {
            self.error = Some(error);
        }
    }
    fn poll(&mut self, _: f64) -> Option<Sample> {
        self.latest = self.controller.snapshot();
        let deadline = Instant::now() + Duration::from_millis(200);
        while self.latest.running && self.latest.cycles <= self.after_cycle {
            if Instant::now() >= deadline {
                self.error = Some("EtherCAT 反馈等待超时".into());
                break;
            }
            thread::sleep(Duration::from_millis(2));
            self.latest = self.controller.snapshot();
        }
        if !self.latest.running {
            self.error = Some(if self.latest.error {
                self.latest.message.clone()
            } else {
                "EtherCAT 通信已停止".into()
            });
        }
        let mut bytes = Vec::with_capacity(148);
        for index in 0x2400..0x2425 {
            let value = self
                .latest
                .tx
                .entries
                .iter()
                .find(|e| e.index == index && e.subindex == 0)
                .and_then(|e| e.read(&self.latest.inputs).ok())
                .and_then(|v| v.parse::<u32>().ok());
            if let Some(word) = value {
                bytes.extend_from_slice(&word.to_le_bytes());
            } else {
                break;
            }
        }
        if matches!(bytes.len(), 80 | 116 | 132 | 144 | 148) {
            let timestamp = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
            if self.diagnostics_timestamp != Some(timestamp) {
                match crate::driver_diagnostics::DriverDiagnostics::decode(0, &bytes) {
                    Ok(data) => {
                        self.diagnostics = data;
                        self.diagnostics_timestamp = Some(timestamp);
                    }
                    Err(error) => self.diagnostics.error = Some(error),
                }
            }
        } else {
            self.diagnostics.error =
                Some("当前固件的 PDO 未提供通信统计, 请更新固件并重新扫描 PDO".into());
        }
        self.error
            .is_none()
            .then_some(self.latest.telemetry.clone())
    }
    fn take_error(&mut self) -> Option<String> {
        self.error.take()
    }
    fn fault_message(&self) -> Option<String> {
        self.original_firmware().then(|| {
            super::neofsa::fault_message([0x2030, 0x2034, 0x2038, 0x203c].map(|index| {
                super::neofsa::word(&self.latest.tx, &self.latest.inputs, index).unwrap_or(0)
            }))
        })
    }
    fn observe(&self) -> Option<DeviceReport> {
        self.attached.then(|| report(&self.latest))
    }
    fn set_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        match self.confirm_mode(mode) {
            Ok(()) => {
                self.settings.mode = mode;
                Ok(())
            }
            Err(error) => {
                let previous = self.settings.mode;
                if self.confirm_mode(previous).is_err() {
                    self.error = Some(error.clone());
                }
                Err(error)
            }
        }
    }
    fn commission(&mut self, action: crate::CommissioningAction) -> Result<(), String> {
        self.send(Request::Action(Action::Commission(action)))
    }
    fn calibration_review(&mut self, op: crate::CalibrationReviewOp) -> Result<(), String> {
        self.send(Request::Action(Action::CalibrationReview(op)))?;
        if op != crate::CalibrationReviewOp::Hold {
            thread::sleep(Duration::from_millis(25));
        }
        Ok(())
    }
    fn reset_fault(&mut self) {
        if let Err(error) = self.send(Request::Action(Action::ResetFault)) {
            self.error = Some(error);
        }
    }
}
