pub(in crate::daemon) mod sdo;
#[cfg(test)]
mod tests;

use crate::{
    daemon::motion::catalog::Catalog,
    profile::DeviceProfile,
    transport::canfd::{
        CanBusIo, ZlgCanFdChannel,
        canopen::{CanopenMaster, NMT_CMD_RESET_NODE, NMT_CMD_START},
    },
};
use rt_shared::contracts::DeviceCapabilities;
use serde_json::{Map, Value, json};
use std::{
    collections::BTreeMap,
    f64::consts::TAU,
    time::{Duration, Instant},
};

pub(in crate::daemon) fn canopen_device_capabilities() -> DeviceCapabilities {
    DeviceCapabilities {
        can_pdo_read: true,
        can_pdo_write: true,
        can_sdo_read: true,
        can_sdo_write: true,
        can_sdo_save: true,
        can_sdo_restore: true,
        can_update_transfer: false,
        is_external: true,
    }
}

pub(in crate::daemon) fn canopen_capabilities_json() -> Value {
    let caps = canopen_device_capabilities();
    json!({
        "kind": "actuator",
        "deviceId": "canopen_cia402",
        "label": "CANopen (CiA 301/402) 从站",
        "isJoint": true,
        "isExternal": true,
        "canEnable": true,
        "canMotion": true,
        "canCalibrate": false,
        "canGravity": true,
        "canMidi": false,
        "canPdoRead": caps.can_pdo_read,
        "canPdoWrite": caps.can_pdo_write,
        "canSdoRead": caps.can_sdo_read,
        "canSdoWrite": caps.can_sdo_write,
        "canSdoSave": caps.can_sdo_save,
        "canSdoRestore": caps.can_sdo_restore,
        "canStoreSdo": caps.can_sdo_save,
        "canRestoreSdo": caps.can_sdo_restore,
        "canUpdateTransfer": caps.can_update_transfer,
        "supportsSdo": caps.can_sdo_read,
        "supportsPdo": caps.can_pdo_read
    })
}

pub(in crate::daemon) struct CanopenRuntimeState {
    pub(in crate::daemon) adapter_label: String,
    pub(in crate::daemon) nominal_bps: u32,
    pub(in crate::daemon) node_id: u8,
    pub(in crate::daemon) device_name: String,
    pub(in crate::daemon) vendor_id: u32,
    pub(in crate::daemon) product_code: u32,
    pub(in crate::daemon) serial_number: u32,
    pub(in crate::daemon) gear_ratio: f64,
    pub(in crate::daemon) counts_per_output_rev: f64,
    pub(in crate::daemon) rated_torque_nm: f64,
    pub(in crate::daemon) master: CanopenMaster<Box<dyn CanBusIo>>,
    pub(in crate::daemon) motion_catalog: Catalog,
    pub(in crate::daemon) diagnostic_profile: Value,
    pub(in crate::daemon) scope_profile: Value,
    pub(in crate::daemon) txpdo_entries: Vec<Value>,
    pub(in crate::daemon) rxpdo_entries: Vec<Value>,
    pub(in crate::daemon) host_command_entries: Vec<Value>,
    pub(in crate::daemon) tuning_groups: Vec<Value>,
    pub(in crate::daemon) workflows: Vec<Value>,
    pub(in crate::daemon) sdo: sdo::CanopenSdoState,
    pub(in crate::daemon) metadata_generation: u64,
    pub(in crate::daemon) statusword: u16,
    pub(in crate::daemon) feedback_mode: i64,
    pub(in crate::daemon) pos_rad: f64,
    pub(in crate::daemon) vel_rad_s: f64,
    pub(in crate::daemon) trq_nm: f64,
    pub(in crate::daemon) error_code: u16,
    pub(in crate::daemon) last_cmd_phys: (f64, f64, f64),
    pub(in crate::daemon) last_sent_cw: u16,
    pub(in crate::daemon) last_sent_mode: i8,
    last_sdo_poll_at: Instant,
}

