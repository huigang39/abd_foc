pub(in crate::app) mod ethercat;
pub(crate) mod gui_bridge;
pub(in crate::app) mod jlink;

pub(in crate::app) mod runtime {
    use crate::app::{
        Workbench, ethercat::Ethercat, jlink::JlinkSetup, sampling::SampleRateMeter, waveform,
    };
    use abd_core::*;
    use std::collections::VecDeque;

    pub(crate) struct RuntimeSession {
        pub ethercat: Ethercat,
        pub gui_bridge: super::gui_bridge::GuiBridgeState,
        pub jlink: JlinkSetup,
        pub core: CoreHandle,
        pub snapshot: RuntimeSnapshot,
        pub archived_logs: VecDeque<(String, RuntimeEvent)>,
        pub(in crate::app) last_runtime_sequence: u64,
        pub parameter_editor: crate::views::parameters::Editor,
        pub torque_loop_stash: Option<Vec<(ParameterKey, ParameterValue)>>,
        pub target: f64,
        pub feedforward: abd_core::MotionFeedforward,
        pub waveform: waveform::Editor,
        pub sound: crate::app::sound::Editor,
        pub gravity: crate::views::operation::gravity::GravityEditor,
        pub settings: RuntimeSettings,
        pub(in crate::app) sample_rate_hz: u32,
        pub(in crate::app) high_speed_sampling: bool,
        pub(in crate::app) sample_rate_meter: SampleRateMeter,
        pub transport: abd_core::TransportKind,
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
            self.runtime.transport == abd_core::TransportKind::Jlink && self.connected()
        }

        pub(in crate::app) fn change_runtime_transport(&mut self, transport: abd_core::TransportKind) {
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
                abd_core::TransportKind::Ethercat => {
                    Box::new(abd_core::ethercat::device::EthercatDevice::new(
                        self.runtime.ethercat.controller.clone(),
                    ))
                }
                _ => Box::new(abd_core::jlink::JlinkDevice::with_target(
                    self.runtime.jlink.target,
                )),
            };
            let previous = self.runtime.core.snapshot();
            let source = previous.source.clone();
            self.runtime.archived_logs.extend(previous.logs.into_iter().map(|event| (source.clone(), event)));
            self.runtime.core = CoreHandle::start(device);
            let sink = self.recording.handle(self.recording_source());
            let sink = if self.runtime.transport == abd_core::TransportKind::Ethercat {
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
            self.sync_motor_geometry();
            if self.runtime.transport == abd_core::TransportKind::Jlink {
                self.command(AppCommand::SetSampleSink(self.scope.history.sink()));
                self.push_connection();
            }
        }

        pub fn sampling(&self) -> bool {
            self.native_sampling() || self.gui_bridge_active()
        }

