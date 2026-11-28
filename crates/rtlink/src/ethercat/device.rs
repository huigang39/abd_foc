use super::{
    profile::{Action, ControlMode as WireMode, Kind},
    session::{Command, Controller, Snapshot},
};
use rtcore::{ControlMode, DevicePort, DeviceReport, RuntimeSettings, Sample};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

pub enum Request {
    Mode(WireMode),
    Output {
        settings: RuntimeSettings,
        enabled: bool,
        target: f64,
    },
    Action(Action),
}

pub struct EthercatDevice {
    controller: Arc<Controller>,
    settings: RuntimeSettings,
    latest: Snapshot,
    error: Option<String>,
    attached: bool,
    after_cycle: u64,
}

fn wire_mode(mode: ControlMode) -> WireMode {
    match mode {
        ControlMode::Speed => WireMode::Velocity,
        ControlMode::Current => WireMode::Current,
    }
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
    let valid = read(0x2200) as u8;
    let calibration = read(0x220e) as u32;
    DeviceReport {
        commissioning: if read(0x2300) == 0x3144_4d43 {
            rtcore::CommissioningCapabilities::from_word(read(0x2309) as u32)
        } else {
            rtcore::CommissioningCapabilities::default()
        },
        control_modes: if read(0x2300) == 0x3144_4d43 {
            rtcore::ControlModes::from_word(read(0x2309) as u32)
        } else {
            rtcore::ControlModes::default()
        },
        faults: read(0x2201) as u32,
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
    pub fn new(controller: Arc<Controller>) -> Self {
        Self {
            controller,
            settings: RuntimeSettings::default(),
            latest: Snapshot::default(),
            error: None,
            attached: false,
            after_cycle: 0,
        }
    }

    fn send(&mut self, request: Request) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.controller.snapshot().busy {
            if Instant::now() >= deadline {
                return Err("EtherCAT 操作等待超时。".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.controller.send(Command::Runtime(request, tx))?;
        self.after_cycle = rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "EtherCAT 控制未应答。".to_owned())??;
        Ok(())
    }

    fn confirm_mode(&mut self, mode: ControlMode) -> Result<(), String> {
        self.send(Request::Mode(wire_mode(mode)))?;
        let expected = match mode {
            ControlMode::Speed => 9,
            ControlMode::Current => -10,
        };
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            self.latest = self.controller.snapshot();
            if !self.latest.running {
                return Err("EtherCAT 通信已停止。".into());
            }
            if self.latest.cycles > self.after_cycle && report(&self.latest).mode == expected {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("设备未确认控制模式，请检查固件支持的模式。".into());
            }
            thread::sleep(Duration::from_millis(2));
        }
    }
}

impl DevicePort for EthercatDevice {
    fn connect(&mut self, settings: &RuntimeSettings) -> Result<(), String> {
        self.latest = self.controller.snapshot();
        if !self.latest.running {
            return Err("请先在连接设置中选择从站并启动通信。".into());
        }
        if self.latest.profile != Kind::AbdFoc {
            return Err("此设备尚未配置 RPM / A 控制换算，请使用 PDO 控制。".into());
        }
        self.settings = *settings;
        self.error = None;
        self.attached = true;
        if let Err(error) = self.confirm_mode(settings.mode) {
            self.disconnect();
            return Err(error);
        }
        Ok(())
    }
    fn disconnect(&mut self) {
        if self.attached {
            let _ = self.send(Request::Output {
                settings: self.settings,
                enabled: false,
                target: 0.0,
            });
            let deadline = Instant::now() + Duration::from_secs(2);
            while self.controller.snapshot().busy && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(2));
            }
            let _ = self.controller.send(Command::Disconnect);
        }
        self.attached = false;
    }
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        if !self.attached {
            return;
        }
        let settings = RuntimeSettings { mode };
        if let Err(error) = self.send(Request::Output {
            settings,
            enabled,
            target,
        }) {
            self.error = Some(error);
        }
    }
    fn poll(&mut self, _: f64) -> Option<Sample> {
        self.latest = self.controller.snapshot();
        let deadline = Instant::now() + Duration::from_millis(200);
        while self.latest.running && self.latest.cycles <= self.after_cycle {
            if Instant::now() >= deadline {
                self.error = Some("EtherCAT 反馈等待超时。".into());
                break;
            }
            thread::sleep(Duration::from_millis(2));
            self.latest = self.controller.snapshot();
        }
        if !self.latest.running {
            self.error = Some(if self.latest.error {
                self.latest.message.clone()
            } else {
                "EtherCAT 通信已停止。".into()
            });
        }
        self.error
            .is_none()
            .then_some(self.latest.telemetry.clone())
    }
    fn take_error(&mut self) -> Option<String> {
        self.error.take()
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
    fn commission(&mut self, action: rtcore::CommissioningAction) -> Result<(), String> {
        self.send(Request::Action(Action::Commission(action)))
    }
    fn reset_fault(&mut self) {
        if let Err(error) = self.send(Request::Action(Action::ResetFault)) {
            self.error = Some(error);
        }
    }
}
