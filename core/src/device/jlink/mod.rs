pub mod bench;
mod calibration;
mod command;
mod integrity {
    pub(super) fn checksum(parts: &[&[u8]]) -> u32 {
        let mut crc = crc32fast::Hasher::new();
        for part in parts {
            crc.update(part);
        }
        crc.finalize()
    }
}
mod mailbox;
mod parameters;
mod sampling;

pub use crate::device::symbols;
pub use crate::targets::Target;
pub use rtlink::jlink::{
    capability, communication, ffi, flash, gate, hss, jlink_executable, list_probes, tuning, watch,
};
use crate::{ControlMode, DevicePort, DeviceReport, RuntimeSettings, Sample};
use ffi::Jlink;
use std::time::{Duration, Instant};

const MAILBOX_SIZE: usize = 256;
const MAILBOX_MAGIC: u32 = 0x4A4C_4E4B;
const LEGACY_LEASE_US: u32 = 1_000_000;
const RPM_TO_RAD: f64 = 0.104_719_755_119_659_78;

const OFF_COMMIT: usize = 12;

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

fn feedback_stall_timeout(status: u32, feedback: Feedback) -> Duration {
    if status == 5
        && feedback.valid & 16 == 0
        && matches!(feedback.statusword & 0x6f, 0x40 | 0x21 | 0x23 | 8)
    {
        Duration::from_secs(5)
    } else {
        Duration::from_millis(100)
    }
}

#[derive(Clone, Copy, Default)]
struct Feedback {
    temperature_protection: u32,
    parameters: bool,
    command: Option<CommandEcho>,
    commissioning: crate::CommissioningCapabilities,
    control_modes: crate::ControlModes,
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
    session: u32,
    position_rad: Option<f64>,
    torque_nm: Option<f64>,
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
            temperature_warnings: crate::temperature::warning_mask(
                self.statusword,
                self.temperature_protection,
            ),
            device_sequence: self.sequence,
            device_time_us: self.time_us,
            target_rpm: self.command.map_or(f64::NAN, |c| c.speed_rpm),
            command_speed_rpm: self.command.map(|c| c.speed_rpm),
            command_iq_a: self.command.map(|c| c.iq_a),
            command_position_rad: self.command.and_then(|c| c.position_rad),
            command_torque_nm: self.command.and_then(|c| c.torque_nm),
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
    mailbox_address: u32,
    parameter_address: u32,
    parameters: parameters::Client,
    jlink: Option<Jlink>,
    session: u32,
    commit: u32,
    enabled: bool,
    mode: ControlMode,
    target: f64,
    feedforward: crate::MotionFeedforward,
    pd_override: Option<(f32, f32)>,
    sound: Option<(crate::sound::Tone, Instant)>,
    sound_sequence: u32,
    sensorless: bool,
    motion_trigger: crate::control_modes::SetpointTrigger,
    review_pulse: Option<u8>,
    commissioning_pulse: Option<crate::CommissioningAction>,
    stop_pulse: bool,
    reset_pulse: bool,
    pulse_commit: Option<u32>,
    feedback: Feedback,
    status: u32,
    accepted_commit: u32,
    last_error: Option<String>,
    probe: Option<u32>,
    speed_khz: u32,
    connected_khz: u32,
    mailbox_size: usize,
    mailbox_header: [u8; 16],
    last_feedback_at: Option<Instant>,
    parameter: Option<(u32, u32, [f32; 8])>,
    parameter_sequence: u32,
    watches: watch::Plan,
    sampling: sampling::Sampler,
    control_polled_at: Option<Instant>,
    sent_request: Option<([u8; REQUEST_BLOCK], Instant)>,
    command_history: command::History,
    fast_torque: Option<bench::FastTorqueConnection>,
}

