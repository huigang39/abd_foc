use super::scope::{ScopeMode, ScopeView};
use abd_core::Sample;
use abd_core::scope::{ScopeBuffer, Signal, Signals};
use crate::simulator::{Command, Config, Event, Fidelity, Frame, Worker};
use std::{collections::VecDeque, path::PathBuf, sync::mpsc, time::Instant};
mod firmware;
mod history;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Component {
    Controller,
    Inverter,
    Motor,
    Gear,
    Load,
}
#[derive(Clone, Copy)]
pub enum Action {
    Prepare,
    Play,
    Step,
    Reset,
}
impl Component {
    pub const ALL: [Self; 5] = [
        Self::Controller,
        Self::Inverter,
        Self::Motor,
        Self::Gear,
        Self::Load,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Controller => "控制器",
            Self::Inverter => "逆变器",
            Self::Motor => "PMSM",
            Self::Gear => "减速机",
            Self::Load => "负载",
        }
    }
}
pub struct Simulation {
    pub config: Config,
    pub active_config: Option<Config>,
    pub selected: Component,
    pub preparing: bool,
    preparation: Option<(
        mpsc::Receiver<Result<crate::simulator::firmware::Firmware, String>>,
        Action,
    )>,
    pub scope: ScopeBuffer,
    pub signals: Signals,
    pub view: ScopeView,
    pub history: history::History,
    pub frozen: Option<VecDeque<Sample>>,
    frozen_count: u64,
    pub running: bool,
    pub pending: bool,
    pub finished: bool,
    pub speed: f64,
    pub achieved_speed: f64,
    pub path: Option<PathBuf>,
    pub error: Option<String>,
    pub notice: String,
    pub count: u64,
    pub exporting: bool,
    worker: Option<Worker>,
    id: u64,
    rate_origin: (Instant, f64),
    export: Option<mpsc::Receiver<Result<u64, String>>>,
}
impl Default for Simulation {
    fn default() -> Self {
        let mut sim = Self {
            config: Config::default(),
            active_config: None,
            selected: Component::Inverter,
            preparing: false,
            preparation: None,
            scope: ScopeBuffer::default(),
            signals: Signals::default(),
            view: ScopeView::default(),
            history: history::History::default(),
            frozen: None,
            frozen_count: 0,
            running: false,
            pending: false,
            finished: false,
            speed: 1.0,
            achieved_speed: 0.0,
            path: None,
            error: None,
            notice: String::new(),
            count: 0,
            worker: None,
            id: 0,
            rate_origin: (Instant::now(), 0.0),
            export: None,
            exporting: false,
        };
        sim.config.control.mode = crate::simulator::ControlMode::Current;
        sim.config.experiment.amplitude = 2.0;
        sim.default_channels();
        sim
    }
}
pub fn signal(index: usize) -> Signal {
    let ch = crate::simulator::CHANNELS[index];
    Signal::Channel {
        index,
        name: ch.label,
        unit: ch.unit,
        key: ch.key,
    }
}
impl Simulation {
    pub fn default_channels(&mut self) {
        self.signals = Signals::default();
        let groups: &[&[usize]] = if self.config.control.mode == crate::simulator::ControlMode::Current {
            &[&[6, 7, 32], &[1, 33], &[9, 10]]
        } else {
            &[&[1, 26, 33], &[6, 7, 32], &[9, 10]]
        };
        for group in groups {
            for (n, &ch) in group.iter().enumerate() {
                self.signals.drop_on(signal(ch), None, n == 0);
            }
        }
        self.view.reset_axes();
        self.view.window_seconds = 2.0;
        self.view.set_mode(ScopeMode::All);
    }
    pub fn set_fidelity(&mut self, fidelity: Fidelity) {
        self.config.inverter.fidelity = fidelity;
        match fidelity {
            Fidelity::Average => {
                self.config.experiment.substeps = 8;
                self.config.experiment.sample_every = 4;
            }
            Fidelity::Switching => {
                self.config.experiment.substeps = 64;
                self.config.experiment.sample_every = 2;
            }
        }
    }
    pub fn poll(&mut self, project: &abd_core::Project) {
        self.poll_preparation(project);
        let events = self.worker.as_ref().map(Worker::poll).unwrap_or_default();
        for event in events {
            match event {
                Event::Started { id, path } if id == self.id => {
                    self.path = Some(path);
                }
                Event::Samples { id, frames } if id == self.id => {
                    self.count += frames.len() as u64;
                    self.scope.push(frames.into_iter().map(|f| sample(id, f)));
                }
                Event::State {
                    id,
                    running,
                    finished,
                } if id == self.id => {
                    self.running = running;
                    self.finished = finished;
                    self.pending = false;
                }
                Event::Error { id, message } if id == self.id => {
                    self.running = false;
                    self.pending = false;
                    self.error = Some(message);
                }
                _ => {}
            }
        }
        let time = self.scope.samples().back().map_or(0.0, |s| s.time);
        let elapsed = self.rate_origin.0.elapsed().as_secs_f64();
        if elapsed >= 0.5 {
            self.achieved_speed = if self.running {
                (time - self.rate_origin.1).max(0.0) / elapsed
            } else {
                0.0
            };
            self.rate_origin = (Instant::now(), time);
        }
        if let Some(rx) = &self.export {
            match rx.try_recv() {
                Ok(result) => {
                    match result {
                        Ok(n) => self.notice = format!("已导出 {n} 个原始采样点"),
                        Err(e) => self.error = Some(e),
                    }
                    self.export = None;
                    self.exporting = false;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.export = None;
                    self.exporting = false;
                    self.error = Some("导出线程已退出".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }
    fn send(&mut self, command: Command) {
        let result = (|| {
            if self.worker.is_none() {
                self.worker = Some(Worker::spawn(
                    abd_core::paths::data_directory().join("simulations"),
                )?);
            }
            self.worker.as_ref().unwrap().send(command)
        })();
        match result {
            Ok(()) => self.pending = true,
            Err(e) => {
                self.error = Some(e);
                self.running = false;
                self.pending = false;
            }
        }
    }
    pub fn reset(&mut self, run: bool) {
        if self.config.firmware.is_none() {
            self.error = Some("请先从当前工程构建仿真固件".into());
            return;
        }
        if let Err(error) = self.config.validate() {
            self.error = Some(error);
            return;
        }
        self.id += 1;
        self.scope.clear();
        self.history.live();
        self.view.history_bounds = None;
        self.frozen = None;
        self.view.reset_data();
        self.active_config = Some(self.config.clone());
        self.running = run;
        self.finished = false;
        self.path = None;
        self.error = None;
        self.count = 0;
        self.rate_origin = (Instant::now(), 0.0);
        self.send(Command::Reset {
            id: self.id,
            config: Box::new(self.config.clone()),
            run,
            speed: self.speed,
        });
    }
    pub fn play(&mut self) {
        if self.history.opened.is_some() {
            self.history.live();
            self.view.reset_data();
        }
        if self.active_config.as_ref() != Some(&self.config)
            || self.finished
            || self.error.is_some()
        {
            self.reset(true);
        } else {
            self.error = None;
            self.running = true;
            self.send(Command::Run(self.speed));
        }
    }
    pub fn pause(&mut self) {
        self.send(Command::Pause);
    }
    pub fn step(&mut self) {
        if self.active_config.as_ref() != Some(&self.config)
            || self.finished
            || self.error.is_some()
        {
            self.reset(false);
        }
        if self.worker.is_some() && self.error.is_none() {
            self.send(Command::Step);
        }
    }
    pub fn freeze(&mut self) {
        if self.frozen.is_some() {
            self.frozen = None;
        } else {
            self.frozen_count = self.count;
            self.frozen = Some(self.scope.samples().clone());
        }
    }
    pub fn update_history(&mut self) {
        let live = self.frozen.as_ref().unwrap_or(self.scope.samples());
        self.history.update(
            self.path.as_deref(),
            if self.frozen.is_some() {
                self.frozen_count
            } else {
                self.count
            },
            self.id,
            live,
            &mut self.view,
        );
    }
    pub fn export_csv(&mut self, all: bool) {
        let Some(source) = self
            .history
            .path(self.path.as_deref())
            .map(std::path::Path::to_owned)
        else {
            return;
        };
        let Some(destination) = rfd::FileDialog::new()
            .add_filter("CSV", &["csv"])
            .set_file_name("simulation.csv")
            .save_file()
        else {
            return;
        };
        let channels: Vec<_> = self
            .signals
            .items()
            .iter()
            .filter_map(|s| {
                if let Signal::Channel { index, .. } = s {
                    Some(*index)
                } else {
                    None
                }
            })
            .collect();
        let range = if all { None } else { self.view.range };
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new()
            .name("simulation-export".into())
            .spawn(move || {
                let _ = tx.send(crate::simulator::recording::export_csv(
                    &source,
                    &destination,
                    &channels,
                    range,
                ));
            }) {
            Ok(_) => {
                self.export = Some(rx);
                self.exporting = true;
                self.notice = "正在导出原始记录...".into();
            }
            Err(e) => self.error = Some(format!("无法启动导出: {e}")),
        }
    }
    pub fn open_history(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_directory(abd_core::paths::data_directory().join("simulations"))
            .add_filter("仿真记录", &["simtrace"])
            .pick_file()
        else {
            return;
        };
        match self.history.open(path) {
            Ok(()) => {
                self.frozen = None;
                self.view.reset_data();
                self.view.set_mode(ScopeMode::All);
            }
            Err(error) => self.error = Some(error),
        }
    }
    pub fn save_scenario(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("仿真方案", &["json"])
            .set_file_name("simulation.json")
            .save_file()
        else {
            return;
        };
        let result = serde_json::to_vec_pretty(&self.config)
            .map_err(|e| e.to_string())
            .and_then(|bytes| std::fs::write(path, bytes).map_err(|e| e.to_string()));
        match result {
            Ok(()) => self.notice = "仿真方案已保存".into(),
            Err(e) => self.error = Some(e),
        }
    }
    pub fn open_scenario(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("仿真方案", &["json"])
            .pick_file()
        else {
            return;
        };
        let result = (|| {
            let metadata = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if metadata.len() > 1_048_576 {
                return Err("仿真方案文件过大".into());
            }
            let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
            let config: Config = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            config.validate()?;
            Ok(config)
        })();
        match result {
            Ok(config) => {
                self.config = config;

                self.config.firmware = None;
                self.error = None;
                self.notice = "方案已载入, 下次运行从零开始".into();
            }
            Err(e) => self.error = Some(e),
        }
    }
    pub fn load_project(&mut self, project: &abd_core::Project) {
        let document = project.document();
        let mut count = 0;
        let id = document.pointer("/catalog/activeActuatorId");
        let actuator = document
            .pointer("/catalog/actuators")
            .and_then(|v| v.as_array())
            .and_then(|a| a.iter().find(|a| Some(&a["id"]) == id));
        if let Some(a) = actuator {
            let c = &mut self.config;
            for (key, target) in [
                ("/motor/resistanceOhm", &mut c.motor.resistance),
                ("/motor/inductanceDH", &mut c.motor.ld),
                ("/motor/inductanceQH", &mut c.motor.lq),
                ("/motor/fluxWb", &mut c.motor.flux),
                ("/reducer/ratio", &mut c.gear.ratio),
                ("/reducer/efficiency", &mut c.gear.efficiency),
                ("/motor/maxCurrentA", &mut c.control.current_limit),
                ("/motor/maxSpeedRpm", &mut c.control.max_motor_rpm),
            ] {
                if let Some(v) = a.pointer(key).and_then(|v| v.as_f64()) {
                    *target = v;
                    count += 1;
                }
            }
            if let Some(p) = a.pointer("/motor/polePairs").and_then(|v| v.as_u64()) {
                c.motor.pole_pairs = u32::try_from(p).unwrap_or(0);
                count += 1;
            }
            if let Some(v) = a
                .pointer("/reducer/backlashArcmin")
                .and_then(|v| v.as_f64())
            {
                c.gear.backlash_rad = v / 60.0 * std::f64::consts::PI / 180.0;
                count += 1;
            }
        }
        let driver_id = document.pointer("/catalog/activeDriverId");
        if let Some(driver) = document
            .pointer("/catalog/drivers")
            .and_then(|v| v.as_array())
            .and_then(|items| items.iter().find(|v| Some(&v["id"]) == driver_id))
            && let Some(voltage) = driver["busVoltageV"].as_f64()
        {
            self.config.inverter.bus_voltage = voltage;
            count += 1;
        }
        if let Some(deadtime) = project
            .configuration_document()
            .pointer("/instances/hw-peripherals/parameters/deadtimeNs")
            .and_then(|v| v.as_f64())
        {
            self.config.inverter.deadtime_ns = deadtime;
            count += 1;
        }
        self.notice = format!("已读取 {count} 项工程参数");
        if count > 0 {
            self.config.name = format!("{} · 单关节试验台", project.name);
        }
        self.error = None;
    }
}
fn sample(id: u64, frame: Frame) -> Sample {
    Sample {
        time: frame.time,
        session: id,
        channels: frame.values.into(),
        ..Default::default()
    }
}