impl CanopenRuntimeState {
    pub(in crate::daemon) fn open_hardware(
        adapter_id: &str,
        nominal_bps: u32,
        termination: bool,
        node_id: u8,
    ) -> Result<Self, String> {
        let ch = ZlgCanFdChannel::open_classic(adapter_id, nominal_bps, termination)?;
        let label = ch.info.label.clone();
        Self::connect_with_bus(Box::new(ch), label, nominal_bps, node_id)
    }

    pub(in crate::daemon) fn connect_with_bus(
        bus: Box<dyn CanBusIo>,
        adapter_label: String,
        nominal_bps: u32,
        node_id: u8,
    ) -> Result<Self, String> {
        let nid = node_id.clamp(1, 127);
        let mut master = CanopenMaster::new(bus, nid);
        master.bus.clear_rx();

        let timeout = Duration::from_millis(80);
        let dev_type = master
            .sdo_read_u32(0x1000, 0, timeout)
            .map_err(|e| format!("无法连接 CANopen 节点 #{nid} (读取 0x1000:00 失败): {e}"))?;
        let device_name = master
            .sdo_read_string(0x1008, 0, Duration::from_millis(50))
            .unwrap_or_else(|_| {
                if (dev_type & 0xFFFF) == 402 {
                    "CiA 402 Servo".into()
                } else {
                    "CANopen Node".into()
                }
            });
        let vendor_id = master
            .sdo_read_u32(0x1018, 1, Duration::from_millis(40))
            .unwrap_or(0);
        let product_code = master
            .sdo_read_u32(0x1018, 2, Duration::from_millis(40))
            .unwrap_or(0);
        let serial_number = master
            .sdo_read_u32(0x1018, 4, Duration::from_millis(40))
            .unwrap_or(0);

        let enc_inc = master
            .sdo_read_u32(0x608F, 1, Duration::from_millis(35))
            .unwrap_or(65_536)
            .max(1);
        let enc_revs = master
            .sdo_read_u32(0x608F, 2, Duration::from_millis(35))
            .unwrap_or(1)
            .max(1);
        let gear_motor = master
            .sdo_read_u32(0x6091, 1, Duration::from_millis(35))
            .unwrap_or(1)
            .max(1);
        let gear_shaft = master
            .sdo_read_u32(0x6091, 2, Duration::from_millis(35))
            .unwrap_or(1)
            .max(1);
        let raw_gear_ratio = f64::from(gear_motor) / f64::from(gear_shaft);
        let gear_ratio = if raw_gear_ratio.is_finite() && raw_gear_ratio > 1e-6 {
            raw_gear_ratio
        } else {
            1.0
        };
        let counts_per_output_rev = (f64::from(enc_inc) / f64::from(enc_revs)) * gear_ratio;
        let counts_per_output_rev =
            if counts_per_output_rev.is_finite() && counts_per_output_rev >= 1.0 {
                counts_per_output_rev
            } else {
                65_536.0
            };

        let rated_trq_mnm = master
            .sdo_read_u32(0x6076, 0, Duration::from_millis(35))
            .unwrap_or(10_000)
            .max(100);
        let rated_torque_nm = (f64::from(rated_trq_mnm) / 1000.0).clamp(0.1, 2000.0);

        master.discover_pdo_mappings();
        let mut sdo_state = sdo::CanopenSdoState::default();
        sdo_state.refresh(&mut master);

        let statusword = master
            .sdo_read_u16(0x6041, 0, Duration::from_millis(35))
            .unwrap_or(0x0021);
        let raw_pos = master
            .sdo_read_u32(0x6064, 0, Duration::from_millis(35))
            .map(|v| v as i32)
            .unwrap_or(0);
        let pos_rad = (f64::from(raw_pos) / counts_per_output_rev) * TAU;

        let _ = master.send_nmt(NMT_CMD_START, nid);
        let _ = master.send_sync();

        let (mode_labels, motion_catalog) = build_canopen_motion_catalog(rated_torque_nm * 2.0);
        let txpdo_entries = build_canopen_txpdo(&mode_labels);
        let rxpdo_entries = build_canopen_rxpdo(&mode_labels);
        let host_command_entries = build_canopen_host_cmds(&mode_labels);
        let scope_profile = build_canopen_scope_profile(&device_name, nid);
        let diagnostic_profile = json!({
            "faultCatalog": [
                { "bit": 0, "id": "cia402_fault", "label": "CiA 402 驱动器故障 (Statusword Bit 3)" },
                { "bit": 1, "id": "canopen_emcy", "label": "CANopen EMCY 紧急报文故障" }
            ]
        });

        Ok(Self {
            adapter_label,
            nominal_bps,
            node_id: nid,
            device_name,
            vendor_id,
            product_code,
            serial_number,
            gear_ratio,
            counts_per_output_rev,
            rated_torque_nm,
            master,
            motion_catalog,
            diagnostic_profile,
            scope_profile,
            txpdo_entries,
            rxpdo_entries,
            host_command_entries,
            tuning_groups: Vec::new(),
            workflows: Vec::new(),
            sdo: sdo_state,
            metadata_generation: 1,
            statusword,
            feedback_mode: 8,
            pos_rad,
            vel_rad_s: 0.0,
            trq_nm: 0.0,
            error_code: 0,
            last_cmd_phys: (pos_rad, 0.0, 0.0),
            last_sent_cw: 6,
            last_sent_mode: 8,
            last_sdo_poll_at: Instant::now(),
        })
    }

