pub(in crate::daemon) mod catalog;
pub(in crate::daemon) mod sdo;
#[cfg(test)]
mod tests;

use crate::{
    daemon::motion::catalog::Catalog,
    ethernet::{
        EthernetProtocol, FsaDiscoveredDevice,
        fsa_v2::{FsaV2Client, V2_MODE_CURRENT, V2_MODE_PD, V2_MODE_POSITION, V2_MODE_VELOCITY},
        fsa_v3::{
            CTRL_WORD_CLEAR_FAULT, CTRL_WORD_SERVO_OFF, FsaV3Client, V3_MODE_CURRENT, V3_MODE_PD,
            V3_MODE_POSITION, V3_MODE_TORQUE, V3_MODE_VELOCITY,
        },
    },
};
use serde_json::Value;
use std::collections::BTreeMap;

pub(in crate::daemon) enum FsaSession {
    V3(Box<FsaV3Client>),
    V2(Box<FsaV2Client>),
}

pub(in crate::daemon) struct FsaRuntimeState {
    pub(in crate::daemon) protocol: EthernetProtocol,
    pub(in crate::daemon) host: String,
    pub(in crate::daemon) device: FsaDiscoveredDevice,
    pub(in crate::daemon) session: FsaSession,
    pub(in crate::daemon) motion_catalog: Catalog,
    pub(in crate::daemon) diagnostic_profile: Value,
    pub(in crate::daemon) scope_profile: Value,
    pub(in crate::daemon) txpdo_entries: Vec<Value>,
    pub(in crate::daemon) rxpdo_entries: Vec<Value>,
    pub(in crate::daemon) host_command_entries: Vec<Value>,
    pub(in crate::daemon) tuning_groups: Vec<Value>,
    pub(in crate::daemon) workflows: Vec<Value>,
    pub(in crate::daemon) sdo: sdo::FsaSdoState,
    pub(in crate::daemon) metadata_generation: u64,
    pub(in crate::daemon) warning_words: rt_shared::drive_error::FaultWords,
    pub(in crate::daemon) sensor_type: u32,
    pub(in crate::daemon) enabled: bool,
    pub(in crate::daemon) active_mode: i64,
    pub(in crate::daemon) hw_mode_synced: bool,
    pub(in crate::daemon) last_controlword: u16,
    pub(in crate::daemon) last_cmd_phys: (f64, f64, f64),
}

