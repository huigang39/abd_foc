use crate::{CHANNELS, Config, ControlMode, Fidelity, controller::Controller};
use std::{collections::VecDeque, f64::consts::TAU};

#[derive(Clone, Debug)]
pub struct Frame {
    pub time: f64,
    pub values: [f64; CHANNELS.len()],
}

// id, iq, motor mechanical angle, motor angular velocity, output angle, output velocity.
type State = [f64; 6];
pub struct Engine {
    pub config: Config,
    state: State,
    ticks: u64,
    controller: Controller,
    firmware: Option<crate::firmware::NativeFirmware>,
    firmware_output: crate::firmware::Output,
    gate_enabled: bool,
    duty: [f64; 3],
    delayed: VecDeque<[f64; 3]>,
    iq_reference: f64,
    speed_reference: f64,
}
struct Electrical {
    phase: [f64; 3],
    voltage: [f64; 3],
    vd: f64,
    vq: f64,
    torque: f64,
    bus_current: f64,
    loss: f64,
}
impl Engine {
    pub fn new(config: Config) -> Result<Self, String> {
        config.validate()?;
        let firmware = config
            .firmware
            .as_ref()
            .map(|f| crate::firmware::NativeFirmware::load(f, config.experiment.prealigned))
            .transpose()?;
        let gate_enabled = firmware.is_none();
        Ok(Self {
            firmware,
            firmware_output: Default::default(),
            gate_enabled,
            config,
            state: [0.0; 6],
            ticks: 0,
            controller: Controller::new()?,
            duty: [0.5; 3],
            delayed: VecDeque::new(),
            iq_reference: 0.0,
            speed_reference: 0.0,
        })
    }
    pub fn time(&self) -> f64 {
        self.ticks as f64 * self.config.dt()
    }
    pub fn finished(&self) -> bool {
        self.time() + self.config.dt() * 0.01 >= self.config.experiment.duration
    }
    pub fn frame(&self) -> Frame {
        let time = self.time();
        let c = &self.config;
        let s = self.state;
        let gates = self.gates(time);
        let e = self.electrical(s, gates);
        let (_, _, torque) = self.mechanical(s, e.torque, time);
        let target = c.target(time);
        Frame {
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
                e.torque,
                torque,
                self.load(time, s[4]),
                s[2] / c.gear.ratio - s[4],
                e.phase[0],
                e.phase[1],
                e.phase[2],
                e.voltage[0],
                e.voltage[1],
                e.voltage[2],
                self.duty[0],
                self.duty[1],
                self.duty[2],
                if c.inverter.fidelity == Fidelity::Switching {
                    u8::from(gates[0].0) as f64
                } else {
                    f64::NAN
                },
                if c.inverter.fidelity == Fidelity::Switching {
                    u8::from(gates[0].1) as f64
                } else {
                    f64::NAN
                },
                e.bus_current,
                e.loss,
                if c.control.mode == ControlMode::Position {
                    target
                } else {
                    f64::NAN
                },
                if c.control.mode != ControlMode::Current {
                    self.speed_reference * 60.0 / TAU / c.gear.ratio
                } else {
                    f64::NAN
                },
                c.inverter.bus_voltage,
                self.firmware_output.faults as f64,
                self.firmware_output.warnings as f64,
                u8::from(self.gate_enabled) as f64,
                if self.firmware.is_some() {
                    self.firmware_output.id as f64
                } else {
                    f64::NAN
                },
                if self.firmware.is_some() {
                    self.firmware_output.iq as f64
                } else {
                    f64::NAN
                },
                if self.firmware.is_some() {
                    self.firmware_output.speed as f64 * 60.0 / TAU
                } else {
                    f64::NAN
                },
                u8::from(self.firmware_output.flags & 4 != 0) as f64,
                u8::from(self.firmware_output.flags & 2 != 0) as f64,
                u8::from(self.firmware_output.flags & 8 != 0) as f64,
            ],
        }
    }
    /// One uniformly sampled frame. Control and integration clocks are integer-based.
    pub fn advance(&mut self) -> Result<Frame, String> {
        for _ in 0..self.config.experiment.sample_every {
            if self
                .ticks
                .is_multiple_of(self.config.experiment.substeps as u64)
            {
                self.control()?;
            }
            let start = self.time();
            let end = start + self.config.dt();
            let mut time = start;
            // Split at exact PWM edges and turn-on delays, even when dead time < dt.
            while time < end - self.config.dt() * 1e-8 {
                let next = if self.config.inverter.fidelity == Fidelity::Switching {
                    self.next_edge(time, end)
                } else {
                    end
                };
                let gates = self.gates((time + next) * 0.5);
                self.integrate(time, next - time, gates);
                time = next;
            }
            self.ticks += 1;
            if self.state.iter().any(|v| !v.is_finite() || v.abs() > 1e8)
                || self.state[0].hypot(self.state[1]) > self.config.control.current_limit * 1000.0
            {
                return Err("模型数值发散，仿真已暂停。请核对参数、增益及积分步长。".into());
            }
        }
        Ok(self.frame())
    }
    fn firmware_control(&mut self) -> Result<(), String> {
        let c = &self.config;
        let speed_mode = c.control.mode == ControlMode::Speed;
        let target = c.target(self.time());
        let input = crate::firmware::Input {
            phase: phase_currents(self.state, c.motor.pole_pairs).map(|v| v as f32),
            bus: c.inverter.bus_voltage as f32,
            motor_angle: self.state[2].rem_euclid(TAU) as f32,
            output_angle: self.state[4].rem_euclid(TAU) as f32,
            motor_temperature: c.experiment.motor_temperature as f32,
            inverter_temperature: c.experiment.inverter_temperature as f32,
            load: self.load(self.time(), self.state[4]) as f32,
            target: if speed_mode {
                target * TAU / 60.0
            } else {
                target
            } as f32,
            forced_angle: c.experiment.forced_angle_rad as f32,
            now_us: (self.time() * 1e6).round() as u64 as u32,
            mode: u32::from(speed_mode),
            flags: u32::from(!c.experiment.motor_encoder_valid)
                | (u32::from(!c.experiment.output_encoder_valid) << 1),
        };
        let out = self.firmware.as_mut().unwrap().step(&input);
        self.firmware_output = out;
        self.iq_reference = out.iq_reference as f64;
        self.speed_reference = if speed_mode {
            target * TAU / 60.0 * c.gear.ratio
        } else {
            0.0
        };
        self.gate_enabled = out.flags & 1 != 0;
        if !self.gate_enabled {
            self.delayed.clear();
            self.duty = [0.5; 3];
        } else {
            let duty = out.duty.map(f64::from);
            if duty
                .iter()
                .any(|d| !d.is_finite() || !(0.0..=1.0).contains(d))
            {
                return Err("固件返回了无效占空比，仿真已停止。".into());
            }
            self.delayed.push_back(duty);
            if self.delayed.len() > c.control.pwm_delay_cycles as usize {
                self.duty = self.delayed.pop_front().unwrap();
            }
        }
        Ok(())
    }
    fn control(&mut self) -> Result<(), String> {
        if self.firmware.is_some() {
            return self.firmware_control();
        }
        let c = &self.config;
        let target = c.target(self.time());
        if c.control.mode == ControlMode::Current {
            self.iq_reference = target.clamp(-c.control.current_limit, c.control.current_limit);
        } else if (self.ticks / c.experiment.substeps as u64)
            .is_multiple_of(c.control.speed_divider as u64)
        {
            let speed = if c.control.mode == ControlMode::Position {
                c.control.position_kp * (target - self.state[4]) * c.gear.ratio
            } else {
                target * TAU / 60.0 * c.gear.ratio
            };
            let limit = c.control.max_motor_rpm * TAU / 60.0;
            self.speed_reference = speed.clamp(-limit, limit);
            self.iq_reference = self
                .controller
                .speed(c, self.speed_reference, self.state[3])?;
        }
        let phase = phase_currents(self.state, c.motor.pole_pairs);
        let duty = self.controller.current(
            c,
            phase,
            (self.state[2] * c.motor.pole_pairs as f64).rem_euclid(TAU),
            self.iq_reference,
        )?;
        self.delayed.push_back(duty);
        if self.delayed.len() > c.control.pwm_delay_cycles as usize {
            self.duty = self.delayed.pop_front().unwrap();
        }
        Ok(())
    }
    fn gates(&self, time: f64) -> [(bool, bool); 3] {
        if !self.gate_enabled {
            return [(false, false); 3];
        }
        let period = self.config.pwm_period();
        let phase = (time / period).rem_euclid(1.0);
        let dead = self.config.inverter.deadtime_ns * 1e-9 / period;
        self.duty.map(|d| {
            if d <= 0.0 {
                return (false, true);
            }
            if d >= 1.0 {
                return (true, false);
            }
            let rise = (1.0 - d) * 0.5;
            let fall = (1.0 + d) * 0.5;
            // Wrapped distance from the off edge also handles a pulse spanning cycle boundaries.
            let high = phase >= rise && phase < fall && phase - rise >= dead;
            let low = (phase < rise || phase >= fall) && (phase - fall).rem_euclid(1.0) >= dead;
            (high, low)
        })
    }
    fn next_edge(&self, time: f64, end: f64) -> f64 {
        let period = self.config.pwm_period();
        let cycle = (time / period).floor();
        let dead = self.config.inverter.deadtime_ns * 1e-9;
        let mut next = end;
        for d in self.duty {
            if d <= 0.0 || d >= 1.0 {
                continue;
            }
            let rise = (1.0 - d) * 0.5 * period;
            let fall = (1.0 + d) * 0.5 * period;
            for offset in [rise, rise + dead, fall, fall + dead] {
                for k in [cycle - 1.0, cycle, cycle + 1.0] {
                    let edge = k * period + offset;
                    if edge > time + period * 1e-10 && edge < next {
                        next = edge;
                    }
                }
            }
        }
        next
    }
    fn electrical(&self, s: State, gates: [(bool, bool); 3]) -> Electrical {
        let c = &self.config;
        let m = &c.motor;
        let i = &c.inverter;
        let phase = phase_currents(s, m.pole_pairs);
        let mut loss = 0.0;
        let mut bus_current = 0.0;
        let poles = std::array::from_fn::<_, 3, _>(|k| {
            let current = phase[k];
            if i.fidelity == Fidelity::Average && self.gate_enabled {
                let correction = i.deadtime_ns * 1e-9 / c.pwm_period() * (current / 0.01).tanh();
                let fraction = (self.duty[k] - correction).clamp(0.0, 1.0);
                bus_current += fraction * current;
                loss += i.on_resistance * current * current;
                fraction * i.bus_voltage - i.on_resistance * current
            } else if gates[k].0 {
                bus_current += current;
                loss += i.on_resistance * current * current;
                i.bus_voltage - i.on_resistance * current
            } else if gates[k].1 {
                loss += i.on_resistance * current * current;
                -i.on_resistance * current
            } else {
                // Both transistors are off: ideal antiparallel diode freewheeling.
                loss += i.diode_drop * current.abs();
                if current < 0.0 {
                    bus_current += current;
                    i.bus_voltage + i.diode_drop
                } else {
                    -i.diode_drop
                }
            }
        });
        let neutral = poles.iter().sum::<f64>() / 3.0;
        let voltage = poles.map(|v| v - neutral);
        let alpha = (2.0 * voltage[0] - voltage[1] - voltage[2]) / 3.0;
        let beta = (voltage[1] - voltage[2]) / 3.0_f64.sqrt();
        let (sn, cs) = (s[2] * m.pole_pairs as f64).sin_cos();
        Electrical {
            phase,
            voltage,
            vd: cs * alpha + sn * beta,
            vq: -sn * alpha + cs * beta,
            torque: 1.5 * m.pole_pairs as f64 * (m.flux * s[1] + (m.ld - m.lq) * s[0] * s[1]),
            bus_current,
            loss,
        }
    }
    fn load(&self, time: f64, position: f64) -> f64 {
        (if time >= self.config.experiment.load_time {
            self.config.experiment.load_nm
        } else {
            0.0
        }) + self.config.gear.gravity_nm * position.sin()
    }
    fn mechanical(&self, s: State, torque: f64, time: f64) -> (f64, f64, f64) {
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
            // Passive loss opposes motor motion for both motoring and back-driving.
            let loss =
                transmitted.abs() / g.ratio * (1.0 / g.efficiency - 1.0) * (s[3] / 0.1).tanh();
            (
                (torque - transmitted / g.ratio - m.damping * s[3] - loss) / m.inertia,
                (transmitted - load) / g.load_inertia,
                transmitted,
            )
        } else {
            let loss = (torque * g.ratio).abs() * (1.0 - g.efficiency) * (s[5] / 0.01).tanh();
            let acceleration = (torque * g.ratio - m.damping * s[3] * g.ratio - loss - load)
                / (g.load_inertia + m.inertia * g.ratio * g.ratio);
            (
                acceleration * g.ratio,
                acceleration,
                g.load_inertia * acceleration + load,
            )
        }
    }
    fn derivative(&self, s: State, time: f64, gates: [(bool, bool); 3]) -> State {
        let m = &self.config.motor;
        let e = self.electrical(s, gates);
        let omega = s[3] * m.pole_pairs as f64;
        let (motor_a, load_a, _) = self.mechanical(s, e.torque, time);
        [
            (e.vd - m.resistance * s[0] + omega * m.lq * s[1]) / m.ld,
            (e.vq - m.resistance * s[1] - omega * (m.ld * s[0] + m.flux)) / m.lq,
            s[3],
            motor_a,
            s[5],
            load_a,
        ]
    }
    fn integrate(&mut self, time: f64, dt: f64, gates: [(bool, bool); 3]) {
        let s = self.state;
        let add = |k: State, scale: f64| std::array::from_fn(|n| s[n] + k[n] * scale);
        let a = self.derivative(s, time, gates);
        let b = self.derivative(add(a, dt * 0.5), time + dt * 0.5, gates);
        let c = self.derivative(add(b, dt * 0.5), time + dt * 0.5, gates);
        let d = self.derivative(add(c, dt), time + dt, gates);
        self.state =
            std::array::from_fn(|n| s[n] + dt / 6.0 * (a[n] + 2.0 * b[n] + 2.0 * c[n] + d[n]));
    }
}
fn phase_currents(s: State, poles: u32) -> [f64; 3] {
    let (sn, cs) = (s[2] * poles as f64).sin_cos();
    let alpha = cs * s[0] - sn * s[1];
    let beta = sn * s[0] + cs * s[1];
    [
        alpha,
        -0.5 * alpha + 3.0_f64.sqrt() * 0.5 * beta,
        -0.5 * alpha - 3.0_f64.sqrt() * 0.5 * beta,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unpowered_rigid_load_conserves_angular_momentum_and_energy() {
        let mut cfg = Config::default();
        cfg.gear.elastic = false;
        cfg.gear.efficiency = 1.0;
        cfg.gear.load_damping = 0.0;
        cfg.gear.friction = 0.0;
        cfg.motor.damping = 0.0;
        cfg.experiment.load_nm = 0.0;
        let engine = Engine::new(cfg).unwrap();
        let s = [0.0, 0.0, 0.0, 9.0, 0.0, 1.0];
        let (am, ao, tau) = engine.mechanical(s, 0.0, 0.0);
        assert_eq!((am, ao, tau), (0.0, 0.0, 0.0));
    }
    #[test]
    fn elastic_gear_torque_is_reciprocal_and_damping_is_passive() {
        let mut cfg = Config::default();
        cfg.gear.efficiency = 1.0;
        cfg.gear.backlash_rad = 0.0;
        cfg.gear.friction = 0.0;
        cfg.gear.load_damping = 0.0;
        cfg.motor.damping = 0.0;
        cfg.experiment.load_nm = 0.0;
        let engine = Engine::new(cfg).unwrap();
        let g = &engine.config.gear;
        let s = [0.0, 0.0, 0.1, 3.0, 0.0, -0.1];
        let (am, ao, tau) = engine.mechanical(s, 0.0, 0.0);
        assert!((am * engine.config.motor.inertia * g.ratio + tau).abs() < 1e-10);
        assert!((ao * g.load_inertia - tau).abs() < 1e-10);
        let rate = engine.config.motor.inertia * s[3] * am
            + g.load_inertia * s[5] * ao
            + g.stiffness * (s[2] / g.ratio - s[4]) * (s[3] / g.ratio - s[5]);
        assert!(rate <= 0.0);
    }
    #[test]
    fn pwm_has_no_shoot_through_and_resolves_substep_deadtime() {
        let mut cfg = Config::default();
        cfg.inverter.fidelity = Fidelity::Switching;
        cfg.experiment.substeps = 64;
        cfg.experiment.sample_every = 2;
        let mut e = Engine::new(cfg).unwrap();
        e.duty = [0.01, 0.5, 0.99];
        let period = 1.0 / e.config.inverter.pwm_hz as f64;
        for k in 0..10000 {
            for (h, l) in e.gates(k as f64 / 10000.0 * period) {
                assert!(!(h && l));
            }
        }
        let rise = 0.25 * period;
        let dead = e.config.inverter.deadtime_ns * 1e-9;
        assert_eq!(e.gates(rise + dead * 0.5)[1], (false, false));
        assert_eq!(e.gates(rise + dead * 1.1)[1], (true, false));
        assert!((e.next_edge(rise + dead * 0.1, rise + dead * 2.0) - (rise + dead)).abs() < 1e-14);
    }
}
