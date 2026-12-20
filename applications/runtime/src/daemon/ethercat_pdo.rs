use super::mailbox::{feedback_error, update_value, word};
use super::*;

pub(super) const ABD_ETHERCAT_PROTOCOL_MAGIC: u32 = 0x4142_4431;
pub(super) const ABD_ETHERCAT_RX_BYTES: usize = 244;
pub(super) const ABD_ETHERCAT_TX_BYTES: usize = 428;
const ETHERCAT_RESTART_INDEX: u16 = 0x2002;
const ETHERCAT_RESTART_SIGNATURE: u32 = 0x5253_5431;
const DIAG_MAGIC: u32 = 0x3147_4444;

const RX_PDO_ASSIGN_INDEX: u16 = 0x1C12;
const TX_PDO_ASSIGN_INDEX: u16 = 0x1C13;

pub(super) const RX_PDO_CONTROL: u16 = 0x1600;
pub(super) const RX_PDO_TUNING: u16 = 0x1601;
pub(super) const RX_PDO_MONITOR: u16 = 0x1602;

pub(super) const TX_PDO_FEEDBACK: u16 = 0x1A00;
pub(super) const TX_PDO_ECHO: u16 = 0x1A01;
pub(super) const TX_PDO_DIAGNOSTICS: u16 = 0x1A02;
pub(super) const TX_PDO_MONITOR: u16 = 0x1A03;

fn rx_group_slice(index: u16) -> Option<(usize, usize)> {
    match index {
        RX_PDO_CONTROL => Some((0, 32)),
        RX_PDO_TUNING => Some((32, 36)),
        RX_PDO_MONITOR => Some((68, 176)),
        _ => None,
    }
}

