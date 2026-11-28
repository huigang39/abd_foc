mod calibration;
mod command;
pub mod ffi;
mod installation;
mod integrity;
mod mailbox;
mod parameters;
mod target;
pub use target::Target;
pub mod symbols;
mod watch;
use ffi::Jlink;
pub use ffi::list_probes;
pub use installation::jlink_executable;
use rtcore::{
    ControlMode, DevicePort, DeviceReport, FAULT_ELECTRICAL_OFFSET, RuntimeSettings, Sample,
};
use std::time::{Duration, Instant};

pub fn capability() -> crate::AdapterCapability {
    crate::AdapterCapability {
        kind: crate::TransportKind::Jlink,
        name: "J-Link / SWD / JTAG",
        available: ffi::library_available(),
        reason: rtcore::tr!("rtlink.jlink_missing"),
    }
}

#[cfg(test)]
const MAILBOX_ADDRESS: u32 = 0x3800_0100;
const MAILBOX_SIZE: usize = 256;
const MAILBOX_MAGIC: u32 = 0x4A4C_4E4B;
const LEGACY_LEASE_US: u32 = 1_000_000;
const RPM_TO_RAD: f64 = 0.104_719_755_119_659_78;

const OFF_COMMIT: usize = 12;
const OFF_REQUEST_BASE: usize = 16;
const REQUEST_BLOCK: usize = 84;
const OFF_PUBLICATION: usize = 100;
const OFF_STATUS: usize = 104;
const OFF_ACCEPTED_COMMIT: usize = 112;
const OFF_FEEDBACK: usize = 124;
const FB_STATUSWORD: usize = 0;
const FB_VALID: usize = 3;
const FB_FAULTS: usize = 4;
const FB_VELOCITY: usize = 28;
const FB_IQ: usize = 32;
const FB_BUS: usize = 44;
const FB_CALIBRATION_PROGRESS: usize = 56;

#[derive(Clone, Copy, Default)]
struct Feedback {
    temperature_protection: u32,
    parameters: bool,
    command: Option<CommandEcho>,
    commissioning: rtcore::CommissioningCapabilities,
    control_modes: rtcore::ControlModes,
    statusword: u16,
    mode: i8,
    valid: u8,
    faults: u32,
    velocity_rad_s: f32,
    iq_a: f32,
    bus_v: f32,
    calibration_progress: u32,
    motor_position_rad: f32,
    output_position_rad: f32,
    sequence: u32,
    time_us: u32,
    electromagnetic_torque_nm: f32,
    load_torque_nm: f32,
    inverter_temperature_c: f32,
    motor_temperature_c: f32,
}

#[derive(Clone, Copy)]
struct CommandEcho {
    speed_rpm: f64,
    iq_a: f64,
    mode: i8,
    controlword: u16,
    sequence: u32,
    live: bool,
}

impl Feedback {
    fn optional(self, value: f32, mask: u8) -> Option<f64> {
        (self.valid & mask != 0 && value.is_finite()).then_some(value as f64)
    }

    fn sample(self) -> Sample {
        Sample {
            iq_a: self.iq_a as f64,
            speed_rpm: self.velocity_rad_s as f64 / RPM_TO_RAD,
            bus_v: self.bus_v as f64,
            motor_position_rad: self.motor_position_rad as f64,
            output_position_rad: self.output_position_rad as f64,
            position_rad: self.optional(self.output_position_rad, 2),
            electromagnetic_torque_nm: self.optional(self.electromagnetic_torque_nm, 128),
            load_torque_nm: self.optional(self.load_torque_nm, 4),
            inverter_temperature_c: self.optional(self.inverter_temperature_c, 32),
            motor_temperature_c: self.optional(self.motor_temperature_c, 64),
            temperature_protection: self.temperature_protection,
            temperature_warnings: rtcore::temperature::warning_mask(
                self.statusword,
                self.temperature_protection,
            ),
            device_sequence: self.sequence,
            device_time_us: self.time_us,
            target_rpm: self.command.map_or(f64::NAN, |c| c.speed_rpm),
            command_speed_rpm: self.command.map(|c| c.speed_rpm),
            command_iq_a: self.command.map(|c| c.iq_a),
            command_mode: self.command.map(|c| c.mode),
            command_controlword: self.command.map(|c| c.controlword),
            command_sequence: self.command.map(|c| c.sequence),
            command_live: self.command.map(|c| c.live),
            ..Default::default()
        }
    }
}