impl JlinkDevice {
    pub fn with_target(target: Target) -> Self {
        Self {
            debug_target: target,
            mailbox_address: target.mailbox(),
            parameter_address: target.parameters(),
            parameters: parameters::Client::default(),
            jlink: None,
            session: 0,
            commit: 0,
            enabled: false,
            mode: ControlMode::Current,
            target: 0.0,
            feedforward: Default::default(),
            pd_override: None,
            sound: None,
            sound_sequence: 0,
            sensorless: false,
            motion_trigger: Default::default(),
            review_pulse: None,
            commissioning_pulse: None,
            stop_pulse: false,
            reset_pulse: false,
            pulse_commit: None,
            feedback: Feedback::default(),
            status: 0,
            accepted_commit: 0,
            last_error: None,
            probe: None,
            speed_khz: 4000,
            connected_khz: 0,
            mailbox_size: 224,
            mailbox_header: [0; 16],
            last_feedback_at: None,
            parameter: None,
            parameter_sequence: 0,
            watches: watch::Plan::default(),
            sampling: sampling::Sampler::default(),
            control_polled_at: None,
            sent_request: None,
            command_history: command::History::default(),
            fast_torque: None,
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
            self.mailbox_address,
            &self.mailbox_header,
            self.mailbox_size,
            |address, bytes| jlink.read(address, bytes),
        )?;
        let feedback = self.decode_snapshot(&buffer);
        let status = u32::from_le_bytes(buffer[OFF_STATUS..OFF_STATUS + 4].try_into().unwrap());
        let accepted = u32::from_le_bytes(
            buffer[OFF_ACCEPTED_COMMIT..OFF_ACCEPTED_COMMIT + 4]
                .try_into()
                .unwrap(),
        );
        Ok((buffer, feedback, status, accepted))
    }

    fn decode_snapshot(&self, buffer: &[u8; MAILBOX_SIZE]) -> Feedback {
        let mut feedback = parse_feedback(buffer);
        if let Some(echo) = &mut feedback.command
            && echo.session == self.session {
                if let Some(request) = self.command_history.get(echo.session, echo.sequence) {
                    let value = |offset| {
                        let value =
                            f32::from_le_bytes(request[offset..offset + 4].try_into().unwrap());
                        value.is_finite().then_some(value as f64)
                    };
                    echo.position_rad = value(24);
                    if u32::from_le_bytes(buffer[252..256].try_into().unwrap()) & (1 << 11) != 0 {
                        echo.torque_nm = value(32);
                    }
                } else if let Some(previous) = self.feedback.command
                    && previous.session == echo.session
                    && previous.sequence == echo.sequence
                {
                    echo.position_rad = previous.position_rad;
                    echo.torque_nm = previous.torque_nm;
                }
            }
        feedback
    }