impl FsaRuntimeState {
    pub(in crate::daemon) fn connect(
        protocol: EthernetProtocol,
        host: &str,
        sample_hz: f64,
    ) -> Result<Self, String> {
        let sub_hz = (sample_hz.round() as u16).clamp(20, 1000);
        match protocol {
            EthernetProtocol::FsaV3 => {
                let mut client = FsaV3Client::connect(host, sub_hz)?;
                let mut sdo_state = sdo::FsaSdoState::default();
                let _ = sdo_state.refresh_v3(&mut client);
                let device = client.device.clone();
                let canonical = client.endpoint.canonical_host();
                let max_vel = sdo_state.value_of("fsa3.max_vel").unwrap_or(30.0);
                let max_tor = sdo_state.value_of("fsa3.max_tor").unwrap_or(60.0);
                let max_cur = sdo_state.value_of("fsa3.max_cur").unwrap_or(30.0);
                let (mode_labels, motion_catalog) =
                    catalog::build_motion_catalog(max_vel, max_tor, max_cur);
                let txpdo_entries = catalog::build_txpdo_entries(&mode_labels, true);
                let rxpdo_entries = catalog::build_rxpdo_entries(&mode_labels);
                let host_command_entries = catalog::build_host_command_entries(&mode_labels);
                let tuning_groups = catalog::build_tuning_groups(true);
                let sensor_type = client.telemetry.sensor_type();
                let (_, init_warnings) = client.telemetry.fault_and_warning_words();
                let diagnostic_profile = catalog::build_diagnostic_profile(true, sensor_type);
                let scope_profile = catalog::build_scope_profile(&device);
                Ok(Self {
                    protocol,
                    host: canonical,
                    device,
                    session: FsaSession::V3(Box::new(client)),
                    motion_catalog,
                    diagnostic_profile,
                    scope_profile,
                    txpdo_entries,
                    rxpdo_entries,
                    host_command_entries,
                    tuning_groups,
                    workflows: Vec::new(),
                    sdo: sdo_state,
                    metadata_generation: 1,
                    warning_words: init_warnings,
                    sensor_type,
                    enabled: false,
                    active_mode: 8,
                    hw_mode_synced: false,
                    last_controlword: 6,
                    last_cmd_phys: (0.0, 0.0, 0.0),
                })
            }
            EthernetProtocol::FsaV2 => {
                let mut client = FsaV2Client::connect(host)?;
                let mut sdo_state = sdo::FsaSdoState::default();
                let _ = sdo_state.refresh_v2(&mut client);
                let device = client.device.clone();
                let canonical = client.endpoint.canonical_host();
                let ratio = client.ctrl_config.actuator_reduction_ratio.max(1.0);
                let max_vel =
                    ((client.ctrl_config.motor_max_speed / ratio) * std::f64::consts::TAU / 60.0)
                        .clamp(2.0, 80.0);
                let max_cur = client.ctrl_config.motor_max_current.clamp(2.0, 120.0);
                let max_tor = (max_cur * 0.1 * ratio).clamp(5.0, 400.0);
                let (mode_labels, motion_catalog) =
                    catalog::build_motion_catalog(max_vel, max_tor, max_cur);
                let txpdo_entries = catalog::build_txpdo_entries(&mode_labels, false);
                let rxpdo_entries = catalog::build_rxpdo_entries(&mode_labels);
                let host_command_entries = catalog::build_host_command_entries(&mode_labels);
                let tuning_groups = catalog::build_tuning_groups(false);
                let sensor_type = client.telemetry.sensor_type();
                let (_, init_warnings) = client.telemetry.fault_and_warning_words();
                let diagnostic_profile = catalog::build_diagnostic_profile(false, sensor_type);
                let scope_profile = catalog::build_scope_profile(&device);
                Ok(Self {
                    protocol,
                    host: canonical,
                    device,
                    session: FsaSession::V2(Box::new(client)),
                    motion_catalog,
                    diagnostic_profile,
                    scope_profile,
                    txpdo_entries,
                    rxpdo_entries,
                    host_command_entries,
                    tuning_groups,
                    workflows: Vec::new(),
                    sdo: sdo_state,
                    metadata_generation: 1,
                    warning_words: init_warnings,
                    sensor_type,
                    enabled: false,
                    active_mode: 8,
                    hw_mode_synced: false,
                    last_controlword: 6,
                    last_cmd_phys: (0.0, 0.0, 0.0),
                })
            }
            EthernetProtocol::Ethercat => Err("EtherCAT 协议请通过原生 EtherCAT 主站连接".into()),
        }
    }

    pub(in crate::daemon) fn connection_summary(&self) -> String {
        let model = self.device.effective_model().unwrap_or("FSA Actuator");
        format!(
            "{} · {} · {} ({})",
            self.protocol.label(),
            self.host,
            model,
            self.device.version_summary()
        )
    }

    pub(in crate::daemon) fn refresh_sdo(&mut self) -> Result<(), String> {
        match &mut self.session {
            FsaSession::V3(c) => self.sdo.refresh_v3(c),
            FsaSession::V2(c) => self.sdo.refresh_v2(c),
        }
    }

    pub(in crate::daemon) fn write_sdo(&mut self, key: &str, value: f64) -> Result<String, String> {
        match &mut self.session {
            FsaSession::V3(c) => self.sdo.write_v3(c, key, value, self.enabled),
            FsaSession::V2(c) => self.sdo.write_v2(c, key, value, self.enabled),
        }
    }

