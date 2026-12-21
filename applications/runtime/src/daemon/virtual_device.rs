use super::*;
use crc32fast::hash as crc32_ieee;
use std::sync::Mutex;

const MBOX_MAGIC: u32 = 0x4A4C_4E4B;
const MBOX_VERSION: u32 = 4;
const ECHO_MAGIC: u32 = 0x3144_4D43;
const PARAM_MAGIC: u32 = 0x3152_4150;
const DIAG_MAGIC: u32 = 0x3147_4444;
const TIMING_MAGIC: u32 = 0x324D_4954;
const SOUND_MAGIC: u32 = 0x3144_4E53;
const ELECTRICAL_ZERO_TAG: u32 = 0x314C_4541;

const OP_DESCRIBE: u32 = 1;
const OP_WRITE: u32 = 2;
const OP_SAVE: u32 = 3;
const OP_DEFAULTS: u32 = 5;
const OP_INFO: u32 = 6;
const OP_DIAGNOSTICS: u32 = 8;
const OP_FRICTION: u32 = 11;
const OP_TUNE: u32 = 12;
const OP_STARTUP_SOUND: u32 = 13;

const CAP_ALL: u32 = 0x4700_0000
    | (1 << 0)
    | (1 << 1)
    | (1 << 2)
    | (1 << 3)
    | (1 << 4)
    | (1 << 5)
    | (1 << 6)
    | (1 << 7)
    | (1 << 8)
    | (1 << 9)
    | (1 << 10)
    | (1 << 11)
    | (1 << 12)
    | (1 << 13)
    | (1 << 23);

#[derive(Clone, Debug)]
struct VirtualParam {
    id: u32,
    name: &'static str,
    group: &'static str,
    unit: &'static str,
    kind: u32,
    flags: u32,
    min: f32,
    max: f32,
    default: f32,
    saved: f32,
    value: f32,
    active: f32,
}

impl VirtualParam {
    fn f32(
        id: u32,
        group: &'static str,
        name: &'static str,
        unit: &'static str,
        flags: u32,
        min: f32,
        max: f32,
        default: f32,
    ) -> Self {
        Self {
            id,
            name,
            group,
            unit,
            kind: 1,
            flags,
            min,
            max,
            default,
            saved: default,
            value: default,
            active: default,
        }
    }

    fn flag(id: u32, group: &'static str, name: &'static str, flags: u32, default: bool) -> Self {
        let v = if default { 1.0 } else { 0.0 };
        Self {
            id,
            name,
            group,
            unit: "",
            kind: 2,
            flags,
            min: 0.0,
            max: 1.0,
            default: v,
            saved: v,
            value: v,
            active: v,
        }
    }