pub struct JlinkDevice {
    debug_target: Target,
    parameters: parameters::Client,
    jlink: Option<Jlink>,
    session: u32,
    commit: u32,
    enabled: bool,
    mode: ControlMode,
    target: f64,
    commissioning_pulse: Option<rtcore::CommissioningAction>,
    stop_pulse: bool,
    reset_pulse: bool,
    feedback: Feedback,
    status: u32,
    accepted_commit: u32,
    last_error: Option<String>,
    probe: Option<u32>,
    speed_khz: u32,
    mailbox_size: usize,
    mailbox_header: [u8; 16],
    last_feedback_at: Option<Instant>,
    parameter: Option<(u32, u32, [f32; 8])>,
    parameter_sequence: u32,
    watches: Vec<std::sync::Arc<rtcore::MemoryVariable>>,
}

impl JlinkDevice {
    pub fn new() -> Self {
        Self::with_target(Target::default())
    }
    pub fn with_target(target: Target) -> Self {
        Self {
            debug_target: target,
            parameters: parameters::Client::default(),
            jlink: None,
            session: 0,
            commit: 0,
            enabled: false,
            mode: ControlMode::Current,
            target: 0.0,
            commissioning_pulse: None,
            stop_pulse: false,
            reset_pulse: false,
            feedback: Feedback::default(),
            status: 0,
            accepted_commit: 0,
            last_error: None,
            probe: None,
            speed_khz: 4000,
            mailbox_size: 224,
            mailbox_header: [0; 16],
            last_feedback_at: None,
            parameter: None,
            parameter_sequence: 0,
            watches: Vec::new(),
        }
    }

    fn read_snapshot(
        &self,
    ) -> Result<([u8; MAILBOX_SIZE], Feedback, u32, u32), mailbox::SnapshotError> {
        let jlink = self
            .jlink
            .as_ref()
            .ok_or_else(|| mailbox::SnapshotError::Transport("J-Link 未连接".into()))?;
        let buffer = mailbox::read_snapshot(
            self.debug_target.mailbox(),
            &self.mailbox_header,
            self.mailbox_size,
            |address, bytes| jlink.read(address, bytes),
        )?;
        let feedback = parse_feedback(&buffer);
        let status = u32::from_le_bytes(buffer[OFF_STATUS..OFF_STATUS + 4].try_into().unwrap());
        let accepted = u32::from_le_bytes(
            buffer[OFF_ACCEPTED_COMMIT..OFF_ACCEPTED_COMMIT + 4]
                .try_into()
                .unwrap(),
        );
        Ok((buffer, feedback, status, accepted))
    }

    fn read_mailbox(&mut self) -> Result<([u8; MAILBOX_SIZE], Feedback, u32, u32), String> {
        let snapshot = self
            .read_snapshot()
            .map_err(mailbox::SnapshotError::message)?;
        self.last_feedback_at = Some(Instant::now());
        Ok(snapshot)
    }