fn tx_group_slice(index: u16) -> Option<(usize, usize)> {
    match index {
        TX_PDO_FEEDBACK => Some((0, 60)),
        TX_PDO_ECHO => Some((60, 72)),
        TX_PDO_DIAGNOSTICS => Some((132, 148)),
        TX_PDO_MONITOR => Some((280, 148)),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct EthercatPdoMapping {
    pub(super) rx_groups: Vec<u16>,
    pub(super) tx_groups: Vec<u16>,
    pub(super) rx_bytes: usize,
    pub(super) tx_bytes: usize,
}

impl EthercatPdoMapping {
    pub(super) fn full() -> Self {
        Self::from_assigned(
            &[RX_PDO_CONTROL, RX_PDO_TUNING, RX_PDO_MONITOR],
            &[
                TX_PDO_FEEDBACK,
                TX_PDO_ECHO,
                TX_PDO_DIAGNOSTICS,
                TX_PDO_MONITOR,
            ],
        )
        .expect("built-in full PDO mapping")
    }

    pub(super) fn standard() -> Self {
        Self::from_assigned(
            &[RX_PDO_CONTROL, RX_PDO_TUNING],
            &[TX_PDO_FEEDBACK, TX_PDO_ECHO, TX_PDO_DIAGNOSTICS],
        )
        .expect("built-in standard PDO mapping")
    }

    pub(super) fn compact() -> Self {
        Self::from_assigned(&[RX_PDO_CONTROL], &[TX_PDO_FEEDBACK])
            .expect("built-in compact PDO mapping")
    }

    pub(super) fn from_assigned(rx: &[u16], tx: &[u16]) -> Option<Self> {
        let mut rx_seen = Vec::with_capacity(rx.len());
        let mut rx_bytes = 0usize;
        for &idx in rx {
            let (_, len) = rx_group_slice(idx)?;
            if rx_seen.contains(&idx) {
                return None;
            }
            rx_seen.push(idx);
            rx_bytes += len;
        }
        if !rx_seen.contains(&RX_PDO_CONTROL) {
            return None;
        }

        let mut tx_seen = Vec::with_capacity(tx.len());
        let mut tx_bytes = 0usize;
        for &idx in tx {
            let (_, len) = tx_group_slice(idx)?;
            if tx_seen.contains(&idx) {
                return None;
            }
            tx_seen.push(idx);
            tx_bytes += len;
        }
        if !tx_seen.contains(&TX_PDO_FEEDBACK) {
            return None;
        }

        Some(Self {
            rx_groups: rx_seen,
            tx_groups: tx_seen,
            rx_bytes,
            tx_bytes,
        })
    }

    pub(super) fn resolve(
        rx_read: Option<&[u16]>,
        tx_read: Option<&[u16]>,
        out_bytes: usize,
        in_bytes: usize,
    ) -> Option<Self> {
        if let (Some(rx), Some(tx)) = (rx_read, tx_read)
            && let Some(mapped) = Self::from_assigned(rx, tx)
            && mapped.rx_bytes == out_bytes
            && mapped.tx_bytes == in_bytes
        {
            return Some(mapped);
        }
        if out_bytes == ABD_ETHERCAT_RX_BYTES && in_bytes == ABD_ETHERCAT_TX_BYTES {
            return Some(Self::full());
        }
        None
    }

    pub(super) fn for_profile(profile: &str) -> Option<Self> {
        match profile {
            "compact" => Some(Self::compact()),
            "full" => Some(Self::full()),
            "slave" => None,
            _ => Some(Self::standard()),
        }
    }

    pub(super) fn has_rx_tuning(&self) -> bool {
        self.rx_groups.contains(&RX_PDO_TUNING)
    }

    pub(super) fn has_tx_echo(&self) -> bool {
        self.tx_groups.contains(&TX_PDO_ECHO)
    }

    pub(super) fn has_tx_diagnostics(&self) -> bool {
        self.tx_groups.contains(&TX_PDO_DIAGNOSTICS)
    }

    pub(super) fn pack_rx(&self, full: &[u8; ABD_ETHERCAT_RX_BYTES]) -> Vec<u8> {
        let mut wire = Vec::with_capacity(self.rx_bytes);
        for &idx in &self.rx_groups {
            if let Some((off, len)) = rx_group_slice(idx) {
                wire.extend_from_slice(&full[off..off + len]);
            }
        }
        wire
    }

    pub(super) fn unpack_tx(&self, wire: &[u8]) -> Option<[u8; ABD_ETHERCAT_TX_BYTES]> {
        if wire.len() < self.tx_bytes {
            return None;
        }
        let mut full = [0u8; ABD_ETHERCAT_TX_BYTES];
        let mut cursor = 0usize;
        for &idx in &self.tx_groups {
            let (off, len) = tx_group_slice(idx)?;
            full[off..off + len].copy_from_slice(&wire[cursor..cursor + len]);
            cursor += len;
        }
        Some(full)
    }
}

fn read_pdo_assign(master: &mut ethercat::Master, slave: u16, assign_index: u16) -> Option<Vec<u16>> {
    let count = *master.sdo_read(slave, assign_index, 0).ok()?.first()? as usize;
    if count == 0 || count > 16 {
        return None;
    }
    let mut groups = Vec::with_capacity(count);
    for sub in 1..=count {
        let bytes = master.sdo_read(slave, assign_index, sub as u8).ok()?;
        let pdo = u16::from_le_bytes(bytes.get(..2)?.try_into().ok()?);
        groups.push(pdo);
    }
    Some(groups)
}

fn write_pdo_assign(
    master: &mut ethercat::Master,
    slave: u16,
    assign_index: u16,
    groups: &[u16],
) -> Result<(), String> {
    master.sdo_write(slave, assign_index, 0, &[0u8])?;
    for (i, &pdo) in groups.iter().enumerate() {
        master.sdo_write(slave, assign_index, (i + 1) as u8, &pdo.to_le_bytes())?;
    }
    master.sdo_write(slave, assign_index, 0, &[groups.len() as u8])
}

pub struct LiveEthercatSession {
    pub(super) master: ethercat::Master,
    pub(super) nic: String,
    pub(super) slave: u16,
    pub(super) pdo_profile: String,
    pub(super) mapping: EthercatPdoMapping,
}

impl LiveEthercatSession {
    pub(super) fn stop_safely(mut self, sequence: u32) {
        let mut safe = [0u8; ABD_ETHERCAT_RX_BYTES];
        safe[4..8].copy_from_slice(&sequence.to_le_bytes());
        let wire = self.mapping.pack_rx(&safe);
        let _ = self.master.write_outputs(self.slave, &wire);
        let _ = self.master.exchange_cycle(2_000);
        let _ = self.master.stop();
    }
}

impl RtlinkDaemonState {
    pub(super) fn build_ethercat_command(
        &self,
        eff_ctrl: u16,
        desired_mode: i8,
        eff_flags: u8,
        sequence: u32,
        eff_target: f32,
        vel_ff: f32,
        trq_ff: f32,
        sound: Option<[f32; 5]>,
        tuning: Option<(u32, [f32; motion::tuning::SLOT_COUNT])>,
    ) -> [u8; ABD_ETHERCAT_RX_BYTES] {
        let mut cmd = [0u8; ABD_ETHERCAT_RX_BYTES];
        let eff_ctrl = if eff_flags == 0 && tuning.is_some_and(|(m, _)| m != 0) {
            eff_ctrl | motion::tuning::CONTROLWORD_TUNING_WRITE
        } else {
            eff_ctrl
        };
        cmd[0..2].copy_from_slice(&eff_ctrl.to_le_bytes());
        cmd[2] = desired_mode as u8;
        cmd[3] = eff_flags;
        cmd[4..8].copy_from_slice(&sequence.to_le_bytes());

        let routed_off = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .and_then(|spec| {
                spec.target_routing
                    .iter()
                    .find(|r| r.modes.contains(&i64::from(desired_mode)))
                    .map(|r| r.offset.saturating_sub(32))
            })
            .unwrap_or(match desired_mode {
                1 | 8 | -128 => 8,
                10 | -124 => 16,
                _ => 12,
            });
        if (8..=64).contains(&routed_off) && eff_target.is_finite() {
            cmd[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
        }
        if routed_off != 12 && vel_ff.is_finite() {
            cmd[12..16].copy_from_slice(&vel_ff.to_le_bytes());
        }
        if routed_off != 16 && trq_ff.is_finite() {
            cmd[16..20].copy_from_slice(&trq_ff.to_le_bytes());
        }
        if let Some(kp) = self
            .rxpdo_values
            .get("pd_kp")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
        {
            cmd[24..28].copy_from_slice(&(kp as f32).to_le_bytes());
        }
        if let Some(kd) = self
            .rxpdo_values
            .get("pd_kd")
            .and_then(as_f64)
            .filter(|v| v.is_finite())
        {
            cmd[28..32].copy_from_slice(&(kd as f32).to_le_bytes());
        }
        if eff_flags == 0
            && let Some((mask, values)) = tuning.filter(|(m, _)| *m != 0)
        {
            for (i, &val) in values.iter().enumerate() {
                let off = 24 + i * 4;
                cmd[off..off + 4].copy_from_slice(&val.to_le_bytes());
            }
            cmd[56..60].copy_from_slice(&mask.to_le_bytes());
        } else if eff_flags == 0
            && let Some(snd) = sound
        {
            for (i, &val) in snd.iter().enumerate() {
                let off = 48 + i * 4;
                cmd[off..off + 4].copy_from_slice(&val.to_le_bytes());
            }
        }
        cmd
    }

    #[cfg(test)]
    pub(super) fn decode_ethercat_feedback(&mut self, inputs: &[u8]) -> bool {
        self.decode_ethercat_feedback_mapped(inputs, &EthercatPdoMapping::full())
            .is_some()
    }

    pub(super) fn decode_ethercat_feedback_mapped(
        &mut self,
        inputs: &[u8],
        mapping: &EthercatPdoMapping,
    ) -> Option<(u16, u32)> {
        let full = mapping.unpack_tx(inputs)?;
        let has_echo = mapping.has_tx_echo();

        let mut buf = [0u8; 256];
        buf[32..100].copy_from_slice(&self.ethercat_last_cmd[0..68]);
        buf[124..256].copy_from_slice(&full[0..132]);

        update_value(&mut self.txpdo_values, "valid_flags", f64::from(buf[127]));
        let mut got_any = false;
        for entry in &self.profile.pdo.txpdo {
            if has_echo && word(&buf, 184) != 0 && entry.key() == "completed_calibrations" {
                continue;
            }
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if !has_echo && off_usize >= 184 {
                    continue;
                }
                if off_usize < buf.len()
                    && let Some(val) = entry.decode_from_slice(&buf[off_usize..])
                {
                    update_value(&mut self.txpdo_values, entry.key(), val);
                    got_any = true;
                } else {
                    self.txpdo_values.remove(entry.key());
                }
            }
        }
        if has_echo {
            update_value(
                &mut self.txpdo_values,
                "error_code",
                f64::from(feedback_error(&buf)),
            );
            got_any |= self.decode_mailbox_readback(&buf, true);
            if word(&buf, 184) == 0 {
                let angle = f32::from_bits(word(&buf, 212));
                if angle.is_finite() {
                    update_value(
                        &mut self.txpdo_values,
                        "electrical_angle_rad",
                        f64::from(angle),
                    );
                }
            }
        }
        if mapping.has_tx_diagnostics()
            && u32::from_le_bytes(full[132..136].try_into().unwrap()) == DIAG_MAGIC
        {
            self.diagnostics.receive_ethercat(&full[132..280]);
        }
        if got_any {
            let statusword = u16::from_le_bytes([full[0], full[1]]);
            let fb_seq = u32::from_le_bytes([full[8], full[9], full[10], full[11]]);
            Some((statusword, fb_seq))
        } else {
            None
        }
    }

    pub(super) fn close_ethercat_session(&mut self, live: &mut Option<LiveEthercatSession>) {
        if let Some(session) = live.take() {
            self.mbox_sequence = self.mbox_sequence.wrapping_add(1).max(1);
            session.stop_safely(self.mbox_sequence);
        }
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_last_cmd = [0u8; ABD_ETHERCAT_RX_BYTES];
    }

    pub(super) fn reboot_ethercat_slave(&mut self, live: &mut Option<LiveEthercatSession>) {
        self.reboot_requested = false;
        self.parameters.reset();
        self.pending_flag_pulses.clear();
        self.pending_ctrl_pulses.clear();
        let slave = live
            .as_ref()
            .map(|s| s.slave)
            .unwrap_or_else(|| self.ethercat_slave.max(1));
        let mut master_opt = live.take().map(|mut s| {
            let _ = s.master.stop();
            s.master
        });
        self.ethercat_pdo_active = false;
        self.ethercat_has_rx_tuning = false;
        self.ethercat_last_cmd = [0u8; ABD_ETHERCAT_RX_BYTES];

        let reboot_res = if let Some(master) = master_opt.as_mut() {
            master.sdo_write(
                slave,
                ETHERCAT_RESTART_INDEX,
                0,
                &ETHERCAT_RESTART_SIGNATURE.to_le_bytes(),
            )
        } else if !self.ethercat_nic.trim().is_empty() {
            ethercat::Master::open(&self.ethercat_nic).and_then(|mut master| {
                master.sdo_write(
                    slave,
                    ETHERCAT_RESTART_INDEX,
                    0,
                    &ETHERCAT_RESTART_SIGNATURE.to_le_bytes(),
                )
            })
        } else {
            Err("未选择 EtherCAT 网卡".into())
        };
        drop(master_opt);
        self.started = Instant::now();
        self.pending_scope_rows.clear();
        self.send_to_rtscope("scope.clear", json!({}));
        match reboot_res {
            Ok(()) => self.push_log("info", "ethercat", "已通过 EtherCAT 重启目标设备"),
            Err(e) => self.push_log("warn", "ethercat", format!("EtherCAT 重启命令失败: {e}")),
        }
        self.revision += 1;
        thread::sleep(Duration::from_millis(120));
    }

    fn open_ethercat_session(&mut self) -> Result<Option<LiveEthercatSession>, String> {
        if crate::session_share::find_ethercat_session_any(Some(&self.ethercat_nic))
            .ok()
            .flatten()
            .is_some()
        {
            self.ethercat_pdo_unsupported = true;
            self.push_log(
                "info",
                "ethercat",
                "检测到外部共享 EtherCAT 会话，保持 SDO 兼容模式",
            );
            return Ok(None);
        }
        let mut master = ethercat::Master::open(&self.ethercat_nic)?;
        let slave = if self.ethercat_slave > 0
            && master
                .slaves
                .iter()
                .any(|s| s.position == self.ethercat_slave)
        {
            self.ethercat_slave
        } else if let Some(first) = master.slaves.first() {
            self.ethercat_slave = first.position;
            first.position
        } else {
            return Err("未检测到任何 EtherCAT 从站".into());
        };
        if let Ok(magic) = master.sdo_read(slave, 0x2000, 0)
            && magic.len() >= 4
            && u32::from_le_bytes(magic[..4].try_into().unwrap()) != ABD_ETHERCAT_PROTOCOL_MAGIC
        {
            self.ethercat_pdo_unsupported = true;
            self.push_log(
                "info",
                "ethercat",
                "该 EtherCAT 从站未使用 ABD-FOC 周期协议，保持 SDO 模式",
            );
            return Ok(None);
        }
        if let Some(desired) = EthercatPdoMapping::for_profile(&self.ethercat_pdo_profile) {
            let _ = write_pdo_assign(&mut master, slave, RX_PDO_ASSIGN_INDEX, &desired.rx_groups);
            let _ = write_pdo_assign(&mut master, slave, TX_PDO_ASSIGN_INDEX, &desired.tx_groups);
        }
        let rx_read = read_pdo_assign(&mut master, slave, RX_PDO_ASSIGN_INDEX);
        let tx_read = read_pdo_assign(&mut master, slave, TX_PDO_ASSIGN_INDEX);

        master.map()?;
        let Some(info) = master.slaves.iter().find(|s| s.position == slave) else {
            return Err("EtherCAT 从站映射后丢失".into());
        };
        let out_bytes = info.output_bits.div_ceil(8);
        let in_bytes = info.input_bits.div_ceil(8);
        let Some(mapping) =
            EthercatPdoMapping::resolve(rx_read.as_deref(), tx_read.as_deref(), out_bytes, in_bytes)
        else {
            self.ethercat_pdo_unsupported = true;
            self.push_log(
                "info",
                "ethercat",
                format!(
                    "EtherCAT 从站 PDO 长度 ({out_bytes}/{in_bytes} B) 非 ABD-FOC 协议，保持 SDO 模式"
                ),
            );
            return Ok(None);
        };

        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        self.mbox_sequence = 1;
        let init_cmd = self.build_ethercat_command(
            0,
            desired_mode,
            0,
            self.mbox_sequence,
            0.0,
            0.0,
            0.0,
            None,
            None,
        );
        let init_wire = mapping.pack_rx(&init_cmd);
        master.write_outputs(slave, &init_wire)?;
        self.ethercat_last_cmd = init_cmd;
        master.start()?;

        if self.pending_ctrl_pulses.front() != Some(&0) {
            self.pending_ctrl_pulses.push_front(0);
        }
        self.ethercat_pdo_active = true;
        self.ethercat_has_rx_tuning = mapping.has_rx_tuning();
        self.last_hw_error_at = None;
        self.last_cmd_write_at = None;
        self.last_cmd_signature = 0;
        self.push_log(
            "info",
            "ethercat",
            format!(
                "EtherCAT 周期 PDO 已就绪 ({} · 从站 #{slave} · Rx {}B / Tx {}B)",
                self.ethercat_nic, mapping.rx_bytes, mapping.tx_bytes
            ),
        );
        self.revision += 1;
        Ok(Some(LiveEthercatSession {
            master,
            nic: self.ethercat_nic.clone(),
            slave,
            pdo_profile: self.ethercat_pdo_profile.clone(),
            mapping,
        }))
    }

    pub(super) fn tick_ethercat_session(&mut self, live: &mut Option<LiveEthercatSession>) {
        if let Some(session) = live.as_ref()
            && (session.nic != self.ethercat_nic
                || (self.ethercat_slave > 0 && session.slave != self.ethercat_slave)
                || session.pdo_profile != self.ethercat_pdo_profile)
        {
            self.close_ethercat_session(live);
        }
        let backed_off = self
            .last_hw_error_at
            .is_some_and(|t| t.elapsed() < Duration::from_millis(600));
        if backed_off {
            return;
        }
        if live.is_none() {
            match self.open_ethercat_session() {
                Ok(Some(session)) => *live = Some(session),
                Ok(None) => return,
                Err(e) => {
                    if self.last_hw_error_at.is_none() {
                        self.push_log("warn", "ethercat", format!("启动 EtherCAT 周期 PDO 失败: {e}"));
                    }
                    self.last_hw_error_at = Some(Instant::now());
                    return;
                }
            }
        }

        self.step_midi();
        let now_s = self.started.elapsed().as_secs_f64();
        let cur_statusword = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        let enable_seq = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .map(|m| m.enable_sequence.as_slice())
            .filter(|s| !s.is_empty())
            .unwrap_or(&[6, 7, 15]);

        let pulse_ready = self
            .last_pulse_step_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(8));
        let waiting_echo = self.can_waiting_for_echo();
        let (eff_ctrl, eff_flags, force_tx) = if waiting_echo {
            (
                u16::from_le_bytes([self.ethercat_last_cmd[0], self.ethercat_last_cmd[1]]),
                self.ethercat_last_cmd[3],
                false,
            )
        } else if pulse_ready && let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
            (pulse_cw, 0u8, true)
        } else if pulse_ready && let Some(&pulse_fl) = self.pending_flag_pulses.front() {
            (6u16, pulse_fl, true)
        } else {
            let want_cw = self
                .rxpdo_values
                .get("controlword")
                .and_then(as_f64)
                .map(|v| v.round().clamp(0.0, 65535.0) as u16)
                .unwrap_or(6);
            let stepped_cw = if want_cw == 15 {
                if (cur_statusword & 0x0008) != 0 {
                    6
                } else if !matches!(cur_statusword & 0x006F, 0x21 | 0x23 | 0x27) {
                    enable_seq.first().copied().unwrap_or(6)
                } else if (cur_statusword & 0x006F) == 0x21 {
                    enable_seq.get(1).copied().unwrap_or(7)
                } else {
                    15
                }
            } else {
                want_cw
            };
            (self.command_controlword(stepped_cw, cur_statusword), 0u8, false)
        };

        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_statusword, now_s);
        let mut sig_h = std::collections::hash_map::DefaultHasher::new();
        use std::hash::{Hash, Hasher};
        eff_ctrl.hash(&mut sig_h);
        self.pp_hold.hash(&mut sig_h);
        desired_mode.hash(&mut sig_h);
        eff_flags.hash(&mut sig_h);
        eff_t.to_bits().hash(&mut sig_h);
        eff_v.to_bits().hash(&mut sig_h);
        eff_q.to_bits().hash(&mut sig_h);
        if eff_flags == 0
            && let Some(snd) = self.pending_sound_frame
        {
            snd[0].to_bits().hash(&mut sig_h);
        }
        let cmd_sig = sig_h.finish();

        let keepalive_due = self
            .last_cmd_write_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(20));
        let has_rx_tuning = live
            .as_ref()
            .is_some_and(|session| session.mapping.has_rx_tuning());
        let send_tuning = eff_flags == 0 && self.pending_tuning_mask != 0 && has_rx_tuning;
        let due_tx = !waiting_echo
            && (force_tx
                || send_tuning
                || self.sound_frame_dirty
                || cmd_sig != self.last_cmd_signature
                || keepalive_due);

        let Some(session) = live.as_mut() else {
            return;
        };

        if due_tx {
            self.mbox_sequence = self.mbox_sequence.wrapping_add(1);
            let tuning_arg =
                send_tuning.then_some((self.pending_tuning_mask, self.pending_tuning_values));
            let cmd = self.build_ethercat_command(
                eff_ctrl,
                desired_mode,
                eff_flags,
                self.mbox_sequence,
                eff_t as f32,
                eff_v as f32,
                eff_q as f32,
                self.pending_sound_frame,
                tuning_arg,
            );
            let wire = session.mapping.pack_rx(&cmd);
            if let Err(e) = session.master.write_outputs(session.slave, &wire) {
                self.lost_ethercat(live, e);
                return;
            }
            self.ethercat_last_cmd = cmd;
            self.pp_sent(eff_ctrl);
            if force_tx {
                self.can_pulse_sent(Instant::now());
            }
            if send_tuning {
                self.pending_tuning_mask = 0;
            } else if eff_flags == 0 && self.pending_sound_frame.is_some() {
                self.sound_frame_dirty = false;
                if (!self.midi.playing || self.midi.paused) && !self.midi.is_live_active() {
                    self.pending_sound_frame = None;
                }
            }
            self.last_cmd_signature = cmd_sig;
            self.last_cmd_write_at = Some(Instant::now());
        }

        let cycle_us = (1_000_000.0 / self.configured_sample_hz.clamp(50.0, 2_000.0)).round() as u32;
        if let Err(e) = session.master.exchange_cycle(cycle_us) {
            self.lost_ethercat(live, e);
            return;
        }
        let inputs = match session.master.inputs(session.slave) {
            Ok(data) => data,
            Err(e) => {
                self.lost_ethercat(live, e);
                return;
            }
        };
        let mapping = session.mapping.clone();

        if let Some((statusword, fb_seq)) = self.decode_ethercat_feedback_mapped(&inputs, &mapping) {
            self.revoke_faulted_enable(statusword);
            self.can_echo_received();
            self.record_hardware_sample();
            self.step_gravity(Instant::now(), Some(fb_seq));
            self.queue_scope_sample(now_s);
        }
    }

    fn lost_ethercat(&mut self, live: &mut Option<LiveEthercatSession>, error: String) {
        if let Some(mut session) = live.take() {
            let _ = session.master.stop();
        }
        self.end_link();
        self.last_hw_error_at = Some(Instant::now());
        self.push_log(
            "error",
            "ethercat",
            format!("EtherCAT 周期通信中断，已断开并撤销使能请求。{error}"),
        );
        self.finish_records();
        self.revision += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn abd_ethercat_state() -> RtlinkDaemonState {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.transport = "ethercat".into();
        s.ethercat_nic = "eth0".into();
        s.ethercat_slave = 1;
        s.connected = true;
        s.profile.connection.mailbox = Some(MailboxProtocolSpec::default());
        s
    }

    #[test]
    fn ethercat_command_encodes_sound_frame_at_values_10_to_14_only_when_flags_zero() {
        let s = abd_ethercat_state();
        let snd = [7.0_f32, 14_000_018.0, 440.0, 0.6, 80_000.0];
        let cmd = s.build_ethercat_command(15, 9, 0, 42, 1.5, 0.2, 0.3, Some(snd), None);
        assert_eq!(u16::from_le_bytes([cmd[0], cmd[1]]), 15);
        assert_eq!(cmd[2] as i8, 9);
        assert_eq!(cmd[3], 0);
        assert_eq!(u32::from_le_bytes(cmd[4..8].try_into().unwrap()), 42);
        assert_eq!(f32::from_le_bytes(cmd[12..16].try_into().unwrap()), 1.5);
        assert_eq!(f32::from_le_bytes(cmd[16..20].try_into().unwrap()), 0.3);
        assert_eq!(f32::from_le_bytes(cmd[20..24].try_into().unwrap()), 0.0);
        for (i, expected) in snd.iter().enumerate() {
            let off = 48 + i * 4;
            assert_eq!(
                f32::from_le_bytes(cmd[off..off + 4].try_into().unwrap()),
                *expected
            );
        }

        let flagged = s.build_ethercat_command(6, 9, 1, 43, 0.0, 0.0, 0.0, Some(snd), None);
        assert_eq!(&flagged[48..68], &[0u8; 20]);
    }

    #[test]
    fn ethercat_feedback_decodes_host_feedback_echo_and_diagnostics() {
        let mut s = abd_ethercat_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}}
        ]))
        .unwrap();
        s.profile.pdo.rxpdo = serde_json::from_value(json!([
            {"id":"rx_controlword","name":"rx_controlword","type":"u16","binding":{"mailboxOffset":248}}
        ]))
        .unwrap();

        let mut inputs = [0u8; ABD_ETHERCAT_TX_BYTES];
        inputs[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        inputs[3] = 0x0f;
        inputs[32..36].copy_from_slice(&1.25_f32.to_le_bytes());
        inputs[44..48].copy_from_slice(&48.5_f32.to_le_bytes());
        inputs[124..126].copy_from_slice(&15u16.to_le_bytes());
        inputs[127] = 3;
        inputs[132..136].copy_from_slice(&DIAG_MAGIC.to_le_bytes());
        inputs[140..144].copy_from_slice(&0x0004u32.to_le_bytes());

        assert!(s.decode_ethercat_feedback(&inputs));
        assert_eq!(s.txpdo_values["statusword"], 0x27 as f64);
        assert_eq!(s.txpdo_values["iq_a"], 1.25);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 48.5);
        assert_eq!(s.rxpdo_actual_values["rx_controlword"], 15.0);
        assert_eq!(s.diagnostics.active_masks().0, 0x0004);
    }

    #[test]
    fn dynamic_pdo_mapping_supports_compact_standard_reordered_and_legacy_fallback() {
        let compact = EthercatPdoMapping::compact();
        assert_eq!((compact.rx_bytes, compact.tx_bytes), (32, 60));

        let standard = EthercatPdoMapping::standard();
        assert_eq!((standard.rx_bytes, standard.tx_bytes), (68, 280));

        // Legacy monolithic firmware reports [0x1600]/[0x1A00] with 244/428 bytes.
        let legacy = EthercatPdoMapping::resolve(
            Some(&[RX_PDO_CONTROL]),
            Some(&[TX_PDO_FEEDBACK]),
            ABD_ETHERCAT_RX_BYTES,
            ABD_ETHERCAT_TX_BYTES,
        )
        .unwrap();
        assert_eq!(legacy, EthercatPdoMapping::full());

        // Missing mandatory control or feedback group is rejected.
        assert!(EthercatPdoMapping::from_assigned(&[RX_PDO_TUNING], &[TX_PDO_FEEDBACK]).is_none());
        assert!(EthercatPdoMapping::from_assigned(&[RX_PDO_CONTROL], &[TX_PDO_ECHO]).is_none());
        assert!(
            EthercatPdoMapping::from_assigned(
                &[RX_PDO_CONTROL, RX_PDO_CONTROL],
                &[TX_PDO_FEEDBACK]
            )
            .is_none()
        );

        // Compact 32B/60B pack and decode.
        let mut s = abd_ethercat_state();
        s.profile.pdo.txpdo = serde_json::from_value(json!([
            {"id":"statusword","name":"statusword","type":"u16","binding":{"mailboxOffset":124}},
            {"id":"iq_a","name":"iq_a","type":"f32","binding":{"mailboxOffset":156}},
            {"id":"bus_voltage_v","name":"bus_voltage_v","type":"f32","binding":{"mailboxOffset":168}}
        ]))
        .unwrap();
        let cmd = s.build_ethercat_command(15, 9, 0, 77, 2.5, 0.0, 0.0, None, None);
        let wire_rx = compact.pack_rx(&cmd);
        assert_eq!(wire_rx.len(), 32);
        assert_eq!(u32::from_le_bytes(wire_rx[4..8].try_into().unwrap()), 77);

        let mut wire_tx = [0u8; 60];
        wire_tx[0..2].copy_from_slice(&0x0027u16.to_le_bytes());
        wire_tx[8..12].copy_from_slice(&99u32.to_le_bytes());
        wire_tx[32..36].copy_from_slice(&3.5_f32.to_le_bytes());
        wire_tx[44..48].copy_from_slice(&50.0_f32.to_le_bytes());
        assert_eq!(
            s.decode_ethercat_feedback_mapped(&wire_tx, &compact),
            Some((0x0027, 99))
        );
        assert_eq!(s.txpdo_values["iq_a"], 3.5);
        assert_eq!(s.txpdo_values["bus_voltage_v"], 50.0);

        // Reordered TxPDO groups: [Diagnostics (148 B), Feedback (60 B)] = 208 B.
        let reordered = EthercatPdoMapping::from_assigned(
            &[RX_PDO_CONTROL],
            &[TX_PDO_DIAGNOSTICS, TX_PDO_FEEDBACK],
        )
        .unwrap();
        assert_eq!(reordered.tx_bytes, 208);
        let mut reordered_wire = vec![0u8; 208];
        reordered_wire[0..4].copy_from_slice(&DIAG_MAGIC.to_le_bytes());
        reordered_wire[8..12].copy_from_slice(&0x0010u32.to_le_bytes());
        reordered_wire[148..150].copy_from_slice(&0x0021u16.to_le_bytes());
        reordered_wire[156..160].copy_from_slice(&123u32.to_le_bytes());
        reordered_wire[180..184].copy_from_slice(&(-1.75_f32).to_le_bytes());
        assert_eq!(
            s.decode_ethercat_feedback_mapped(&reordered_wire, &reordered),
            Some((0x0021, 123))
        );
        assert_eq!(s.txpdo_values["iq_a"], -1.75);
        assert_eq!(s.diagnostics.active_masks().0, 0x0010);
    }

    #[test]
    fn ethercat_command_packs_tuning_mask_and_gains_with_controlword_bit() {
        let s = abd_ethercat_state();
        let snd = [7.0_f32, 14_000_018.0, 440.0, 0.6, 80_000.0];
        let vals = [12.0_f32, 0.5, 8.0, 16.0, 25.0, 2.0, 0.02, 35.0];
        let mask = 0x55u32;
        let cmd = s.build_ethercat_command(
            15,
            9,
            0,
            88,
            1.0,
            0.0,
            0.0,
            Some(snd),
            Some((mask, vals)),
        );
        assert_eq!(
            u16::from_le_bytes([cmd[0], cmd[1]]),
            15 | motion::tuning::CONTROLWORD_TUNING_WRITE
        );
        for (i, expected) in vals.iter().enumerate() {
            let off = 24 + i * 4;
            assert_eq!(
                f32::from_le_bytes(cmd[off..off + 4].try_into().unwrap()),
                *expected
            );
        }
        assert_eq!(u32::from_le_bytes(cmd[56..60].try_into().unwrap()), mask);
        assert_eq!(&cmd[60..68], &[0u8; 8]);
    }
}