    fn read_mailbox(&mut self) -> Result<([u8; MAILBOX_SIZE], Feedback, u32, u32), String> {
        let deadline = Instant::now() + Duration::from_millis(100);
        loop {
            match self.read_snapshot() {
                Ok(snapshot) => {
                    self.last_feedback_at = Some(Instant::now());
                    return Ok(snapshot);
                }
                Err(mailbox::SnapshotError::Updating) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) => return Err(error.message()),
            }
        }
    }

    fn connect_session(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.fast_torque = None;
        self.mode = settings.mode;
        let (jlink, used_khz) = tuning::open_device_with_attach_tuned(
            self.probe,
            self.speed_khz,
            self.debug_target.device(),
            self.debug_target.debug_interface(),
            self.debug_target.live_attach(),
        )?;
        self.connected_khz = used_khz;
        let base = self.debug_target.mailbox();
        let addresses = if base == 0x38000100 {
            vec![base, 0x38007100]
        } else {
            vec![base]
        };
        let (address, header) = mailbox::discover(
            &addresses,
            |address, bytes| jlink.read(address, bytes),
            || std::thread::sleep(Duration::from_millis(2)),
        )?;
        self.mailbox_address = address;
        self.parameter_address = if address == 0x38007100 {
            0x38007800
        } else {
            self.debug_target.parameters()
        };
        let size = u32::from_le_bytes(header[8..12].try_into().unwrap());
        self.jlink = Some(jlink);
        self.sent_request = None;
        self.mailbox_size = size as usize;
        self.mailbox_header = header;
        self.session = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.subsec_nanos() | 1)
            .unwrap_or(0x1357_9BDF);
        self.commit = u32::from_le_bytes(header[12..16].try_into().unwrap()) & !1;
        self.enabled = false;
        self.target = 0.0;
        self.pd_override = None;
        self.parameter = None;
        self.parameter_sequence = 0;
        self.review_pulse = None;
        self.commissioning_pulse = None;
        self.stop_pulse = false;
        self.reset_pulse = false;
        self.pulse_commit = None;
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut takeover = false;
        let mut accepted_session = 0;
        while Instant::now() < deadline {
            self.send_command(true)?;
            std::thread::sleep(Duration::from_millis(20));
            match self.read_snapshot() {
                Ok((buffer, feedback, status, accepted)) => {
                    self.feedback = feedback;
                    if !self.feedback.control_modes.supports(self.mode)
                        && let Some(mode) = self.feedback.control_modes.modes().next()
                    {
                        self.mode = mode;
                    }
                    self.status = status;
                    self.accepted_commit = accepted;
                    let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
                    accepted_session = session;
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
            return Err(crate::diagnostics::message(
                "设备未接受控制",
                "请确认固件支持所选控制模式, 并停止其他控制程序",
                format!(
                    "状态 {}; 请求序号 {}, 确认序号 {}; 请求会话 {}, 确认会话 {}; 状态字 0x{:04X}, 故障 0x{:08X}",
                    self.status,
                    self.commit,
                    self.accepted_commit,
                    self.session,
                    accepted_session,
                    self.feedback.statusword,
                    self.feedback.faults
                ),
            ));
        }
        self.last_feedback_at = Some(Instant::now());
        Ok(())
    }

    fn command_flags(&self, takeover: bool) -> u8 {
        if takeover {
            return 0;
        }
        if self.stop_pulse {
            2
        } else if let Some(flag) = self.review_pulse {
            flag
        } else if let Some(action) = self.commissioning_pulse {
            action.request_flag()
        } else {
            0
        }
    }

    fn acknowledge_pulse(&mut self, accepted: u32) {
        if self
            .pulse_commit
            .is_some_and(|first| accepted.wrapping_sub(first) < 0x8000_0000)
        {
            self.review_pulse = None;
            self.commissioning_pulse = None;
            self.stop_pulse = false;
            self.reset_pulse = false;
            self.pulse_commit = None;
        }
    }

    fn send_command(&mut self, takeover: bool) -> Result<(), String> {
        let session = self.session;
        let mode_byte = self.mode.code();
        let mut word = 0u16;
        if !takeover {
            word = if self.reset_pulse {
                0x80
            } else if !self.enabled {
                6
            } else {
                match self.feedback.statusword & 0x6f {
                    0x21 => 7,
                    0x23 | 0x27 => 15,
                    _ => 6,
                }
            };
        }
        let (motion_word, target) = self.motion_trigger.apply(
            self.mode,
            self.enabled && !takeover && word == 15,
            self.target,
            self.feedback
                .command
                .map(|c| (c.mode, c.controlword, self.feedback.statusword)),
        );
        word |= motion_word;
        if self.sensorless && !takeover {
            word |= 0x0800;
        }
        let mut flags = self.command_flags(takeover);
        let mut values = [0f32; 15];
        if self.enabled && !takeover && self.mode.has_target() {
            values[self.mode.target_slot()] = (target
                * if self.mode.speed_target() {
                    RPM_TO_RAD
                } else {
                    1.0
                }) as f32;
        }
        if self.enabled && !takeover {
            if matches!(
                self.mode,
                ControlMode::Pp | ControlMode::Csp | ControlMode::Pd
            ) {
                values[1] = (self.feedforward.velocity_rpm * RPM_TO_RAD) as f32;
            }
            if matches!(
                self.mode,
                ControlMode::Pp
                    | ControlMode::Csp
                    | ControlMode::Pd
                    | ControlMode::Speed
                    | ControlMode::Pv
            ) {
                values[2] = self.feedforward.effort as f32;
            }
        }
        if let Some((sequence, operation, input)) = self.parameter
            && !takeover
            && self.review_pulse.is_none()
        {
            flags |= 64;
            values[4] = sequence as f32;
            values[5] = operation as f32;
            values[6] = 6.0;
            values[7..15].copy_from_slice(&input);
        }
        if !takeover
            && flags == 0
            && self.enabled
            && self.mode == ControlMode::Pd
            && self.parameter.is_none()
            && let Some((kp, kd)) = self.pd_override
        {
            flags |= 4;
            values[4] = kp.max(0.0);
            values[5] = kd.max(0.0);
        }
        if !takeover
            && flags == 0
            && self.enabled
            && let Some((mut tone, received)) = self.sound
        {
            tone.duration_us = tone
                .duration_us
                .saturating_sub(received.elapsed().as_micros().min(u32::MAX as u128) as u32);
            if tone.synthesis.is_none() && tone.duration_us == 0 {
                tone.amplitude_a = 0.0;
            }
            tone.write_values(&mut values)?;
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
        if !takeover
            && self.sent_request.as_ref().is_some_and(|(sent, at)| {
                *sent == block
                    && at.elapsed()
                        < Duration::from_millis(if self.commit == self.accepted_commit {
                            10
                        } else {
                            20
                        })
            })
        {
            return Ok(());
        }
        let jlink = self.jlink.as_ref().ok_or("J-Link 未连接")?;
        command::publish(
            self.mailbox_address,
            &mut self.commit,
            &block,
            |address, bytes| jlink.write(address, bytes),
            || jlink.recover_transfer(),
        )?;
        self.sent_request = Some((block, Instant::now()));
        self.command_history.remember(self.commit, block);
        if !takeover && (flags & !(64 | 4) != 0 || word & 0x80 != 0) {
            self.pulse_commit.get_or_insert(self.commit);
        }
        Ok(())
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
            self.mailbox_address,
            &mut self.commit,
            &block,
            |address, bytes| jlink.write(address, bytes),
            || jlink.recover_transfer(),
        );
        self.enabled = false;
    }
}