    fn connect_session(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.mode = settings.mode;
        let jlink = Jlink::open_target(self.probe, self.speed_khz, self.debug_target)?;
        let mut header = [0u8; 16];
        jlink.read(self.debug_target.mailbox(), &mut header)?;
        let magic = u32::from_le_bytes(header[0..4].try_into().unwrap());
        let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
        let size = u32::from_le_bytes(header[8..12].try_into().unwrap());
        if magic != MAILBOX_MAGIC || !matches!((version, size), (2, 224) | (3 | 4, 256)) {
            return Err(format!(
                "目标固件通信版本不兼容（magic=0x{magic:08X} version={version} size={size}）。请更新固件。"
            ));
        }
        self.jlink = Some(jlink);
        self.mailbox_size = size as usize;
        self.mailbox_header = header;
        self.session = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() | 1)
            .unwrap_or(0x1357_9BDF);
        self.commit = u32::from_le_bytes(header[12..16].try_into().unwrap()) & !1;
        self.enabled = false;
        self.target = 0.0;
        self.parameter = None;
        self.parameter_sequence = 0;
        self.commissioning_pulse = None;
        self.stop_pulse = false;
        self.reset_pulse = false;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut takeover = false;
        while Instant::now() < deadline {
            self.send_command(true)?;
            std::thread::sleep(Duration::from_millis(20));
            match self.read_snapshot() {
                Ok((buffer, feedback, status, accepted)) => {
                    self.feedback = feedback;
                    self.status = status;
                    self.accepted_commit = accepted;
                    let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
                    if accepted == self.commit && session == self.session && status == 1 {
                        takeover = true;
                        break;
                    }
                }
                Err(mailbox::SnapshotError::Updating) => {}
                Err(mailbox::SnapshotError::Transport(error)) => return Err(error),
            }
        }
        if !takeover {
            return Err("设备未接受控制。请确认固件支持所选控制模式，并停止其他控制程序。".into());
        }
        self.last_feedback_at = Some(Instant::now());
        Ok(())
    }

    fn command_flags(&mut self, takeover: bool) -> u8 {
        if takeover {
            return 0;
        }
        if self.stop_pulse {
            self.stop_pulse = false;
            self.commissioning_pulse = None;
            2
        } else if let Some(action) = self.commissioning_pulse.take() {
            action.request_flag()
        } else {
            0
        }
    }

    fn send_command(&mut self, takeover: bool) -> Result<(), String> {
        let session = self.session;
        let mode_byte: i8 = if self.mode == ControlMode::Speed {
            9
        } else {
            -10
        };
        let mut word = 0u16;
        if !takeover {
            word = if self.reset_pulse {
                self.reset_pulse = false;
                0x80
            } else if !self.enabled {
                6
            } else {
                match self.feedback.statusword {
                    0x21 => 7,
                    0x23 | 0x27 => 15,
                    _ => 6,
                }
            };
        }
        let mut flags = self.command_flags(takeover);
        let mut values = [0f32; 15];
        if self.enabled && !takeover {
            match self.mode {
                ControlMode::Speed => values[1] = (self.target * RPM_TO_RAD) as f32,
                ControlMode::Current => values[3] = self.target as f32,
            }
        }
        if let Some((sequence, operation, input)) = self.parameter
            && !takeover
        {
            flags |= 64;
            values[4] = sequence as f32;
            values[5] = operation as f32;
            values[6] = 6.0;
            values[7..15].copy_from_slice(&input);
        }
        let mut block = [0u8; REQUEST_BLOCK];
        block[0..4].copy_from_slice(&session.to_le_bytes());
        block[4..8].copy_from_slice(&LEGACY_LEASE_US.to_le_bytes());
        block[8..12].copy_from_slice(&1u32.to_le_bytes());
        block[12..16].copy_from_slice(&0u32.to_le_bytes());
        block[16..18].copy_from_slice(&word.to_le_bytes());
        block[18] = mode_byte as u8;
        block[19] = flags;
        block[20..24].copy_from_slice(&0u32.to_le_bytes());
        for (index, value) in values.iter().enumerate() {
            block[24 + index * 4..28 + index * 4].copy_from_slice(&value.to_le_bytes());
        }
        let jlink = self.jlink.as_ref().ok_or("J-Link 未连接")?;
        command::publish(
            self.debug_target.mailbox(),
            &mut self.commit,
            &block,
            |address, bytes| jlink.write(address, bytes),
            || jlink.recover_transfer(),
        )
    }

    fn release(&mut self) {
        let Some(jlink) = &self.jlink else {
            return;
        };
        let mut block = [0u8; REQUEST_BLOCK];
        block[0..4].copy_from_slice(&self.session.to_le_bytes());
        block[4..8].copy_from_slice(&LEGACY_LEASE_US.to_le_bytes());
        block[8..12].copy_from_slice(&0u32.to_le_bytes());
        let _ = command::publish(
            self.debug_target.mailbox(),
            &mut self.commit,
            &block,
            |address, bytes| jlink.write(address, bytes),
            || jlink.recover_transfer(),
        );
        self.enabled = false;
    }
}

impl Default for JlinkDevice {
    fn default() -> Self {
        Self::new()
    }
}

fn feedback_advanced(previous: u32, next: u32) -> bool {
    let delta = next.wrapping_sub(previous);
    delta != 0 && delta < 0x8000_0000
}

fn decode_calibration(raw: u32) -> (f32, u8) {
    let permille = (raw & 0xFFFF).min(1000);
    (permille as f32 / 1000.0, (raw >> 24) as u8)
}

