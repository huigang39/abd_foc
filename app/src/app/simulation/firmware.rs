use super::{Action, Simulation};
use crate::simulator::{ControlMode, Modulation, firmware::Firmware};
use std::sync::mpsc;

impl Simulation {
    pub fn request(&mut self, action: Action, project: &abd_core::Project) {
        if self.preparing || self.pending {
            return;
        }
        if !matches!(action, Action::Prepare)
            && self
                .config
                .firmware
                .as_ref()
                .is_some_and(|f| f.fingerprint == project.digest())
        {
            self.perform(action);
            return;
        }
        let project = project.clone();
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new()
            .name("simulation-firmware-build".into())
            .spawn(move || {
                let result = rtcode::simulation::prepare(&project).and_then(|v| {
                    serde_json::from_value(v).map_err(|e| format!("仿真固件元数据无效: {e}"))
                });
                let _ = tx.send(result);
            }) {
            Ok(_) => {
                self.preparation = Some((rx, action));
                self.preparing = true;
                self.error = None;
                self.notice = "正在生成并编译当前工程的仿真固件...".into();
            }
            Err(e) => self.error = Some(format!("无法启动仿真固件构建: {e}")),
        }
    }
    fn perform(&mut self, action: Action) {
        match action {
            Action::Prepare => {}
            Action::Play => self.play(),
            Action::Step => self.step(),
            Action::Reset => self.reset(false),
        }
    }
    pub(super) fn poll_preparation(&mut self, project: &abd_core::Project) {
        let Some((rx, action)) = &self.preparation else {
            return;
        };
        let action = *action;
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("仿真固件构建线程已退出".into()),
        };
        self.preparation = None;
        self.preparing = false;
        match result {
            Ok(binding) => {
                if binding.fingerprint != project.digest() {
                    self.error =
                        Some("工程在构建期间发生变化, 请重新运行以生成最新仿真固件".into());
                    return;
                }
                self.bind(binding);
                self.notice = "已绑定当前工程".into();
                self.perform(action);
            }
            Err(e) => {
                self.config.firmware = None;
                self.error = Some(e);
                self.notice.clear();
            }
        }
    }
    pub(super) fn bind(&mut self, binding: Firmware) {
        let values = &binding.parameters["config"];
        let number = |key: &str| values.pointer(key).and_then(|v| v.as_f64());
        let c = &mut self.config.control;
        for (key, target) in [
            ("/current/kp_d", &mut c.current_kp_d),
            ("/current/kp_q", &mut c.current_kp_q),
            ("/current/ki", &mut c.current_ki),
            ("/current/current_limit_a", &mut c.current_limit),
            ("/current/angle_delay_cycles", &mut c.angle_delay_cycles),
            ("/speed/kp", &mut c.speed_kp),
            ("/speed/ki", &mut c.speed_ki),
            ("/speed/kd", &mut c.speed_kd),
        ] {
            if let Some(value) = number(key) {
                *target = value;
            }
        }
        c.feedforward = values["current"]["feedforward"] == true;
        let old = c.mode;
        c.mode = ControlMode::ALL
            .into_iter()
            .find(|mode| {
                Some(i64::from(mode.code())) == values["default_mode"].as_i64()
                    && binding.supports(*mode)
            })
            .or_else(|| {
                ControlMode::ALL
                    .into_iter()
                    .find(|mode| binding.supports(*mode))
            })
            .unwrap_or(ControlMode::Current);
        if old != c.mode {
            self.config.experiment.amplitude = if c.mode.speed_target() {
                60.0
            } else if c.mode.effort_target() {
                2.0
            } else {
                0.1
            };
        }
        if let (Some(period), Some(outer)) = (
            number("/sample_period_us"),
            values["task_period_us"].get(3).and_then(|v| v.as_f64()),
        ) {
            c.speed_divider = (outer / period).round().max(1.0) as u32;
        }
        let i = &mut self.config.inverter;
        i.pwm_hz = (1.0 / binding.period()).round() as u32;
        if let Some(v) = number("/modulation/duty_min") {
            i.duty_min = v;
        }
        if let Some(v) = number("/modulation/duty_max") {
            i.duty_max = v;
        }
        i.modulation = if binding
            .project
            .pointer("/instances/algo-modulation/parameters/method")
            .and_then(|v| v.as_str())
            == Some("spwm")
        {
            Modulation::Spwm
        } else {
            Modulation::Svpwm
        };
        self.config.firmware = Some(binding);
    }
}