    pub(in crate::daemon) fn connection_summary(&self) -> String {
        if self.vendor_id != 0 || self.product_code != 0 {
            format!(
                "CANopen · {} · {} kbps · 节点 #{} ({} {:08X}:{:08X})",
                self.adapter_label,
                self.nominal_bps / 1_000,
                self.node_id,
                self.device_name,
                self.vendor_id,
                self.product_code
            )
        } else {
            format!(
                "CANopen · {} · {} kbps · 节点 #{} ({})",
                self.adapter_label,
                self.nominal_bps / 1_000,
                self.node_id,
                self.device_name
            )
        }
    }

    pub(in crate::daemon) fn reboot(&mut self) -> Result<(), String> {
        self.master.send_nmt(NMT_CMD_RESET_NODE, self.node_id)
    }

    pub(in crate::daemon) fn close(&mut self) {
        let mut objects = BTreeMap::new();
        objects.insert((0x6040, 0), 6u16.to_le_bytes().to_vec());
        objects.insert((0x6060, 0), vec![self.last_sent_mode as u8]);
        let _ = self.master.send_mapped_rpdos(&objects);
        let _ = self.master.send_sync();
    }

    pub(in crate::daemon) fn step_cycle(
        &mut self,
        desired_cw: u16,
        desired_mode: i64,
        target: f64,
        vel_ff: f64,
        trq_ff: f64,
    ) -> Result<(BTreeMap<String, f64>, BTreeMap<String, f64>, bool), String> {
        let prev_pdo_seq = self.master.pdo_rx_seq;
        let _ = self.master.drain_bus(0)?;
        self.decode_cached_tpdo();

        let cia_mode = match desired_mode {
            1 => 1i8,
            3 => 3i8,
            4 => 4i8,
            9 => 9i8,
            10 => 10i8,
            _ => 8i8,
        };

        let next_cw = if (desired_cw & 0x0080) != 0 {
            0x0080u16
        } else if (desired_cw & 0x000F) == 0x000F {
            super::step_cia402_enable(15, self.statusword, &[6, 7, 15])
        } else {
            0x0006u16
        };

        let (cmd_pos, cmd_vel, cmd_trq) = match cia_mode {
            1 | 8 => (target, vel_ff, trq_ff),
            3 | 9 => (self.pos_rad, target, trq_ff),
            4 | 10 => (self.pos_rad, 0.0, target + trq_ff),
            _ => (target, 0.0, 0.0),
        };
        self.last_cmd_phys = (cmd_pos, cmd_vel, cmd_trq);

        let pos_counts = ((cmd_pos / TAU) * self.counts_per_output_rev)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
        let vel_counts = ((cmd_vel / TAU) * self.counts_per_output_rev)
            .round()
            .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32;
        let trq_per_thousand = ((cmd_trq / self.rated_torque_nm.max(0.01)) * 1000.0)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16;

        let mut rpdo_vals = BTreeMap::new();
        rpdo_vals.insert((0x6040, 0), next_cw.to_le_bytes().to_vec());
        rpdo_vals.insert((0x6060, 0), vec![cia_mode as u8]);
        rpdo_vals.insert((0x607A, 0), pos_counts.to_le_bytes().to_vec());
        rpdo_vals.insert((0x60FF, 0), vel_counts.to_le_bytes().to_vec());
        rpdo_vals.insert((0x6071, 0), trq_per_thousand.to_le_bytes().to_vec());

        let sent_rpdos = self.master.send_mapped_rpdos(&rpdo_vals)?;
        if sent_rpdos == 0 {
            if cia_mode != self.last_sent_mode {
                let _ = self.master.sdo_download(
                    0x6060,
                    0,
                    &[cia_mode as u8],
                    Duration::from_millis(25),
                );
            }
            if next_cw != self.last_sent_cw {
                let _ = self.master.sdo_download(
                    0x6040,
                    0,
                    &next_cw.to_le_bytes(),
                    Duration::from_millis(25),
                );
            }
        } else if matches!(cia_mode, 1 | 3 | 4) && cia_mode != self.last_sent_mode {
            let _ =
                self.master
                    .sdo_download(0x6060, 0, &[cia_mode as u8], Duration::from_millis(25));
        }
        self.last_sent_cw = next_cw;
        self.last_sent_mode = cia_mode;

        let _ = self.master.send_sync();
        let _ = self.master.drain_bus(1)?;
        self.decode_cached_tpdo();

        let mut fresh = self.master.pdo_rx_seq != prev_pdo_seq;
        if !fresh && self.last_sdo_poll_at.elapsed() >= Duration::from_millis(25) {
            self.last_sdo_poll_at = Instant::now();
            if let Ok(sw) = self
                .master
                .sdo_read_u16(0x6041, 0, Duration::from_millis(20))
            {
                self.statusword = sw;
                fresh = true;
            }
            if let Ok(p) = self
                .master
                .sdo_read_u32(0x6064, 0, Duration::from_millis(20))
            {
                self.pos_rad = (f64::from(p as i32) / self.counts_per_output_rev) * TAU;
            }
            if let Ok(v) = self
                .master
                .sdo_read_u32(0x606C, 0, Duration::from_millis(20))
            {
                self.vel_rad_s = (f64::from(v as i32) / self.counts_per_output_rev) * TAU;
            }
            if let Ok(t) = self
                .master
                .sdo_read_u16(0x6077, 0, Duration::from_millis(20))
            {
                self.trq_nm = (f64::from(t as i16) / 1000.0) * self.rated_torque_nm;
            }
        }

        if let Some(emcy) = self.master.last_emcy {
            self.error_code = emcy.error_code;
        } else if (self.statusword & 0x0008) == 0 {
            self.error_code = 0;
        }

        let mut tx = BTreeMap::new();
        tx.insert("output_position_rad".into(), self.pos_rad);
        tx.insert("output_velocity_rad_s".into(), self.vel_rad_s);
        tx.insert("em_torque_nm".into(), self.trq_nm);
        tx.insert("feedback_mode".into(), self.feedback_mode as f64);
        tx.insert("statusword".into(), f64::from(self.statusword));
        tx.insert("error_code".into(), f64::from(self.error_code));
        let fault_word0 =
            u32::from((self.statusword & 0x0008) != 0) | (u32::from(self.error_code != 0) << 1);
        for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
            .iter()
            .enumerate()
        {
            tx.insert(
                (*id).to_owned(),
                if i == 0 { f64::from(fault_word0) } else { 0.0 },
            );
        }

        let mut rx_act = BTreeMap::new();
        rx_act.insert("rx_output_position_rad".into(), cmd_pos);
        rx_act.insert("rx_output_velocity_rad_s".into(), cmd_vel);
        rx_act.insert("rx_torque_nm".into(), cmd_trq);
        rx_act.insert("rx_mode".into(), f64::from(cia_mode));
        rx_act.insert("rx_controlword".into(), f64::from(next_cw));

        Ok((tx, rx_act, fresh))
    }