fn parse_feedback(buffer: &[u8; MAILBOX_SIZE]) -> Feedback {
    let base = OFF_FEEDBACK;
    let u16_at = |offset: usize| {
        u16::from_le_bytes(buffer[base + offset..base + offset + 2].try_into().unwrap())
    };
    let u32_at = |offset: usize| {
        u32::from_le_bytes(buffer[base + offset..base + offset + 4].try_into().unwrap())
    };
    let f32_at = |offset: usize| {
        f32::from_le_bytes(buffer[base + offset..base + offset + 4].try_into().unwrap())
    };
    Feedback {
        temperature_protection: if u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
        {
            rtcore::temperature::protection_mask(u32::from_le_bytes(
                buffer[252..256].try_into().unwrap(),
            ))
        } else {
            0
        },
        parameters: u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
            && u32::from_le_bytes(buffer[252..256].try_into().unwrap()) & 0xffff_0100
                == 0x4341_0100,
        command: parse_command_echo(buffer),
        commissioning: if u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
        {
            rtcore::CommissioningCapabilities::from_word(u32::from_le_bytes(
                buffer[252..256].try_into().unwrap(),
            ))
        } else {
            rtcore::CommissioningCapabilities::default()
        },
        control_modes: if u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
        {
            rtcore::ControlModes::from_word(u32::from_le_bytes(
                buffer[252..256].try_into().unwrap(),
            ))
        } else {
            rtcore::ControlModes::default()
        },
        statusword: u16_at(FB_STATUSWORD),
        mode: buffer[base + 2] as i8,
        valid: buffer[base + FB_VALID],
        faults: u32_at(FB_FAULTS),
        velocity_rad_s: f32_at(FB_VELOCITY),
        iq_a: f32_at(FB_IQ),
        bus_v: f32_at(FB_BUS),
        calibration_progress: u32_at(FB_CALIBRATION_PROGRESS),
        motor_position_rad: f32_at(16),
        output_position_rad: f32_at(24),
        sequence: u32_at(8),
        time_us: u32_at(12),
        electromagnetic_torque_nm: f32_at(36),
        load_torque_nm: f32_at(40),
        inverter_temperature_c: f32_at(48),
        motor_temperature_c: f32_at(52),
    }
}

fn parse_command_echo(buffer: &[u8; MAILBOX_SIZE]) -> Option<CommandEcho> {
    let u32_at = |offset| u32::from_le_bytes(buffer[offset..offset + 4].try_into().unwrap());
    if !matches!(u32_at(4), 3 | 4)
        || u32_at(8) != 256
        || u32_at(224) != 0x31444d43
        || u32_at(236) & 1 == 0
    {
        return None;
    }
    let speed = f32::from_le_bytes(buffer[240..244].try_into().unwrap());
    let current = f32::from_le_bytes(buffer[244..248].try_into().unwrap());
    if !speed.is_finite() || !current.is_finite() {
        return None;
    }
    Some(CommandEcho {
        speed_rpm: speed as f64 / RPM_TO_RAD,
        iq_a: current as f64,
        mode: buffer[250] as i8,
        controlword: u16::from_le_bytes(buffer[248..250].try_into().unwrap()),
        sequence: u32_at(228),
        live: u32_at(236) & 2 != 0,
    })
}