fn feedback_advanced(previous: u32, next: u32) -> bool {
    let delta = next.wrapping_sub(previous);
    delta != 0 && delta < 0x8000_0000
}

fn reset_output_stopped(
    expected_session: u32,
    expected_commit: u32,
    session: u32,
    accepted: u32,
    status: u32,
    feedback: Feedback,
) -> bool {
    session == expected_session
        && accepted == expected_commit
        && status == 1
        && feedback.statusword & 4 == 0
        && feedback.valid & 16 == 0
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
            crate::temperature::protection_mask(u32::from_le_bytes(
                buffer[252..256].try_into().unwrap(),
            ))
        } else {
            0
        },
        parameters: u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
            && crate::control_modes::known_capabilities(u32::from_le_bytes(
                buffer[252..256].try_into().unwrap(),
            ))
            && u32::from_le_bytes(buffer[252..256].try_into().unwrap()) & 0x100 != 0,
        command: parse_command_echo(buffer),
        commissioning: if u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
        {
            crate::CommissioningCapabilities::from_word(u32::from_le_bytes(
                buffer[252..256].try_into().unwrap(),
            ))
        } else {
            crate::CommissioningCapabilities::default()
        },
        control_modes: if u32::from_le_bytes(buffer[8..12].try_into().unwrap()) == 256
            && u32::from_le_bytes(buffer[224..228].try_into().unwrap()) == 0x3144_4d43
        {
            crate::ControlModes::from_word(u32::from_le_bytes(buffer[252..256].try_into().unwrap()))
        } else {
            crate::ControlModes::default()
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
        session: u32_at(232),
        position_rad: None,
        torque_nm: None,
        speed_rpm: speed as f64 / RPM_TO_RAD,
        iq_a: current as f64,
        mode: buffer[250] as i8,
        controlword: u16::from_le_bytes(buffer[248..250].try_into().unwrap()),
        sequence: u32_at(228),
        live: u32_at(236) & 2 != 0,
    })
}

