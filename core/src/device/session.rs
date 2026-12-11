use crate::{
    CalibrationBackup, CommissioningAction, CommissioningCapabilities, ControlMode, ControlModes,
    MemoryVariable, ParameterAction, ParameterSnapshot, VariableReading,
    driver_diagnostics::DriverDiagnostics, session_share::SessionIdentity, sound::Tone,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub const DEFAULT_SAMPLE_RATE_HZ: u32 = 100;
pub const FAULT_ELECTRICAL_OFFSET: u32 = 2048;

#[derive(Clone, Debug, Default)]
pub struct Sample {
    pub captured_at: Option<Instant>,
    pub channels: Arc<[f64]>,
    pub variables: Arc<[VariableReading]>,
    pub session: u64,
    pub time: f64,
    pub iq_a: f64,
    pub speed_rpm: f64,
    pub target_rpm: f64,
    pub bus_v: f64,
    pub motor_position_rad: f64,
    pub output_position_rad: f64,
    pub position_rad: Option<f64>,
    pub electrical_angle_rad: Option<f64>,
    pub electromagnetic_torque_nm: Option<f64>,
    pub load_torque_nm: Option<f64>,
    pub inverter_temperature_c: Option<f64>,
    pub motor_temperature_c: Option<f64>,
    pub temperature_protection: u32,
    pub temperature_warnings: u32,
    pub command_speed_rpm: Option<f64>,
    pub command_iq_a: Option<f64>,
    pub command_position_rad: Option<f64>,
    pub command_torque_nm: Option<f64>,
    pub command_mode: Option<i8>,
    pub command_controlword: Option<u16>,
    pub command_sequence: Option<u32>,
    pub command_live: Option<bool>,
    pub device_sequence: u32,
    pub device_time_us: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum CalibrationReviewOp {
    Hold,
    Commit,
    Discard,
}

impl CalibrationReviewOp {
    pub const fn request_flag(self) -> u8 {
        match self {
            Self::Commit => 130,
            Self::Discard => 131,
            Self::Hold => 132,
        }
    }

    pub const fn neo_special(self) -> u8 {
        match self {
            Self::Commit => 12,
            Self::Discard => 13,
            Self::Hold => 14,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventLevel {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MotionFeedforward {
    pub velocity_rpm: f64,
    pub effort: f64,
}

impl MotionFeedforward {
    pub fn validate(self, mode: ControlMode) -> Result<(), String> {
        if [self.velocity_rpm, self.effort]
            .iter()
            .any(|v| !v.is_finite() || v.abs() > f32::MAX as f64)
        {
            return Err("前馈必须是可表示的有限数值".into());
        }
        let position = matches!(mode, ControlMode::Pp | ControlMode::Csp | ControlMode::Pd);
        let velocity = matches!(mode, ControlMode::Speed | ControlMode::Pv);
        if (!position && self.velocity_rpm != 0.0) || (!position && !velocity && self.effort != 0.0)
        {
            return Err("当前模式不支持这些前馈".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeviceReport {
    pub commissioning: CommissioningCapabilities,
    pub control_modes: ControlModes,
    pub faults: u32,
    pub statusword: u16,
    pub mode: i8,
    pub valid: u8,
    pub calibrating: bool,
    pub calibrated: bool,
    pub calibration_progress: f32,
    pub calibration_error: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct RuntimeSettings {
    pub mode: ControlMode,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            mode: ControlMode::Current,
        }
    }
}

pub trait DevicePort: Send + 'static {
    fn session_identity(&self) -> Option<SessionIdentity> {
        None
    }
    fn read_memory(&self, _address: u32, _len: usize) -> Result<Vec<u8>, String> {
        Err("当前通信方式不支持直接内存读取".into())
    }
    fn write_memory(&self, _address: u32, _bytes: &[u8]) -> Result<(), String> {
        Err("当前通信方式不支持直接内存写入".into())
    }
    fn read_sdo(&self, _slave: u16, _index: u16, _sub: u8) -> Result<Vec<u8>, String> {
        Err("当前通信方式不支持 CoE SDO 读取".into())
    }
    fn write_sdo(&self, _slave: u16, _index: u16, _sub: u8, _bytes: &[u8]) -> Result<(), String> {
        Err("当前通信方式不支持 CoE SDO 写入".into())
    }
    fn firmware_build(&mut self) -> Option<String> {
        None
    }
    fn sensorless_supported(&self) -> bool {
        false
    }
    fn sensorless(&self) -> bool {
        false
    }
    fn set_sensorless(&mut self, _enabled: bool) -> Result<(), String> {
        Err("当前固件未提供无感运行".into())
    }
    fn sound_supported(&self) -> bool {
        false
    }
    fn sound_options_supported(&self) -> bool {
        false
    }
    fn sound_synthesis_supported(&self) -> bool {
        false
    }
    fn set_sound(&mut self, tone: Option<Tone>) -> Result<(), String> {
        if tone.is_some() {
            Err("当前通信固件未提供 MIDI 播放".into())
        } else {
            Ok(())
        }
    }
    fn calibration_status_supported(&self) -> bool {
        true
    }
    fn set_high_speed_sampling(&mut self, _enabled: bool) {}
    fn set_sample_rate(&mut self, _hz: u32) {}
    fn set_sampling_channels(&mut self, _channels: Vec<String>) {}
    fn sampling_status(&self) -> SamplingStatus {
        SamplingStatus::default()
    }
    fn sampling_poll_interval(&self) -> Option<Duration> {
        None
    }
    fn take_sample_batch(&mut self) -> Option<Vec<Sample>> {
        None
    }
    fn driver_diagnostics(&self) -> DriverDiagnostics {
        DriverDiagnostics::default()
    }
    fn parameters(&mut self, _: ParameterAction) -> Result<(), String> {
        Err("当前连接未提供在线配参, 请使用支持配参的 J-Link 固件".into())
    }
    fn parameter_snapshot(&self) -> ParameterSnapshot {
        ParameterSnapshot::default()
    }
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String>;
    fn disconnect(&mut self);
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64);
    fn set_pd_override(&mut self, _gains: Option<(f32, f32)>) -> bool {
        false
    }
    fn set_feedforward(
        &mut self,
        mode: ControlMode,
        value: MotionFeedforward,
    ) -> Result<(), String> {
        value.validate(mode)?;
        if value != MotionFeedforward::default() {
            return Err("当前连接未提供前馈控制".into());
        }
        Ok(())
    }
    fn poll(&mut self, dt: f64) -> Option<Sample>;
    fn take_error(&mut self) -> Option<String> {
        None
    }
    fn fault_message(&self) -> Option<String> {
        None
    }
    fn commission(&mut self, _: CommissioningAction) -> Result<(), String> {
        Err("当前固件未提供此操作".into())
    }
    fn calibration_review(&mut self, _op: CalibrationReviewOp) -> Result<(), String> {
        Ok(())
    }
    fn calibration_key(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn read_calibration(&mut self) -> Result<Option<CalibrationBackup>, String> {
        Ok(None)
    }
    fn restore_calibration(&mut self, _: &CalibrationBackup) -> Result<(), String> {
        Err("当前固件不支持校准恢复".into())
    }
    fn reset_fault(&mut self) {}
    fn reset_target(&mut self) -> Result<(), String> {
        Err("当前通信固件未提供重启指令".into())
    }
    fn reset_label(&self) -> &'static str {
        "重启"
    }
    fn observe(&self) -> Option<DeviceReport> {
        None
    }
    fn set_connection(&mut self, _probe: Option<u32>, _speed_khz: u32) {}
    fn set_watches(&mut self, _variables: Vec<Arc<MemoryVariable>>) {}
    fn set_mode(&mut self, _mode: ControlMode) -> Result<(), String> {
        Err("当前通信方式不支持在线切换模式".into())
    }
}

pub trait SampleSink: Send + 'static {
    fn record(&mut self, sample: Sample) -> Result<(), String>;
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct SamplingStatus {
    pub hss: bool,
    pub requested_hz: u32,
    pub active_hz: u32,
    pub swd_khz: u32,
    pub actual_hz: f64,
    pub frames: u64,
    pub long_intervals: u64,
    pub max_interval_us: u32,
    pub channels: usize,
    pub bytes: u64,
    pub display_dropped: u64,
    pub warning: Option<String>,
}

pub mod wait {
    pub use rtlink::duration::DeadlineWaiter;
}

pub mod recording {
    use super::{EventLevel, Sample};
    use serde_json::Value;
    use std::time::SystemTime;

    #[derive(Clone, Debug)]
    pub struct SessionEvent {
        pub timestamp: SystemTime,
        pub kind: String,
        pub level: EventLevel,
        pub message: String,
        pub data: Value,
    }

    impl SessionEvent {
        pub fn new(kind: &str, level: EventLevel, message: impl Into<String>, data: Value) -> Self {
            Self {
                timestamp: SystemTime::now(),
                kind: kind.into(),
                level,
                message: crate::diagnostics::ascii_punctuation(&message.into()),
                data,
            }
        }
    }

    pub trait SessionSink: Send + Sync + 'static {
        fn event(&self, event: SessionEvent);
        fn sample(&self, sample: Sample);
    }
}

pub use recording::{SessionEvent, SessionSink};