    pub(in crate::daemon) fn save_sdo(&mut self) -> Result<String, String> {
        match &mut self.session {
            FsaSession::V3(c) => self.sdo.save_v3(c, self.enabled),
            FsaSession::V2(c) => self.sdo.save_v2(c, self.enabled),
        }
    }

    pub(in crate::daemon) fn apply_live_tuning(
        &mut self,
        values: &serde_json::Map<String, Value>,
    ) -> Result<String, String> {
        let mut parts = Vec::new();
        match &mut self.session {
            FsaSession::V3(c) => {
                let mut cur_pos_kp = self.sdo.value_of("fsa3.rt_cur_pos_kp").unwrap_or(10.0) as f32;
                let mut cur_vel_kp = self.sdo.value_of("fsa3.rt_cur_vel_kp").unwrap_or(0.05) as f32;
                let mut cur_vel_ki = self.sdo.value_of("fsa3.rt_cur_vel_ki").unwrap_or(1.0) as f32;
                let mut tor_pos_kp = self.sdo.value_of("fsa3.rt_pos_kp").unwrap_or(0.0) as f32;
                let mut tor_vel_kp = self.sdo.value_of("fsa3.rt_vel_kp").unwrap_or(0.0) as f32;
                let mut tor_vel_ki = self.sdo.value_of("fsa3.rt_vel_ki").unwrap_or(0.0) as f32;
                let mut pd_kp = self.sdo.value_of("fsa3.rt_pd_kp").unwrap_or(20.0) as f32;
                let mut pd_kd = self.sdo.value_of("fsa3.rt_pd_kd").unwrap_or(0.5) as f32;
                let mut touched_cur_pid = false;
                let mut touched_tor_pid = false;
                let mut touched_pd = false;
                for (k, raw) in values {
                    let v = raw
                        .as_f64()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                        .ok_or_else(|| format!("调参值无效: {k}"))?
                        as f32;
                    let bare = k.strip_prefix("rxpdo.").unwrap_or(k);
                    match bare {
                        "position_kp" | "fsa3.rt_cur_pos_kp" | "fsa3.pos_kp" => {
                            cur_pos_kp = v;
                            touched_cur_pid = true;
                            parts.push(format!("pos_kp={v}"));
                        }
                        "velocity_kp" | "fsa3.rt_cur_vel_kp" | "fsa3.vel_kp" => {
                            cur_vel_kp = v;
                            touched_cur_pid = true;
                            parts.push(format!("vel_kp={v}"));
                        }
                        "velocity_ki" | "fsa3.rt_cur_vel_ki" | "fsa3.vel_ki" => {
                            cur_vel_ki = v;
                            touched_cur_pid = true;
                            parts.push(format!("vel_ki={v}"));
                        }
                        "fsa3.rt_pos_kp" => {
                            tor_pos_kp = v;
                            touched_tor_pid = true;
                            parts.push(format!("tor_pos_kp={v}"));
                        }
                        "fsa3.rt_vel_kp" => {
                            tor_vel_kp = v;
                            touched_tor_pid = true;
                            parts.push(format!("tor_vel_kp={v}"));
                        }
                        "fsa3.rt_vel_ki" => {
                            tor_vel_ki = v;
                            touched_tor_pid = true;
                            parts.push(format!("tor_vel_ki={v}"));
                        }
                        "pd_kp" | "fsa3.rt_pd_kp" | "fsa3.pd_kp" => {
                            pd_kp = v;
                            touched_pd = true;
                            parts.push(format!("pd_kp={v}"));
                        }
                        "pd_kd" | "fsa3.rt_pd_kd" | "fsa3.pd_kd" => {
                            pd_kd = v;
                            touched_pd = true;
                            parts.push(format!("pd_kd={v}"));
                        }
                        other => return Err(format!("FSA v3 不支持在线调节 {other}")),
                    }
                }
                if touched_cur_pid {
                    c.set_realtime_cur_pid(cur_pos_kp, cur_vel_kp, cur_vel_ki)?;
                    self.sdo
                        .update_cached("fsa3.rt_cur_pos_kp", f64::from(cur_pos_kp));
                    self.sdo
                        .update_cached("fsa3.rt_cur_vel_kp", f64::from(cur_vel_kp));
                    self.sdo
                        .update_cached("fsa3.rt_cur_vel_ki", f64::from(cur_vel_ki));
                }
                if touched_tor_pid {
                    c.set_realtime_pid(tor_pos_kp, tor_vel_kp, tor_vel_ki)?;
                    self.sdo
                        .update_cached("fsa3.rt_pos_kp", f64::from(tor_pos_kp));
                    self.sdo
                        .update_cached("fsa3.rt_vel_kp", f64::from(tor_vel_kp));
                    self.sdo
                        .update_cached("fsa3.rt_vel_ki", f64::from(tor_vel_ki));
                }
                if touched_pd {
                    c.set_realtime_pd(pd_kp, pd_kd)?;
                    self.sdo.update_cached("fsa3.rt_pd_kp", f64::from(pd_kp));
                    self.sdo.update_cached("fsa3.rt_pd_kd", f64::from(pd_kd));
                }
            }
            FsaSession::V2(c) => {
                let mut pos_kp = c.pid_pd[0];
                let mut vel_kp = c.pid_pd[1];
                let mut vel_ki = c.pid_pd[2];
                let mut pd_kp = c.pid_pd[3];
                let mut pd_kd = c.pid_pd[4];
                let mut touched_pid = false;
                let mut touched_pd = false;
                for (k, raw) in values {
                    let v = raw
                        .as_f64()
                        .filter(|n| n.is_finite() && *n >= 0.0)
                        .ok_or_else(|| format!("调参值无效: {k}"))?
                        as f32;
                    let bare = k.strip_prefix("rxpdo.").unwrap_or(k);
                    match bare {
                        "position_kp" | "fsa2.pos_kp" => {
                            pos_kp = v;
                            touched_pid = true;
                            parts.push(format!("pos_kp={v}"));
                        }
                        "velocity_kp" | "fsa2.vel_kp" => {
                            vel_kp = v;
                            touched_pid = true;
                            parts.push(format!("vel_kp={v}"));
                        }
                        "velocity_ki" | "fsa2.vel_ki" => {
                            vel_ki = v;
                            touched_pid = true;
                            parts.push(format!("vel_ki={v}"));
                        }
                        "pd_kp" | "fsa2.pd_kp" => {
                            pd_kp = v;
                            touched_pd = true;
                            parts.push(format!("pd_kp={v}"));
                        }
                        "pd_kd" | "fsa2.pd_kd" => {
                            pd_kd = v;
                            touched_pd = true;
                            parts.push(format!("pd_kd={v}"));
                        }
                        other => return Err(format!("FSA v2 不支持在线调节 {other}")),
                    }
                }
                if touched_pid {
                    c.set_pid_imm(pos_kp, vel_kp, vel_ki)?;
                    self.sdo.update_cached("fsa2.pos_kp", f64::from(pos_kp));
                    self.sdo.update_cached("fsa2.vel_kp", f64::from(vel_kp));
                    self.sdo.update_cached("fsa2.vel_ki", f64::from(vel_ki));
                }
                if touched_pd {
                    c.set_pd_imm(pd_kp, pd_kd)?;
                    self.sdo.update_cached("fsa2.pd_kp", f64::from(pd_kp));
                    self.sdo.update_cached("fsa2.pd_kd", f64::from(pd_kd));
                }
            }
        }
        Ok(parts.join(", "))
    }

