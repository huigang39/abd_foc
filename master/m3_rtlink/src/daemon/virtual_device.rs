use super::*;
use crc32fast::hash as crc32_ieee;
use std::sync::Mutex;

use super::diagnostics::{
    CPU_MAGIC, DIAG_MAGIC, EVENT_LOG_MAGIC, EXT_MAGIC, PROFILER_MAGIC, SOUND_MAGIC,
    TELEMETRY_MAGIC, TIMING_MAGIC,
};

const MBOX_MAGIC: u32 = 0x4A4C_4E4B;
const MBOX_VERSION: u32 = 1;
const ECHO_MAGIC: u32 = 0x3144_4D43;
const SDO_MAILBOX_MAGIC: u32 = 0x3152_4150;
const ELECTRICAL_ZERO_TAG: u32 = 0x314C_4541;
const VIRTUAL_COUNTER_HZ: u32 = 100_000_000;
const VIRTUAL_EVENT_CAP: usize = 64;

#[derive(Clone, Copy, Debug)]
struct VirtualProfileSlot {
    domain: u8,
    budget_us: u16,
    base_ticks: u32,
    calls: u32,
    latest_ticks: u32,
    min_ticks: u32,
    max_ticks: u32,
    total_ticks: u64,
    overruns: u32,
}

#[derive(Clone, Copy, Debug)]
struct VirtualEventRow {
    sequence: u32,
    timestamp_us: u32,
    meta: u32,
    code: u32,
    detail: u32,
}

#[derive(Default)]
struct VirtualEventRing {
    entries: VecDeque<VirtualEventRow>,
    dropped: u32,
    sequence: u32,
}

impl VirtualEventRing {
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        domain: u8,
        kind: u8,
        level: u8,
        sub: u8,
        ts_us: u32,
        code: u32,
        detail: u32,
    ) {
        self.sequence = self.sequence.wrapping_add(1).max(1);
        let meta = u32::from(kind)
            | (u32::from(domain) << 8)
            | (u32::from(level) << 16)
            | (u32::from(sub) << 24);
        if self.entries.len() >= VIRTUAL_EVENT_CAP {
            self.entries.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.entries.push_back(VirtualEventRow {
            sequence: self.sequence,
            timestamp_us: ts_us,
            meta,
            code,
            detail,
        });
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.dropped = 0;
        self.sequence = 0;
    }
}

const OP_DESCRIBE: u32 = 1;
const OP_WRITE: u32 = 2;
const OP_SAVE: u32 = 3;
const OP_DEFAULTS: u32 = 5;
const OP_INFO: u32 = 6;
const OP_DIAGNOSTICS: u32 = 8;
const OP_HISTORY: u32 = 9;
const OP_READ: u32 = 10;
const OP_FRICTION: u32 = 11;
const OP_TUNE: u32 = 12;
const OP_STARTUP_SOUND: u32 = 13;

const CAP_ALL: u32 = 0x4300_0000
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
    | (1 << 14)
    | (1 << 15)
    | (1 << 16)
    | (1 << 17)
    | (1 << 18)
    | (1 << 21)
    | (1 << 23);

#[derive(Clone, Debug)]
struct VirtualSdo {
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

impl VirtualSdo {
    #[allow(clippy::too_many_arguments)]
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
    Cogging,
    HarmonicReducerTorqueRipple,
    TorqueZero,
}

impl ActiveCalibration {
    fn ready_stage(self) -> u8 {
        match self {
            Self::ElectricalZero => 5,
            Self::EncoderJoint { .. } => 17,
            Self::FrictionId => 94,
            Self::Cogging => 5,
            Self::HarmonicReducerTorqueRipple => 5,
            Self::TorqueZero => 5,
        }
    }

    fn completed_bit(self) -> u32 {
        match self {
            Self::ElectricalZero => 1,
            Self::EncoderJoint { mask } => mask,
            Self::FrictionId => 16,
            Self::Cogging => 4096,
            Self::HarmonicReducerTorqueRipple => 32,
            Self::TorqueZero => 8,
        }
    }