impl DevicePort for JlinkDevice {
    fn firmware_build(&mut self) -> Option<String> {
        let platform = self.debug_target.definition()?;
        let mut identity = [0u8; 64];
        self.jlink
            .as_ref()?
            .read(platform.debug.identity_address, &mut identity)
            .ok()?;
        if u32::from_le_bytes(identity[0..4].try_into().ok()?) != 0x42415641
            || u32::from_le_bytes(identity[4..8].try_into().ok()?) != 1
            || u32::from_le_bytes(identity[8..12].try_into().ok()?) != 64
            || identity[16..48].iter().all(|b| *b == 0)
        {
            return None;
        }
        Some(
            identity[16..48]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        )
    }
    fn sensorless_supported(&self) -> bool {
        self.jlink.is_some() && self.feedback.commissioning.supports_sensorless()
    }
    fn sensorless(&self) -> bool {
        self.jlink.is_some() && self.sensorless
    }
    fn set_sensorless(&mut self, enabled: bool) -> Result<(), String> {
        if enabled && !self.sensorless_supported() {
            return Err("当前固件未配置无感运行".into());
        }
        if self.feedback.valid & 16 != 0 {
            return Err("请先结束当前校准".into());
        }
        let previous = self.sensorless;
        if previous == enabled {
            return Ok(());
        }
        if let Some(link) = &mut self.jlink {
            self.sampling.stop(link);
        }
        self.sampling.dirty = true;
        let was_enabled = self.enabled;
        self.sensorless = enabled;
        self.sent_request = None;
        let try_confirm = |device: &mut Self| -> Result<bool, String> {
            let until = Instant::now() + Duration::from_millis(450);
            while Instant::now() < until {
                device.sent_request = None;
                device.send_command(false)?;
                std::thread::sleep(Duration::from_millis(8));
                let (buffer, feedback, status, accepted) = device.read_mailbox()?;
                device.feedback = feedback;
                device.status = status;
                device.accepted_commit = accepted;
                let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
                if accepted != device.commit || session != device.session {
                    continue;
                }
                device.acknowledge_pulse(accepted);
                if status == 1 {
                    return Ok(true);
                }
                if status == 3 {
                    return Ok(false);
                }
            }
            Err("设备未确认有感/无感切换, 请检查连接".into())
        };
        match try_confirm(self) {
            Ok(true) => Ok(()),
            Ok(false) if was_enabled => {
                self.sensorless = previous;
                self.enabled = false;
                self.stop_pulse = true;
                self.pulse_commit = None;
                let down_until = Instant::now() + Duration::from_millis(600);
                let mut stopped = false;
                while Instant::now() < down_until {
                    self.sent_request = None;
                    self.send_command(false)?;
                    std::thread::sleep(Duration::from_millis(8));
                    let (_, feedback, status, accepted) = self.read_mailbox()?;
                    self.feedback = feedback;
                    self.status = status;
                    self.accepted_commit = accepted;
                    self.acknowledge_pulse(accepted);
                    if feedback.statusword & 0x6f != 0x27 {
                        stopped = true;
                        break;
                    }
                }
                self.stop_pulse = false;
                if stopped {
                    self.sensorless = enabled;
                    if matches!(try_confirm(self), Ok(true)) {
                        self.enabled = true;
                        let up_until = Instant::now() + Duration::from_millis(800);
                        while Instant::now() < up_until {
                            self.sent_request = None;
                            self.send_command(false)?;
                            std::thread::sleep(Duration::from_millis(8));
                            let (_, feedback, status, accepted) = self.read_mailbox()?;
                            self.feedback = feedback;
                            self.status = status;
                            self.accepted_commit = accepted;
                            self.acknowledge_pulse(accepted);
                            if feedback.statusword & 0x6f == 0x27 {
                                break;
                            }
                        }
                        return Ok(());
                    }
                }
                self.sensorless = previous;
                self.enabled = was_enabled;
                self.sent_request = None;
                let _ = self.send_command(false);
                Err("当前控制模式不支持切换无感运行 (请切换速度模式或启用高频注入)".into())
            }
            Ok(false) => {
                self.sensorless = previous;
                self.sent_request = None;
                let _ = self.send_command(false);
                Err("当前控制模式不支持无感运行".into())
            }
            Err(error) => {
                self.sensorless = previous;
                self.enabled = was_enabled;
                self.sent_request = None;
                let _ = self.send_command(false);
                Err(error)
            }
        }
    }
    fn sound_synthesis_supported(&self) -> bool {
        self.jlink.is_some() && self.feedback.commissioning.supports_sound_synthesis()
    }
    fn sound_options_supported(&self) -> bool {
        self.jlink.is_some() && self.feedback.commissioning.supports_sound_options()
    }
    fn sound_supported(&self) -> bool {
        self.jlink.is_some() && self.feedback.commissioning.supports_sound()
    }
    fn set_sound(&mut self, tone: Option<crate::sound::Tone>) -> Result<(), String> {
        if let Some(mut tone) = tone {
            if tone.injection.code() != 0 && !self.sound_options_supported() {
                return Err("当前固件仅支持 d 轴正弦注入".into());
            }
            if !self.sound_supported() || !self.enabled {
                return Err("当前固件未启用 MIDI 播放, 或执行器已失能".into());
            }
            if (tone.polyphonic || tone.synthesis.is_some()) && !self.sound_synthesis_supported() {
                return Err("当前固件不支持多声部合成".into());
            }
            tone.validate()?;
            self.sound_sequence = self.sound_sequence % 16_777_215 + 1;
            tone.sequence = self.sound_sequence;
            self.sound = Some((tone, Instant::now()));
        } else {
            self.sound = None;
        }
        self.control_polled_at = None;
        Ok(())
    }
    fn set_high_speed_sampling(&mut self, enabled: bool) {
        if self.sampling.high_speed != Some(enabled) {
            self.sampling.high_speed = Some(enabled);
            self.sampling.dirty = true;
        }
    }
    fn set_sample_rate(&mut self, hz: u32) {
        if self.sampling.hz != hz {
            self.sampling.hz = hz;
            self.sampling.dirty = true;
        }
    }

