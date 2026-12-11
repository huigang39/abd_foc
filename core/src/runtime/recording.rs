use super::{AppCommand, DeviceReport, DeviceState, RuntimeSnapshot};
use crate::{ControlMode, EventLevel, SessionEvent, SessionSink};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

type StateKey = (
    DeviceState,
    ControlMode,
    Option<String>,
    Option<crate::CommissioningAction>,
);
type ParameterKey = (u64, u32, u32, u32, bool, bool, Option<String>);

pub(super) struct Journal {
    sink: Option<Arc<dyn SessionSink>>,
    last_sequence: u64,
    state: Option<StateKey>,
    parameters: Option<ParameterKey>,
    report: Option<DeviceReport>,
    report_time: Instant,
    backup: Option<crate::CalibrationBackup>,
    control_modes: crate::ControlModes,
}

impl Default for Journal {
    fn default() -> Self {
        Self {
            sink: None,
            last_sequence: 0,
            state: None,
            parameters: None,
            report: None,
            report_time: Instant::now(),
            backup: None,
            control_modes: crate::ControlModes::default(),
        }
    }
}

impl Journal {
    pub fn install(&mut self, sink: Arc<dyn SessionSink>) {
        *self = Self {
            sink: Some(sink),
            ..Self::default()
        };
    }

    fn emit(&self, kind: &str, level: EventLevel, message: impl Into<String>, data: Value) {
        if let Some(sink) = &self.sink {
            sink.event(SessionEvent::new(kind, level, message, data));
        }
    }

    pub fn sample(&self, sample: crate::Sample) {
        if let Some(sink) = &self.sink {
            sink.sample(sample);
        }
    }

    pub fn command(&self, command: &AppCommand, mode: ControlMode) {
        if self.sink.is_none() {
            return;
        }
        let (action, data) = match command {
            AppCommand::Connect(settings) => ("connect", json!({"mode":settings.mode})),
            AppCommand::Disconnect => ("disconnect", json!({})),
            AppCommand::Shutdown => ("shutdown", json!({})),
            AppCommand::Enable => ("enable", json!({})),
            AppCommand::Disable => ("disable", json!({})),
            AppCommand::SetTarget(value) => {
                ("set_target", json!({"value":value,"unit":self.unit(mode)}))
            }
            AppCommand::SetMotionTarget { target, feedforward } => (
                "set_motion_target", json!({"value":target,"unit":self.unit(mode),"feedforward":feedforward}),
            ),
            AppCommand::SetFeedforward(value) => ("set_feedforward", json!({"feedforward":value})),
            AppCommand::SetSensorless(enabled) => ("set_sensorless", json!({"sensorless":enabled})),
            AppCommand::SetMode(value) => ("set_mode", json!({"mode":value})),
            AppCommand::StartWaveform(config) => (
                "start_waveform",
                json!({"config":config,"unit":self.unit(mode)}),
            ),
            AppCommand::StopWaveform => ("stop_waveform", json!({})),
            AppCommand::StartSound(playback) => ("start_sound", json!({"name":playback.name,
                "track":playback.track.name,"amplitudeA":playback.amplitude_a,
                "transpose":playback.transpose,"rate":playback.rate,"volume":playback.volume,"durationUs":playback.track.duration_us})),
            AppCommand::SetSoundRate(rate) => ("sound_rate", json!({"rate":rate})),
            AppCommand::SeekSound(position_us) => ("sound_seek", json!({"positionUs":position_us})),
            AppCommand::SetSoundAmplitude(amplitude_a) => ("sound_amplitude", json!({"amplitudeA":amplitude_a})),
            AppCommand::SetSoundPaused(paused) => ("sound_pause", json!({"paused":paused})),
            AppCommand::SetSoundSynthesis(settings) => ("sound_synthesis", json!({"settings":settings})),
            AppCommand::SetSoundInjection(injection) => ("sound_injection", json!({"injection":injection})),
            AppCommand::SetSoundVolume(volume) => ("sound_volume", json!({"volume":volume})),
            AppCommand::SetSoundTranspose(transpose) => ("sound_transpose", json!({"semitones":transpose})),
            AppCommand::StopSound => ("stop_sound", json!({})),
            AppCommand::ResetFault => ("reset_fault", json!({})),
            AppCommand::ResetTarget => ("reset_target", json!({})),
            AppCommand::Commission(action) => (
                "commission",
                json!({"action":format!("{action:?}"),"label":action.label()}),
            ),
            AppCommand::ConfirmCalibration => ("confirm_calibration", json!({})),
            AppCommand::DiscardCalibration => ("discard_calibration", json!({})),
            AppCommand::ConfirmGravity => ("confirm_gravity", json!({})),
            AppCommand::DiscardGravity => ("discard_gravity", json!({})),
            AppCommand::SetMotorGeometry { pole_pairs, ratio } => (
                "motor_geometry",
                json!({"polePairs":pole_pairs,"ratio":ratio}),
            ),
            AppCommand::RestoreCalibration(backup) => {
                ("restore_calibration", json!({"backup":backup}))
            }
            AppCommand::Parameters(action) => ("parameters", json!({"action":action})),
            AppCommand::SetSampleRate(hz) => ("sample_rate", json!({"hz":hz})),
            AppCommand::SetHighSpeedSampling(enabled) => ("high_speed_sampling", json!({"enabled":enabled})),
            AppCommand::SetSamplingChannels(channels) => {
                ("sampling_channels", json!({"channels":channels}))
            }
            AppCommand::SetConnection { probe, speed_khz } => (
                "connection_settings",
                json!({"probe":probe,"speed_khz":speed_khz}),
            ),
            AppCommand::SetWatches(variables) => (
                "watch_variables",
                json!({"variables":variables.iter().map(|v|v.as_ref()).collect::<Vec<_>>()}),
            ),
            AppCommand::SetDisplayUnits(units) => ("display_units", json!({"units":units})),
            AppCommand::CaptureGravityReference => ("capture_gravity_reference", json!({})),
            AppCommand::StartGravityIdentification(cfg) => (
                "start_gravity_identification",
                json!({"centerRad":cfg.center_rad,"maxSwingRad":cfg.max_swing_rad,"rampSpeedRadS":cfg.ramp_speed_rad_s,"holdS":cfg.hold_s}),
            ),
            AppCommand::SetGravityModel(model) => ("set_gravity_model", json!({"model":model})),
            AppCommand::StartGravityCompensation(cfg) => (
                "start_gravity_compensation",
                json!({"model":cfg.model,"damping":cfg.damping,"maxEffort":cfg.max_effort}),
            ),
            AppCommand::UpdateGravityCompensation(cfg) => (
                "update_gravity_compensation",
                json!({"model":cfg.model,"damping":cfg.damping,"maxEffort":cfg.max_effort}),
            ),
            AppCommand::StopGravity => ("stop_gravity", json!({})),
            AppCommand::SetSampleSink(_)
            | AppCommand::SetSessionSink(_)
            | AppCommand::SetCalibrationStore(_) => return,
        };
        self.emit(
            "operation",
            EventLevel::Info,
            action,
            json!({"phase":"requested","mode":mode,"arguments":data}),
        );
    }