    fn requires_confirm(self) -> bool {
        !matches!(self, Self::EncoderJoint { .. })
    }
}

struct VirtualActuatorInner {
    mbox_base: u32,
    sdo_base: u32,
    uid_addr: Option<u32>,
    uid: Vec<u8>,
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
    cmd_target_id: f32,
    lease_us: u32,
    last_command_at: Instant,
    timed_out: bool,
    pp_goal_rad: f64,
    pp_acknowledged: bool,
    prev_flags: u8,
    prev_reset_bit: bool,
    last_sdo_seq: u32,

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
    profiling_enabled: bool,
    event_log_enabled: bool,
    profile_generation: u32,
    profile_slots: [VirtualProfileSlot; 16],
    isr_events: VirtualEventRing,
    fg_events: VirtualEventRing,
    bench_active: bool,
    bench_locked_rotor: bool,
    bench_speed_clamp_rad_s: Option<f64>,
    bench_load_torque_nm: f64,
    nominal_bus_v: f64,
    phase_r_ohm: f64,
    flux_wb: f64,
    rated_current_a: f64,
    max_current_a: f64,
    bench_dc_current_a: f64,
    bench_input_power_w: f64,
    bench_back_emf_v: f64,
    params: Vec<VirtualSdo>,
}

fn default_virtual_profile_slots() -> [VirtualProfileSlot; 16] {
    let spec: [(u8, u16, u32); 16] = [
        (0, 40, 140),
        (0, 40, 210),
        (0, 40, 190),
        (0, 40, 110),
        (0, 40, 260),
        (0, 40, 130),
        (0, 40, 120),
        (0, 40, 1160),
        (1, 1000, 320),
        (1, 1000, 680),
        (1, 1000, 450),
        (1, 2000, 280),
        (1, 10000, 190),
        (1, 1000, 0),
        (1, 1000, 520),
        (1, 1000, 310),
    ];
    std::array::from_fn(|idx| {
        let (domain, budget_us, base_ticks) = spec[idx];
        VirtualProfileSlot {
            domain,
            budget_us,
            base_ticks,
            calls: 0,
            latest_ticks: 0,
            min_ticks: 0,
            max_ticks: 0,
            total_ticks: 0,
            overruns: 0,
        }
    })
}

impl VirtualActuatorInner {
    fn new(mbox_base: u32, sdo_base: u32) -> Self {
        let now = Instant::now();
        let params = vec![
            VirtualSdo::f32(
                0x3102,
                "电流环",
                "电流环带宽",
                "Hz",
                0,
                100.0,
                5000.0,
                1200.0,
            ),
            VirtualSdo::flag(0x3103, "电流环", "电压前馈解耦", 0, true),
            VirtualSdo::f32(0x3104, "电流环", "电角度源", "", 8, 0.0, 2.0, 1.0),
            VirtualSdo::f32(0x3106, "电流环", "死区补偿", "", 0, 0.0, 2.0, 0.55),
            VirtualSdo::f32(0x4102, "速度源", "速度观测带宽", "Hz", 0, 5.0, 500.0, 80.0),
            VirtualSdo::f32(0x4202, "力矩环", "力矩环 Kt", "A/(N·m)", 0, 0.01, 5.0, 0.12),
            VirtualSdo::f32(0x4203, "力矩环", "力矩环 Ks", "", 0, 0.1, 20.0, 1.0),
            VirtualSdo::f32(0x4204, "力矩环", "力矩环 Kv", "", 0, 0.0, 5.0, 0.05),
            VirtualSdo::f32(0x4205, "力矩环", "力矩限幅", "N·m", 0, 0.5, 120.0, 30.0),
            VirtualSdo::flag(0x420C, "力矩环", "力矩闭环使能", 0, false),
            VirtualSdo::f32(0x4301, "PD 环", "PD 环分频", "", 1 | 8, 1.0, 16.0, 1.0),
            VirtualSdo::f32(0x4302, "PD 环", "PD 环 Kp", "N·m/rad", 0, 0.0, 200.0, 10.0),
            VirtualSdo::f32(0x4303, "PD 环", "PD 环 Kd", "N·m·s/rad", 0, 0.0, 20.0, 0.5),
            VirtualSdo::f32(0x4401, "速度环", "速度环分频", "", 1 | 8, 1.0, 16.0, 1.0),
            VirtualSdo::f32(0x4402, "速度环", "速度环 Kp", "A·s/rad", 0, 0.0, 100.0, 0.8),
            VirtualSdo::f32(0x4403, "速度环", "速度环 Ki", "A/rad", 0, 0.0, 500.0, 15.0),
            VirtualSdo::f32(0x4501, "位置环", "位置环分频", "", 1 | 8, 1.0, 16.0, 1.0),
            VirtualSdo::flag(0x4502, "位置环", "全闭环", 1, false),
            VirtualSdo::f32(0x4503, "位置环", "位置环 Kp", "1/s", 0, 0.0, 200.0, 20.0),
            VirtualSdo::f32(0x6101, "无感控制", "无感观测器", "", 8, 0.0, 2.0, 1.0),
            VirtualSdo::f32(0x6102, "无感控制", "无感零速启动", "", 8, 0.0, 1.0, 1.0),
            VirtualSdo::f32(0x1106, "电机参数", "电机最大电流", "A", 1, 1.0, 100.0, 25.0),
            VirtualSdo::f32(
                0x1107,
                "电机参数",
                "电机极对数",
                "",
                1 | 8 | 32,
                1.0,
                64.0,
                14.0,
            ),
            VirtualSdo::f32(
                0x1204,
                "力矩传感器",
                "正向残余力矩",
                "N·m",
                2 | 4,
                -5.0,
                5.0,
                0.0,
            ),
            VirtualSdo::f32(0xD101, "故障保护", "母线过压阈值", "V", 1, 20.0, 80.0, 62.0),
            VirtualSdo::f32(0xD102, "故障保护", "母线欠压阈值", "V", 1, 10.0, 50.0, 18.0),
            VirtualSdo::f32(
                0xD201,
                "故障保护",
                "电机预警温度",
                "°C",
                0,
                30.0,
                130.0,
                75.0,
            ),
            VirtualSdo::f32(
                0xD202,
                "故障保护",
                "电机过温阈值",
                "°C",
                0,
                40.0,
                150.0,
                90.0,
            ),
            VirtualSdo::f32(
                0xD401,
                "故障保护",
                "超速保护阈值",
                "rad/s",
                0,
                0.5,
                300.0,
                30.0,
            ),
            VirtualSdo::f32(
                0xDF01,
                "校准数据",
                "输出轴零位",
                "rad",
                2 | 4,
                -6.2832,
                6.2832,
                0.0,
            ),
        ];
        let mut inner = Self {
            mbox_base,
            sdo_base,
            uid_addr: None,
            uid: vec![
                0x56, 0x49, 0x52, 0x54, 0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07,
            ],
            boot: 1,
            revision: 1,
            saved_revision: 1,
            mbox: [0u8; 256],
            pmbox: [0u8; 512],
            owner: 0,
            accepted_commit: 0,
            publication: 2,
            statusword: 0x0021,
            mode: -124,
            cmd_controlword: 6,
            cmd_mode: -124,
            cmd_target_pos: 0.0,
            cmd_target_vel: 0.0,
            cmd_target_trq: 0.0,
            cmd_target_id: 0.0,
            lease_us: 500_000,
            last_command_at: now,
            timed_out: false,
            pp_goal_rad: 0.0,
            pp_acknowledged: false,
            prev_flags: 0,
            prev_reset_bit: false,
            last_sdo_seq: 0,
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
            completed_calibrations: 1,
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
            profiling_enabled: true,
            event_log_enabled: true,
            profile_generation: 1,
            profile_slots: default_virtual_profile_slots(),
            isr_events: VirtualEventRing::default(),
            fg_events: VirtualEventRing::default(),
            bench_active: false,
            bench_locked_rotor: false,
            bench_speed_clamp_rad_s: None,
            bench_load_torque_nm: 0.0,
            nominal_bus_v: 48.0,
            phase_r_ohm: 0.15,
            flux_wb: 0.008,
            rated_current_a: 10.0,
            max_current_a: 25.0,
            bench_dc_current_a: 0.05,
            bench_input_power_w: 2.4,
            bench_back_emf_v: 0.0,
            params,
        };
        inner.record_fg_event(1, 0, 0, 1, inner.boot);
        inner.init_headers();
        inner.publish_feedback();
        inner
    }

    fn now_us(&self) -> u32 {
        self.started.elapsed().as_micros() as u32
    }

    fn record_fg_event(&mut self, kind: u8, level: u8, sub: u8, code: u32, detail: u32) {
        if self.event_log_enabled {
            let ts = self.now_us();
            self.fg_events.push(1, kind, level, sub, ts, code, detail);
        }
    }

    fn record_isr_event(&mut self, kind: u8, level: u8, sub: u8, code: u32, detail: u32) {
        if self.event_log_enabled {
            let ts = self.now_us();
            self.isr_events.push(0, kind, level, sub, ts, code, detail);
        }
    }

    fn reset_profiling(&mut self) {
        self.profile_slots = default_virtual_profile_slots();
        self.profile_generation = self.profile_generation.wrapping_add(1).max(1);
    }

    fn tick_profiling(&mut self) {
        if !self.profiling_enabled {
            return;
        }
        let jitter = (self.sample_count as u32 % 17) * 4;
        for (idx, slot) in self.profile_slots.iter_mut().enumerate() {
            if slot.base_ticks == 0 {
                continue;
            }
            if idx >= 8 && !self.sample_count.is_multiple_of(2) {
                continue;
            }
            let ticks = slot.base_ticks + (jitter + (idx as u32 * 7)) % 45;
            if slot.calls == 0 || ticks < slot.min_ticks {
                slot.min_ticks = ticks;
            }
            if ticks > slot.max_ticks {
                slot.max_ticks = ticks;
            }
            slot.latest_ticks = ticks;
            slot.total_ticks = slot.total_ticks.saturating_add(u64::from(ticks));
            slot.calls = slot.calls.saturating_add(1);
            let budget_ticks = u32::from(slot.budget_us) * (VIRTUAL_COUNTER_HZ / 1_000_000);
            if budget_ticks > 0 && ticks > budget_ticks {
                slot.overruns = slot.overruns.saturating_add(1);
            }
        }
    }

    fn reconfigure_addresses(&mut self, mbox_base: u32, sdo_base: u32) {
        self.mbox_base = mbox_base;
        self.sdo_base = sdo_base;
        self.init_headers();
        self.publish_feedback();
    }

    fn init_headers(&mut self) {
        put_u32(&mut self.mbox, 0, MBOX_MAGIC);
        put_u32(&mut self.mbox, 4, MBOX_VERSION);
        put_u32(&mut self.mbox, 8, 256);

        put_u32(&mut self.pmbox, 0, SDO_MAILBOX_MAGIC);
        put_u32(&mut self.pmbox, 4, 1);
        put_u32(&mut self.pmbox, 8, self.boot);
        put_u32(&mut self.pmbox, 12, 512);
    }

    fn is_enabled(&self) -> bool {
        (self.statusword & 0x0004) != 0 && (self.statusword & 0x0008) == 0
    }

    fn sdo_value(&self, id: u32) -> Option<f32> {
        self.params.iter().find(|p| p.id == id).map(|p| p.active)
    }

    fn set_sdo_active(&mut self, id: u32, val: f32) {
        if let Some(p) = self.params.iter_mut().find(|p| p.id == id) {
            let clamped = val.clamp(p.min, p.max);
            p.active = clamped;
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
                let was_enabled = self.is_enabled();
                self.owner = 0;
                self.accepted_commit = req_commit;
                self.cmd_controlword = 6;
                self.pp_goal_rad = self.output_pos_rad;
                self.pp_acknowledged = false;
                self.statusword = if self.latched_faults != 0 {
                    0x0008
                } else {
                    0x0021
                };
                self.record_fg_event(8, 0, 0, 1 << 8, 0);
                if was_enabled {
                    self.record_fg_event(
                        7,
                        0,
                        0,
                        (1 << 8) | ((self.mode as u8 as u32) << 16),
                        u32::from(self.error_code),
                    );
                }
            }
            self.publish_feedback();
            return;
        }
        if self.owner != 0 && self.owner != req_session {
            return;
        }
        let prev_owner = self.owner;
        let was_enabled = self.is_enabled();
        self.owner = req_session;
        self.lease_us = get_u32(&self.mbox, 20).clamp(20_000, 1_000_000);
        self.last_command_at = Instant::now();
        self.timed_out = false;
        if prev_owner == 0 && self.owner != 0 {
            self.record_fg_event(8, 0, 1, 1, self.owner);
        }
        self.accepted_commit = req_commit;
        self.command_count += 1;