    fn decode_cached_tpdo(&mut self) {
        if let Some(b) = self.master.rx_pdo_objects.get(&(0x6041, 0))
            && b.len() >= 2
        {
            self.statusword = u16::from_le_bytes([b[0], b[1]]);
        }
        if let Some(b) = self.master.rx_pdo_objects.get(&(0x6061, 0))
            && !b.is_empty()
        {
            self.feedback_mode = i64::from(b[0] as i8);
        }
        if let Some(b) = self.master.rx_pdo_objects.get(&(0x6064, 0))
            && b.len() >= 4
        {
            let cnt = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            self.pos_rad = (f64::from(cnt) / self.counts_per_output_rev) * TAU;
        }
        if let Some(b) = self.master.rx_pdo_objects.get(&(0x606C, 0))
            && b.len() >= 4
        {
            let cnt = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            self.vel_rad_s = (f64::from(cnt) / self.counts_per_output_rev) * TAU;
        }
        if let Some(b) = self.master.rx_pdo_objects.get(&(0x6077, 0))
            && b.len() >= 2
        {
            let raw = i16::from_le_bytes([b[0], b[1]]);
            self.trq_nm = (f64::from(raw) / 1000.0) * self.rated_torque_nm;
        }
        if let Some(b) = self.master.rx_pdo_objects.get(&(0x603F, 0))
            && b.len() >= 2
        {
            self.error_code = u16::from_le_bytes([b[0], b[1]]);
        }
    }