    fn set_sampling_channels(&mut self, channels: Vec<String>) {
        if self.sampling.channels != channels {
            self.sampling.channels = channels;
            self.sampling.dirty = true;
        }
    }

    fn sampling_status(&self) -> crate::SamplingStatus {
        let mut status = self.sampling.status.clone();
        status.swd_khz = if self.jlink.is_some() {
            self.connected_khz
        } else {
            0
        };
        status
    }

    fn session_identity(&self) -> Option<crate::session_share::SessionIdentity> {
        let probe = self.jlink.as_ref().and_then(Jlink::serial).or(self.probe);
        Some(crate::session_share::SessionIdentity::jlink(
            probe,
            self.speed_khz,
            self.debug_target.device(),
        ))
    }

    fn read_memory(&self, address: u32, len: usize) -> Result<Vec<u8>, String> {
        let jlink = self.jlink.as_ref().ok_or("J-Link 未连接")?;
        let mut buffer = vec![0u8; len];
        jlink.read(address, &mut buffer)?;
        Ok(buffer)
    }

    fn write_memory(&self, address: u32, bytes: &[u8]) -> Result<(), String> {
        let jlink = self.jlink.as_ref().ok_or("J-Link 未连接")?;
        jlink.write(address, bytes)
    }

    fn sampling_poll_interval(&self) -> Option<Duration> {
        self.sampling
            .high_speed
            .unwrap_or(self.sampling.hz > 1000)
            .then_some(Duration::from_millis(1))
    }

    fn take_sample_batch(&mut self) -> Option<Vec<Sample>> {
        self.sampling.take()
    }