    fn encode(&self, v: f32) -> u32 {
        if self.kind == 2 {
            u32::from(v != 0.0)
        } else {
            v.to_bits()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ActiveCalibration {
    ElectricalZero,
    EncoderJoint { mask: u32 },
    FrictionId,
    TorqueRipple,
    TorqueZero,
}

impl ActiveCalibration {
    fn ready_stage(self) -> u8 {
        match self {
            Self::ElectricalZero => 5,
            Self::EncoderJoint { .. } => 17,
            Self::FrictionId => 94,
            Self::TorqueRipple => 5,
            Self::TorqueZero => 5,
        }
    }

    fn completed_bit(self) -> u32 {
        match self {
            Self::ElectricalZero => 1,
            Self::EncoderJoint { mask } => mask,
            Self::FrictionId => 16,
            Self::TorqueRipple => 32,
            Self::TorqueZero => 8,
        }
    }

    fn requires_confirm(self) -> bool {
        !matches!(self, Self::EncoderJoint { .. })
    }
}

struct VirtualActuatorInner {
    mbox_base: u32,
    params_base: u32,
    boot: u32,
    revision: u32,
    saved_revision: u32,
    mbox: [u8; 256],
    pmbox: [u8; 512],

    owner: u32,
    accepted_commit: u32,
    publication: u32,
    statusword: u16,
    mode: i8,
    cmd_controlword: u16,
    cmd_mode: i8,
    cmd_target_pos: f32,
    cmd_target_vel: f32,
    cmd_target_trq: f32,
    prev_flags: u8,
    prev_reset_bit: bool,
    last_param_seq: u32,

    started: Instant,
    last_step: Instant,
    reducer_ratio: f64,
    pole_pairs: f64,
    motor_pos_rad: f64,
    output_pos_rad: f64,
    motor_vel_rad_s: f64,
    output_vel_rad_s: f64,
    iq_a: f64,
    id_a: f64,
    em_torque_nm: f64,
    load_torque_nm: f64,
    bus_voltage_v: f64,
    motor_temp_c: f64,
    inverter_temp_c: f64,
    electrical_angle_rad: f64,
    electrical_zero_rad: f32,
    completed_calibrations: u32,

    cal_active: Option<ActiveCalibration>,
    cal_pending: Option<ActiveCalibration>,
    cal_tick: u32,
    cal_total_ticks: u32,
    cal_progress_tenths: u16,
    pending_confirm_stage: u8,

    latched_faults: u32,
    persistent_faults: u32,
    error_code: u16,
    sample_count: u64,
    command_count: u64,
    sdo_write_count: u64,
    sdo_save_count: u64,
    reboot_count: u64,
    params: Vec<VirtualParam>,
}

impl VirtualActuatorInner {
    fn new(mbox_base: u32, params_base: u32) -> Self {
        let now = Instant::now();
        let params = vec![
            VirtualParam::f32(
                0x3110,
                "电流环",
                "电流环带宽",
                "Hz",
                0,
                100.0,
                5000.0,
                1200.0,
            ),
            VirtualParam::flag(0x3120, "电流环", "电压前馈解耦", 0, true),
            VirtualParam::f32(0x4110, "速度源", "速度观测带宽", "Hz", 0, 5.0, 500.0, 80.0),
            VirtualParam::f32(0x4220, "力矩环", "力矩环 Kt", "A/(N·m)", 0, 0.01, 5.0, 0.12),
            VirtualParam::f32(0x4230, "力矩环", "力矩环 Ks", "", 0, 0.1, 20.0, 1.0),
            VirtualParam::f32(0x4240, "力矩环", "力矩环 Kv", "", 0, 0.0, 5.0, 0.05),
            VirtualParam::f32(0x4250, "力矩环", "力矩限幅", "N·m", 0, 0.5, 120.0, 30.0),
            VirtualParam::flag(0x42C0, "力矩环", "力矩闭环使能", 0, false),
            VirtualParam::f32(0x4310, "速度环", "速度环 Kp", "A·s/rad", 0, 0.0, 50.0, 0.8),
            VirtualParam::f32(0x4320, "速度环", "速度环 Ki", "A/rad", 0, 0.0, 500.0, 15.0),
            VirtualParam::f32(0x4410, "位置环", "位置环 Kp", "1/s", 0, 0.0, 200.0, 20.0),
            VirtualParam::f32(
                0x4420,
                "速度环",
                "速度环 Kp(标准)",
                "A·s/rad",
                0,
                0.0,
                100.0,
                0.8,
            ),
            VirtualParam::f32(
                0x4430,
                "速度环",
                "速度环 Ki(标准)",
                "A/rad",
                0,
                0.0,
                500.0,
                15.0,
            ),
            VirtualParam::f32(0x4510, "PD 环", "PD 环 Kp", "N·m/rad", 0, 0.0, 200.0, 10.0),
            VirtualParam::f32(0x4520, "PD 环", "PD 环 Kd", "N·m·s/rad", 0, 0.0, 20.0, 0.5),
            VirtualParam::f32(0x6110, "无感控制", "无感观测器", "", 0, 0.0, 2.0, 1.0),
            VirtualParam::f32(0x6120, "无感控制", "无感零速启动", "", 0, 0.0, 1.0, 1.0),
            VirtualParam::f32(0x1160, "电机参数", "电机最大电流", "A", 1, 1.0, 100.0, 25.0),
            VirtualParam::f32(
                0x1170,
                "电机参数",
                "电机极对数",
                "",
                1 | 8 | 16,
                1.0,
                64.0,
                14.0,
            ),
            VirtualParam::f32(
                0x1240,
                "力矩传感器",
                "力矩零点偏置",
                "N·m",
                2 | 4,
                -5.0,
                5.0,
                0.0,
            ),
        ];
        let mut inner = Self {
            mbox_base,
            params_base,
            boot: 1,
            revision: 1,
            saved_revision: 1,
            mbox: [0u8; 256],
            pmbox: [0u8; 512],
            owner: 0,
            accepted_commit: 0,
            publication: 2,
            statusword: 0x0021,
            mode: 9,
            cmd_controlword: 6,
            cmd_mode: 9,
            cmd_target_pos: 0.0,
            cmd_target_vel: 0.0,
            cmd_target_trq: 0.0,
            prev_flags: 0,
            prev_reset_bit: false,
            last_param_seq: 0,
            started: now,
            last_step: now,
            reducer_ratio: 10.0,
            pole_pairs: 14.0,
            motor_pos_rad: 0.0,
            output_pos_rad: 0.0,
            motor_vel_rad_s: 0.0,
            output_vel_rad_s: 0.0,
            iq_a: 0.0,
            id_a: 0.0,
            em_torque_nm: 0.0,
            load_torque_nm: 0.0,
            bus_voltage_v: 48.0,
            motor_temp_c: 32.5,
            inverter_temp_c: 30.0,
            electrical_angle_rad: 0.0,
            electrical_zero_rad: 0.42,
            completed_calibrations: 0,
            cal_active: None,
            cal_pending: None,
            cal_tick: 0,
            cal_total_ticks: 12,
            cal_progress_tenths: 0,
            pending_confirm_stage: 0,
            latched_faults: 0,
            persistent_faults: 0,
            error_code: 0,
            sample_count: 0,
            command_count: 0,
            sdo_write_count: 0,
            sdo_save_count: 0,
            reboot_count: 0,
            params,
        };
        inner.init_headers();
        inner.publish_feedback();
        inner
    }

    fn reconfigure_addresses(&mut self, mbox_base: u32, params_base: u32) {
        self.mbox_base = mbox_base;
        self.params_base = params_base;
        self.init_headers();
        self.publish_feedback();
    }

    fn init_headers(&mut self) {
        put_u32(&mut self.mbox, 0, MBOX_MAGIC);
        put_u32(&mut self.mbox, 4, MBOX_VERSION);
        put_u32(&mut self.mbox, 8, 256);

        put_u32(&mut self.pmbox, 0, PARAM_MAGIC);
        put_u32(&mut self.pmbox, 4, 1);
        put_u32(&mut self.pmbox, 8, self.boot);
        put_u32(&mut self.pmbox, 12, 512);
    }

    fn is_enabled(&self) -> bool {
        (self.statusword & 0x0004) != 0 && (self.statusword & 0x0008) == 0
    }

    fn param_value(&self, id: u32) -> Option<f32> {
        self.params.iter().find(|p| p.id == id).map(|p| p.active)
    }

    fn set_param_active(&mut self, id: u32, val: f32) {
        if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
            let clamped = val.clamp(p.min, p.max);
            p.active = clamped;
            p.value = clamped;
        }
    }

    fn handle_mbox_commit(&mut self) {
        let req_commit = get_u32(&self.mbox, 12);
        let req_session = get_u32(&self.mbox, 16);
        let req_code = get_u32(&self.mbox, 24);
        let req_crc = get_u32(&self.mbox, 28);
        let expected_crc =
            RtlinkDaemonState::seqlock_crc(&[&self.mbox[12..28], &self.mbox[32..100]]);
        if req_crc != expected_crc || req_commit == 0 || req_commit & 1 != 0 {
            return;
        }
        if req_code == 0 {
            if self.owner == req_session {
                self.owner = 0;
                self.accepted_commit = req_commit;
                self.cmd_controlword = 6;
                self.statusword = if self.latched_faults != 0 {
                    0x0008
                } else {
                    0x0021
                };
            }
            self.publish_feedback();
            return;
        }
        if self.owner != 0 && self.owner != req_session {
            return;
        }
        self.owner = req_session;
        self.accepted_commit = req_commit;
        self.command_count += 1;

        let raw_cw = u16::from_le_bytes([self.mbox[32], self.mbox[33]]);
        let tuning_write = (raw_cw & motion::tuning::CONTROLWORD_TUNING_WRITE) != 0;
        let cw = raw_cw & !motion::tuning::CONTROLWORD_TUNING_WRITE;
        let mode = self.mbox[34] as i8;
        let flags = self.mbox[35];

        self.cmd_controlword = cw;
        self.cmd_mode = mode;
        self.cmd_target_pos = get_f32(&self.mbox, 40);
        self.cmd_target_vel = get_f32(&self.mbox, 44);
        self.cmd_target_trq = get_f32(&self.mbox, 48);

        if tuning_write {
            let mask = get_u32(&self.mbox, 88);
            const SLOT_PARAM_IDS: [u32; 8] = [
                0x4510, 0x4520, 0x4310, 0x4320, 0x4410, 0x4220, 0x4230, 0x4240,
            ];
            for (i, &pid) in SLOT_PARAM_IDS.iter().enumerate() {
                if mask & (1u32 << i) != 0 {
                    let v = get_f32(&self.mbox, 56 + i * 4);
                    if v.is_finite() {
                        self.set_param_active(pid, v);
                        if i == 2 {
                            self.set_param_active(0x4420, v);
                        } else if i == 3 {
                            self.set_param_active(0x4430, v);
                        }
                    }
                }
            }
            if (mask & motion::tuning::TUNING_TORQUE_LIMIT) != 0 {
                let v = get_f32(&self.mbox, 92);
                if v.is_finite() {
                    self.set_param_active(0x4250, v);
                }
            }
            let want_en = (mask & motion::tuning::TUNING_TORQUE_LOOP_ENABLE) != 0;
            let want_dis = (mask & motion::tuning::TUNING_TORQUE_LOOP_DISABLE) != 0;
            if want_en ^ want_dis {
                self.set_param_active(0x42C0, if want_en { 1.0 } else { 0.0 });
            }
        }

        let reset_bit = (cw & 0x0080) != 0;
        if reset_bit && !self.prev_reset_bit {
            if self.persistent_faults == 0 {
                self.latched_faults = 0;
                self.error_code = 0;
                self.statusword = 0x0021;
            } else {
                self.latched_faults |= self.persistent_faults;
                self.statusword = 0x0008;
            }
        }
        self.prev_reset_bit = reset_bit;

        if self.latched_faults != 0 {
            self.statusword = 0x0008;
        } else if self.cal_active.is_some() {
            self.statusword = 0x0021;
        } else {
            self.mode = mode;
            match cw & 0x000F {
                0x000F => {
                    self.statusword = match self.statusword & 0x006F {
                        0x0021 => 0x0023,
                        0x0023 | 0x0027 => 0x0027,
                        _ => 0x0021,
                    };
                }
                0x0007 => self.statusword = 0x0023,
                _ => self.statusword = 0x0021,
            }
        }

        if flags != 0 && self.prev_flags == 0 {
            self.handle_cal_flag(flags);
        }
        self.prev_flags = flags;

        self.publish_feedback();
    }

    fn handle_cal_flag(&mut self, flag: u8) {
        match flag {
            132 => {}

            1 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::ElectricalZero);
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }

            8 | 24 | 136 => {
                if self.latched_faults == 0 {
                    let mask = match flag {
                        136 => 2,
                        24 => 4,
                        _ => 6,
                    };
                    self.cal_active = Some(ActiveCalibration::EncoderJoint { mask });
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }

            128 | 0x90..=0x94 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::FrictionId);
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }

            16 | 129 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::TorqueRipple);
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }
            4 | 32 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::TorqueZero);
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }

            130 => {
                if let Some(cal) = self.cal_pending.take() {
                    self.completed_calibrations |= cal.completed_bit();
                    if matches!(cal, ActiveCalibration::ElectricalZero) {
                        self.electrical_zero_rad = 1.2345;
                    }
                    self.pending_confirm_stage = 0;
                    self.cal_progress_tenths = 0;
                    self.revision = self.revision.wrapping_add(1);
                }
            }

            2 | 131 => {
                self.cal_active = None;
                self.cal_pending = None;
                self.cal_tick = 0;
                self.cal_progress_tenths = 0;
                self.pending_confirm_stage = 0;
            }
            _ => {}
        }
    }

    fn step_physics(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_step)
            .as_secs_f64()
            .clamp(0.0005, 0.05);
        self.last_step = now;
        self.sample_count += 1;

        if self.persistent_faults != 0 {
            self.latched_faults |= self.persistent_faults;
            self.statusword = 0x0008;
        }

        if let Some(cal) = self.cal_active {
            self.cal_tick = self.cal_tick.saturating_add(1);
            let total = self.cal_total_ticks.max(2);
            let frac = (f64::from(self.cal_tick) / f64::from(total)).clamp(0.0, 1.0);
            self.cal_progress_tenths = (frac * 1000.0).round() as u16;
            self.id_a = 1.5;
            self.iq_a = 0.0;
            self.electrical_angle_rad = frac * std::f64::consts::TAU;
            self.motor_pos_rad =
                (self.electrical_angle_rad - f64::from(self.electrical_zero_rad)) / self.pole_pairs;
            self.output_pos_rad = self.motor_pos_rad / self.reducer_ratio;
            if self.cal_tick >= total {
                self.cal_active = None;
                self.id_a = 0.0;
                if cal.requires_confirm() {
                    self.cal_pending = Some(cal);
                    self.pending_confirm_stage = cal.ready_stage();
                } else {
                    self.completed_calibrations |= cal.completed_bit();
                    self.pending_confirm_stage = cal.ready_stage();
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            self.publish_feedback();
            return;
        }

        if self.is_enabled() {
            let kt = f64::from(self.param_value(0x4220).unwrap_or(0.12)).max(0.01);
            let vel_kp = f64::from(self.param_value(0x4310).unwrap_or(0.8)).max(0.05);
            let pos_kp = f64::from(self.param_value(0x4410).unwrap_or(20.0)).max(0.5);
            let max_i = f64::from(self.param_value(0x1160).unwrap_or(25.0)).max(1.0);

            let desired_vel = match self.mode {
                9 | 3 => f64::from(self.cmd_target_vel),

                8 | 1 => {
                    let err = f64::from(self.cmd_target_pos) - self.output_pos_rad;
                    (err * pos_kp * 0.25 + f64::from(self.cmd_target_vel)).clamp(-10.0, 10.0)
                }

                10 | 4 => {
                    let target_iq = (f64::from(self.cmd_target_trq) / (kt * self.reducer_ratio))
                        .clamp(-max_i, max_i);
                    self.iq_a += (target_iq - self.iq_a) * (dt * 40.0).min(1.0);
                    self.em_torque_nm = self.iq_a * kt * self.reducer_ratio;
                    self.load_torque_nm = self.em_torque_nm * 0.92;
                    let accel = (self.em_torque_nm - self.output_vel_rad_s * 0.8) / 0.15;
                    self.output_vel_rad_s = (self.output_vel_rad_s + accel * dt).clamp(-20.0, 20.0);
                    self.output_pos_rad += self.output_vel_rad_s * dt;
                    self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
                    self.motor_pos_rad = self.output_pos_rad * self.reducer_ratio;
                    self.electrical_angle_rad = (self.motor_pos_rad * self.pole_pairs
                        + f64::from(self.electrical_zero_rad))
                    .rem_euclid(std::f64::consts::TAU);
                    self.id_a = 0.0;
                    self.publish_feedback();
                    return;
                }

                -128 => {
                    let pd_kp = f64::from(self.param_value(0x4510).unwrap_or(10.0)).max(0.1);
                    let pd_kd = f64::from(self.param_value(0x4520).unwrap_or(0.5)).max(0.01);
                    let pos_err = f64::from(self.cmd_target_pos) - self.output_pos_rad;
                    let vel_err = f64::from(self.cmd_target_vel) - self.output_vel_rad_s;
                    let desired_trq =
                        pos_err * pd_kp + vel_err * pd_kd + f64::from(self.cmd_target_trq);
                    let target_iq = (desired_trq / (kt * self.reducer_ratio)).clamp(-max_i, max_i);
                    self.iq_a += (target_iq - self.iq_a) * (dt * 40.0).min(1.0);
                    self.em_torque_nm = self.iq_a * kt * self.reducer_ratio;
                    self.load_torque_nm = self.em_torque_nm * 0.92;
                    let accel = (self.em_torque_nm - self.output_vel_rad_s * 1.2) / 0.15;
                    self.output_vel_rad_s = (self.output_vel_rad_s + accel * dt).clamp(-20.0, 20.0);
                    self.output_pos_rad += self.output_vel_rad_s * dt;
                    self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
                    self.motor_pos_rad = self.output_pos_rad * self.reducer_ratio;
                    self.electrical_angle_rad = (self.motor_pos_rad * self.pole_pairs
                        + f64::from(self.electrical_zero_rad))
                    .rem_euclid(std::f64::consts::TAU);
                    self.id_a = 0.0;
                    self.publish_feedback();
                    return;
                }
                _ => f64::from(self.cmd_target_vel),
            };

            let alpha = (dt * 25.0).min(1.0);
            let prev_vel = self.output_vel_rad_s;
            self.output_vel_rad_s += (desired_vel - self.output_vel_rad_s) * alpha;
            self.output_pos_rad += self.output_vel_rad_s * dt;
            self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
            self.motor_pos_rad = self.output_pos_rad * self.reducer_ratio;
            self.electrical_angle_rad = (self.motor_pos_rad * self.pole_pairs
                + f64::from(self.electrical_zero_rad))
            .rem_euclid(std::f64::consts::TAU);

            let vel_err = desired_vel - prev_vel;
            let ff_iq = f64::from(self.cmd_target_trq) / (kt * self.reducer_ratio);
            let target_iq =
                (vel_err * vel_kp + self.output_vel_rad_s * 0.35 + ff_iq).clamp(-max_i, max_i);
            self.iq_a += (target_iq - self.iq_a) * (dt * 30.0).min(1.0);
            self.id_a = 0.0;
            self.em_torque_nm = self.iq_a * kt * self.reducer_ratio;
            self.load_torque_nm = self.em_torque_nm * 0.92;

            let target_temp = 32.5 + self.iq_a.abs() * 0.15;
            self.motor_temp_c += (target_temp - self.motor_temp_c) * (dt * 0.5).min(1.0);
        } else {
            let decay = (dt * 15.0).min(1.0);
            self.output_vel_rad_s *= 1.0 - decay;
            self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
            self.iq_a *= 1.0 - decay;
            self.id_a *= 1.0 - decay;
            self.em_torque_nm = 0.0;
            self.load_torque_nm = 0.0;
        }

        self.publish_feedback();
    }

    fn publish_feedback(&mut self) {
        self.publication = self.publication.wrapping_add(2);
        if self.publication == 0 {
            self.publication = 2;
        }
        let sample_us = self.started.elapsed().as_micros() as u32;
        let mut valid_flags: u8 = 0x01 | 0x02 | 0x04 | 0x40;
        if self.completed_calibrations & 1 != 0 {
            valid_flags |= 0x08;
        }
        if self.cal_active.is_some() {
            valid_flags |= 16;
        }

        put_u32(&mut self.mbox, 0, MBOX_MAGIC);
        put_u32(&mut self.mbox, 4, MBOX_VERSION);
        put_u32(&mut self.mbox, 8, 256);

        put_u32(&mut self.mbox, 100, self.publication);
        put_u32(&mut self.mbox, 104, 1);
        put_u32(&mut self.mbox, 108, CAP_ALL);
        put_u32(&mut self.mbox, 112, self.accepted_commit);
        put_u32(&mut self.mbox, 116, self.owner);

        self.mbox[124..126].copy_from_slice(&self.statusword.to_le_bytes());
        self.mbox[126] = self.mode as u8;
        self.mbox[127] = valid_flags;
        put_u32(&mut self.mbox, 128, self.latched_faults);
        put_u32(&mut self.mbox, 132, self.sample_count as u32);
        put_u32(&mut self.mbox, 136, sample_us);
        put_f32(&mut self.mbox, 140, self.motor_pos_rad as f32);
        put_f32(&mut self.mbox, 144, self.motor_vel_rad_s as f32);
        put_f32(&mut self.mbox, 148, self.output_pos_rad as f32);
        put_f32(&mut self.mbox, 152, self.output_vel_rad_s as f32);
        put_f32(&mut self.mbox, 156, self.iq_a as f32);
        put_f32(&mut self.mbox, 160, self.em_torque_nm as f32);
        put_f32(&mut self.mbox, 164, self.load_torque_nm as f32);
        put_f32(&mut self.mbox, 168, self.bus_voltage_v as f32);
        put_f32(&mut self.mbox, 172, self.inverter_temp_c as f32);
        put_f32(&mut self.mbox, 176, self.motor_temp_c as f32);

        let cal_word =
            u32::from(self.cal_progress_tenths) | (u32::from(self.pending_confirm_stage) << 16);
        put_u32(&mut self.mbox, 180, cal_word);
        put_u32(&mut self.mbox, 184, 0);
        self.mbox[188..190].copy_from_slice(&0u16.to_le_bytes());
        self.mbox[190..192].copy_from_slice(&self.error_code.to_le_bytes());
        put_f32(&mut self.mbox, 212, self.electrical_angle_rad as f32);
        put_f32(&mut self.mbox, 216, self.completed_calibrations as f32);
        put_f32(&mut self.mbox, 220, self.id_a as f32);

        put_u32(&mut self.mbox, 224, ECHO_MAGIC);
        put_u32(&mut self.mbox, 228, self.accepted_commit);
        put_u32(&mut self.mbox, 232, self.owner);
        put_u32(&mut self.mbox, 236, if self.owner != 0 { 3 } else { 0 });
        put_f32(&mut self.mbox, 240, self.cmd_target_vel);
        put_f32(&mut self.mbox, 244, self.cmd_target_trq);
        self.mbox[248..250].copy_from_slice(&self.cmd_controlword.to_le_bytes());
        self.mbox[250] = self.cmd_mode as u8;
        let tl_on = self.param_value(0x42C0).is_some_and(|v| v != 0.0);
        self.mbox[251] = 3
            | motion::tuning::HOST_FEATURE_TORQUE_LOOP_PDO
            | if tl_on {
                motion::tuning::HOST_FEATURE_TORQUE_CLOSED_LOOP
            } else {
                0
            };
        put_u32(&mut self.mbox, 252, CAP_ALL);

        let crc = RtlinkDaemonState::seqlock_crc(&[&self.mbox[104..120], &self.mbox[124..256]]);
        put_u32(&mut self.mbox, 120, crc);
    }

    fn handle_param_request(&mut self) {
        let req = &self.pmbox[16..80];
        let seq = get_u32(req, 0);
        if seq == 0 || seq == self.last_param_seq {
            return;
        }
        let crc = get_u32(req, 60);
        if crc != crc32_ieee(&req[..60]) {
            return;
        }
        self.last_param_seq = seq;

        let owner = get_u32(req, 4);
        let op = get_u32(req, 8);
        let arg0 = get_u32(req, 12);
        let _arg1 = get_u32(req, 16);
        let arg2 = get_u32(req, 20);
        let arg3 = get_u32(req, 24);
        let expected_rev = get_u32(req, 28);
        let expected_boot = get_u32(req, 32);

        let mut resp = [0u8; 256];
        put_u32(&mut resp, 0, seq);
        put_u32(&mut resp, 8, self.boot);
        put_u32(&mut resp, 20, self.params.len() as u32);
        put_u32(&mut resp, 24, 1);
        put_u32(&mut resp, 44 * 4, owner);
        put_u32(&mut resp, 45 * 4, crc);

        let mut status = 1u32;

        if expected_boot != 0 && expected_boot != self.boot {
            status = 8;
        } else {
            match op {
                OP_INFO => {
                    put_u32(&mut resp, 7 * 4, ELECTRICAL_ZERO_TAG);
                    put_u32(&mut resp, 8 * 4, self.electrical_zero_rad.to_bits());
                }
                OP_DESCRIBE => {
                    let idx = arg0 as usize;
                    if let Some(p) = self.params.get(idx) {
                        put_u32(&mut resp, 7 * 4, p.id);
                        put_u32(&mut resp, 8 * 4, p.encode(p.active));
                        put_u32(&mut resp, 9 * 4, p.kind);
                        put_u32(&mut resp, 10 * 4, p.flags);
                        put_u32(&mut resp, 11 * 4, p.encode(p.value));
                        put_u32(&mut resp, 12 * 4, p.encode(p.saved));
                        put_u32(&mut resp, 13 * 4, p.encode(p.default));
                        put_u32(&mut resp, 14 * 4, p.min.to_bits());
                        put_u32(&mut resp, 15 * 4, p.max.to_bits());
                        write_cstr(&mut resp[64..96], p.group);
                        write_cstr(&mut resp[96..160], p.name);
                        write_cstr(&mut resp[160..176], p.unit);
                    } else {
                        status = 3;
                    }
                }
                OP_WRITE | OP_TUNE => {
                    let enabled = self.is_enabled();
                    if expected_rev != 0 && expected_rev != self.revision {
                        status = 5;
                    } else if let Some(p) = self.params.iter_mut().find(|p| p.id == arg0) {
                        if (p.flags & 6) != 0 {
                            status = 7;
                        } else if (p.flags & 1) != 0 && enabled {
                            status = 4;
                        } else {
                            let val = if arg2 == 2 {
                                if arg3 <= 1 { arg3 as f32 } else { f32::NAN }
                            } else {
                                f32::from_bits(arg3)
                            };
                            if !val.is_finite() || val < p.min || val > p.max {
                                status = 3;
                            } else {
                                if op == OP_TUNE {
                                    p.active = val;
                                } else {
                                    p.value = val;
                                    if (p.flags & 16) == 0 {
                                        p.active = val;
                                    }
                                }
                                self.revision = self.revision.wrapping_add(1);
                                self.sdo_write_count += 1;
                            }
                        }
                    } else {
                        status = 3;
                    }
                }
                OP_SAVE => {
                    if self.is_enabled() {
                        status = 4;
                    } else {
                        for p in &mut self.params {
                            if (p.flags & 6) == 0 {
                                p.saved = p.value;
                            }
                        }
                        self.saved_revision = self.revision;
                        self.sdo_save_count += 1;
                    }
                }
                OP_DEFAULTS => {
                    if self.is_enabled() {
                        status = 4;
                    } else {
                        for p in &mut self.params {
                            if (p.flags & 6) == 0 {
                                p.value = p.default;
                                p.active = p.default;
                            }
                        }
                        self.revision = self.revision.wrapping_add(1);
                    }
                }
                OP_DIAGNOSTICS => {
                    let d = &mut resp[28..176];
                    put_u32(d, 0, DIAG_MAGIC);
                    put_u32(d, 4, 1);
                    put_u32(d, 8, self.latched_faults);
                    put_u32(d, 12, 0);

                    put_u32(d, 4 * 4, self.sample_count as u32);
                    put_u32(d, 10 * 4, 3);

                    put_u32(d, 12 * 4, self.sample_count as u32);
                    put_u32(d, 18 * 4, 3);

                    put_u32(d, 20 * 4, TIMING_MAGIC);
                    put_u32(d, 21 * 4, 1200);
                    put_u32(d, 22 * 4, 1600);
                    put_u32(d, 23 * 4, 1800);
                    put_u32(d, 24 * 4, 1200);
                    put_u32(d, 25 * 4, 50);
                    put_u32(d, 26 * 4, 5000);
                    put_u32(d, 27 * 4, (self.sample_count as u32).max(1));
                    put_u32(d, 28 * 4, 0);
                    put_u32(d, 36 * 4, 100_000_000);

                    put_u32(d, 29 * 4, SOUND_MAGIC);
                    put_u32(d, 30 * 4, 0.0f32.to_bits());
                    put_u32(d, 31 * 4, 2.0f32.to_bits());
                    put_u32(d, 32 * 4, 3.0f32.to_bits());
                }
                OP_FRICTION | OP_STARTUP_SOUND => {
                    status = 2;
                }
                _ => {
                    status = 2;
                }
            }
        }

        put_u32(&mut resp, 4, status);
        put_u32(&mut resp, 12, self.revision);
        put_u32(&mut resp, 16, self.saved_revision);
        let resp_crc = crc32_ieee(&resp[..252]);
        put_u32(&mut resp, 252, resp_crc);
        self.pmbox[80..336].copy_from_slice(&resp);
    }

    fn reboot(&mut self) {
        self.boot = self.boot.wrapping_add(1).max(1);
        self.reboot_count += 1;

        for p in &mut self.params {
            p.value = p.saved;
            p.active = p.saved;
        }
        self.revision = self.saved_revision;
        self.owner = 0;
        self.accepted_commit = 0;
        self.cmd_controlword = 6;
        self.cmd_target_pos = 0.0;
        self.cmd_target_vel = 0.0;
        self.cmd_target_trq = 0.0;
        self.output_vel_rad_s = 0.0;
        self.motor_vel_rad_s = 0.0;
        self.iq_a = 0.0;
        self.id_a = 0.0;
        self.em_torque_nm = 0.0;
        self.load_torque_nm = 0.0;
        self.cal_active = None;
        self.cal_pending = None;
        self.cal_tick = 0;
        self.cal_progress_tenths = 0;
        self.pending_confirm_stage = 0;
        self.latched_faults = self.persistent_faults;
        if self.latched_faults == 0 {
            self.error_code = 0;
        }
        self.statusword = if self.latched_faults != 0 {
            0x0008
        } else {
            0x0021
        };
        self.prev_flags = 0;
        self.prev_reset_bit = false;
        self.last_param_seq = 0;
        self.pmbox.fill(0);
        self.init_headers();
        self.publish_feedback();
    }
}

