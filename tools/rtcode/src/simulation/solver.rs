use libloading::Library;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    f64::consts::{FRAC_PI_2, PI, TAU},
    ffi::c_void,
    path::PathBuf,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimChannel {
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
}

pub const SIM_CHANNELS: [SimChannel; 18] = [
    SimChannel { key: "output_position_rad", label: "输出位置", unit: "rad" },
    SimChannel { key: "output_speed_rpm", label: "输出速度", unit: "rpm" },
    SimChannel { key: "motor_position_rad", label: "电机机械角", unit: "rad" },
    SimChannel { key: "motor_speed_rpm", label: "电机速度", unit: "rpm" },
    SimChannel { key: "electrical_angle_rad", label: "电气角", unit: "rad" },
    SimChannel { key: "id_a", label: "Id", unit: "A" },
    SimChannel { key: "iq_a", label: "Iq", unit: "A" },
    SimChannel { key: "iq_target_a", label: "Iq 指令", unit: "A" },
    SimChannel { key: "electromagnetic_torque_nm", label: "电磁转矩", unit: "N·m" },
    SimChannel { key: "transmission_torque_nm", label: "传动输出转矩", unit: "N·m" },
    SimChannel { key: "load_torque_nm", label: "外部负载转矩", unit: "N·m" },
    SimChannel { key: "phase_a_current_a", label: "Ia", unit: "A" },
    SimChannel { key: "phase_b_current_a", label: "Ib", unit: "A" },
    SimChannel { key: "phase_c_current_a", label: "Ic", unit: "A" },
    SimChannel { key: "bus_current_a", label: "母线电流", unit: "A" },
    SimChannel { key: "conduction_loss_w", label: "逆变器导通损耗", unit: "W" },
    SimChannel { key: "speed_target_rpm", label: "输出速度指令", unit: "rpm" },
    SimChannel { key: "bus_voltage_v", label: "母线电压", unit: "V" },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fidelity {
    Average,
    Switching,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SimControlMode {
    Current,
    Speed,
    Position,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Excitation {
    Step,
    Sine,
    Sweep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Modulation {
    Svpwm,
    Spwm,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FirmwareBinding {
    pub library: PathBuf,
    pub sha256: String,
    pub fingerprint: String,
    pub parameters: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotorParams {
    pub pole_pairs: u32,
    pub resistance: f64,
    pub ld: f64,
    pub lq: f64,
    pub flux: f64,
    pub inertia: f64,
    pub damping: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GearParams {
    pub ratio: f64,
    pub efficiency: f64,
    pub elastic: bool,
    pub stiffness: f64,
    pub damping: f64,
    pub backlash_rad: f64,
    pub load_inertia: f64,
    pub load_damping: f64,
    pub friction: f64,
    pub gravity_nm: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InverterParams {
    pub fidelity: Fidelity,
    pub modulation: Modulation,
    pub bus_voltage: f64,
    pub pwm_hz: u32,
    pub deadtime_ns: f64,
    pub on_resistance: f64,
    pub diode_drop: f64,
    pub duty_min: f64,
    pub duty_max: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ControlParams {
    pub mode: SimControlMode,
    pub current_kp_d: f64,
    pub current_kp_q: f64,
    pub current_ki: f64,
    pub current_limit: f64,
    pub feedforward: bool,
    pub angle_delay_cycles: f64,
    pub pwm_delay_cycles: u32,
    pub speed_kp: f64,
    pub speed_ki: f64,
    pub speed_kd: f64,
    pub speed_divider: u32,
    pub max_motor_rpm: f64,
    pub position_kp: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExperimentParams {
    pub excitation: Excitation,
    pub amplitude: f64,
    pub start_time: f64,
    pub frequency: f64,
    pub sweep_end_hz: f64,
    pub load_nm: f64,
    pub load_time: f64,
    pub duration: f64,
    pub substeps: u32,
    pub sample_every: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimConfig {
    #[serde(default)]
    pub firmware: Option<FirmwareBinding>,
    pub name: String,
    pub motor: MotorParams,
    pub gear: GearParams,
    pub inverter: InverterParams,
    pub control: ControlParams,
    pub experiment: ExperimentParams,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            firmware: None,
            name: "PMSM 单关节机电仿真".into(),
            motor: MotorParams {
                pole_pairs: 7,
                resistance: 0.3,
                ld: 0.0002,
                lq: 0.0002,
                flux: 0.012,
                inertia: 0.00008,
                damping: 0.0001,
            },
            gear: GearParams {
                ratio: 9.0,
                efficiency: 0.9,
                elastic: true,
                stiffness: 200.0,
                damping: 0.4,
                backlash_rad: 0.001,
                load_inertia: 0.03,
                load_damping: 0.03,
                friction: 0.1,
                gravity_nm: 0.0,
            },
            inverter: InverterParams {
                fidelity: Fidelity::Average,
                modulation: Modulation::Svpwm,
                bus_voltage: 48.0,
                pwm_hz: 10_000,
                deadtime_ns: 500.0,
                on_resistance: 0.008,
                diode_drop: 0.7,
                duty_min: 0.02,
                duty_max: 0.99,
            },
            control: ControlParams {
                mode: SimControlMode::Speed,
                current_kp_d: 1.0,
                current_kp_q: 1.0,
                current_ki: 1500.0,
                current_limit: 12.0,
                feedforward: true,
                angle_delay_cycles: 0.0,
                pwm_delay_cycles: 1,
                speed_kp: 0.08,
                speed_ki: 0.8,
                speed_kd: 0.0,
                speed_divider: 10,
                max_motor_rpm: 6000.0,
                position_kp: 12.0,
            },
            experiment: ExperimentParams {
                excitation: Excitation::Step,
                amplitude: 60.0,
                start_time: 0.05,
                frequency: 1.0,
                sweep_end_hz: 20.0,
                load_nm: 1.0,
                load_time: 0.5,
                duration: 1.5,
                substeps: 8,
                sample_every: 4,
            },
        }
    }
}

impl SimConfig {
    pub fn from_project(project: &Value) -> Self {
        let mut cfg = Self::default();
        if let Some(name) = project["name"].as_str() {
            cfg.name = format!("{name} 机电仿真");
        }
        let act = crate::model::active_equipment(project, "actuators");
        if let Some(pp) = act["motor"]["polePairs"].as_u64() {
            cfg.motor.pole_pairs = (pp as u32).clamp(1, 100);
        }
        if let Some(r) = act["motor"]["resistanceOhm"].as_f64().filter(|v| *v > 0.0) {
            cfg.motor.resistance = r;
        }
        if let Some(ld) = act["motor"]["inductanceDH"].as_f64().filter(|v| *v > 0.0) {
            cfg.motor.ld = ld;
        }
        if let Some(lq) = act["motor"]["inductanceQH"].as_f64().filter(|v| *v > 0.0) {
            cfg.motor.lq = lq;
        }
        if let Some(flux) = act["motor"]["fluxLinkageWb"].as_f64().filter(|v| *v > 0.0) {
            cfg.motor.flux = flux;
        }
        if let Some(ratio) = act["reducer"]["ratio"].as_f64().filter(|v| *v >= 1.0) {
            cfg.gear.ratio = ratio;
        }
        let drv = crate::model::active_equipment(project, "drivers");
        if let Some(vbus) = drv["nominalVoltageV"].as_f64().filter(|v| *v > 0.0) {
            cfg.inverter.bus_voltage = vbus;
        }
        if let Some(ilim) = drv["maxCurrentA"].as_f64().filter(|v| *v > 0.0) {
            cfg.control.current_limit = ilim.min(100.0);
        }
        cfg
    }

    pub fn pwm_period(&self) -> f64 {
        1.0 / (self.inverter.pwm_hz.max(100) as f64)
    }

    pub fn dt(&self) -> f64 {
        self.pwm_period() / (self.experiment.substeps.max(1) as f64)
    }

    pub fn target(&self, time: f64) -> f64 {
        let e = &self.experiment;
        let t = time - e.start_time;
        if t < 0.0 {
            return 0.0;
        }
        let value = match e.excitation {
            Excitation::Step => 1.0,
            Excitation::Sine => (TAU * e.frequency * t).sin(),
            Excitation::Sweep => {
                let dur = (e.duration - e.start_time).max(0.01);
                let slope = (e.sweep_end_hz - e.frequency) / dur;
                (TAU * (e.frequency * t + 0.5 * slope * t * t)).sin()
            }
        };
        e.amplitude * value
    }
}

#[repr(C)]
struct NativeInput {
    phase: [f32; 3],
    bus: f32,
    motor_angle: f32,
    output_angle: f32,
    motor_temperature: f32,
    inverter_temperature: f32,
    load: f32,
    target: f32,
    forced_angle: f32,
    now_us: u32,
    mode: u32,
    flags: u32,
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
struct NativeOutput {
    duty: [f32; 3],
    id: f32,
    iq: f32,
    iq_reference: f32,
    speed: f32,
    faults: u32,
    warnings: u32,
    flags: u32,
}

type StepFn = unsafe extern "C" fn(*mut c_void, *const NativeInput, *mut NativeOutput);
type DestroyFn = unsafe extern "C" fn(*mut c_void);

pub struct LoadedFirmware {
    state: std::ptr::NonNull<c_void>,
    step: StepFn,
    destroy: DestroyFn,
    _library: Library,
}

impl LoadedFirmware {
    pub fn load(binding: &FirmwareBinding) -> Result<Self, String> {
        let bytes = std::fs::read(&binding.library)
            .map_err(|e| format!("仿真固件不可用, 请重新构建: {e}"))?;
        if format!("{:x}", Sha256::digest(&bytes)) != binding.sha256 {
            return Err("仿真固件校验失败, 请重新构建".into());
        }
        unsafe {
            let library = Library::new(&binding.library).map_err(|e| e.to_string())?;
            let abi = library
                .get::<unsafe extern "C" fn() -> u32>(b"abd_sim_abi\0")
                .map_err(|e| e.to_string())?;
            if abi() != 2 {
                return Err("仿真固件接口版本不匹配".into());
            }
            let create = *library
                .get::<unsafe extern "C" fn(u32) -> *mut c_void>(b"abd_sim_create\0")
                .map_err(|e| e.to_string())?;
            let step = *library
                .get::<StepFn>(b"abd_sim_step\0")
                .map_err(|e| e.to_string())?;
            let destroy = *library
                .get::<DestroyFn>(b"abd_sim_destroy\0")
                .map_err(|e| e.to_string())?;
            let state = std::ptr::NonNull::new(create(1)).ok_or("固件控制链初始化失败")?;
            Ok(Self {
                state,
                step,
                destroy,
                _library: library,
            })
        }
    }
}

impl Drop for LoadedFirmware {
    fn drop(&mut self) {
        unsafe { (self.destroy)(self.state.as_ptr()) };
    }
}

/// Pure-Rust FOC Current + Speed PI controller (zero compile-time C dependency!)
#[derive(Default)]
struct PureRustFocController {
    id_int: f64,
    iq_int: f64,
    speed_int: f64,
    prev_speed_err: f64,
    prev_elec_angle: Option<f64>,
}

impl PureRustFocController {
    fn step_speed(&mut self, cfg: &SimConfig, reference_rad_s: f64, measured_rad_s: f64) -> f64 {
        let c = &cfg.control;
        let dt = (c.speed_divider.max(1) as f64) * cfg.pwm_period();
        let err = reference_rad_s - measured_rad_s;
        self.speed_int = (self.speed_int + c.speed_ki * err * dt)
            .clamp(-c.current_limit, c.current_limit);
        let deriv = if dt > 0.0 {
            (err - self.prev_speed_err) / dt
        } else {
            0.0
        };
        self.prev_speed_err = err;
        (c.speed_kp * err + self.speed_int + c.speed_kd * deriv)
            .clamp(-c.current_limit, c.current_limit)
    }

    fn step_current(
        &mut self,
        cfg: &SimConfig,
        phase: [f64; 3],
        elec_angle: f64,
        iq_ref: f64,
    ) -> [f64; 3] {
        let c = &cfg.control;
        let m = &cfg.motor;
        let inv = &cfg.inverter;
        let dt = cfg.pwm_period();

        // Clarke + Park
        let i_alpha = (2.0 * phase[0] - phase[1] - phase[2]) / 3.0;
        let i_beta = (phase[1] - phase[2]) / 3.0_f64.sqrt();
        let (sn, cs) = elec_angle.sin_cos();
        let id = cs * i_alpha + sn * i_beta;
        let iq = -sn * i_alpha + cs * i_beta;

        let omega_e = if let Some(prev) = self.prev_elec_angle {
            let mut d = elec_angle - prev;
            while d > PI {
                d -= TAU;
            }
            while d < -PI {
                d += TAU;
            }
            d / dt
        } else {
            0.0
        };
        self.prev_elec_angle = Some(elec_angle);

        let iq_cmd = iq_ref.clamp(-c.current_limit, c.current_limit);
        let err_d = 0.0 - id;
        let err_q = iq_cmd - iq;

        let v_max = if inv.modulation == Modulation::Spwm {
            inv.bus_voltage * 0.5 * (inv.duty_max - inv.duty_min)
        } else {
            inv.bus_voltage / 3.0_f64.sqrt() * (inv.duty_max - inv.duty_min)
        };

        self.id_int = (self.id_int + c.current_ki * err_d * dt).clamp(-v_max, v_max);
        self.iq_int = (self.iq_int + c.current_ki * err_q * dt).clamp(-v_max, v_max);

        let (ff_d, ff_q) = if c.feedforward {
            (-omega_e * m.lq * iq, omega_e * (m.ld * id + m.flux))
        } else {
            (0.0, 0.0)
        };

        let mut vd = c.current_kp_d * err_d + self.id_int + ff_d;
        let mut vq = c.current_kp_q * err_q + self.iq_int + ff_q;
        let mag = vd.hypot(vq);
        if mag > v_max && mag > 1e-9 {
            let scale = v_max / mag;
            vd *= scale;
            vq *= scale;
        }

        let adv_angle = elec_angle + omega_e * dt * c.angle_delay_cycles;
        let (asn, acs) = adv_angle.sin_cos();
        let v_alpha = acs * vd - asn * vq;
        let v_beta = asn * vd + acs * vq;

        let va = v_alpha;
        let vb = -0.5 * v_alpha + 3.0_f64.sqrt() * 0.5 * v_beta;
        let vc = -0.5 * v_alpha - 3.0_f64.sqrt() * 0.5 * v_beta;

        let vbus = inv.bus_voltage.max(1.0);
        if inv.modulation == Modulation::Spwm {
            [
                (0.5 + va / vbus).clamp(inv.duty_min, inv.duty_max),
                (0.5 + vb / vbus).clamp(inv.duty_min, inv.duty_max),
                (0.5 + vc / vbus).clamp(inv.duty_min, inv.duty_max),
            ]
        } else {
            let vmax = va.max(vb).max(vc);
            let vmin = va.min(vb).min(vc);
            let v_offset = -0.5 * (vmax + vmin);
            [
                (0.5 + (va + v_offset) / vbus).clamp(inv.duty_min, inv.duty_max),
                (0.5 + (vb + v_offset) / vbus).clamp(inv.duty_min, inv.duty_max),
                (0.5 + (vc + v_offset) / vbus).clamp(inv.duty_min, inv.duty_max),
            ]
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SimFrame {
    pub time: f64,
    pub values: [f64; SIM_CHANNELS.len()],
}

type StateVec = [f64; 6];

pub struct SimEngine {
    pub config: SimConfig,
    state: StateVec,
    ticks: u64,
    controller: PureRustFocController,
    firmware: Option<LoadedFirmware>,
    duty: [f64; 3],
    delayed: VecDeque<[f64; 3]>,
    iq_reference: f64,
    speed_reference: f64,
}

impl SimEngine {
    pub fn new(config: SimConfig) -> Result<Self, String> {
        let firmware = config
            .firmware
            .as_ref()
            .map(LoadedFirmware::load)
            .transpose()?;
        Ok(Self {
            config,
            state: [0.0; 6],
            ticks: 0,
            controller: PureRustFocController::default(),
            firmware,
            duty: [0.5; 3],
            delayed: VecDeque::new(),
            iq_reference: 0.0,
            speed_reference: 0.0,
        })
    }

    pub fn time(&self) -> f64 {
        (self.ticks as f64) * self.config.dt()
    }

    pub fn finished(&self) -> bool {
        self.time() + self.config.dt() * 0.01 >= self.config.experiment.duration
    }

    pub fn frame(&self) -> SimFrame {
        let time = self.time();
        let c = &self.config;
        let s = self.state;
        let phase = phase_currents(s, c.motor.pole_pairs);
        let (em_torque, bus_current, loss) = self.electrical_metrics(s, phase);
        let (_, _, trans_torque) = self.mechanical(s, em_torque, time);
        SimFrame {
            time,
            values: [
                s[4],
                s[5] * 60.0 / TAU,
                s[2],
                s[3] * 60.0 / TAU,
                (s[2] * c.motor.pole_pairs as f64).rem_euclid(TAU),
                s[0],
                s[1],
                self.iq_reference,
                em_torque,
                trans_torque,
                self.load(time, s[4]),
                phase[0],
                phase[1],
                phase[2],
                bus_current,
                loss,
                self.speed_reference * 60.0 / TAU / c.gear.ratio.max(1.0),
                c.inverter.bus_voltage,
            ],
        }
    }

    pub fn advance(&mut self) -> Result<SimFrame, String> {
        let sample_every = self.config.experiment.sample_every.max(1);
        let substeps = self.config.experiment.substeps.max(1) as u64;
        for _ in 0..sample_every {
            if self.ticks.is_multiple_of(substeps) {
                self.step_control()?;
            }
            let t = self.time();
            let dt = self.config.dt();
            self.integrate(t, dt);
            self.ticks += 1;
            if self.state.iter().any(|v| !v.is_finite() || v.abs() > 1e8) {
                return Err("模型数值发散, 请检查电机参数或积分步长".into());
            }
        }
        Ok(self.frame())
    }

    fn step_control(&mut self) -> Result<(), String> {
        let time = self.time();
        let target = self.config.target(time);
        let pole_pairs = self.config.motor.pole_pairs;
        let phase = phase_currents(self.state, pole_pairs);

        let load_val = self.load(time, self.state[4]) as f32;
        if let Some(fw) = self.firmware.as_mut() {
            let speed_mode = self.config.control.mode == SimControlMode::Speed;
            let input = NativeInput {
                phase: phase.map(|v| v as f32),
                bus: self.config.inverter.bus_voltage as f32,
                motor_angle: self.state[2].rem_euclid(TAU) as f32,
                output_angle: self.state[4].rem_euclid(TAU) as f32,
                motor_temperature: 25.0,
                inverter_temperature: 25.0,
                load: load_val,
                target: if speed_mode {
                    (target * TAU / 60.0) as f32
                } else {
                    target as f32
                },
                forced_angle: 0.0,
                now_us: (time * 1e6).round() as u32,
                mode: match self.config.control.mode {
                    SimControlMode::Current => 0,
                    SimControlMode::Speed => 1,
                    SimControlMode::Position => 7,
                },
                flags: 0,
            };
            let mut out = NativeOutput::default();
            unsafe { (fw.step)(fw.state.as_ptr(), &input, &mut out) };
            self.iq_reference = out.iq_reference as f64;
            let duty = out.duty.map(f64::from);
            self.delayed.push_back(duty);
            if self.delayed.len() > self.config.control.pwm_delay_cycles as usize {
                self.duty = self.delayed.pop_front().unwrap();
            }
            return Ok(());
        }

        let substeps = self.config.experiment.substeps.max(1) as u64;
        let divider = self.config.control.speed_divider.max(1) as u64;
        match self.config.control.mode {
            SimControlMode::Current => {
                self.iq_reference = target.clamp(
                    -self.config.control.current_limit,
                    self.config.control.current_limit,
                );
            }
            SimControlMode::Speed | SimControlMode::Position => {
                if (self.ticks / substeps).is_multiple_of(divider) {
                    let speed_cmd = if self.config.control.mode == SimControlMode::Position {
                        self.config.control.position_kp
                            * (target - self.state[4])
                            * self.config.gear.ratio
                    } else {
                        target * TAU / 60.0 * self.config.gear.ratio
                    };
                    let limit = self.config.control.max_motor_rpm * TAU / 60.0;
                    self.speed_reference = speed_cmd.clamp(-limit, limit);
                    self.iq_reference = self.controller.step_speed(
                        &self.config,
                        self.speed_reference,
                        self.state[3],
                    );
                }
            }
        }
        let elec_angle = (self.state[2] * pole_pairs as f64).rem_euclid(TAU);
        let duty = self
            .controller
            .step_current(&self.config, phase, elec_angle, self.iq_reference);
        self.delayed.push_back(duty);
        if self.delayed.len() > self.config.control.pwm_delay_cycles as usize {
            self.duty = self.delayed.pop_front().unwrap();
        }
        Ok(())
    }

    fn electrical_metrics(&self, s: StateVec, phase: [f64; 3]) -> (f64, f64, f64) {
        let m = &self.config.motor;
        let inv = &self.config.inverter;
        let mut bus_current = 0.0;
        let mut loss = 0.0;
        for k in 0..3 {
            let cur = phase[k];
            let correction =
                inv.deadtime_ns * 1e-9 / self.config.pwm_period() * (cur / 0.01).tanh();
            let frac = (self.duty[k] - correction).clamp(0.0, 1.0);
            bus_current += frac * cur;
            loss += inv.on_resistance * cur * cur;
        }
        let torque = 1.5 * (m.pole_pairs as f64) * (m.flux * s[1] + (m.ld - m.lq) * s[0] * s[1]);
        (torque, bus_current, loss)
    }

    fn electrical_vd_vq(&self, s: StateVec) -> (f64, f64, f64) {
        let m = &self.config.motor;
        let inv = &self.config.inverter;
        let phase = phase_currents(s, m.pole_pairs);
        let poles: [f64; 3] = std::array::from_fn(|k| {
            let cur = phase[k];
            let correction =
                inv.deadtime_ns * 1e-9 / self.config.pwm_period() * (cur / 0.01).tanh();
            let frac = (self.duty[k] - correction).clamp(0.0, 1.0);
            frac * inv.bus_voltage - inv.on_resistance * cur
        });
        let neutral = (poles[0] + poles[1] + poles[2]) / 3.0;
        let v = poles.map(|p| p - neutral);
        let alpha = (2.0 * v[0] - v[1] - v[2]) / 3.0;
        let beta = (v[1] - v[2]) / 3.0_f64.sqrt();
        let (sn, cs) = (s[2] * m.pole_pairs as f64).sin_cos();
        let vd = cs * alpha + sn * beta;
        let vq = -sn * alpha + cs * beta;
        let torque = 1.5 * (m.pole_pairs as f64) * (m.flux * s[1] + (m.ld - m.lq) * s[0] * s[1]);
        (vd, vq, torque)
    }

    fn load(&self, time: f64, pos: f64) -> f64 {
        (if time >= self.config.experiment.load_time {
            self.config.experiment.load_nm
        } else {
            0.0
        }) + self.config.gear.gravity_nm * pos.sin()
    }

    fn mechanical(&self, s: StateVec, torque: f64, time: f64) -> (f64, f64, f64) {
        let g = &self.config.gear;
        let m = &self.config.motor;
        let load =
            self.load(time, s[4]) + g.load_damping * s[5] + g.friction * (s[5] / 0.01).tanh();
        if g.elastic {
            let delta = s[2] / g.ratio - s[4];
            let gap = g.backlash_rad * 0.5;
            let twist = (delta.abs() - gap).max(0.0) * delta.signum();
            let connected = gap == 0.0 || delta.abs() > gap;
            let transmitted = g.stiffness * twist
                + if connected {
                    g.damping * (s[3] / g.ratio - s[5])
                } else {
                    0.0
                };
            let loss = transmitted.abs() / g.ratio
                * (1.0 / g.efficiency.max(0.05) - 1.0)
                * (s[3] / 0.1).tanh();
            (
                (torque - transmitted / g.ratio - m.damping * s[3] - loss) / m.inertia,
                (transmitted - load) / g.load_inertia,
                transmitted,
            )
        } else {
            let loss = (torque * g.ratio).abs() * (1.0 - g.efficiency) * (s[5] / 0.01).tanh();
            let accel = (torque * g.ratio - m.damping * s[3] * g.ratio - loss - load)
                / (g.load_inertia + m.inertia * g.ratio * g.ratio);
            (accel * g.ratio, accel, g.load_inertia * accel + load)
        }
    }

    fn derivative(&self, s: StateVec, time: f64) -> StateVec {
        let m = &self.config.motor;
        let (vd, vq, torque) = self.electrical_vd_vq(s);
        let omega = s[3] * (m.pole_pairs as f64);
        let (motor_a, load_a, _) = self.mechanical(s, torque, time);
        [
            (vd - m.resistance * s[0] + omega * m.lq * s[1]) / m.ld,
            (vq - m.resistance * s[1] - omega * (m.ld * s[0] + m.flux)) / m.lq,
            s[3],
            motor_a,
            s[5],
            load_a,
        ]
    }

    fn integrate(&mut self, time: f64, dt: f64) {
        let s = self.state;
        let add = |k: StateVec, scale: f64| std::array::from_fn(|n| s[n] + k[n] * scale);
        let a = self.derivative(s, time);
        let b = self.derivative(add(a, dt * 0.5), time + dt * 0.5);
        let c = self.derivative(add(b, dt * 0.5), time + dt * 0.5);
        let d = self.derivative(add(c, dt), time + dt);
        self.state =
            std::array::from_fn(|n| s[n] + dt / 6.0 * (a[n] + 2.0 * b[n] + 2.0 * c[n] + d[n]));
    }
}

fn phase_currents(s: StateVec, pole_pairs: u32) -> [f64; 3] {
    let (sn, cs) = (s[2] * pole_pairs as f64).sin_cos();
    let alpha = cs * s[0] - sn * s[1];
    let beta = sn * s[0] + cs * s[1];
    [
        alpha,
        -0.5 * alpha + 3.0_f64.sqrt() * 0.5 * beta,
        -0.5 * alpha - 3.0_f64.sqrt() * 0.5 * beta,
    ]
}

/// Emit generic 2D vector primitives (`rtui/v1` `vector_canvas`) for the rotating stator/rotor
/// and drivetrain blocks so `rtstudio` draws them with zero motor-domain code!
pub fn build_scene_vector_canvas(cfg: &SimConfig, frame: &SimFrame) -> Value {
    let cx = 88.0;
    let cy = 72.0;
    let outer_r = 56.0;
    let stator_inner_r = outer_r * 0.74;
    let rotor_r = outer_r * 0.62;
    let shaft_r = outer_r * 0.20;

    let motor_angle = frame.values[2];
    let output_angle = frame.values[0];
    let speed_rpm = frame.values[1];
    let phase_currents = [frame.values[11], frame.values[12], frame.values[13]];

    let mut primitives = vec![
        // Rotor/stator background box
        json!({"kind": "rect", "x": 12.0, "y": 8.0, "w": 152.0, "h": 144.0, "radius": 8.0, "fill": "#F8FAFC", "stroke": "#E2E8F0", "strokeWidth": 1.0}),
        // Stator yoke
        json!({"kind": "circle", "cx": cx, "cy": cy, "r": outer_r, "fill": "#FFFFFF", "stroke": "#CBD5E1", "strokeWidth": 2.0}),
        json!({"kind": "circle", "cx": cx, "cy": cy, "r": stator_inner_r, "stroke": "#CBD5E1", "strokeWidth": 1.2}),
    ];

    // 3-phase winding slots
    let phase_colors = ["#EF4444", "#22C55E", "#3B82F6"];
    let slot_r = (outer_r + stator_inner_r) * 0.5;
    for (ph, base_col) in phase_colors.iter().enumerate() {
        let alpha = (phase_currents[ph].abs() / 8.0).clamp(0.28, 1.0);
        let base_a = -FRAC_PI_2 + (ph as f64) * (TAU / 3.0);
        for opp in [0.0, PI] {
            let a = base_a + opp;
            primitives.push(json!({
                "kind": "circle",
                "cx": cx + slot_r * a.cos(),
                "cy": cy + slot_r * a.sin(),
                "r": 4.8,
                "fill": base_col,
                "opacity": alpha
            }));
        }
    }

    // Rotor core
    primitives.push(json!({"kind": "circle", "cx": cx, "cy": cy, "r": rotor_r, "fill": "#F1F5F9", "stroke": "#6366F1", "strokeWidth": 1.5}));

    // Alternating N / S poles
    let visual_pp = cfg.motor.pole_pairs.clamp(1, 8) as usize;
    let total_poles = visual_pp * 2;
    let pole_ring_r = rotor_r * 0.74;
    let pole_dot_r = (TAU * pole_ring_r / (total_poles as f64 * 3.1)).clamp(2.2, 5.5);
    for i in 0..total_poles {
        let ang = motor_angle - FRAC_PI_2 + (i as f64) * (TAU / total_poles as f64);
        primitives.push(json!({
            "kind": "circle",
            "cx": cx + pole_ring_r * ang.cos(),
            "cy": cy + pole_ring_r * ang.sin(),
            "r": pole_dot_r,
            "fill": if i % 2 == 0 { "#F43F5E" } else { "#38BDF8" }
        }));
    }

    // Rotor d-axis pointer & output shaft pointer
    let d_ang = motor_angle - FRAC_PI_2;
    primitives.push(json!({
        "kind": "line",
        "x1": cx, "y1": cy,
        "x2": cx + rotor_r * 0.92 * d_ang.cos(),
        "y2": cy + rotor_r * 0.92 * d_ang.sin(),
        "stroke": "#F43F5E",
        "strokeWidth": 2.0
    }));
    let out_ang = output_angle - FRAC_PI_2;
    primitives.push(json!({
        "kind": "line",
        "x1": cx, "y1": cy,
        "x2": cx + outer_r * 0.96 * out_ang.cos(),
        "y2": cy + outer_r * 0.96 * out_ang.sin(),
        "stroke": "#6366F1",
        "strokeWidth": 2.4
    }));
    primitives.push(json!({"kind": "circle", "cx": cx, "cy": cy, "r": shaft_r, "fill": "#FFFFFF", "stroke": "#94A3B8", "strokeWidth": 1.2}));
    primitives.push(json!({
        "kind": "text",
        "x": cx, "y": 139.0,
        "align": "center",
        "text": format!("{speed_rpm:+.1} rpm · t={:.3}s", frame.time),
        "color": "#475569",
        "size": 11.5
    }));

    // 5-block drivetrain chain
    let blocks = [
        ("sim.comp.control", "控制器", format!("Iq* {:+.2} A", frame.values[7])),
        ("sim.comp.inverter", "逆变器", format!("{:.0} V · {} kHz", cfg.inverter.bus_voltage, cfg.inverter.pwm_hz / 1000)),
        ("sim.comp.motor", "电机本体", format!("{} 极对 · {:+.2} N·m", cfg.motor.pole_pairs, frame.values[8])),
        ("sim.comp.gear", "减速传动", format!("1:{:.1} · {:+.2} N·m", cfg.gear.ratio, frame.values[9])),
        ("sim.comp.load", "外部负载", format!("{:+.2} N·m", frame.values[10])),
    ];
    for (idx, (hit_id, title, subtitle)) in blocks.iter().enumerate() {
        let bx = 182.0 + (idx as f64) * 116.0;
        let by = 44.0;
        primitives.push(json!({
            "kind": "rect",
            "id": hit_id,
            "x": bx, "y": by, "w": 100.0, "h": 68.0, "radius": 8.0,
            "fill": "#FFFFFF", "stroke": "#CBD5E1", "strokeWidth": 1.2
        }));
        primitives.push(json!({
            "kind": "text",
            "x": bx + 50.0, "y": by + 26.0,
            "align": "center", "text": title, "color": "#0F172A", "size": 12.5
        }));
        primitives.push(json!({
            "kind": "text",
            "x": bx + 50.0, "y": by + 48.0,
            "align": "center", "text": subtitle, "color": "#64748B", "size": 11.0
        }));
        if idx + 1 < blocks.len() {
            primitives.push(json!({
                "kind": "line",
                "x1": bx + 102.0, "y1": by + 34.0,
                "x2": bx + 114.0, "y2": by + 34.0,
                "stroke": "#94A3B8", "strokeWidth": 1.6
            }));
        }
    }

    json!({
        "kind": "vector_canvas",
        "id": "sim.scene",
        "viewBox": [0.0, 0.0, 760.0, 160.0],
        "height": 164.0,
        "primitives": primitives
    })
}
