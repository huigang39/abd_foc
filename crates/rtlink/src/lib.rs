use rtcore::{ControlMode, DevicePort, Project, Sample};

const LCG_MULTIPLIER: u64 = 6364136223846793005;
const LCG_INCREMENT: u64 = 1442695040888963407;
const LCG_SEED: u64 = 9876543210987654321;
const LCG_SCALE: f64 = 9007199254740992.0;
const SPEED_TAU_S: f64 = 0.3;
const TORQUE_MODE_SPEED_TAU_S: f64 = 0.55;
const IQ_TAU_S: f64 = 0.025;
const ACCEL_LIMIT_RPM_PER_S: f64 = 2500.0;
const TORQUE_MODE_SPEED_PER_A: f64 = 220.0;
const SPEED_SETTLE_BAND_RPM: f64 = 30.0;
const SPEED_RIPPLE_RPM: f64 = 3.5;
const SPEED_RIPPLE_HZ: f64 = 23.0;
const SPEED_NOISE_RPM: f64 = 6.0;
const IQ_NOISE_A: f64 = 0.02;
const LOAD_INERTIA_A_PER_RPM_S: f64 = 0.0004;
const LOAD_VISCOUS_A_PER_RPM: f64 = 0.00008;
const LOAD_COULOMB_A: f64 = 0.15;
const COULOMB_SIGN_BAND_RPM: f64 = 1.0;
const BUS_DROOP_V_PER_A: f64 = 0.3;
const BUS_RIPPLE_V: f64 = 0.08;
const BUS_RIPPLE_HZ: f64 = 17.0;
const BUS_NOISE_V: f64 = 0.015;

pub struct UnavailableDevice;

impl DevicePort for UnavailableDevice {
    fn connect(&mut self, _: &Project) -> Result<(), String> {
        Err(rtcore::tr!("rtlink.hardware_service_unavailable").into())
    }

    fn disconnect(&mut self) {}

    fn set_output(&mut self, _: bool, _: ControlMode, _: f64) {}

    fn poll(&mut self, _: f64) -> Sample {
        Sample::default()
    }
}