        pub fn telemetry(&self) -> Sample {
            if !self.native_sampling() && self.runtime.gui_bridge.latest_sample.session != 0 {
                self.runtime.gui_bridge.latest_sample.clone()
            } else if self.runtime.transport == abd_core::TransportKind::Ethercat {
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
            if matches!(cmd, AppCommand::StartWaveform(_))
                && let Err(error) = self.runtime.feedforward.validate(self.runtime.settings.mode).and_then(|_|
                    self.runtime.core.send(AppCommand::SetFeedforward(self.runtime.feedforward))) {
                    self.runtime_message(error, true);
                    return;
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
            self.runtime.probes = abd_core::jlink::list_probes();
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

        pub fn motor_geometry(&self) -> (f64, f64) {
            if let Some(config) = self.configuration.project.configuration.as_ref() {
                let actuator = abd_core::actuator::selected(&config.0);
                let pole_pairs = actuator["motor"]["polePairs"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v >= 1.0)
                    .unwrap_or(0.0);
                let ratio = actuator["reducer"]["ratio"]
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(1.0);
                return (pole_pairs, ratio);
            }
            (0.0, 1.0)
        }

        pub fn sync_motor_geometry(&mut self) {
            let (pole_pairs, ratio) = self.motor_geometry();
            let _ = self
                .runtime
                .core
                .send(AppCommand::SetMotorGeometry { pole_pairs, ratio });
        }
    }
}

pub(in crate::app) mod sampling {
    use crate::app::Workbench;
    use crate::gui;
    use crate::theme::*;
    use abd_core::{AppCommand, Sample};
    use std::{
        collections::VecDeque,
        time::{Duration, Instant},
    };

    #[derive(Default)]
    pub(in crate::app) struct SampleRateMeter {
        session: Option<u64>,
        times: VecDeque<f64>,
        received_at: Option<Instant>,
    }

    impl SampleRateMeter {
        pub fn observe(&mut self, samples: &[Sample], now: Instant) {
            for sample in samples {
                if !sample.time.is_finite() || sample.time < 0.0 {
                    continue;
                }
                if self.session != Some(sample.session)
                    || self.times.back().is_some_and(|last| sample.time < *last)
                {
                    self.times.clear();
                    self.session = Some(sample.session);
                }
                if self.times.back() == Some(&sample.time) {
                    continue;
                }
                self.times.push_back(sample.time);
                self.received_at = Some(now);
                while self.times.len() > 2
                    && (sample.time - self.times[0] > 2.0
                        || self.times.len() > abd_core::MAX_SAMPLE_RATE_HZ as usize * 2 + 2)
                {
                    self.times.pop_front();
                }
            }
        }

        pub fn hz(&self, now: Instant) -> Option<f64> {
            if now.saturating_duration_since(self.received_at?) > Duration::from_secs(2)
                || self.times.len() < 2
            {
                return None;
            }
            let elapsed = self.times.back()? - self.times.front()?;
            (elapsed > 0.0).then(|| (self.times.len() - 1) as f64 / elapsed)
        }
    }

    impl Workbench {
        pub(crate) fn sampling_frequency_control(&mut self, ui: &mut gui::Ui) {
            let ethercat = self.runtime.transport == abd_core::TransportKind::Ethercat;
            let mut hz = if ethercat {
                self.ethercat_frequency_hz()
            } else {
                self.runtime.sample_rate_hz as f64
            };
            let actual = self
                .sampling()
                .then(|| self.runtime.sample_rate_meter.hz(Instant::now()))
                .flatten();
            let editable = !ethercat || (!self.runtime.ethercat.snapshot.running && !self.busy());
            let mut input = ui
                .native
                .number_input(
                    &mut hz,
                    if ethercat {
                        10.0..=10_000.0
                    } else {
                        1.0..=abd_core::MAX_SAMPLE_RATE_HZ as f64
                    },
                )
                .w(84)
                .h(CONTROL_HEIGHT)
                .decimals(1)
                .trim_zeros()
                .steppers_hidden()
                .commit_on_enter()
                .aria_label("采样频率")
                .disabled(!editable)
                .tooltip(if editable {
                    "输入目标采样频率, 按 Enter 确认; 连接采样时显示实际采样频率"
                } else {
                    "实际采样频率; 停止 EtherCAT 通信后可调整"
                });
            if let Some(actual_hz) = actual {
                input = input.idle_text(format!("{actual_hz:.0}"));
            }
            let response = input.response();
            ui.native.text("Hz").text_size(SMALL_SIZE).muted();
            if response.changed() {
                self.runtime.sample_rate_meter = Default::default();
                if ethercat {
                    self.set_ethercat_frequency_hz(hz);
                } else {
                    self.runtime.sample_rate_hz = hz.round() as u32;
                    self.command(AppCommand::SetSampleRate(self.runtime.sample_rate_hz));
                    if let Err(error) = crate::store::save_sample_rate_hz(self.runtime.sample_rate_hz) {
                        self.runtime_message(error, true);
                    }
                }
            }
        }

        pub(crate) fn sampling_controls(&mut self, ui: &mut gui::Ui) {
            self.sampling_frequency_control(ui);
            let ethercat = self.runtime.transport == abd_core::TransportKind::Ethercat;
            if ethercat {
                let label = self
                    .runtime
                    .ethercat
                    .snapshot
                    .cycle_stats
                    .feedback_hz
                    .map_or_else(|| "反馈 — Hz".to_owned(), |hz| format!("反馈 {hz:.0} Hz"));
                crate::widgets::info(
                    ui,
                    &format!("{label}\n根据固件反馈序号统计的新反馈频率, 重复反馈不计为更新"),
                );
            } else if self.runtime.transport == abd_core::TransportKind::Jlink {
                let enabled = !self.busy() && !self.runtime.snapshot.parameters.busy;
                let changed = ui.add_enabled_ui(enabled, |ui| {
                    crate::widgets::segmented(ui, &mut self.runtime.high_speed_sampling, &[(false, "DMR"), (true, "HSS")])
                }).inner;
                if changed {
                    self.command(AppCommand::SetHighSpeedSampling(self.runtime.high_speed_sampling));
                    self.runtime.sample_rate_meter = Default::default();
                    if let Err(error) = crate::store::save_high_speed_sampling(self.runtime.high_speed_sampling) {
                        self.runtime_message(error, true);
                    }
                }
                let status = &self.runtime.snapshot.sampling;
                if let Some(warning) = &status.warning {
                    let color = gui::color(warn(ui.ctx()));
                    ui.native.icon(crate::toolkit::IconName::Info).text_color(color).tooltip(warning);
                } else {
                    let mut notes = Vec::new();
                    if status.active_hz > 0 && status.active_hz != status.requested_hz {
                        notes.push(format!("HSS 已自动调整为 {} Hz (请求 {} Hz)", status.active_hz, status.requested_hz));
                    }
                    if status.swd_khz > 0 && status.swd_khz != self.runtime.debug_speed_khz {
                        notes.push(format!("SWD 已自动调整为 {} kHz (设置 {} kHz)", status.swd_khz, self.runtime.debug_speed_khz));
                    }
                    if !notes.is_empty() {
                        let color = gui::color(muted(ui.ctx()));
                        ui.native.icon(crate::toolkit::IconName::Info).text_color(color).tooltip(notes.join("\n"));
                    }
                }

            }
        }
    }


}

pub(crate) mod sound {
    use abd_core::sound::{Playback, Song};
    use std::{io::Read, path::Path, sync::mpsc};

    type LoadResult = Result<Option<(String, Song)>, String>;

    pub(crate) struct PianoView {
        pub start_s: f64,
        pub span_s: f64,
        pub follow: bool,
        pub dragging: bool,
        pub visible: bool,
    }

    impl Default for PianoView {
        fn default() -> Self {
            Self { start_s: 0.0, span_s: 16.0, follow: true, dragging: false, visible: false }
        }
    }

    pub(crate) struct Editor {
        pub injection: abd_core::sound::Injection,
        pub synthesis: abd_core::sound::Synthesis,
        pub roll: PianoView,
        pub name: String,
        pub song: Option<Song>,
        pub track: usize,
        pub amplitude_a: f64,
        pub transpose: f32,
        pub rate: f32,
        pub volume: f32,
        pub position_us: u64,
        pub error: Option<String>,
        was_playing: bool,
        stopping: bool,
        pending: Option<mpsc::Receiver<LoadResult>>,
    }

    impl Default for Editor {
        fn default() -> Self {
            let mut editor = Self { name: String::new(), song: None, track: 0, amplitude_a: 0.25,
                synthesis: Default::default(), injection: Default::default(), roll: Default::default(),
                transpose: 0.0, rate: 1.0, volume: 1.0, position_us: 0, error: None,
                was_playing: false, stopping: false, pending: None };
            editor.select_demo();
            editor
        }
    }

    impl Editor {
        pub fn select_demo(&mut self) {
            if self.loading() { return; }
            match Song::parse(include_bytes!("../../../../assets/midi/nokia.mid")) {
                Ok(song) => self.set_song("Nokia 经典铃声".into(), song),
                Err(error) => self.error = Some(error),
            }
        }

        fn set_song(&mut self, name: String, song: Song) {
            self.name = name;
            self.reset_position();
            self.track = song.tracks.iter().position(|track| !track.segments.is_empty()).unwrap_or(0);
            self.song = Some(song);
            self.error = None;
        }

        pub fn loading(&self) -> bool { self.pending.is_some() }

        pub fn stopping(&self) -> bool { self.stopping }

        pub fn sync_playback(&mut self, status: Option<&abd_core::sound::Status>) {
            match status {
                Some(status) if !self.stopping => self.position_us = status.elapsed_us,
                None => {
                    if self.was_playing || self.stopping { self.position_us = 0; }
                    self.stopping = false;
                }
                _ => {}
            }
            self.was_playing = status.is_some();
        }

        pub fn reset_position(&mut self) {
            self.position_us = 0;
            self.roll.start_s = 0.0;
            self.stopping = self.was_playing;
        }

        pub fn select_file(&mut self) {
            if self.loading() { return; }
            let (tx, rx) = mpsc::sync_channel(1);
            self.error = None;
            match std::thread::Builder::new().name("midi-file".into()).spawn(move || {
                let result = rfd::FileDialog::new()
                    .set_title("选择 MIDI 文件")
                    .add_filter("MIDI", &["mid", "midi"])
                    .pick_file()
                    .map(|path| read_song(&path))
                    .transpose();
                let _ = tx.send(result);
            }) {
                Ok(_) => self.pending = Some(rx),
                Err(error) => self.error = Some(format!("无法打开 MIDI 文件选择框: {error}")),
            }
        }

        pub fn poll(&mut self) -> bool {
            let Some(rx) = &self.pending else { return false; };
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return false,
                Err(mpsc::TryRecvError::Disconnected) => Err("MIDI 文件读取已中断".into()),
            };
            self.pending = None;
            match result {
                Ok(Some((name, song))) => {
                    self.set_song(name, song);
                    true
                }
                Ok(None) => false,
                Err(error) => {
                    self.error = Some(error);
                    false
                }
            }
        }

        pub fn playback(&self) -> Result<Playback, String> {
            let track = self.song.as_ref().and_then(|song| song.tracks.get(self.track)).ok_or("请选择 MIDI 文件和轨道")?.clone();
            let playback = Playback { synthesis: self.synthesis, injection: self.injection, name: self.name.clone(), track, amplitude_a: self.amplitude_a as f32,
                transpose: self.transpose.round() as i8, rate: self.rate as f64, volume: self.volume };
            playback.validate()?;
            Ok(playback)
        }
    }

    fn read_song(path: &Path) -> Result<(String, Song), String> {
        let mut bytes = Vec::new();
        std::fs::File::open(path).map_err(|error| error.to_string())?
            .take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes).map_err(|error| error.to_string())?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok((name, Song::parse(&bytes)?))
    }
}