    pub(in crate::daemon) fn clear_fault(&mut self) -> Result<(), String> {
        self.enabled = false;
        self.last_controlword = 6;
        match &mut self.session {
            FsaSession::V3(c) => {
                let _ = c.set_control_word(CTRL_WORD_SERVO_OFF);
                c.set_control_word(CTRL_WORD_CLEAR_FAULT)
            }
            FsaSession::V2(c) => {
                let _ = c.disable_control();
                c.clear_fault()
            }
        }
    }

    pub(in crate::daemon) fn reboot(&mut self) -> Result<(), String> {
        self.enabled = false;
        self.last_controlword = 6;
        match &mut self.session {
            FsaSession::V3(c) => c.reboot(),
            FsaSession::V2(c) => c.reboot(),
        }
    }

    pub(in crate::daemon) fn poll_fresh_position(&mut self) -> Result<f64, String> {
        match &mut self.session {
            FsaSession::V3(c) => c.refresh_pvct_now().map(|t| t.position_rad),
            FsaSession::V2(c) => c.query_pvct_once().map(|t| t.position_rad),
        }
    }

    pub(in crate::daemon) fn mark_command_dirty(&mut self) {
        if let FsaSession::V3(c) = &mut self.session {
            c.flush_next_stream();
        }
    }