    pub(in crate::daemon) fn host_commands_map(&self) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        out.insert("cmd_output_position_rad".into(), self.last_cmd_phys.0);
        out.insert("cmd_output_velocity_rad_s".into(), self.last_cmd_phys.1);
        out.insert("cmd_torque_nm".into(), self.last_cmd_phys.2);
        out.insert("cmd_mode".into(), f64::from(self.last_sent_mode));
        out.insert("cmd_controlword".into(), f64::from(self.last_sent_cw));
        out
    }
}

fn build_canopen_motion_catalog(torque_span: f64) -> (Map<String, Value>, Catalog) {
    let trq_span = (torque_span.clamp(1.0, 500.0) * 100.0).round() / 100.0;
    let vel_span = 20.0;
    let pos_span = (TAU * 1000.0).round() / 1000.0;
    let options = vec![
        json!({
            "value": 8,
            "label": "CSP",
            "note": "周期同步位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": true,
            "effortFeedforward": true
        }),
        json!({
            "value": 9,
            "label": "CSV",
            "note": "周期同步速度",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
            "effortFeedforward": true
        }),
        json!({
            "value": 10,
            "label": "CST",
            "note": "周期同步力矩",
            "unit": "N·m",
            "defaultSpan": trq_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": true
        }),
        json!({
            "value": 1,
            "label": "PP",
            "note": "轮廓位置",
            "unit": "rad",
            "defaultSpan": pos_span,
            "quantity": "position",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
        json!({
            "value": 3,
            "label": "PV",
            "note": "轮廓速度",
            "unit": "rad/s",
            "defaultSpan": vel_span,
            "quantity": "velocity",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
        json!({
            "value": 4,
            "label": "PT",
            "note": "轮廓力矩",
            "unit": "N·m",
            "defaultSpan": trq_span,
            "quantity": "effort",
            "velocityFeedforward": false,
            "effortFeedforward": false
        }),
    ];

    let mut labels = Map::new();
    labels.insert("0".into(), json!("未设置"));
    labels.insert("1".into(), json!("PP"));
    labels.insert("3".into(), json!("PV"));
    labels.insert("4".into(), json!("PT"));
    labels.insert("6".into(), json!("HM"));
    labels.insert("8".into(), json!("CSP"));
    labels.insert("9".into(), json!("CSV"));
    labels.insert("10".into(), json!("CST"));

    let mut synth = DeviceProfile::default();
    synth.panels.push(json!({
        "widgets": [
            { "bind": "rxpdo.mode", "options": options },
            { "bind": "rxpdo.target", "max": trq_span.max(vel_span) }
        ]
    }));
    let mut catalog = Catalog::from_profile(&synth);
    catalog.velocity_span = vel_span;
    catalog.effort_span = trq_span;
    catalog.effort_unit = "N·m".into();
    (labels, catalog)
}

fn build_canopen_txpdo(mode_labels: &Map<String, Value>) -> Vec<Value> {
    vec![
        json!({
            "id": "output_position_rad",
            "label": "输出轴位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "0x6064:00"
        }),
        json!({
            "id": "output_velocity_rad_s",
            "label": "输出轴速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "0x606C:00"
        }),
        json!({
            "id": "em_torque_nm",
            "label": "输出轴力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "0x6077:00"
        }),
        json!({
            "id": "feedback_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "0x6061:00"
        }),
        json!({
            "id": "statusword",
            "label": "状态字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x6041:00"
        }),
        json!({
            "id": "error_code",
            "label": "故障码",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x603F:00"
        }),
    ]
}

fn build_canopen_rxpdo(mode_labels: &Map<String, Value>) -> Vec<Value> {
    vec![
        json!({
            "id": "rx_output_position_rad",
            "label": "输出轴目标位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "0x607A:00"
        }),
        json!({
            "id": "rx_output_velocity_rad_s",
            "label": "输出轴目标速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "0x60FF:00"
        }),
        json!({
            "id": "rx_torque_nm",
            "label": "输出轴目标力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "0x6071:00"
        }),
        json!({
            "id": "rx_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "0x6060:00"
        }),
        json!({
            "id": "rx_controlword",
            "label": "控制字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x6040:00"
        }),
    ]
}

fn build_canopen_host_cmds(mode_labels: &Map<String, Value>) -> Vec<Value> {
    vec![
        json!({
            "id": "cmd_output_position_rad",
            "label": "输出轴目标位置",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad",
            "binding": "0x607A:00"
        }),
        json!({
            "id": "cmd_output_velocity_rad_s",
            "label": "输出轴目标速度",
            "group": "输出轴",
            "type": "f32",
            "unit": "rad/s",
            "binding": "0x60FF:00"
        }),
        json!({
            "id": "cmd_torque_nm",
            "label": "输出轴目标力矩",
            "group": "输出轴",
            "type": "f32",
            "unit": "N·m",
            "binding": "0x6071:00"
        }),
        json!({
            "id": "cmd_mode",
            "label": "控制模式",
            "group": "状态",
            "type": "i8",
            "unit": "",
            "options": mode_labels,
            "binding": "0x6060:00"
        }),
        json!({
            "id": "cmd_controlword",
            "label": "控制字",
            "group": "状态",
            "type": "u16",
            "unit": "",
            "format": "hex",
            "binding": "0x6040:00"
        }),
    ]
}

fn build_canopen_scope_profile(device_name: &str, node_id: u8) -> Value {
    json!({
        "schema": "rtscope-profile/v1",
        "name": format!("{device_name} (#{node_id})"),
        "channels": [
            { "id": "output_position_rad", "label": "输出轴位置", "group": "输出轴", "unit": "rad" },
            { "id": "rx_output_position_rad", "label": "目标位置", "group": "输出轴", "unit": "rad" },
            { "id": "output_velocity_rad_s", "label": "输出轴速度", "group": "输出轴", "unit": "rad/s" },
            { "id": "rx_output_velocity_rad_s", "label": "目标速度", "group": "输出轴", "unit": "rad/s" },
            { "id": "em_torque_nm", "label": "输出轴力矩", "group": "输出轴", "unit": "N·m" },
            { "id": "rx_torque_nm", "label": "目标力矩", "group": "输出轴", "unit": "N·m" }
        ],
        "presetTabs": [
            {
                "id": "motion",
                "title": "CiA 402 运动",
                "channels": [
                    "output_position_rad",
                    "rx_output_position_rad",
                    "output_velocity_rad_s",
                    "em_torque_nm"
                ]
            }
        ]
    })
}