pub(crate) mod waveform {
    use abd_core::{ControlMode, waveform::Config};

    pub(crate) struct Editor {
        pub selected: bool,
        pub settings_open: bool,
        pub speed: Config,
        pub current: Config,
        pub pd: Config,
    }

    impl Default for Editor {
        fn default() -> Self {
            Self {
                selected: false,
                settings_open: false,
                speed: Config::for_mode(ControlMode::Speed),
                current: Config::for_mode(ControlMode::Current),
                pd: Config::for_mode(ControlMode::Pd),
            }
        }
    }

    impl Editor {
        pub fn load() -> Self {
            let [speed, current, pd] = crate::store::load_command_waveforms();
            Self {
                selected: false,
                settings_open: false,
                speed,
                current,
                pd,
            }
        }
        pub fn save(&self) -> Result<(), String> {
            let mut valid = crate::store::load_command_waveforms();
            for (saved, draft) in valid.iter_mut().zip([&self.speed, &self.current, &self.pd]) {
                if draft.validate().is_ok() {
                    *saved = draft.clone();
                }
            }
            crate::store::save_command_waveforms(&valid)
        }
        pub fn config_mut(&mut self, mode: ControlMode) -> &mut Config {
            match mode {
                mode if mode.speed_target() => &mut self.speed,
                mode if mode.effort_target() => &mut self.current,
                _ => &mut self.pd,
            }
        }
    }
}
