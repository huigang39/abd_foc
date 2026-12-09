use super::{
    Workbench, ethercat::Ethercat, jlink::JlinkSetup, sampling::SampleRateMeter, waveform,
};
use abd_core::*;
use std::collections::VecDeque;

pub(crate) struct RuntimeSession {
    pub ethercat: Ethercat,
    pub jlink: JlinkSetup,
    pub core: CoreHandle,
    pub snapshot: RuntimeSnapshot,
    pub archived_logs: VecDeque<(String, RuntimeEvent)>,
    pub(super) last_runtime_sequence: u64,
    pub parameter_editor: crate::views::parameters::Editor,
    pub torque_loop_stash: Option<Vec<(ParameterKey, ParameterValue)>>,
    pub target: f64,
    pub feedforward: abd_core::MotionFeedforward,
    pub waveform: waveform::Editor,
    pub sound: super::sound::Editor,
    pub gravity: crate::views::operation::gravity::GravityEditor,
    pub settings: RuntimeSettings,
    pub(super) sample_rate_hz: u32,
    pub(super) high_speed_sampling: bool,
    pub(super) sample_rate_meter: SampleRateMeter,
    pub transport: rtlink::TransportKind,
    pub probe: Option<u32>,
    pub probes: Vec<u32>,
    pub debug_speed_khz: u32,
}

impl Workbench {
    pub fn busy(&self) -> bool {
        self.jobs.busy()
            || self.runtime.ethercat.snapshot.busy
            || self.simulation.exporting
            || self.simulation.preparing
    }

    pub fn connected(&self) -> bool {
        self.runtime.snapshot.state != DeviceState::Disconnected
    }

    pub fn jlink_connected(&self) -> bool {
        self.runtime.transport == rtlink::TransportKind::Jlink && self.connected()
    }

    pub(super) fn change_runtime_transport(&mut self, transport: rtlink::TransportKind) {
        if self.runtime.transport == transport
            || self.connected()
            || self.runtime.ethercat.snapshot.connected
            || self.busy()
        {
            return;
        }
        self.runtime.transport = transport;
        self.select_runtime_transport();
    }

    pub(crate) fn select_runtime_transport(&mut self) {
        let device: Box<dyn DevicePort> = match self.runtime.transport {
            rtlink::TransportKind::Ethercat => {
                Box::new(rtlink::ethercat::device::EthercatDevice::new(
                    self.runtime.ethercat.controller.clone(),
                ))
            }
            _ => Box::new(rtlink::jlink::JlinkDevice::with_target(
                self.runtime.jlink.target,
            )),
        };
        let previous = self.runtime.core.snapshot();
        let source = previous.source.clone();
        self.runtime.archived_logs.extend(previous.logs.into_iter().map(|event| (source.clone(), event)));
        self.runtime.core = CoreHandle::start(device);
        let sink = self.recording.handle(self.recording_source());
        let sink = if self.runtime.transport == rtlink::TransportKind::Ethercat {
            sink.events_only()
        } else {
            sink
        };
        self.command(AppCommand::SetSessionSink(std::sync::Arc::new(sink)));
        self.reset_watch_transport();
        self.runtime.jlink.sampling_channels.clear();
        self.sync_watches();
        self.runtime.sample_rate_meter = Default::default();
        self.command(AppCommand::SetSampleRate(self.runtime.sample_rate_hz));
        self.command(AppCommand::SetHighSpeedSampling(self.runtime.high_speed_sampling));
        self.runtime.snapshot = RuntimeSnapshot::default();
        self.runtime.torque_loop_stash = None;
        self.runtime.last_runtime_sequence = 0;
        self.runtime.target = 0.0;
        self.runtime.feedforward = Default::default();
        self.command(AppCommand::SetCalibrationStore(Box::new(
            crate::store::calibration::LocalCalibrationStore::default(),
        )));
        if self.runtime.transport == rtlink::TransportKind::Jlink {
            self.command(AppCommand::SetSampleSink(self.scope.history.sink()));
            self.push_connection();
        }
    }

    pub fn sampling(&self) -> bool {
        match self.runtime.transport {
            rtlink::TransportKind::Jlink => self.connected(),
            rtlink::TransportKind::Ethercat => self.runtime.ethercat.snapshot.running,
            rtlink::TransportKind::CanFd => false,
        }
    }

    pub fn telemetry(&self) -> Sample {
        if self.runtime.transport == rtlink::TransportKind::Ethercat {
            self.runtime.ethercat.snapshot.telemetry.clone()
        } else {
            self.runtime.snapshot.telemetry.clone()
        }
    }

    pub fn command(&mut self, cmd: AppCommand) {
        if matches!(
            cmd,
            AppCommand::Enable
                | AppCommand::StartWaveform(_)
                | AppCommand::StartSound(_)
                | AppCommand::StartGravityIdentification(_)
                | AppCommand::StartGravityCompensation(_)
                | AppCommand::Commission(_)
        )
            && let Some(error) = self.recording.status().error.or_else(|| self.scope.history.recording_error())
        {
            self.runtime_message(error, true);
            return;
        }
        if matches!(cmd, AppCommand::StartWaveform(_)) {
            if let Err(error) = self.runtime.feedforward.validate(self.runtime.settings.mode).and_then(|_|
                self.runtime.core.send(AppCommand::SetFeedforward(self.runtime.feedforward))) {
                self.runtime_message(error, true);
                return;
            }
        }
        if matches!(cmd, AppCommand::Connect(_)) {
            self.record_context("connect_requested");
        }
        if matches!(cmd, AppCommand::SetTarget(_) | AppCommand::SetMotionTarget { .. } | AppCommand::StartWaveform(_))
            && let Err(error) = self
                .runtime
                .core
                .send(AppCommand::SetDisplayUnits(self.scope.view.units))
        {
            self.runtime_message(error, true);
            return;
        }
        if let Err(e) = self.runtime.core.send(cmd) {
            self.runtime_message(e, true);
        }
    }

    pub fn refresh_probes(&mut self) {
        if self.connected() {
            return;
        }
        self.runtime.probes = rtlink::jlink::list_probes();
        if self
            .runtime
            .probe
            .is_none_or(|serial| !self.runtime.probes.contains(&serial))
        {
            self.runtime.probe = self.runtime.probes.first().copied();
        }
        self.push_connection();
    }

    pub fn push_connection(&mut self) {
        self.command(AppCommand::SetConnection {
            probe: self.runtime.probe,
            speed_khz: self.runtime.debug_speed_khz,
        });
    }
}