pub struct VirtualActuator {
    inner: Mutex<VirtualActuatorInner>,
}

impl VirtualActuator {
    pub fn new(mbox_base: u32, params_base: u32) -> Self {
        Self {
            inner: Mutex::new(VirtualActuatorInner::new(mbox_base, params_base)),
        }
    }

    pub fn reconfigure(&self, mbox_base: u32, params_base: u32) {
        if let Ok(mut g) = self.inner.lock() {
            g.reconfigure_addresses(mbox_base, params_base);
        }
    }

    pub fn step(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.step_physics();
        }
    }

    pub fn reboot(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.reboot();
        }
    }

    pub fn inject_fault(&self, fault_bits: u32, error_code: u16, persistent: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.latched_faults |= fault_bits;
            if persistent {
                g.persistent_faults |= fault_bits;
            }
            if error_code != 0 {
                g.error_code = error_code;
            } else if g.error_code == 0 && fault_bits != 0 {
                g.error_code = 0x2310;
            }
            if g.latched_faults != 0 {
                g.statusword = 0x0008;
                g.cal_active = None;
                g.iq_a = 0.0;
                g.id_a = 0.0;
                g.em_torque_nm = 0.0;
            }
            g.publish_feedback();
        }
    }

    pub fn clear_condition(&self, fault_bits: Option<u32>) {
        if let Ok(mut g) = self.inner.lock() {
            match fault_bits {
                Some(bits) => g.persistent_faults &= !bits,
                None => g.persistent_faults = 0,
            }
            g.publish_feedback();
        }
    }

    pub fn configure(&self, params: &Value) {
        if let Ok(mut g) = self.inner.lock() {
            if let Some(ticks) = params["calibrationTicks"].as_u64() {
                g.cal_total_ticks = (ticks as u32).clamp(2, 5000);
            }
            if let Some(v) = params["busVoltageV"].as_f64()
                && v.is_finite()
            {
                g.bus_voltage_v = v;
            }
            if let Some(v) = params["motorTempC"].as_f64()
                && v.is_finite()
            {
                g.motor_temp_c = v;
            }
            if let Some(v) = params["inverterTempC"].as_f64()
                && v.is_finite()
            {
                g.inverter_temp_c = v;
            }
            if let Some(v) = params["reducerRatio"].as_f64()
                && v.is_finite()
                && v > 0.0
            {
                g.reducer_ratio = v;
            }
            g.publish_feedback();
        }
    }

    pub fn snapshot(&self) -> Value {
        let Ok(g) = self.inner.lock() else {
            return Value::Null;
        };
        let params: Vec<Value> = g
            .params
            .iter()
            .map(|p| {
                json!({
                    "id": format!("param.{:04X}", p.id),
                    "name": p.name,
                    "value": p.value,
                    "saved": p.saved,
                    "active": p.active,
                    "default": p.default,
                })
            })
            .collect();
        json!({
            "mboxBase": format!("0x{:08X}", g.mbox_base),
            "paramsBase": format!("0x{:08X}", g.params_base),
            "boot": g.boot,
            "revision": g.revision,
            "savedRevision": g.saved_revision,
            "owner": g.owner,
            "statusword": g.statusword,
            "enabled": g.is_enabled(),
            "mode": g.mode,
            "sensorlessActive": (g.cmd_controlword & motion::sensorless::SENSORLESS_CONTROLWORD) != 0,
            "torqueLoopEnabled": g.param_value(0x42C0).is_some_and(|v| v != 0.0),
            "latchedFaults": g.latched_faults,
            "persistentFaults": g.persistent_faults,
            "errorCode": g.error_code,
            "completedCalibrations": g.completed_calibrations,
            "pendingConfirmStage": g.pending_confirm_stage,
            "electricalZeroRad": g.electrical_zero_rad,
            "physics": {
                "outputPosRad": g.output_pos_rad,
                "outputVelRadS": g.output_vel_rad_s,
                "motorPosRad": g.motor_pos_rad,
                "motorVelRadS": g.motor_vel_rad_s,
                "iqA": g.iq_a,
                "idA": g.id_a,
                "busVoltageV": g.bus_voltage_v,
                "motorTempC": g.motor_temp_c,
                "inverterTempC": g.inverter_temp_c,
            },
            "counters": {
                "samples": g.sample_count,
                "commands": g.command_count,
                "sdoWrites": g.sdo_write_count,
                "sdoSaves": g.sdo_save_count,
                "reboots": g.reboot_count,
            },
            "params": params,
        })
    }

    pub fn read(&self, addr: u32, out: &mut [u8]) -> Result<(), String> {
        let g = self
            .inner
            .lock()
            .map_err(|_| "虚拟执行器状态锁定失败".to_owned())?;
        if addr >= g.mbox_base
            && addr.saturating_sub(g.mbox_base) as usize + out.len() <= g.mbox.len()
        {
            let off = (addr - g.mbox_base) as usize;
            out.copy_from_slice(&g.mbox[off..off + out.len()]);
            return Ok(());
        }
        if g.params_base != 0
            && addr >= g.params_base
            && addr.saturating_sub(g.params_base) as usize + out.len() <= g.pmbox.len()
        {
            let off = (addr - g.params_base) as usize;
            out.copy_from_slice(&g.pmbox[off..off + out.len()]);
            return Ok(());
        }
        Err(format!(
            "虚拟执行器读取地址越界: 0x{addr:08X} ({} bytes)",
            out.len()
        ))
    }

    pub fn write(&self, addr: u32, data: &[u8]) -> Result<(), String> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| "虚拟执行器状态锁定失败".to_owned())?;
        if addr >= g.mbox_base
            && addr.saturating_sub(g.mbox_base) as usize + data.len() <= g.mbox.len()
        {
            let off = (addr - g.mbox_base) as usize;
            g.mbox[off..off + data.len()].copy_from_slice(data);
            if off <= 12 && off + data.len() >= 16 {
                g.handle_mbox_commit();
            }
            return Ok(());
        }
        if g.params_base != 0
            && addr >= g.params_base
            && addr.saturating_sub(g.params_base) as usize + data.len() <= g.pmbox.len()
        {
            let off = (addr - g.params_base) as usize;
            g.pmbox[off..off + data.len()].copy_from_slice(data);
            if off <= 16 && off + data.len() >= 20 {
                g.handle_param_request();
            }
            return Ok(());
        }
        Err(format!(
            "虚拟执行器写入地址越界: 0x{addr:08X} ({} bytes)",
            data.len()
        ))
    }
}

fn put_u32(buf: &mut [u8], off: usize, val: u32) {
    buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
}

fn put_f32(buf: &mut [u8], off: usize, val: f32) {
    buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
}

fn get_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn get_f32(buf: &[u8], off: usize) -> f32 {
    f32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

fn write_cstr(dst: &mut [u8], text: &str) {
    dst.fill(0);
    let bytes = text.as_bytes();
    let n = bytes.len().min(dst.len().saturating_sub(1));
    dst[..n].copy_from_slice(&bytes[..n]);
}
