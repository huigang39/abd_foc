use super::{Action, Simulation};
use rtsim::{ControlMode, Modulation, firmware::Firmware};
use std::sync::mpsc;

impl Simulation {
    pub fn request(&mut self, action: Action, project: &rtcore::Project) {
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
                let result = codeforge::simulation::prepare(&project).and_then(|v| {
                    serde_json::from_value(v).map_err(|e| format!("仿真固件元数据无效：{e}"))
                });
                let _ = tx.send(result);
            }) {
            Ok(_) => {
                self.preparation = Some((rx, action));
                self.preparing = true;
                self.error = None;
                self.notice = "正在生成并编译当前工程的仿真固件…".into();
            }
            Err(e) => self.error = Some(format!("无法启动仿真固件构建：{e}")),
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
    pub(super) fn poll_preparation(&mut self, project: &rtcore::Project) {
        let Some((rx, action)) = &self.preparation else {
            return;
        };
        let action = *action;
        let result = match rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("仿真固件构建线程已退出。".into()),
        };
        self.preparation = None;
        self.preparing = false;
        match result {
            Ok(binding) => {
                if binding.fingerprint != project.digest() {
                    self.error =
                        Some("工程在构建期间发生变化，请重新运行以生成最新仿真固件。".into());
                    return;
                }
                self.bind(binding);
                self.notice = "已绑定当前工程。".into();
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
        c.mode = if binding.speed_enabled() && values["default_speed_mode"] == true {
            ControlMode::Speed
        } else {
            ControlMode::Current
        };
        if old != c.mode {
            self.config.experiment.amplitude = if c.mode == ControlMode::Current {
                2.0
            } else {
                60.0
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
            .pointer("/instances/alg-modulation/parameters/method")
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_firmware_drives_model_and_configured_protection_disables_pwm() {
        let project = rtcore::Project::reference_example();
        let binding: Firmware =
            serde_json::from_value(codeforge::simulation::prepare(&project).unwrap()).unwrap();
        let mut sim = Simulation::default();
        sim.load_project(&project);
        sim.bind(binding);
        sim.config.control.mode = ControlMode::Current;
        sim.config.experiment.amplitude = 1.0;
        sim.config.experiment.duration = 0.25;
        sim.config.experiment.start_time = 0.1;
        sim.config.experiment.load_nm = 0.0;
        sim.config.gear.elastic = false;
        sim.config.gear.load_inertia = 10.0;
        let mut engine = rtsim::Engine::new(sim.config.clone()).unwrap();
        let mut enabled = false;
        while !engine.finished() {
            let f = engine.advance().unwrap();
            enabled |= f.values[30] == 1.0;
        }
        let final_frame = engine.frame();
        assert!(enabled, "firmware never enabled: {:?}", final_frame.values);
        assert_eq!(final_frame.values[28], 0.0, "unexpected firmware faults");
        assert!(
            (final_frame.values[6] - 1.0).abs() < 0.15,
            "current did not track: {:?}",
            final_frame.values
        );
        let binding = sim.config.firmware.as_ref().unwrap();
        assert_eq!(binding.fingerprint, project.digest());
        let voltage_protected = binding.parameters["config"]["bus_protection_enabled"] == true;
        assert!(voltage_protected);
        sim.config.inverter.bus_voltage =
            binding.parameters["config"]["bus_min_v"].as_f64().unwrap() * 0.5;
        let mut engine = rtsim::Engine::new(sim.config).unwrap();
        while !engine.finished() {
            engine.advance().unwrap();
        }
        let f = engine.frame();
        assert_ne!(f.values[28] as u32 & 4, 0);
        assert_eq!(f.values[30], 0.0);
    }

    #[test]
    fn configured_spwm_is_used_without_a_fallback_controller() {
        let mut project = rtcore::Project::reference_example();
        project.configuration.as_mut().unwrap().set_parameter(
            "alg-modulation",
            "method",
            serde_json::json!("spwm"),
        );
        let binding: Firmware =
            serde_json::from_value(codeforge::simulation::prepare(&project).unwrap()).unwrap();
        let mut sim = Simulation::default();
        sim.load_project(&project);
        sim.bind(binding);
        assert_eq!(sim.config.inverter.modulation, Modulation::Spwm);
        sim.config.control.mode = ControlMode::Current;
        sim.config.experiment.amplitude = 1.0;
        sim.config.experiment.start_time = 0.1;
        sim.config.experiment.duration = 0.25;
        sim.config.experiment.load_nm = 0.0;
        sim.config.gear.elastic = false;
        sim.config.gear.load_inertia = 10.0;
        let mut engine = rtsim::Engine::new(sim.config.clone()).unwrap();
        let mut checked = 0;
        while !engine.finished() {
            let frame = engine.advance().unwrap();
            if frame.time > 0.2 && frame.values[30] == 1.0 {
                let mean = frame.values[18..21].iter().sum::<f64>() / 3.0;
                assert!(
                    (mean - 0.5).abs() < 1e-6,
                    "SPWM contains common-mode injection: {mean}"
                );
                checked += 1;
            }
        }
        assert!(checked > 100);
        assert!((engine.frame().values[6] - 1.0).abs() < 0.15);
        sim.config.control.mode = ControlMode::Position;
        assert!(
            sim.config.validate().is_err(),
            "unsupported mode must not run a synthetic position loop"
        );
        project.configuration.as_mut().unwrap().set_parameter(
            "alg-modulation",
            "method",
            serde_json::json!("unsupported-test-method"),
        );
        assert!(codeforge::simulation::prepare(&project).is_err());
    }
}