pub struct SimulatedDevice {
    enabled: bool,
    mode: ControlMode,
    target: f64,
    speed: f64,
    iq: f64,
    bus: f64,
    time: f64,
    limit: f64,
    seed: u64,
}
impl SimulatedDevice {
    fn next_noise(&mut self) -> f64 {
        self.seed = self
            .seed
            .wrapping_mul(LCG_MULTIPLIER)
            .wrapping_add(LCG_INCREMENT);
        ((self.seed >> 11) as f64 / LCG_SCALE) * 2.0 - 1.0
    }
}
impl Default for SimulatedDevice {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: ControlMode::Speed,
            target: 0.0,
            speed: 0.0,
            iq: 0.0,
            bus: 24.0,
            time: 0.0,
            limit: 3.0,
            seed: LCG_SEED,
        }
    }
}
impl DevicePort for SimulatedDevice {
    fn connect(&mut self, p: &Project) -> Result<(), String> {
        *self = Self::default();
        self.bus = p.power.nominal_bus_v;
        self.limit = p.control.iq_limit_a;
        self.mode = p.control.mode;
        Ok(())
    }
    fn disconnect(&mut self) {
        self.enabled = false;
        self.target = 0.0;
        self.speed = 0.0;
        self.iq = 0.0;
    }
    fn set_output(&mut self, enabled: bool, mode: ControlMode, target: f64) {
        self.enabled = enabled;
        self.mode = mode;
        self.target = if enabled { target } else { 0.0 };
    }
    fn poll(&mut self, dt: f64) -> Sample {
        self.time += dt;
        let speed_mode = self.mode == ControlMode::Speed;
        let desired = if self.enabled {
            if speed_mode {
                self.target
            } else {
                self.target * TORQUE_MODE_SPEED_PER_A
            }
        } else {
            0.0
        };
        let tau = if speed_mode {
            SPEED_TAU_S
        } else {
            TORQUE_MODE_SPEED_TAU_S
        };
        let step_cap = ACCEL_LIMIT_RPM_PER_S * dt.max(0.0);
        let step = ((desired - self.speed) * (1.0 - (-dt / tau).exp())).clamp(-step_cap, step_cap);
        let accel = if dt > 0.0 { step / dt } else { 0.0 };
        self.speed += step;
        let coulomb = if self.speed > COULOMB_SIGN_BAND_RPM {
            LOAD_COULOMB_A
        } else if self.speed < -COULOMB_SIGN_BAND_RPM {
            -LOAD_COULOMB_A
        } else {
            0.0
        };
        let iq_demand = if self.enabled {
            if speed_mode {
                (accel * LOAD_INERTIA_A_PER_RPM_S + self.speed * LOAD_VISCOUS_A_PER_RPM + coulomb)
                    .clamp(-self.limit, self.limit)
            } else {
                self.target.clamp(-self.limit, self.limit)
            }
        } else {
            0.0
        };
        self.iq += (iq_demand - self.iq) * (1.0 - (-dt / IQ_TAU_S).exp());
        let settled = (desired - self.speed).abs() < SPEED_SETTLE_BAND_RPM;
        let ripple = if self.enabled && settled {
            SPEED_RIPPLE_RPM * (self.time * SPEED_RIPPLE_HZ).sin()
        } else {
            0.0
        };
        let speed_noise = if self.enabled {
            SPEED_NOISE_RPM * self.next_noise()
        } else {
            0.0
        };
        let iq_noise = if self.enabled {
            IQ_NOISE_A * self.next_noise()
        } else {
            0.0
        };
        let bus_noise = BUS_NOISE_V * self.next_noise();
        Sample {
            iq_a: self.iq + iq_noise,
            speed_rpm: self.speed + ripple + speed_noise,
            target_rpm: desired,
            bus_v: self.bus - BUS_DROOP_V_PER_A * self.iq.abs()
                + BUS_RIPPLE_V * (self.time * BUS_RIPPLE_HZ).sin()
                + bus_noise,
            ..Sample::default()
        }
    }
}
pub struct AdapterCapability {
    pub name: &'static str,
    pub available: bool,
    pub reason: &'static str,
}
pub fn capabilities() -> [AdapterCapability; 2] {
    [
        AdapterCapability {
            name: "J-Link / SWD",
            available: false,
            reason: rtcore::tr!("rtlink.hardware_service_unavailable"),
        },
        AdapterCapability {
            name: "EtherCAT",
            available: false,
            reason: rtcore::tr!("rtlink.master_service_unavailable"),
        },
    ]
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disconnected_and_disabled_devices_do_not_drive() {
        let mut d = SimulatedDevice::default();
        d.connect(&Project::example()).unwrap();
        d.set_output(false, ControlMode::Speed, 1000.0);
        assert_eq!(d.poll(0.1).speed_rpm, 0.0);
        d.set_output(true, ControlMode::Speed, 1000.0);
        assert!(d.poll(0.1).speed_rpm > 0.0);
        d.disconnect();
        assert_eq!(d.poll(0.1).speed_rpm, 0.0);
    }

    #[test]
    fn speed_tracks_target_through_first_order_inertia() {
        let mut d = SimulatedDevice::default();
        d.connect(&Project::example()).unwrap();
        d.set_output(true, ControlMode::Speed, 1200.0);
        let early = d.poll(0.05);
        assert_eq!(early.target_rpm, 1200.0);
        assert!(early.speed_rpm < 200.0, "early {}", early.speed_rpm);
        let mut prev = early.speed_rpm;
        for _ in 0..1200 {
            let s = d.poll(0.005);
            assert!(
                (s.speed_rpm - prev).abs() <= ACCEL_LIMIT_RPM_PER_S * 0.005 + 18.0,
                "delta {}",
                (s.speed_rpm - prev).abs()
            );
            prev = s.speed_rpm;
        }
        assert!((prev - 1200.0).abs() < 20.0, "settled {}", prev);
        d.set_output(false, ControlMode::Speed, 0.0);
        for _ in 0..600 {
            d.poll(0.005);
        }
        let off = d.poll(0.005);
        assert!(off.iq_a.abs() < 1e-6, "off iq {}", off.iq_a);
        assert!(off.speed_rpm.abs() < 1.0, "off speed {}", off.speed_rpm);
    }

    #[test]
    fn acceleration_and_current_obey_limits() {
        let mut p = Project::example();
        p.control.iq_limit_a = 0.8;
        let mut d = SimulatedDevice::default();
        d.connect(&p).unwrap();
        d.set_output(true, ControlMode::Speed, 3000.0);
        let mut prev = 0.0;
        for _ in 0..900 {
            let s = d.poll(0.01);
            assert!(
                s.speed_rpm - prev <= ACCEL_LIMIT_RPM_PER_S * 0.01 + 14.0,
                "rise {}",
                s.speed_rpm - prev
            );
            assert!(
                s.iq_a.abs() <= 0.8 + IQ_NOISE_A + 1e-9,
                "iq {}",
                s.iq_a.abs()
            );
            prev = s.speed_rpm;
        }
        assert!(prev > 2900.0, "reached {}", prev);
    }

    #[test]
    fn measurement_noise_is_bounded_and_reproducible() {
        let mut a = SimulatedDevice::default();
        let mut b = SimulatedDevice::default();
        a.connect(&Project::example()).unwrap();
        b.connect(&Project::example()).unwrap();
        for i in 0..800 {
            let target = if i < 400 { 800.0 } else { -400.0 };
            a.set_output(true, ControlMode::Speed, target);
            b.set_output(true, ControlMode::Speed, target);
            let sa = a.poll(0.01);
            let sb = b.poll(0.01);
            assert_eq!(sa.iq_a.to_bits(), sb.iq_a.to_bits());
            assert_eq!(sa.speed_rpm.to_bits(), sb.speed_rpm.to_bits());
            assert_eq!(sa.bus_v.to_bits(), sb.bus_v.to_bits());
            assert!(sa.iq_a.abs() <= 3.0 + IQ_NOISE_A + 1e-9);
            assert!(sa.speed_rpm.abs() <= 840.0, "speed {}", sa.speed_rpm);
            assert!(sa.bus_v <= 24.0 + BUS_RIPPLE_V + BUS_NOISE_V);
            assert!(
                sa.bus_v >= 24.0 - BUS_DROOP_V_PER_A * 3.0 - BUS_RIPPLE_V - BUS_NOISE_V,
                "bus {}",
                sa.bus_v
            );
        }
    }
}