    fn driver_diagnostics(&self) -> crate::driver_diagnostics::DriverDiagnostics {
        let mut data = self.parameters.diagnostics.clone();
        if !self.feedback.parameters {
            data.error = Some("当前固件未提供通信统计服务".into());
        }
        data
    }
    fn parameters(&mut self, action: crate::ParameterAction) -> Result<(), String> {
        if !self.feedback.parameters {
            return Err("当前固件未提供在线配参, 请编译并烧录新版固件".into());
        }
        self.parameters.start(action)
    }
    fn parameter_snapshot(&self) -> crate::ParameterSnapshot {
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

    fn set_watches(&mut self, variables: Vec<std::sync::Arc<crate::MemoryVariable>>) {
        self.sampling.variables = variables.clone();
        self.sampling.dirty = true;
        self.watches.configure(variables);
    }

    fn set_connection(&mut self, probe: Option<u32>, speed_khz: u32) {
        self.probe = probe;
        self.speed_khz = speed_khz.clamp(100, 50_000);
    }

    fn disconnect(&mut self) {
        self.sound = None;
        self.pd_override = None;
        self.parameters = parameters::Client::default();
        if let Some(link) = &mut self.jlink {
            self.sampling.stop(link);
        }
        let _ = self.sampling.take();
        self.sampling.dirty = true;
        if self.jlink.is_some() {
            self.release();
            std::thread::sleep(Duration::from_millis(5));
            self.jlink = None;
        }
        self.enabled = false;
        self.target = 0.0;
        self.review_pulse = None;
        self.commissioning_pulse = None;
        self.stop_pulse = false;
        self.reset_pulse = false;
        self.pulse_commit = None;
        self.parameter = None;
        self.last_feedback_at = None;
        self.control_polled_at = None;
        self.feedback = Feedback::default();
        self.command_history = command::History::default();
        self.sensorless = false;
        self.status = 0;
        self.accepted_commit = 0;
        self.last_error = None;
    }

    fn reset_target(&mut self) -> Result<(), String> {
        if self.parameters.snapshot.busy {
            return Err("请等待参数操作完成后复位".into());
        }
        if let Some(link) = &mut self.jlink {
            link.hss_stop()?;
            self.sampling.stop(link);
            self.set_output(false, self.mode, 0.0);
            self.sent_request = None;
            self.send_command(false)?;
            let commit = self.commit;
            let deadline = Instant::now() + Duration::from_secs(1);
            loop {
                match self.read_snapshot() {
                    Ok((buffer, feedback, status, accepted)) => {
                        let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
                        if reset_output_stopped(
                            self.session,
                            commit,
                            session,
                            accepted,
                            status,
                            feedback,
                        ) {
                            break;
                        }
                    }
                    Err(mailbox::SnapshotError::Updating) => {}
                    Err(mailbox::SnapshotError::Transport(error)) => return Err(error),
                }
                if Instant::now() >= deadline {
                    return Err("设备未确认关闭功率输出, 已取消 J-Link 复位".into());
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        let mut link = match self.jlink.take() {
            Some(link) => link,
            None => Jlink::open_device_with_attach(
                self.probe,
                self.speed_khz,
                self.debug_target.device(),
                self.debug_target.debug_interface(),
                self.debug_target.live_attach(),
            )?,
        };
        let result = link.reset_and_run();
        drop(link);
        self.disconnect();
        result
    }

    fn reset_label(&self) -> &'static str {
        "复位"
    }

    fn set_pd_override(&mut self, gains: Option<(f32, f32)>) -> bool {
        self.pd_override =
            gains.filter(|(kp, kd)| kp.is_finite() && *kp >= 0.0 && kd.is_finite() && *kd >= 0.0);
        self.control_polled_at = None;
        true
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
            self.sound = None;
        }
        self.control_polled_at = None;
        self.enabled = enabled;
        if !enabled {
            self.feedforward = Default::default();
            self.pd_override = None;
            self.review_pulse = None;
            self.commissioning_pulse = None;
            self.stop_pulse = true;
            self.reset_pulse = false;
            self.pulse_commit = None;
        }
        self.mode = mode;
        self.target = if target.is_finite() { target } else { 0.0 };
    }

    fn set_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        if self.enabled || self.feedback.valid & 16 != 0 {
            return Err("请先失能并结束校准, 再切换模式".into());
        }
        let previous = self.mode;
        if let Some(link) = &mut self.jlink {
            self.sampling.stop(link);
        }
        self.sampling.dirty = true;
        self.mode = mode;
        self.target = 0.0;
        let expected = mode.code();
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
                self.acknowledge_pulse(accepted);
                if status == 1 && feedback.mode == expected {
                    return Ok(());
                }
                if status == 3 {
                    return Err("固件不支持该模式, 或设备正被其他程序控制".into());
                }
            }
            Err("设备未确认模式切换, 请检查连接".into())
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
        if let Some(link) = &mut self.jlink {
            self.sampling
                .service(link, self.mailbox_address, self.mailbox_size);
        }
        if self.sampling.active()
            && self
                .control_polled_at
                .is_some_and(|at| at.elapsed() < Duration::from_millis(10))
        {
            return None;
        }
        self.control_polled_at = Some(Instant::now());
        self.jlink.as_ref()?;
        let reclaim = self.status == 4
            && !self.enabled
            && self.review_pulse.is_none()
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
                    let timeout = feedback_stall_timeout(
                        if session == self.session { status } else { 0 },
                        feedback,
                    );
                    if self
                        .last_feedback_at
                        .is_none_or(|at| at.elapsed() >= timeout)
                    {
                        self.last_error = Some(format!(
                            "设备反馈已停止更新. 请检查调试连接或降低通信速度\n请求序号 {}, 确认序号 {accepted}, 反馈序号 {}",
                            self.commit, feedback.sequence
                        ));
                    }
                    return None;
                }
                self.feedback = feedback;
                self.status = status;
                self.accepted_commit = accepted;
                self.acknowledge_pulse(accepted);
                self.last_feedback_at = Some(Instant::now());
                self.last_error = None;
                if status == 1 {
                    if self.feedback.parameters {
                        self.parameters.poll_diagnostics();
                    }
                    let jlink = self.jlink.as_ref().unwrap();
                    self.parameters.poll(
                        self.parameter_address,
                        self.session,
                        |address, bytes| jlink.read(address, bytes),
                        |address, bytes| jlink.write(address, bytes),
                    );
                }
                let mut sample = feedback.sample();
                sample.variables = if self.sampling.active() {
                    self.sampling.latest_variables()
                } else {
                    self.watches
                        .read(|address, bytes| self.jlink.as_ref().unwrap().read(address, bytes))
                };
                self.sampling.capture_feedback(&sample);
                Some(sample)
            }
            Err(mailbox::SnapshotError::Updating) => {
                if self
                    .last_feedback_at
                    .is_none_or(|at| at.elapsed() >= Duration::from_millis(100))
                {
                    self.last_error =
                        Some("超过 100 ms 未读到完整反馈. 请提高调试速度或降低通信频率".into());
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
    fn read_calibration(&mut self) -> Result<Option<crate::CalibrationBackup>, String> {
        self.read_backup()
    }
    fn restore_calibration(&mut self, backup: &crate::CalibrationBackup) -> Result<(), String> {
        self.restore_backup(backup)
    }

    fn commission(&mut self, action: crate::CommissioningAction) -> Result<(), String> {
        if !self.feedback.commissioning.supports(action) {
            return Err(format!("当前固件未启用{}", action.label()));
        }
        if self.enabled || self.feedback.statusword & 0x6f == 0x27 || self.feedback.valid & 16 != 0
        {
            return Err("请先失能并结束当前校准".into());
        }
        self.stop_pulse = false;
        self.reset_pulse = false;
        self.review_pulse = None;
        self.pulse_commit = None;
        self.commissioning_pulse = Some(action);
        self.control_polled_at = None;
        Ok(())
    }

    fn calibration_review(&mut self, op: crate::CalibrationReviewOp) -> Result<(), String> {
        if self.jlink.is_none() {
            return Err("J-Link 未连接".into());
        }
        if self.enabled || self.feedback.statusword & 0x6f == 0x27 || self.feedback.valid & 16 != 0
        {
            return Err("请先失能并结束当前校准".into());
        }
        self.stop_pulse = false;
        self.reset_pulse = false;
        self.commissioning_pulse = None;
        self.pulse_commit = None;
        self.review_pulse = Some(op.request_flag());
        self.sent_request = None;
        self.control_polled_at = None;
        let until = Instant::now() + Duration::from_millis(250);
        let mut confirmed = false;
        let mut unsupported = false;
        while Instant::now() < until {
            self.sent_request = None;
            self.send_command(false)?;
            std::thread::sleep(Duration::from_millis(5));
            let (buffer, feedback, status, accepted) = self.read_mailbox()?;
            self.feedback = feedback;
            self.status = status;
            self.accepted_commit = accepted;
            let session = u32::from_le_bytes(buffer[116..120].try_into().unwrap());
            if accepted != self.commit || session != self.session {
                continue;
            }
            if status == 1 {
                self.acknowledge_pulse(accepted);
                confirmed = true;
                break;
            }
            if status == 3 {
                unsupported = true;
                break;
            }
        }
        self.review_pulse = None;
        self.pulse_commit = None;
        self.sent_request = None;
        let _ = self.send_command(false);
        if unsupported {
            return if op == crate::CalibrationReviewOp::Hold {
                Ok(())
            } else {
                Err("当前固件版本较旧, 不支持校准暂存写入/废弃".into())
            };
        }
        if !confirmed {
            return if op == crate::CalibrationReviewOp::Hold {
                Ok(())
            } else {
                Err("设备未确认校准写入/废弃指令, 请检查连接".into())
            };
        }
        if op != crate::CalibrationReviewOp::Hold {
            std::thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    fn reset_fault(&mut self) {
        self.control_polled_at = None;
        self.stop_pulse = false;
        self.review_pulse = None;
        self.commissioning_pulse = None;
        self.pulse_commit = None;
        self.reset_pulse = true;
    }

    fn take_error(&mut self) -> Option<String> {
        self.last_error.take()
    }

    fn observe(&self) -> Option<DeviceReport> {
        self.jlink.as_ref()?;
        let feedback = self.feedback;
        let (calibration_progress, calibration_error) =
            decode_calibration(feedback.calibration_progress);
        Some(DeviceReport {
            commissioning: feedback.commissioning,
            control_modes: feedback.control_modes,
            faults: feedback.faults,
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