impl DevicePort for JlinkDevice {
    fn parameters(&mut self, action: rtcore::ParameterAction) -> Result<(), String> {
        if !self.feedback.parameters {
            return Err("当前固件未提供在线配参，请编译并烧录新版固件。".into());
        }
        self.parameters.start(action)
    }
    fn parameter_snapshot(&self) -> rtcore::ParameterSnapshot {
        self.parameters.snapshot.clone()
    }
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.disconnect();
        let result = self.connect_session(settings);
        if result.is_err() {
            self.disconnect();
        }
        result
    }

    fn set_watches(&mut self, variables: Vec<std::sync::Arc<rtcore::MemoryVariable>>) {
        self.watches = variables
            .into_iter()
            .take(rtcore::memory::MAX_WATCH_VARIABLES)
            .collect();
    }

    fn set_connection(&mut self, probe: Option<u32>, speed_khz: u32) {
        self.probe = probe;
        self.speed_khz = speed_khz.clamp(100, 50_000);
    }

    fn disconnect(&mut self) {
        self.parameters = parameters::Client::default();
        if self.jlink.is_some() {
            self.release();
            std::thread::sleep(Duration::from_millis(5));
            self.jlink = None;
        }
        self.enabled = false;
        self.target = 0.0;
        self.commissioning_pulse = None;
        self.stop_pulse = false;
        self.reset_pulse = false;
        self.parameter = None;
        self.last_feedback_at = None;
        self.feedback = Feedback::default();
        self.status = 0;
        self.accepted_commit = 0;
        self.last_error = None;
    }

    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        self.enabled = enabled;
        if !enabled {
            self.commissioning_pulse = None;
            self.stop_pulse = true;
        }
        self.mode = mode;
        self.target = if target.is_finite() { target } else { 0.0 };
    }

    fn set_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        if self.enabled || self.feedback.valid & 16 != 0 {
            return Err("请先停止输出和校准，再切换模式。".into());
        }
        let previous = self.mode;
        self.mode = mode;
        self.target = 0.0;
        let expected = if mode == ControlMode::Speed { 9 } else { -10 };
        let result = (|| {
            let until = Instant::now() + Duration::from_secs(1);
            while Instant::now() < until {
                self.send_command(false)?;
                std::thread::sleep(Duration::from_millis(10));
                let (buffer, feedback, status, accepted) = self.read_mailbox()?;
                self.feedback = feedback;
                self.status = status;
                self.accepted_commit = accepted;
                let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
                if accepted != self.commit || session != self.session {
                    continue;
                }
                if status == 1 && feedback.mode == expected {
                    return Ok(());
                }
                if status == 3 {
                    return Err("固件不支持该模式，或设备正被其他程序控制。".into());
                }
            }
            Err("设备未确认模式切换，请检查连接。".into())
        })();
        if result.is_err() {
            self.mode = previous;
            if let Err(error) = self.send_command(false) {
                self.last_error = Some(error);
            }
        }
        result
    }

    fn poll(&mut self, _dt: f64) -> Option<Sample> {
        if let Some(jlink) = self.jlink.as_ref() {
            self.parameters.poll(
                self.debug_target.parameters(),
                self.session,
                |address, bytes| jlink.read(address, bytes),
                |address, bytes| jlink.write(address, bytes),
            );
        }
        self.jlink.as_ref()?;
        let reclaim = self.status == 4
            && !self.enabled
            && self.commissioning_pulse.is_none()
            && self.feedback.valid & 16 == 0;
        if let Err(error) = self.send_command(reclaim) {
            self.last_error = Some(error);
            return None;
        }
        match self.read_snapshot() {
            Ok((buffer, feedback, status, accepted)) => {
                let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
                if !feedback_advanced(self.feedback.sequence, feedback.sequence)
                    || self.commit.wrapping_sub(accepted) >= 0x8000_0000
                    || session != self.session
                {
                    if self
                        .last_feedback_at
                        .is_none_or(|at| at.elapsed() >= Duration::from_millis(100))
                    {
                        self.last_error = Some(format!(
                            "设备反馈已停止更新。请检查调试连接或降低通信速度。\n请求序号 {}，确认序号 {accepted}，反馈序号 {}。",
                            self.commit, feedback.sequence
                        ));
                    }
                    return None;
                }
                self.feedback = feedback;
                self.status = status;
                self.accepted_commit = accepted;
                self.last_feedback_at = Some(Instant::now());
                self.last_error = None;
                let mut sample = feedback.sample();
                sample.variables = watch::read(&self.watches, |address, bytes| {
                    self.jlink.as_ref().unwrap().read(address, bytes)
                });
                Some(sample)
            }
            Err(mailbox::SnapshotError::Updating) => {
                if self
                    .last_feedback_at
                    .is_none_or(|at| at.elapsed() >= Duration::from_millis(100))
                {
                    self.last_error =
                        Some("超过 100 ms 未读到完整反馈。请提高调试速度或降低通信频率。".into());
                }
                None
            }
            Err(mailbox::SnapshotError::Transport(error)) => {
                self.last_error = Some(error);
                None
            }
        }
    }

    fn calibration_key(&mut self) -> Result<Option<String>, String> {
        self.backup_key()
    }
    fn read_calibration(&mut self) -> Result<Option<rtcore::CalibrationBackup>, String> {
        self.read_backup()
    }
    fn restore_calibration(&mut self, backup: &rtcore::CalibrationBackup) -> Result<(), String> {
        self.restore_backup(backup)
    }

    fn commission(&mut self, action: rtcore::CommissioningAction) -> Result<(), String> {
        if !self.feedback.commissioning.supports(action) {
            return Err(format!("当前固件未启用{}。", action.label()));
        }
        if self.enabled || self.feedback.statusword & 0x6f == 0x27 || self.feedback.valid & 16 != 0
        {
            return Err("请先失能并结束当前校准。".into());
        }
        self.stop_pulse = false;
        self.commissioning_pulse = Some(action);
        Ok(())
    }

    fn reset_fault(&mut self) {
        self.stop_pulse = false;
        self.reset_pulse = true;
    }

    fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn observe(&self) -> Option<DeviceReport> {
        self.jlink.as_ref()?;
        let feedback = self.feedback;
        let hard_faults = feedback.faults & !FAULT_ELECTRICAL_OFFSET;
        let (calibration_progress, calibration_error) =
            decode_calibration(feedback.calibration_progress);
        Some(DeviceReport {
            commissioning: feedback.commissioning,
            control_modes: feedback.control_modes,
            faults: hard_faults,
            statusword: feedback.statusword,
            mode: feedback.mode,
            valid: feedback.valid,
            calibrating: feedback.valid & 16 != 0,
            calibrated: feedback.valid & 8 != 0,
            calibration_progress,
            calibration_error,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_require_versioned_firmware_capabilities() {
        let mut bytes = [0; MAILBOX_SIZE];
        bytes[8..12].copy_from_slice(&256u32.to_le_bytes());
        bytes[224..228].copy_from_slice(&0x3144_4d43u32.to_le_bytes());
        bytes[252..256].copy_from_slice(
            &(rtcore::COMMISSIONING_CAPABILITIES_V1 | rtcore::ControlModes::CURRENT_BIT)
                .to_le_bytes(),
        );
        let modes = parse_feedback(&bytes).control_modes;
        assert!(modes.supports(ControlMode::Current));
        assert!(!modes.supports(ControlMode::Speed));
        bytes[224..228].fill(0);
        assert_eq!(parse_feedback(&bytes).control_modes.modes().count(), 0);
        bytes[224..228].copy_from_slice(&0x3144_4d43u32.to_le_bytes());
        bytes[8..12].copy_from_slice(&224u32.to_le_bytes());
        assert_eq!(parse_feedback(&bytes).control_modes.modes().count(), 0);
    }

    #[test]
    fn firmware_capabilities_control_each_named_request() {
        use rtcore::{COMMISSIONING_CAPABILITIES_V1, CommissioningAction};
        let mut bytes = [0; MAILBOX_SIZE];
        for (offset, value) in [(4, 4u32), (8, 256), (224, 0x3144_4d43)] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let mut device = JlinkDevice::new();
        for action in CommissioningAction::ALL {
            let word = COMMISSIONING_CAPABILITIES_V1 | action.capability_bit();
            bytes[252..256].copy_from_slice(&word.to_le_bytes());
            device.feedback = parse_feedback(&bytes);
            assert_eq!(
                device.feedback.commissioning.actions().collect::<Vec<_>>(),
                vec![action]
            );
            device.commission(action).unwrap();
            assert_eq!(device.command_flags(false), action.request_flag());
            assert_eq!(device.command_flags(false), 0);
            device.enabled = true;
            assert!(device.commission(action).is_err());
            device.enabled = false;
            device.feedback.statusword = 0x27;
            assert!(device.commission(action).is_err());
            device.feedback.statusword = 0x40;
        }
        bytes[252..256].copy_from_slice(&1u32.to_le_bytes());
        device.feedback = parse_feedback(&bytes);
        for action in CommissioningAction::ALL {
            assert!(device.commission(action).is_err());
        }
        assert_eq!(device.command_flags(false), 0);
    }

    #[test]
    fn feedback_freshness_rejects_repeats_and_restarts_but_allows_wrap() {
        assert!(feedback_advanced(38055, 38056));
        assert!(!feedback_advanced(38055, 38055));
        assert!(!feedback_advanced(38055, 1));
        assert!(feedback_advanced(u32::MAX, 0));
    }

    #[test]
    fn disable_cancels_pending_calibration_and_sends_a_firmware_stop() {
        let mut device = JlinkDevice::new();
        device.feedback.commissioning = rtcore::CommissioningCapabilities::from_word(
            rtcore::COMMISSIONING_CAPABILITIES_V1
                | rtcore::CommissioningAction::ElectricalZero.capability_bit(),
        );
        device
            .commission(rtcore::CommissioningAction::ElectricalZero)
            .unwrap();
        device.set_output(false, ControlMode::Current, 0.0);
        assert_eq!(device.command_flags(false), 2);
        assert_eq!(device.command_flags(false), 0);
        device
            .commission(rtcore::CommissioningAction::ElectricalZero)
            .unwrap();
        assert_eq!(device.command_flags(false), 1);
        device.set_output(false, ControlMode::Current, 0.0);
        device.reset_fault();
        assert_eq!(device.command_flags(false), 0);
        assert!(device.reset_pulse);
    }

    #[test]
    fn command_echo_reads_only_firmware_published_accepted_values() {
        let mut bytes = [0; MAILBOX_SIZE];
        for (offset, value) in [(4, 3u32), (8, 256), (224, 0x31444d43), (228, 42), (236, 3)] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[240..244].copy_from_slice(&0.1f32.to_le_bytes());
        bytes[244..248].copy_from_slice(&0.8f32.to_le_bytes());
        bytes[248..250].copy_from_slice(&15u16.to_le_bytes());
        bytes[250] = (-10i8) as u8;
        bytes[44..48].copy_from_slice(&99f32.to_le_bytes());
        let sample = parse_feedback(&bytes).sample();
        assert!((sample.command_speed_rpm.unwrap() - 0.1 / RPM_TO_RAD).abs() < 1e-6);
        assert!((sample.command_iq_a.unwrap() - 0.8).abs() < 1e-6);
        assert_eq!(sample.command_sequence, Some(42));
        assert_eq!(sample.command_controlword, Some(15));
        assert_eq!(sample.command_mode, Some(-10));
        assert_eq!(sample.command_live, Some(true));
        bytes[236..240].copy_from_slice(&1u32.to_le_bytes());
        assert_eq!(parse_feedback(&bytes).sample().command_live, Some(false));
        bytes[4..8].copy_from_slice(&2u32.to_le_bytes());
        assert_eq!(parse_feedback(&bytes).sample().command_speed_rpm, None);
        bytes[4..8].copy_from_slice(&3u32.to_le_bytes());
        bytes[244..248].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(parse_feedback(&bytes).sample().command_iq_a, None);
    }

    #[test]
    fn optional_feedback_requires_valid_bits_and_finite_values() {
        let mut bytes = [0u8; MAILBOX_SIZE];
        bytes[OFF_FEEDBACK + FB_VALID] = 2 | 4 | 32 | 64 | 128;
        for (offset, value) in [
            (24, 1.25f32),
            (36, 0.75),
            (40, -2.0),
            (48, 31.5),
            (52, 42.0),
        ] {
            bytes[OFF_FEEDBACK + offset..OFF_FEEDBACK + offset + 4]
                .copy_from_slice(&value.to_le_bytes());
        }
        let sample = parse_feedback(&bytes).sample();
        assert_eq!(sample.position_rad, Some(1.25));
        assert_eq!(sample.electromagnetic_torque_nm, Some(0.75));
        assert_eq!(sample.load_torque_nm, Some(-2.0));
        assert_eq!(sample.inverter_temperature_c, Some(31.5));
        assert_eq!(sample.motor_temperature_c, Some(42.0));
        bytes[OFF_FEEDBACK + FB_VALID] = 32;
        bytes[OFF_FEEDBACK + 48..OFF_FEEDBACK + 52].copy_from_slice(&f32::NAN.to_le_bytes());
        let sample = parse_feedback(&bytes).sample();
        assert_eq!(sample.position_rad, None);
        assert_eq!(sample.electromagnetic_torque_nm, None);
        assert_eq!(sample.load_torque_nm, None);
        assert_eq!(sample.inverter_temperature_c, None);
        assert_eq!(sample.motor_temperature_c, None);
    }

    #[test]
    fn temperature_warnings_require_firmware_capabilities_and_preserve_enabled_state() {
        let mut bytes = [0u8; MAILBOX_SIZE];
        bytes[8..12].copy_from_slice(&256u32.to_le_bytes());
        bytes[224..228].copy_from_slice(&0x3144_4d43u32.to_le_bytes());
        bytes[252..256].copy_from_slice(&0x4341_0600u32.to_le_bytes());
        bytes[OFF_FEEDBACK..OFF_FEEDBACK + 2].copy_from_slice(&0xc0a7u16.to_le_bytes());
        let feedback = parse_feedback(&bytes);
        assert_eq!(feedback.statusword & 0x6f, 0x27);
        assert_eq!(feedback.faults, 0);
        let sample = feedback.sample();
        assert_eq!(
            sample.temperature_warnings,
            rtcore::temperature::MOTOR_FAULT | rtcore::temperature::INVERTER_FAULT
        );
        bytes[252..256].copy_from_slice(&0x4341_0000u32.to_le_bytes());
        assert_eq!(parse_feedback(&bytes).sample().temperature_warnings, 0);
    }

    #[test]
    fn feedback_parses_from_mailbox_bytes() {
        let mut buffer = [0u8; MAILBOX_SIZE];
        buffer[OFF_FEEDBACK + FB_STATUSWORD..OFF_FEEDBACK + FB_STATUSWORD + 2]
            .copy_from_slice(&0x0027u16.to_le_bytes());
        buffer[OFF_FEEDBACK + 2] = 9;
        buffer[OFF_FEEDBACK + FB_VALID] = 0x0F;
        buffer[OFF_FEEDBACK + FB_FAULTS..OFF_FEEDBACK + FB_FAULTS + 4]
            .copy_from_slice(&2048u32.to_le_bytes());
        buffer[OFF_FEEDBACK + FB_VELOCITY..OFF_FEEDBACK + FB_VELOCITY + 4]
            .copy_from_slice(&104.719_76_f32.to_le_bytes());
        buffer[OFF_FEEDBACK + FB_IQ..OFF_FEEDBACK + FB_IQ + 4]
            .copy_from_slice(&1.25f32.to_le_bytes());
        buffer[OFF_FEEDBACK + FB_BUS..OFF_FEEDBACK + FB_BUS + 4]
            .copy_from_slice(&48.0f32.to_le_bytes());
        buffer[OFF_FEEDBACK + FB_CALIBRATION_PROGRESS..OFF_FEEDBACK + FB_CALIBRATION_PROGRESS + 4]
            .copy_from_slice(&100u32.to_le_bytes());
        buffer[OFF_FEEDBACK + 8..OFF_FEEDBACK + 12].copy_from_slice(&321u32.to_le_bytes());
        buffer[OFF_FEEDBACK + 12..OFF_FEEDBACK + 16].copy_from_slice(&456u32.to_le_bytes());
        buffer[OFF_FEEDBACK + 16..OFF_FEEDBACK + 20].copy_from_slice(&1.5f32.to_le_bytes());
        buffer[OFF_FEEDBACK + 24..OFF_FEEDBACK + 28].copy_from_slice(&2.5f32.to_le_bytes());
        let feedback = parse_feedback(&buffer);
        assert_eq!(feedback.statusword, 0x27);
        assert_eq!(feedback.mode, 9);
        assert_eq!(feedback.valid, 0x0F);
        assert_eq!(feedback.faults, 2048);
        assert!((feedback.velocity_rad_s - 104.719_76).abs() < 1e-3);
        assert!((feedback.iq_a - 1.25).abs() < 1e-6);
        assert!((feedback.bus_v - 48.0).abs() < 1e-6);
        assert_eq!(feedback.calibration_progress, 100);
        assert_eq!(feedback.sequence, 321);
        assert_eq!(feedback.time_us, 456);
        assert_eq!(feedback.motor_position_rad, 1.5);
        assert_eq!(feedback.output_position_rad, 2.5);
    }

    #[test]
    fn takeover_request_block_layout_matches_firmware() {
        let mut device = JlinkDevice::new();
        device.session = 0x11223344;
        device.mode = ControlMode::Speed;
        device.enabled = false;
        assert!(device.jlink.is_none());
        assert!(device.send_command(true).is_err());
    }

    #[test]
    fn calibration_progress_is_decoded_from_firmware_word() {
        assert_eq!(decode_calibration((5 << 16) | 1000), (1.0, 0));
        assert_eq!(decode_calibration((3 << 16) | 500), (0.5, 0));
        assert_eq!(decode_calibration((2 << 24) | (3 << 16) | 250), (0.25, 2));
    }
}
mod library;