    pub(in crate::daemon) fn close(&mut self) {
        self.enabled = false;
        match &mut self.session {
            FsaSession::V3(c) => {
                let _ = c.disable_control_atomic();
                c.disable_subscribe();
            }
            FsaSession::V2(c) => {
                let _ = c.disable_control();
                c.disable_subscribe();
            }
        }
    }

    pub(in crate::daemon) fn step_cycle(
        &mut self,
        desired_cw: u16,
        desired_mode: i64,
        target: f64,
        vel_ff: f64,
        trq_ff: f64,
    ) -> Result<(BTreeMap<String, f64>, BTreeMap<String, f64>, bool), String> {
        let want_clear = (desired_cw & 0x0080) != 0;
        let want_enable = !want_clear && (desired_cw & 0x000F) == 0x000F;

        if want_clear && (self.last_controlword & 0x0080) == 0 {
            let _ = self.clear_fault();
            self.hw_mode_synced = false;
            self.last_controlword = desired_cw;
        } else if !want_enable && self.enabled {
            match &mut self.session {
                FsaSession::V3(c) => {
                    let _ = c.disable_control_atomic();
                }
                FsaSession::V2(c) => {
                    let _ = c.disable_control();
                }
            }
            self.enabled = false;
            self.hw_mode_synced = false;
            self.last_controlword = desired_cw;
        } else if want_enable && (!self.enabled || desired_mode != self.active_mode) {
            match &mut self.session {
                FsaSession::V3(c) => {
                    let v3_mode = map_cia_mode_to_v3(desired_mode);
                    let pos_now = c.telemetry.position_rad as f32;
                    let init_pos = if matches!(desired_mode, 1 | 8 | -128) && target.is_finite() {
                        target as f32
                    } else {
                        pos_now
                    };
                    if !self.enabled {
                        c.enable_control_atomic(v3_mode, init_pos)?;
                    } else {
                        c.switch_mode_atomic(v3_mode, init_pos)?;
                    }
                }
                FsaSession::V2(c) => {
                    if self.enabled && desired_mode != self.active_mode {
                        let _ = c.disable_control();
                    }
                    let v2_mode = map_cia_mode_to_v2(desired_mode);
                    c.enable_control(v2_mode)?;
                }
            }
            self.enabled = true;
            self.active_mode = desired_mode;
            self.hw_mode_synced = true;
            self.last_controlword = desired_cw;
        } else {
            if !self.enabled && (!self.hw_mode_synced || desired_mode != self.active_mode) {
                if let FsaSession::V3(c) = &mut self.session {
                    let _ = c.set_control_mode(map_cia_mode_to_v3(desired_mode));
                }
                self.hw_mode_synced = true;
            }
            self.active_mode = desired_mode;
            self.last_controlword = desired_cw;
        }

        let (cmd_pos, cmd_vel, cmd_trq) = match desired_mode {
            1 | 8 | -128 => (target, vel_ff, trq_ff),
            3 | 9 => (0.0, target, trq_ff),
            10 | 4 => (0.0, 0.0, target + trq_ff),
            -1 => (0.0, 0.0, target),
            _ => (0.0, 0.0, 0.0),
        };
        self.last_cmd_phys = (cmd_pos, cmd_vel, cmd_trq);

        if self.enabled {
            match &mut self.session {
                FsaSession::V3(c) => match desired_mode {
                    1 | 8 => {
                        let _ = c.stream_pvct_ffd(
                            target as f32,
                            0.0,
                            0.0,
                            0.0,
                            vel_ff as f32,
                            trq_ff as f32,
                            0.0,
                        );
                    }
                    -128 => {
                        let _ = c.stream_pvct_ffd(
                            target as f32,
                            vel_ff as f32,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                            trq_ff as f32,
                        );
                    }
                    3 | 9 => {
                        let _ = c.stream_pvct_ffd(
                            0.0,
                            target as f32,
                            0.0,
                            0.0,
                            0.0,
                            trq_ff as f32,
                            0.0,
                        );
                    }
                    10 | 4 => {
                        let _ = c.stream_pvct_ffd(
                            0.0,
                            0.0,
                            0.0,
                            (target + trq_ff) as f32,
                            0.0,
                            0.0,
                            0.0,
                        );
                    }
                    -1 => {
                        let _ = c.stream_pvct_ffd(0.0, 0.0, target as f32, 0.0, 0.0, 0.0, 0.0);
                    }
                    _ => {}
                },
                FsaSession::V2(c) => match desired_mode {
                    1 | 8 => {
                        let _ = c.stream_position(target, vel_ff, trq_ff);
                    }
                    -128 => {
                        let _ = c.stream_pd(target, vel_ff, trq_ff);
                    }
                    3 | 9 => {
                        let _ = c.stream_velocity(target, trq_ff);
                    }
                    10 | 4 => {
                        let _ = c.stream_torque(target + trq_ff);
                    }
                    -1 => {
                        let _ = c.stream_current(target);
                    }
                    _ => {}
                },
            }
        }

        let mut tx = BTreeMap::new();
        let mut rx_act = BTreeMap::new();
        let fresh;

        match &mut self.session {
            FsaSession::V3(c) => {
                let (tel, got) = c.poll_telemetry()?;
                fresh = got;
                let stype = tel.sensor_type();
                if stype != 0 && stype != self.sensor_type {
                    self.sensor_type = stype;
                    self.diagnostic_profile = catalog::build_diagnostic_profile(true, stype);
                    self.metadata_generation = self.metadata_generation.wrapping_add(1);
                }
                let (fault_words, warning_words) = tel.fault_and_warning_words();
                self.warning_words = warning_words;
                let has_fault = tel.any_fault();
                let has_warning = rt_shared::drive_error::words_any(&warning_words);
                if has_fault {
                    self.enabled = false;
                }
                let mut sw: u16 = if has_fault {
                    0x0008
                } else if self.enabled {
                    0x0027
                } else {
                    0x0021
                };
                if has_warning {
                    sw |= 0x0080;
                }
                let err_code = (tel.primary_error() & 0xFFFF) as u16;
                tx.insert("output_position_rad".into(), tel.position_rad);
                tx.insert("output_velocity_rad_s".into(), tel.velocity_rad_s);
                tx.insert("load_torque_nm".into(), tel.torque_nm);
                tx.insert("em_torque_nm".into(), tel.em_torque_nm);
                tx.insert("iq_a".into(), tel.current_a);
                tx.insert("bus_voltage_v".into(), tel.vbus_v);
                tx.insert("inverter_temp_c".into(), tel.mos_temp_c);
                tx.insert("motor_temp_c".into(), tel.coil_temp_c);
                tx.insert("feedback_mode".into(), self.active_mode as f64);
                tx.insert("statusword".into(), f64::from(sw));
                tx.insert("error_code".into(), f64::from(err_code));
                for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
                    .iter()
                    .enumerate()
                {
                    tx.insert((*id).to_owned(), f64::from(fault_words[i]));
                }
            }
            FsaSession::V2(c) => {
                let (tel, got) = c.poll_telemetry()?;
                fresh = got;
                let (fault_words, warning_words) = tel.fault_and_warning_words();
                self.warning_words = warning_words;
                let has_fault = tel.any_fault();
                let has_warning = rt_shared::drive_error::words_any(&warning_words);
                if has_fault {
                    self.enabled = false;
                }
                let mut sw: u16 = if has_fault {
                    0x0008
                } else if self.enabled {
                    0x0027
                } else {
                    0x0021
                };
                if has_warning {
                    sw |= 0x0080;
                }
                let err_code = (tel.primary_error() & 0xFFFF) as u16;
                tx.insert("output_position_rad".into(), tel.position_rad);
                tx.insert("output_velocity_rad_s".into(), tel.velocity_rad_s);
                tx.insert("load_torque_nm".into(), tel.torque_nm);
                tx.insert("em_torque_nm".into(), tel.em_torque_nm);
                tx.insert("iq_a".into(), tel.current_a);
                tx.insert("bus_voltage_v".into(), tel.vbus_v);
                tx.insert("inverter_temp_c".into(), tel.mos_temp_c);
                tx.insert("motor_temp_c".into(), tel.coil_temp_c);
                tx.insert("feedback_mode".into(), self.active_mode as f64);
                tx.insert("statusword".into(), f64::from(sw));
                tx.insert("error_code".into(), f64::from(err_code));
                for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS
                    .iter()
                    .enumerate()
                {
                    tx.insert((*id).to_owned(), f64::from(fault_words[i]));
                }
            }
        }

        rx_act.insert("rx_output_position_rad".into(), cmd_pos);
        rx_act.insert("rx_output_velocity_rad_s".into(), cmd_vel);
        rx_act.insert("rx_torque_nm".into(), cmd_trq);
        rx_act.insert("rx_mode".into(), self.active_mode as f64);
        rx_act.insert(
            "rx_controlword".into(),
            f64::from(if self.enabled { 15u16 } else { 6u16 }),
        );

        Ok((tx, rx_act, fresh))
    }