        let raw_cw = u16::from_le_bytes([self.mbox[32], self.mbox[33]]);
        let tuning_write = (raw_cw & motion::tuning::CONTROLWORD_TUNING_WRITE) != 0;
        let cw = raw_cw & !motion::tuning::CONTROLWORD_TUNING_WRITE;
        let mode = self.mbox[34] as i8;
        let flags = self.mbox[35];
        let prev_cw = self.cmd_controlword;
        let prev_mode = self.mode;

        self.cmd_controlword = cw;
        self.cmd_mode = mode;
        self.cmd_target_pos = get_f32(&self.mbox, 40);
        self.cmd_target_vel = get_f32(&self.mbox, 44);
        self.cmd_target_trq = get_f32(&self.mbox, 48);
        self.cmd_target_id = get_f32(&self.mbox, 52);

        if tuning_write {
            let mask = get_u32(&self.mbox, 88);
            for spec in &motion::tuning::SLOTS {
                if mask & spec.bit == 0 {
                    continue;
                }
                let offset = if spec.bit == motion::tuning::TUNING_TORQUE_LIMIT {
                    92
                } else {
                    56 + spec.slot * 4
                };
                let value = get_f32(&self.mbox, offset);
                if value.is_finite() {
                    for key in spec.sdo_keys {
                        if let Some(id) = key
                            .strip_prefix("sdo.")
                            .and_then(|v| u32::from_str_radix(v, 16).ok())
                        {
                            self.set_sdo_active(id, value);
                        }
                    }
                }
            }
        }

        let reset_bit = (cw & 0x0080) != 0;
        if reset_bit && !self.prev_reset_bit {
            let prev_faults = self.latched_faults;
            if self.persistent_faults == 0 {
                self.latched_faults = 0;
                self.error_code = 0;
                self.statusword = 0x0021;
                if prev_faults != 0 {
                    self.record_fg_event(2, 0, 0, 1, prev_faults);
                    self.record_fg_event(4, 0, 0, 0, prev_faults);
                }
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
        let now_enabled = self.is_enabled();
        if now_enabled != was_enabled {
            let cur = u32::from(now_enabled);
            let prev = u32::from(was_enabled);
            self.record_fg_event(
                7,
                0,
                cur as u8,
                cur | (prev << 8) | ((self.mode as u8 as u32) << 16),
                u32::from(self.error_code),
            );
        }

        if flags != 0 && self.prev_flags == 0 {
            self.handle_cal_flag(flags);
        }
        self.prev_flags = flags;

        if !self.is_enabled() || self.mode != 1 {
            self.pp_goal_rad = self.output_pos_rad;
            self.pp_acknowledged = false;
        } else {
            if !was_enabled || prev_mode != 1 {
                self.pp_goal_rad = self.output_pos_rad;
                self.pp_acknowledged = false;
            }
            if (cw & 0x0010) == 0 {
                self.pp_acknowledged = false;
            } else if (prev_cw & 0x0010) == 0 || prev_mode != 1 {
                let immediate = (cw & 0x0020) != 0;
                let relative = (cw & 0x0040) != 0;
                let base = if relative {
                    if immediate {
                        self.output_pos_rad
                    } else {
                        self.pp_goal_rad
                    }
                } else {
                    0.0
                };
                let goal = f64::from(self.cmd_target_pos) + base;
                if goal.is_finite() {
                    self.pp_goal_rad = goal;
                    self.pp_acknowledged = true;
                }
            }
        }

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

            128 | 0x90..=0x93 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::FrictionId);
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }

            16 => {
                if self.latched_faults == 0 && !self.is_enabled() {
                    let zero_offset = self.output_pos_rad as f32;
                    self.output_pos_rad = 0.0;
                    self.motor_pos_rad = 0.0;
                    self.pp_goal_rad = 0.0;
                    if let Some(p) = self.params.iter_mut().find(|p| p.id == 0xDF01) {
                        let clamped = zero_offset.clamp(p.min, p.max);
                        p.value = clamped;
                        p.saved = clamped;
                        p.active = clamped;
                    }
                    self.completed_calibrations |= 64;
                    self.revision = self.revision.wrapping_add(1);
                }
            }