    pub fn output(&self, enabled: bool, mode: ControlMode, value: f64) {
        if self.sink.is_some() {
            self.emit(
                "output",
                EventLevel::Info,
                "给定已提交",
                json!({"enabled":enabled,"mode":mode,"value":value,"unit":self.unit(mode)}),
            );
        }
    }

    pub fn publish(&mut self, state: &RuntimeSnapshot, report: Option<DeviceReport>) {
        self.control_modes = state.control_modes;
        let Some(sink) = &self.sink else {
            return;
        };
        for log in state
            .logs
            .iter()
            .filter(|log| log.sequence > self.last_sequence)
        {
            sink.event(SessionEvent {
                timestamp: log.timestamp,
                kind: "log".into(),
                level: log.level,
                message: log.message.clone(),
                data: json!({"sequence":log.sequence}),
            });
        }
        self.last_sequence = state.sequence;
        let key = (
            state.state,
            state.mode,
            state.fault.clone(),
            state.active_calibration,
        );
        if self.state.as_ref() != Some(&key) {
            self.emit(
                "state",
                EventLevel::Info,
                state.state.label(),
                json!({
                    "state":format!("{:?}",state.state), "mode":state.mode, "fault":state.fault,
                    "target":state.target, "unit":self.unit(state.mode),
                    "calibration":state.active_calibration.map(|a|format!("{a:?}")),
                }),
            );
            self.state = Some(key);
        }
        if let Some(report) = report {
            let mut previous = self.report;
            if let Some(previous) = &mut previous {
                previous.calibration_progress = report.calibration_progress;
            }
            if previous != Some(report)
                || (self.report != Some(report)
                    && self.report_time.elapsed() >= Duration::from_millis(100))
            {
                self.emit("device_report", if report.faults != 0 || report.calibration_error != 0 { EventLevel::Warning } else { EventLevel::Info }, "设备状态", json!({
                    "faults":report.faults,"statusword":report.statusword,"mode":report.mode,"valid":report.valid,
                    "calibrating":report.calibrating,"calibrated":report.calibrated,
                    "calibration_progress":report.calibration_progress,"calibration_error":report.calibration_error,
                    "commissioning":report.commissioning.actions().map(|a|format!("{a:?}")).collect::<Vec<_>>(),
                    "control_modes":report.control_modes.modes().collect::<Vec<_>>(),
                }));
                self.report = Some(report);
                self.report_time = Instant::now();
            }
        } else {
            self.report = None;
        }
        let p = &state.parameters;
        let key = (
            p.operation,
            p.boot,
            p.revision,
            p.saved_revision,
            p.busy,
            p.available,
            p.error.clone(),
        );
        if self.parameters.as_ref() != Some(&key) {
            self.emit(
                "parameters",
                if p.error.is_some() {
                    EventLevel::Error
                } else {
                    EventLevel::Info
                },
                p.error.as_deref().unwrap_or("设备参数"),
                json!(p),
            );
            self.parameters = Some(key);
        }
        if self.backup != state.calibration_backup {
            self.emit(
                "calibration_backup",
                EventLevel::Info,
                "校准结果",
                json!(state.calibration_backup),
            );
            self.backup = state.calibration_backup.clone();
        }
    }
    fn unit(&self, mode: ControlMode) -> &'static str {
        mode.target_unit(self.control_modes)
    }
}