    pub(in crate::daemon) fn host_commands_map(&self) -> BTreeMap<String, f64> {
        let mut out = BTreeMap::new();
        out.insert("cmd_output_position_rad".into(), self.last_cmd_phys.0);
        out.insert("cmd_output_velocity_rad_s".into(), self.last_cmd_phys.1);
        out.insert("cmd_torque_nm".into(), self.last_cmd_phys.2);
        out.insert("cmd_mode".into(), self.active_mode as f64);
        out.insert(
            "cmd_controlword".into(),
            f64::from(if self.enabled { 15u16 } else { 6u16 }),
        );
        out
    }
}

fn map_cia_mode_to_v3(mode: i64) -> u32 {
    match mode {
        1 | 8 => V3_MODE_POSITION,
        3 | 9 => V3_MODE_VELOCITY,
        10 | 4 => V3_MODE_TORQUE,
        -1 => V3_MODE_CURRENT,
        -128 => V3_MODE_PD,
        _ => V3_MODE_POSITION,
    }
}

fn map_cia_mode_to_v2(mode: i64) -> u8 {
    match mode {
        1 | 8 => V2_MODE_POSITION,
        3 | 9 => V2_MODE_VELOCITY,
        10 | 4 | -1 => V2_MODE_CURRENT,
        -128 => V2_MODE_PD,
        _ => V2_MODE_POSITION,
    }
}