            129 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::HarmonicReducerTorqueRipple);
                    self.cal_pending = None;
                    self.cal_tick = 0;
                    self.cal_progress_tenths = 0;
                    self.pending_confirm_stage = 0;
                    self.statusword = 0x0021;
                }
            }

            133 => {
                if self.latched_faults == 0 {
                    self.cal_active = Some(ActiveCalibration::Cogging);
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
                    let mut bits = cal.completed_bit();
                    if matches!(cal, ActiveCalibration::FrictionId)
                        && self.params.iter().any(|p| p.id == 0x7103)
                    {
                        bits |= 4096;
                    }
                    self.completed_calibrations |= bits;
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
        self.tick_profiling();

        if self.persistent_faults != 0 {
            self.latched_faults |= self.persistent_faults;
            self.statusword = 0x0008;
        }

        if self.owner != 0 && (self.is_enabled() || self.cal_active.is_some()) {
            let active_timeout_us = self.lease_us.min(120_000).max(50_000);
            if now.saturating_duration_since(self.last_command_at)
                > Duration::from_micros(u64::from(active_timeout_us))
            {
                self.owner = 0;
                self.timed_out = true;
                self.cal_active = None;
                self.cal_pending = None;
                self.cmd_controlword = 6;
                self.cmd_target_vel = 0.0;
                self.cmd_target_trq = 0.0;
                self.cmd_target_id = 0.0;
                self.iq_a = 0.0;
                self.id_a = 0.0;
                self.em_torque_nm = 0.0;
                self.load_torque_nm = 0.0;
                self.statusword = if self.latched_faults != 0 {
                    0x0008
                } else {
                    0x0021
                };
                self.record_fg_event(8, 1, 0, 4, active_timeout_us);
            }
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
            let kt_base = f64::from(self.sdo_value(0x4202).unwrap_or(0.12)).max(0.01);
            let vel_kp = f64::from(self.sdo_value(0x4402).unwrap_or(0.8)).max(0.05);
            let pos_kp = f64::from(self.sdo_value(0x4503).unwrap_or(20.0)).max(0.5);
            let max_i = if self.bench_active {
                self.max_current_a
                    .max(f64::from(self.sdo_value(0x1106).unwrap_or(25.0)))
            } else {
                f64::from(self.sdo_value(0x1106).unwrap_or(25.0)).max(1.0)
            };

            let sat_factor = |iq: f64, rated: f64, peak: f64| -> f64 {
                if !self.bench_active || iq.abs() <= rated {
                    1.0
                } else {
                    let span = (peak - rated).max(1.0);
                    let over = ((iq.abs() - rated) / span).clamp(0.0, 1.5);
                    (1.0 - 0.13 * over * over).clamp(0.72, 1.0)
                }
            };
            let voltage_current_ceiling = |vel_out_rad_s: f64| -> f64 {
                if !self.bench_active {
                    return max_i;
                }
                let omega_e = vel_out_rad_s.abs() * self.reducer_ratio * self.pole_pairs;
                let back_emf = omega_e * self.flux_wb;
                let v_max = (self.nominal_bus_v / 3.0_f64.sqrt()) * 0.96;
                ((v_max - back_emf).max(0.0) / (self.phase_r_ohm + 0.04)).min(max_i)
            };

            if self.bench_active {
                let micro_noise = ((self.sample_count as f64) * 1.73).sin() * 0.0025
                    + (self.output_pos_rad * 4.0).sin() * 0.0018
                    + (self.motor_temp_c - 29.0) * 0.0006;
                match self.mode {
                    10 | 4 => {
                        let i_cap = voltage_current_ceiling(self.output_vel_rad_s);
                        let raw_iq =
                            f64::from(self.cmd_target_trq) / (kt_base * self.reducer_ratio);
                        let target_iq = raw_iq.clamp(-i_cap, i_cap);
                        let target_id = if self.cmd_target_id.is_finite()
                            && (self.cmd_controlword & 0x0100) == 0
                        {
                            f64::from(self.cmd_target_id).clamp(-max_i, max_i)
                        } else {
                            0.0
                        };
                        self.iq_a += (target_iq - self.iq_a) * (dt * 85.0).min(1.0);
                        self.id_a += (target_id - self.id_a) * (dt * 85.0).min(1.0);
                        let kt_eff = kt_base * sat_factor(self.iq_a, self.rated_current_a, max_i);
                        self.em_torque_nm = self.iq_a * kt_eff * self.reducer_ratio;
                        if self.bench_locked_rotor {
                            self.output_vel_rad_s = 0.0;
                            self.load_torque_nm = if self.em_torque_nm.abs() > 0.03 {
                                self.em_torque_nm * 0.96 + micro_noise
                            } else {
                                self.bench_load_torque_nm + micro_noise
                            };
                        } else if let Some(clamp_v) = self.bench_speed_clamp_rad_s {
                            self.output_vel_rad_s +=
                                (clamp_v - self.output_vel_rad_s) * (dt * 30.0).min(1.0);
                            if self.em_torque_nm.abs() > 0.05 {
                                self.load_torque_nm = self.em_torque_nm * 0.94 + micro_noise;
                            } else {
                                let drag_scale = (self.reducer_ratio / 50.0).clamp(0.35, 2.2);
                                let stribeck = if self.output_vel_rad_s.abs() > 0.01 {
                                    (0.36 + 0.18 * (-self.output_vel_rad_s.abs() * 3.5).exp())
                                        * self.output_vel_rad_s.signum()
                                } else {
                                    0.0
                                };
                                self.load_torque_nm = (stribeck + 0.11 * self.output_vel_rad_s)
                                    * drag_scale
                                    + micro_noise;
                            }
                        } else {
                            let opp = if self.em_torque_nm.abs() > 0.05 {
                                self.bench_load_torque_nm.abs() * self.em_torque_nm.signum()
                            } else {
                                self.bench_load_torque_nm
                            };
                            let net = self.em_torque_nm - opp - self.output_vel_rad_s * 0.35;
                            self.output_vel_rad_s =
                                (self.output_vel_rad_s + (net / 0.15) * dt).clamp(-35.0, 35.0);
                            self.load_torque_nm = if self.em_torque_nm.abs() > 0.05 {
                                if self.bench_load_torque_nm.abs() > 1e-3 {
                                    self.em_torque_nm * 0.94 + micro_noise
                                } else {
                                    self.em_torque_nm * 0.92 + micro_noise
                                }
                            } else if self.bench_load_torque_nm.abs() > 1e-3 {
                                self.bench_load_torque_nm + micro_noise
                            } else {
                                micro_noise
                            };
                        }
                    }
                    -124 => {
                        let duty = if (self.cmd_controlword & 0x0100) != 0 {
                            0.0
                        } else {
                            (f64::from(self.cmd_target_trq) * 0.01).clamp(0.0, 1.0)
                        };
                        self.id_a = 0.0;
                        let brake_iq = (-self.output_vel_rad_s * 2.5 * duty).clamp(-max_i, max_i);
                        self.iq_a += (brake_iq - self.iq_a) * (dt * 60.0).min(1.0);
                        self.em_torque_nm = self.iq_a * kt_base * self.reducer_ratio;
                        let net = self.em_torque_nm + self.bench_load_torque_nm
                            - self.output_vel_rad_s * (0.35 + 8.0 * duty);
                        self.output_vel_rad_s =
                            (self.output_vel_rad_s + (net / 0.15) * dt).clamp(-35.0, 35.0);
                        self.load_torque_nm = self.em_torque_nm * 0.92 + micro_noise;
                    }
                    _ => {
                        let desired_vel = f64::from(self.cmd_target_vel);
                        let omega_e_max =
                            ((self.nominal_bus_v / 3.0_f64.sqrt()) * 0.96) / self.flux_wb.max(1e-5);
                        let max_phys_vel =
                            (omega_e_max / (self.reducer_ratio * self.pole_pairs)).max(0.5);
                        let target_vel = if self.bench_locked_rotor {
                            0.0
                        } else if let Some(clamp_v) = self.bench_speed_clamp_rad_s {
                            clamp_v.clamp(-max_phys_vel, max_phys_vel)
                        } else {
                            desired_vel.clamp(-max_phys_vel, max_phys_vel)
                        };
                        let i_cap = voltage_current_ceiling(self.output_vel_rad_s);
                        let friction_iq = 0.18 * target_vel.signum() + target_vel * 0.035;
                        let load_iq =
                            self.bench_load_torque_nm / (kt_base * self.reducer_ratio).max(0.02);
                        let vel_err = target_vel - self.output_vel_rad_s;
                        let req_iq =
                            (friction_iq + load_iq + vel_err * vel_kp * 1.5).clamp(-i_cap, i_cap);
                        self.iq_a += (req_iq - self.iq_a) * (dt * 35.0).min(1.0);
                        let target_id = if !matches!(self.mode, -124 | 6)
                            && self.cmd_target_id.is_finite()
                            && (self.cmd_controlword & 0x0100) == 0
                        {
                            f64::from(self.cmd_target_id).clamp(-max_i, max_i)
                        } else {
                            0.0
                        };
                        self.id_a += (target_id - self.id_a) * (dt * 45.0).min(1.0);
                        let kt_eff = kt_base * sat_factor(self.iq_a, self.rated_current_a, max_i);
                        self.em_torque_nm = self.iq_a * kt_eff * self.reducer_ratio;
                        if self.bench_locked_rotor {
                            self.output_vel_rad_s = 0.0;
                            self.load_torque_nm = self.em_torque_nm * 0.96 + micro_noise;
                        } else {
                            let reach_ratio = if load_iq.abs() > i_cap && load_iq.abs() > 1e-3 {
                                (i_cap / load_iq.abs()).clamp(0.15, 1.0)
                            } else {
                                1.0
                            };
                            let ripple_vel = if target_vel.abs() > 0.05 {
                                (self.output_pos_rad * 2.0).sin() * 0.0025
                            } else {
                                0.0
                            };
                            let eff_vel = target_vel * reach_ratio + ripple_vel;
                            self.output_vel_rad_s +=
                                (eff_vel - self.output_vel_rad_s) * (dt * 25.0).min(1.0);
                            self.load_torque_nm = if self.bench_load_torque_nm.abs() > 1e-3 {
                                self.bench_load_torque_nm
                                    .min(self.em_torque_nm.abs() * 0.95)
                                    * self.em_torque_nm.signum().max(1.0)
                                    + micro_noise
                            } else {
                                self.output_vel_rad_s * 0.08 + micro_noise
                            };
                        }
                    }
                }
                self.output_pos_rad += self.output_vel_rad_s * dt;
                self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
                self.motor_pos_rad = self.output_pos_rad * self.reducer_ratio;
                self.electrical_angle_rad = (self.motor_pos_rad * self.pole_pairs
                    + f64::from(self.electrical_zero_rad))
                .rem_euclid(std::f64::consts::TAU);

                let omega_e = self.motor_vel_rad_s.abs() * self.pole_pairs;
                self.bench_back_emf_v = omega_e * self.flux_wb * 3.0_f64.sqrt();
                let p_mech = (self.load_torque_nm * self.output_vel_rad_s).max(0.0);
                let p_cu = 1.5 * (self.iq_a * self.iq_a + self.id_a * self.id_a) * self.phase_r_ohm;
                let p_core = 2.8 + self.motor_vel_rad_s.abs() * 0.025 + self.iq_a.abs() * 0.35;
                self.bench_input_power_w = (p_mech + p_cu + p_core).max(2.4);
                self.bench_dc_current_a =
                    (self.bench_input_power_w / self.nominal_bus_v.max(12.0)).max(0.05);
                self.bus_voltage_v =
                    (self.nominal_bus_v - self.bench_dc_current_a * 0.085).clamp(12.0, 80.0);
                let steady_motor_t = 31.0 + p_cu * 0.42 + p_core * 0.22;
                let steady_inv_t = 29.0 + self.iq_a.abs() * 0.55 + self.bench_dc_current_a * 0.25;
                self.motor_temp_c += (steady_motor_t - self.motor_temp_c) * (dt * 0.45).min(1.0);
                self.inverter_temp_c +=
                    (steady_inv_t - self.inverter_temp_c) * (dt * 0.35).min(1.0);
                self.publish_feedback();
                return;
            }

            let kt = kt_base;

            let desired_vel = match self.mode {
                9 | 3 => f64::from(self.cmd_target_vel),

                8 => {
                    if (self.cmd_controlword & 0x0100) != 0 {
                        0.0
                    } else {
                        let err = f64::from(self.cmd_target_pos) - self.output_pos_rad;
                        (err * pos_kp * 0.25 + f64::from(self.cmd_target_vel)).clamp(-10.0, 10.0)
                    }
                }

                1 => {
                    if (self.cmd_controlword & 0x0100) != 0 {
                        0.0
                    } else {
                        let err = self.pp_goal_rad - self.output_pos_rad;
                        (err * pos_kp * 0.25 + f64::from(self.cmd_target_vel)).clamp(-10.0, 10.0)
                    }
                }

                10 | 4 => {
                    let target_iq = (f64::from(self.cmd_target_trq) / (kt * self.reducer_ratio))
                        .clamp(-max_i, max_i);
                    let target_id =
                        if self.cmd_target_id.is_finite() && (self.cmd_controlword & 0x0100) == 0 {
                            f64::from(self.cmd_target_id).clamp(-max_i, max_i)
                        } else {
                            0.0
                        };
                    self.iq_a += (target_iq - self.iq_a) * (dt * 40.0).min(1.0);
                    self.id_a += (target_id - self.id_a) * (dt * 45.0).min(1.0);
                    let p_cu =
                        1.5 * (self.iq_a * self.iq_a + self.id_a * self.id_a) * self.phase_r_ohm;
                    let target_temp = 32.5 + self.iq_a.abs() * 0.15 + p_cu * 0.42;
                    self.motor_temp_c += (target_temp - self.motor_temp_c) * (dt * 0.5).min(1.0);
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
                    self.publish_feedback();
                    return;
                }

                -128 => {
                    let pd_kp = f64::from(self.sdo_value(0x4302).unwrap_or(10.0)).max(0.1);
                    let pd_kd = f64::from(self.sdo_value(0x4303).unwrap_or(0.5)).max(0.01);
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
                    let target_id =
                        if self.cmd_target_id.is_finite() && (self.cmd_controlword & 0x0100) == 0 {
                            f64::from(self.cmd_target_id).clamp(-max_i, max_i)
                        } else {
                            0.0
                        };
                    self.id_a += (target_id - self.id_a) * (dt * 45.0).min(1.0);
                    let p_cu =
                        1.5 * (self.iq_a * self.iq_a + self.id_a * self.id_a) * self.phase_r_ohm;
                    let target_temp = 32.5 + self.iq_a.abs() * 0.15 + p_cu * 0.42;
                    self.motor_temp_c += (target_temp - self.motor_temp_c) * (dt * 0.5).min(1.0);
                    self.publish_feedback();
                    return;
                }
                -124 => {
                    let duty = if (self.cmd_controlword & 0x0100) != 0 {
                        0.0
                    } else {
                        (f64::from(self.cmd_target_trq) * 0.01).clamp(0.0, 1.0)
                    };
                    self.id_a = 0.0;
                    let brake_iq = (-self.output_vel_rad_s * 2.5 * duty).clamp(-max_i, max_i);
                    self.iq_a += (brake_iq - self.iq_a) * (dt * 60.0).min(1.0);
                    self.em_torque_nm = self.iq_a * kt * self.reducer_ratio;
                    self.load_torque_nm = self.em_torque_nm * 0.92;
                    let damp = 0.8 + 12.0 * duty;
                    let accel = (self.em_torque_nm - self.output_vel_rad_s * damp) / 0.15;
                    self.output_vel_rad_s = (self.output_vel_rad_s + accel * dt).clamp(-20.0, 20.0);
                    self.output_pos_rad += self.output_vel_rad_s * dt;
                    self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
                    self.motor_pos_rad = self.output_pos_rad * self.reducer_ratio;
                    self.electrical_angle_rad = (self.motor_pos_rad * self.pole_pairs
                        + f64::from(self.electrical_zero_rad))
                    .rem_euclid(std::f64::consts::TAU);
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
            let target_id = if !matches!(self.mode, -124 | 6)
                && self.cmd_target_id.is_finite()
                && (self.cmd_controlword & 0x0100) == 0
            {
                f64::from(self.cmd_target_id).clamp(-max_i, max_i)
            } else {
                0.0
            };
            self.id_a += (target_id - self.id_a) * (dt * 45.0).min(1.0);
            self.em_torque_nm = self.iq_a * kt * self.reducer_ratio;
            self.load_torque_nm = self.em_torque_nm * 0.92;

            let p_cu = 1.5 * (self.iq_a * self.iq_a + self.id_a * self.id_a) * self.phase_r_ohm;
            let target_temp = 32.5 + self.iq_a.abs() * 0.15 + p_cu * 0.42;
            self.motor_temp_c += (target_temp - self.motor_temp_c) * (dt * 0.5).min(1.0);
        } else {
            let decay = (dt * 15.0).min(1.0);
            self.output_vel_rad_s *= 1.0 - decay;
            self.motor_vel_rad_s = self.output_vel_rad_s * self.reducer_ratio;
            self.iq_a = 0.0;
            self.id_a = 0.0;
            self.em_torque_nm = 0.0;
            self.load_torque_nm = 0.0;
            if self.bench_active {
                self.bench_input_power_w = 2.4;
                self.bench_dc_current_a = 2.4 / self.nominal_bus_v.max(12.0);
                self.bench_back_emf_v = 0.0;
                self.bus_voltage_v +=
                    (self.nominal_bus_v - self.bus_voltage_v) * (dt * 8.0).min(1.0);
                self.motor_temp_c += (31.0 - self.motor_temp_c) * (dt * 0.25).min(1.0);
                self.inverter_temp_c += (29.0 - self.inverter_temp_c) * (dt * 0.25).min(1.0);
            }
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
        put_u32(
            &mut self.mbox,
            104,
            if self.timed_out && self.owner == 0 {
                4
            } else {
                1
            },
        );
        put_u32(&mut self.mbox, 108, CAP_ALL);
        put_u32(&mut self.mbox, 112, self.accepted_commit);
        put_u32(&mut self.mbox, 116, self.owner);

        let mut wire_statusword = self.statusword;
        if self.is_enabled() {
            if self.mode == 1 {
                if self.pp_acknowledged && (self.cmd_controlword & 0x0010) != 0 {
                    wire_statusword |= 0x1000;
                }
                if (self.pp_goal_rad - self.output_pos_rad).abs() <= 0.01
                    && self.output_vel_rad_s.abs() <= 0.05
                {
                    wire_statusword |= 0x0400;
                }
            } else if self.mode == 8 {
                wire_statusword |= 0x1000;
            }
        }
        self.mbox[124..126].copy_from_slice(&wire_statusword.to_le_bytes());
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

        let kt_out = 1.5 * self.pole_pairs * self.flux_wb * self.reducer_ratio;
        let max_i = f64::from(self.sdo_value(0x1108).unwrap_or(self.max_current_a as f32)).max(0.5);
        let echo_iq_a = if kt_out > 1e-6 {
            (f64::from(self.cmd_target_trq) / kt_out).clamp(-max_i, max_i) as f32
        } else {
            self.cmd_target_trq
        };
        const DEFAULT_PHASE_RESISTANCE_MOHM: f32 = 180.0;
        const OHM_PER_MILLIOHM: f64 = 1e-3;
        let r_ohm = (f64::from(
            self.sdo_value(0x1102)
                .unwrap_or(DEFAULT_PHASE_RESISTANCE_MOHM),
        ) * OHM_PER_MILLIOHM)
            .max(0.01);
        let sim_input_power_w = if self.is_enabled() || (valid_flags & 16) != 0 {
            (self.em_torque_nm * self.output_vel_rad_s
                + 1.5 * (self.id_a * self.id_a + self.iq_a * self.iq_a) * r_ohm) as f32
        } else {
            0.0
        };
        let echo_flags = (if self.owner != 0 { 3u32 } else { 0u32 })
            | (u32::from(ethercat::float16::encode(sim_input_power_w)) << 16);
        put_u32(&mut self.mbox, 224, ECHO_MAGIC);
        put_u32(&mut self.mbox, 228, self.accepted_commit);
        put_u32(&mut self.mbox, 232, self.owner);
        put_u32(&mut self.mbox, 236, echo_flags);
        put_f32(&mut self.mbox, 240, self.cmd_target_vel);
        put_f32(&mut self.mbox, 244, echo_iq_a);
        self.mbox[248..250].copy_from_slice(&self.cmd_controlword.to_le_bytes());
        self.mbox[250] = self.cmd_mode as u8;
        self.mbox[251] = 3 | 0x20;
        put_u32(&mut self.mbox, 252, CAP_ALL);

        let crc = RtlinkDaemonState::seqlock_crc(&[&self.mbox[104..120], &self.mbox[124..256]]);
        put_u32(&mut self.mbox, 120, crc);
    }

    fn handle_sdo_request(&mut self) {
        let req = &self.pmbox[16..80];
        let seq = get_u32(req, 0);
        if seq == 0 || seq == self.last_sdo_seq {
            return;
        }
        let crc = get_u32(req, 60);
        if crc != crc32_ieee(&req[..60]) {
            return;
        }
        self.last_sdo_seq = seq;

        let owner = get_u32(req, 4);
        let op = get_u32(req, 8);
        let arg0 = get_u32(req, 12);
        let arg1 = get_u32(req, 16);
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

        let mutating = matches!(op, OP_WRITE | OP_TUNE | OP_SAVE | OP_DEFAULTS);
        if expected_boot != self.boot {
            status = 8;
        } else if mutating && self.cal_active.is_some() {
            status = 4;
        } else if mutating && (expected_rev != self.revision || self.revision == u32::MAX) {
            status = 5;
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
                        let live = arg1 == sdo::DESCRIBE_LIVE;
                        if live {
                            put_u32(&mut resp, 8 * 4, p.encode(p.active));
                        }
                        put_u32(&mut resp, 9 * 4, p.kind);
                        put_u32(&mut resp, 10 * 4, p.flags | if live { 16 } else { 0 });
                        put_u32(&mut resp, 11 * 4, p.encode(p.value));
                        put_u32(&mut resp, 12 * 4, p.encode(p.saved));
                        put_u32(&mut resp, 13 * 4, p.encode(p.default));
                        put_u32(&mut resp, 14 * 4, p.min.to_bits());
                        put_u32(&mut resp, 15 * 4, p.max.to_bits());
                        write_cstr(&mut resp[64..112], p.group);
                        write_cstr(&mut resp[112..160], p.name);
                        write_cstr(&mut resp[160..176], p.unit);
                    } else {
                        status = 3;
                    }
                }
                OP_WRITE | OP_TUNE => {
                    let enabled = self.is_enabled();
                    if let Some(p) = self.params.iter_mut().find(|p| p.id == arg0) {
                        if (p.flags & 6) != 0 || (op == OP_TUNE && p.flags & 32 != 0) {
                            status = 7;
                        } else if arg1 != 0 || arg2 != p.kind {
                            status = 3;
                        } else if (p.flags & 1) != 0 && enabled {
                            status = 4;
                        } else {
                            let val = if arg2 == 2 {
                                if arg3 <= 1 { arg3 as f32 } else { f32::NAN }
                            } else {
                                f32::from_bits(arg3)
                            };
                            if !val.is_finite()
                                || val < p.min
                                || val > p.max
                                || (p.flags & 8 != 0 && val.fract() != 0.)
                            {
                                status = 3;
                            } else {
                                if op == OP_TUNE {
                                    p.active = val;
                                } else {
                                    p.value = val;
                                    if (p.flags & 32) == 0 {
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
                        self.record_fg_event(9, 0, 1, 1 | (1 << 8) | (1 << 16), 512);
                    }
                }
                OP_DEFAULTS => {
                    if self.is_enabled() {
                        status = 4;
                    } else {
                        for p in &mut self.params {
                            if (p.flags & 6) == 0 {
                                p.value = p.default;
                                if p.flags & 32 == 0 {
                                    p.active = p.default;
                                }
                            }
                        }
                        self.revision = self.revision.wrapping_add(1);
                    }
                }
                OP_DIAGNOSTICS => match arg0 {
                    0 => {
                        let d = &mut resp[28..176];
                        put_u32(d, 0, DIAG_MAGIC);
                        put_u32(d, 4, self.now_us().max(1));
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
                        put_u32(d, 26 * 4, 4000);
                        put_u32(d, 27 * 4, (self.sample_count as u32).max(1));
                        put_u32(d, 28 * 4, 0);
                        put_u32(d, 36 * 4, VIRTUAL_COUNTER_HZ);

                        put_u32(d, 29 * 4, SOUND_MAGIC);
                        put_u32(d, 30 * 4, 0.0f32.to_bits());
                        put_u32(d, 31 * 4, 2.0f32.to_bits());
                        put_u32(d, 32 * 4, 3.0f32.to_bits());
                    }
                    1 => {
                        put_u32(&mut resp, 7 * 4, EXT_MAGIC);
                        put_u32(&mut resp, 18 * 4, CPU_MAGIC);
                        put_u32(&mut resp, 19 * 4, 1850);
                        put_u32(&mut resp, 20 * 4, 28);
                        put_u32(&mut resp, 21 * 4, 0);
                        put_u32(&mut resp, 22 * 4, 0);
                        put_u32(&mut resp, 23 * 4, 1000);
                        if self.profiling_enabled || self.event_log_enabled {
                            let flags = u32::from(self.profiling_enabled)
                                | (u32::from(self.event_log_enabled) << 1);
                            let prof_count = if self.profiling_enabled { 16u32 } else { 0u32 };
                            let isr_count = (self.isr_events.entries.len() as u32) & 0xff;
                            let fg_count = (self.fg_events.entries.len() as u32) & 0xff;
                            put_u32(&mut resp, 24 * 4, TELEMETRY_MAGIC);
                            put_u32(
                                &mut resp,
                                25 * 4,
                                flags | (prof_count << 8) | (isr_count << 16) | (fg_count << 24),
                            );
                            put_u32(&mut resp, 26 * 4, VIRTUAL_COUNTER_HZ);
                            put_u32(&mut resp, 27 * 4, self.isr_events.sequence);
                            put_u32(&mut resp, 28 * 4, self.fg_events.sequence);
                            put_u32(&mut resp, 29 * 4, self.isr_events.dropped);
                            put_u32(&mut resp, 30 * 4, self.fg_events.dropped);
                            put_u32(&mut resp, 31 * 4, self.profile_generation);
                        }
                    }
                    2..=5 => {
                        if !self.profiling_enabled {
                            status = 2;
                        } else {
                            let start = ((arg0 - 2) * 4) as usize;
                            let count = (16 - start).min(4);
                            put_u32(&mut resp, 7 * 4, PROFILER_MAGIC);
                            put_u32(
                                &mut resp,
                                8 * 4,
                                (start as u32) | ((count as u32) << 8) | (16u32 << 16),
                            );
                            put_u32(&mut resp, 9 * 4, VIRTUAL_COUNTER_HZ);
                            for i in 0..count {
                                let idx = start + i;
                                let slot = &self.profile_slots[idx];
                                let base = (10 + i * 8) * 4;
                                put_u32(
                                    &mut resp,
                                    base,
                                    (idx as u32)
                                        | (u32::from(slot.domain) << 8)
                                        | (u32::from(slot.budget_us) << 16),
                                );
                                put_u32(&mut resp, base + 4, slot.calls);
                                put_u32(&mut resp, base + 8, slot.latest_ticks);
                                put_u32(&mut resp, base + 12, slot.min_ticks);
                                put_u32(&mut resp, base + 16, slot.max_ticks);
                                put_u32(&mut resp, base + 20, slot.total_ticks as u32);
                                put_u32(&mut resp, base + 24, (slot.total_ticks >> 32) as u32);
                                put_u32(&mut resp, base + 28, slot.overruns);
                            }
                        }
                    }
                    7..=28 => {
                        if !self.event_log_enabled {
                            status = 2;
                        } else {
                            let is_fg = arg0 >= 18;
                            let ring = if is_fg {
                                &self.fg_events
                            } else {
                                &self.isr_events
                            };
                            let chunk = (arg0 - if is_fg { 18 } else { 7 }) as usize;
                            let start = chunk * 6;
                            let total = ring.entries.len();
                            let count = total.saturating_sub(start).min(6);
                            put_u32(&mut resp, 7 * 4, EVENT_LOG_MAGIC);
                            put_u32(
                                &mut resp,
                                8 * 4,
                                u32::from(is_fg)
                                    | ((count as u32) << 8)
                                    | (((total as u32) & 0xff) << 16)
                                    | ((VIRTUAL_EVENT_CAP as u32) << 24),
                            );
                            put_u32(&mut resp, 9 * 4, ring.dropped);
                            put_u32(&mut resp, 10 * 4, ring.sequence);
                            for i in 0..count {
                                let row = ring.entries[start + i];
                                let base = (11 + i * 5) * 4;
                                put_u32(&mut resp, base, row.sequence);
                                put_u32(&mut resp, base + 4, row.timestamp_us);
                                put_u32(&mut resp, base + 8, row.meta);
                                put_u32(&mut resp, base + 12, row.code);
                                put_u32(&mut resp, base + 16, row.detail);
                            }
                        }
                    }
                    29 => {
                        if (arg1 & 3) == 0
                            || ((arg1 & 1) != 0 && !self.profiling_enabled)
                            || ((arg1 & 2) != 0 && !self.event_log_enabled)
                        {
                            status = 2;
                        } else {
                            if (arg1 & 1) != 0 {
                                self.reset_profiling();
                            }
                            if (arg1 & 2) != 0 {
                                self.isr_events.clear();
                                self.fg_events.clear();
                            }
                            let flags = u32::from(self.profiling_enabled)
                                | (u32::from(self.event_log_enabled) << 1);
                            put_u32(&mut resp, 7 * 4, TELEMETRY_MAGIC);
                            put_u32(&mut resp, 8 * 4, flags);
                            put_u32(&mut resp, 9 * 4, self.profile_generation);
                        }
                    }
                    _ => {
                        status = 2;
                    }
                },
                OP_HISTORY | OP_READ => {
                    if arg0 >= 3 {
                        status = 2;
                    } else {
                        let seq_no = (self.sdo_save_count + 1).max(1);
                        let (rec_id, rec_val): (u32, f32) = match arg0 {
                            0 => (
                                0x3102,
                                self.params
                                    .iter()
                                    .find(|p| p.id == 0x3102)
                                    .map_or(1200.0, |p| p.saved),
                            ),
                            1 => (0xE101, self.electrical_zero_rad),
                            _ => (0xF102, self.boot as f32),
                        };
                        let mut payload = [0u8; 28];
                        put_u32(&mut payload, 0, rec_id);
                        put_u32(&mut payload, 4, 0);
                        put_u32(&mut payload, 8, 1);
                        put_u32(&mut payload, 12, 4);
                        put_u32(&mut payload, 16, seq_no as u32);
                        put_u32(&mut payload, 20, (seq_no >> 32) as u32);
                        put_u32(&mut payload, 24, rec_val.to_bits());
                        let payload_crc = crc32_ieee(&payload);
                        if op == OP_HISTORY {
                            let total = 4u32;
                            let start = arg1;
                            if start >= total {
                                status = 3;
                            } else {
                                let n = (total - start).min(4);
                                put_u32(&mut resp, 7 * 4, 0x3154_5348);
                                put_u32(&mut resp, 8 * 4, arg0);
                                put_u32(&mut resp, 9 * 4, total);
                                put_u32(&mut resp, 10 * 4, start);
                                put_u32(&mut resp, 11 * 4, n);
                                for i in 0..n {
                                    let slot_idx = start + i;
                                    let off = (12 + 8 * i as usize) * 4;
                                    put_u32(&mut resp, off, slot_idx);
                                    if slot_idx == 0 {
                                        put_u32(&mut resp, off + 4, 1);
                                        put_u32(&mut resp, off + 8, seq_no as u32);
                                        put_u32(&mut resp, off + 12, (seq_no >> 32) as u32);
                                        put_u32(&mut resp, off + 16, payload.len() as u32);
                                        put_u32(&mut resp, off + 20, payload_crc);
                                    } else {
                                        put_u32(&mut resp, off + 4, 0);
                                    }
                                }
                            }
                        } else {
                            let slot_idx = arg1;
                            let byte_off = arg2 as usize;
                            let req_seq = u64::from(arg3);
                            if slot_idx != 0
                                || req_seq != (seq_no & 0xffff_ffff)
                                || byte_off > payload.len()
                            {
                                status = 5;
                            } else {
                                let count = (payload.len() - byte_off).min(112);
                                put_u32(&mut resp, 7 * 4, 0x3144_5348);
                                put_u32(&mut resp, 8 * 4, arg0);
                                put_u32(&mut resp, 9 * 4, slot_idx);
                                put_u32(&mut resp, 10 * 4, seq_no as u32);
                                put_u32(&mut resp, 11 * 4, (seq_no >> 32) as u32);
                                put_u32(&mut resp, 12 * 4, payload.len() as u32);
                                put_u32(&mut resp, 13 * 4, byte_off as u32);
                                put_u32(&mut resp, 14 * 4, count as u32);
                                put_u32(&mut resp, 15 * 4, payload_crc);
                                resp[64..64 + count]
                                    .copy_from_slice(&payload[byte_off..byte_off + count]);
                            }
                        }
                    }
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
        if let Some(pairs) = self.sdo_value(0x1107) {
            self.pole_pairs = f64::from(pairs);
        }
        self.revision = self.saved_revision;
        self.owner = 0;
        self.accepted_commit = 0;
        self.cmd_controlword = 6;
        self.cmd_target_pos = 0.0;
        self.cmd_target_vel = 0.0;
        self.cmd_target_trq = 0.0;
        self.cmd_target_id = 0.0;
        self.timed_out = false;
        self.last_command_at = Instant::now();
        self.pp_goal_rad = self.output_pos_rad;
        self.pp_acknowledged = false;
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
        self.last_sdo_seq = 0;
        self.pmbox.fill(0);
        self.reset_profiling();
        self.isr_events.clear();
        self.fg_events.clear();
        self.record_fg_event(1, 0, 0, 1, self.boot);
        self.init_headers();
        self.publish_feedback();
    }
}

pub struct VirtualActuator {
    inner: Mutex<VirtualActuatorInner>,
}

impl VirtualActuator {
    pub fn new(mbox_base: u32, sdo_base: u32) -> Self {
        Self {
            inner: Mutex::new(VirtualActuatorInner::new(mbox_base, sdo_base)),
        }
    }

    pub fn reconfigure(&self, mbox_base: u32, sdo_base: u32) {
        if let Ok(mut g) = self.inner.lock() {
            g.reconfigure_addresses(mbox_base, sdo_base);
        }
    }

    pub fn set_uid_mapping(&self, uid_addr: Option<u32>, uid_bytes: Option<usize>) {
        if let Ok(mut g) = self.inner.lock() {
            g.uid_addr = uid_addr;
            if let Some(len) = uid_bytes.filter(|n| (1..=32).contains(n))
                && g.uid.len() != len
            {
                let mut resized = Vec::with_capacity(len);
                for idx in 0..len {
                    resized.push(*g.uid.get(idx).unwrap_or(&(idx as u8 + 1)));
                }
                g.uid = resized;
            }
        }
    }

    pub fn uid_bytes(&self) -> Vec<u8> {
        self.inner.lock().map(|g| g.uid.clone()).unwrap_or_default()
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
                let ec = u32::from(g.error_code);
                g.record_isr_event(11, 2, 0, fault_bits, fault_bits);
                g.record_fg_event(3, 2, 0, ec << 16, fault_bits);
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
            if let Some(v) = params["polePairs"].as_f64()
                && v.is_finite()
                && v >= 1.0
            {
                g.pole_pairs = v.round();
            }
            if let Some(v) = params["nominalBusV"].as_f64()
                && v.is_finite()
                && v > 5.0
            {
                g.nominal_bus_v = v;
                g.bus_voltage_v = v;
            }
            if let Some(v) = params["resistanceOhm"].as_f64()
                && v.is_finite()
                && v > 0.0
            {
                g.phase_r_ohm = v;
            }
            if let Some(v) = params["fluxWb"].as_f64()
                && v.is_finite()
                && v > 0.0
            {
                g.flux_wb = v;
            }
            if let Some(v) = params["ratedCurrentA"].as_f64()
                && v.is_finite()
                && v > 0.0
            {
                g.rated_current_a = v;
            }
            if let Some(v) = params["maxCurrentA"].as_f64()
                && v.is_finite()
                && v > 0.0
            {
                g.max_current_a = v;
                if let Some(p) = g.params.iter_mut().find(|p| p.id == 0x1106) {
                    let c = (v as f32).clamp(p.min, p.max);
                    p.value = c;
                    p.saved = c;
                    p.active = c;
                }
            }
            if let Some(v) = params["ktMotorNmPerA"].as_f64()
                && v.is_finite()
                && v > 0.0
                && let Some(p) = g.params.iter_mut().find(|p| p.id == 0x4202)
            {
                let c = (v as f32).clamp(p.min, p.max);
                p.value = c;
                p.saved = c;
                p.active = c;
            }
            if let Some(v) = params["profilingEnabled"].as_bool() {
                g.profiling_enabled = v;
            }
            if let Some(v) = params["eventLogEnabled"].as_bool() {
                g.event_log_enabled = v;
            }
            if let Some(raw) = params["mcuUid"].as_str()
                && let Some(bytes) = super::identify::parse_uid_hex(raw)
            {
                g.uid = bytes;
            }
            g.publish_feedback();
        }
    }

    pub fn configure_bench(&self, params: &Value) {
        if let Ok(mut g) = self.inner.lock() {
            if let Some(active) = params["active"].as_bool() {
                g.bench_active = active;
                if !active {
                    g.bench_locked_rotor = false;
                    g.bench_speed_clamp_rad_s = None;
                    g.bench_load_torque_nm = 0.0;
                    g.bus_voltage_v = g.nominal_bus_v;
                }
            }
            if let Some(locked) = params["lockedRotor"].as_bool() {
                g.bench_locked_rotor = locked;
            }
            if params.get("speedClampRadS").is_some() {
                g.bench_speed_clamp_rad_s =
                    params["speedClampRadS"].as_f64().filter(|v| v.is_finite());
            }
            if let Some(trq) = params["loadTorqueNm"].as_f64()
                && trq.is_finite()
            {
                g.bench_load_torque_nm = trq;
            }
            g.publish_feedback();
        }
    }

    pub fn bench_metrics(&self) -> Value {
        let Ok(g) = self.inner.lock() else {
            return Value::Null;
        };
        json!({
            "active": g.bench_active,
            "torqueNm": g.load_torque_nm,
            "emTorqueNm": g.em_torque_nm,
            "velocityRadS": g.output_vel_rad_s,
            "motorVelRadS": g.motor_vel_rad_s,
            "iqA": g.iq_a,
            "idA": g.id_a,
            "busVoltageV": g.bus_voltage_v,
            "dcCurrentA": g.bench_dc_current_a,
            "inputPowerW": g.bench_input_power_w,
            "backEmfV": g.bench_back_emf_v,
            "motorTempC": g.motor_temp_c,
            "inverterTempC": g.inverter_temp_c,
        })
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
                    "id": format!("sdo.{:04X}", p.id),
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
            "paramsBase": format!("0x{:08X}", g.sdo_base),
            "boot": g.boot,
            "revision": g.revision,
            "savedRevision": g.saved_revision,
            "owner": g.owner,
            "statusword": g.statusword,
            "enabled": g.is_enabled(),
            "mode": g.mode,
            "sensorlessActive": g.sdo_value(0x3104).is_some_and(|v| (v - 2.0).abs() < 0.5),
            "torqueLoopEnabled": g.sdo_value(0x420C).is_some_and(|v| v != 0.0),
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
        if g.sdo_base != 0
            && addr >= g.sdo_base
            && addr.saturating_sub(g.sdo_base) as usize + out.len() <= g.pmbox.len()
        {
            let off = (addr - g.sdo_base) as usize;
            out.copy_from_slice(&g.pmbox[off..off + out.len()]);
            return Ok(());
        }
        if let Some(uid_addr) = g.uid_addr
            && addr == uid_addr
            && !g.uid.is_empty()
            && out.len() <= g.uid.len()
        {
            out.copy_from_slice(&g.uid[..out.len()]);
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
        if g.sdo_base != 0
            && addr >= g.sdo_base
            && addr.saturating_sub(g.sdo_base) as usize + data.len() <= g.pmbox.len()
        {
            let off = (addr - g.sdo_base) as usize;
            g.pmbox[off..off + data.len()].copy_from_slice(data);
            if off <= 16 && off + data.len() >= 20 {
                g.handle_sdo_request();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn commit_cmd(dev: &VirtualActuator, commit: u32, cw: u16, mode: i8, pos: f32) {
        let mut req = [0u8; 100];
        req[12..16].copy_from_slice(&commit.to_le_bytes());
        req[16..20].copy_from_slice(&0x5254_4C4Bu32.to_le_bytes());
        req[20..24].copy_from_slice(&500_000u32.to_le_bytes());
        req[24..28].copy_from_slice(&1u32.to_le_bytes());
        req[32..34].copy_from_slice(&cw.to_le_bytes());
        req[34] = mode as u8;
        req[40..44].copy_from_slice(&pos.to_le_bytes());
        let crc = RtlinkDaemonState::seqlock_crc(&[&req[12..28], &req[32..100]]);
        req[28..32].copy_from_slice(&crc.to_le_bytes());
        dev.write(16, &req[16..100]).unwrap();
        dev.write(12, &req[12..16]).unwrap();
    }

    #[test]
    fn pp_mode_ignores_position_without_bit4_edge_and_acks_with_bit12() {
        let dev = VirtualActuator::new(0, 0x1000);
        commit_cmd(&dev, 2, 0x0000, 1, 0.0);
        commit_cmd(&dev, 4, 0x0006, 1, 0.0);
        commit_cmd(&dev, 6, 0x0007, 1, 0.0);
        commit_cmd(&dev, 8, 0x000f, 1, 0.0);

        commit_cmd(&dev, 10, 0x000f, 1, 1.5);
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(5));
            dev.step();
        }
        let mut mbox = [0u8; 256];
        dev.read(0, &mut mbox).unwrap();
        let sw_no_edge = u16::from_le_bytes([mbox[124], mbox[125]]);
        let pos_no_edge = get_f32(&mbox, 148);
        assert_eq!(sw_no_edge & 0x1000, 0);
        assert!(
            pos_no_edge.abs() < 1e-3,
            "moved without bit 4 edge: {pos_no_edge}"
        );

        commit_cmd(&dev, 12, 0x003f, 1, 1.5);
        dev.read(0, &mut mbox).unwrap();
        let sw_acked = u16::from_le_bytes([mbox[124], mbox[125]]);
        assert_ne!(sw_acked & 0x1000, 0, "missing bit 12 setpoint ack");

        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(5));
            dev.step();
        }
        dev.read(0, &mut mbox).unwrap();
        let pos_after_edge = get_f32(&mbox, 148);
        assert!(
            pos_after_edge > 0.3,
            "failed to move after bit 4 edge: {pos_after_edge}"
        );

        commit_cmd(&dev, 14, 0x000f, 1, 1.5);
        dev.read(0, &mut mbox).unwrap();
        let sw_cleared = u16::from_le_bytes([mbox[124], mbox[125]]);
        assert_eq!(
            sw_cleared & 0x1000,
            0,
            "bit 12 did not clear after bit 4 lowered"
        );
    }
}
