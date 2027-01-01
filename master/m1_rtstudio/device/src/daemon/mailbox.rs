use super::*;

pub(super) fn update_value(values: &mut telemetry::batch::TrackedValueMap, key: &str, value: f64) {
    values.set_or_insert(key, value);
}

pub(super) fn feedback_error(buf: &[u8; 256]) -> u16 {
    u16::from_le_bytes([buf[190], buf[191]])
}

pub(super) enum Link<'a> {
    Direct(&'a Jlink),
    Shared(&'a share::ActiveSessionInfo),
    Virtual(&'a virtual_device::VirtualActuator),
}

impl Link<'_> {
    pub(super) fn is_hardware(&self) -> bool {
        matches!(self, Self::Direct(_) | Self::Shared(_))
    }

    pub(super) fn read(&self, addr: u32, out: &mut [u8]) -> Result<(), String> {
        match self {
            Self::Direct(link) => link.read(addr, out),
            Self::Shared(info) => {
                let data = share::read_memory_shared(info, addr, out.len() as u32, None)?;
                if data.len() != out.len() {
                    return Err("J-Link 返回的邮箱数据不完整".into());
                }
                out.copy_from_slice(&data);
                Ok(())
            }
            Self::Virtual(dev) => dev.read(addr, out),
        }
    }

    pub(super) fn write(&self, addr: u32, data: &[u8]) -> Result<(), String> {
        match self {
            Self::Direct(link) => link.write(addr, data),
            Self::Shared(info) => share::write_memory_shared(info, "rtlink-daemon", addr, data),
            Self::Virtual(dev) => dev.write(addr, data),
        }
    }
}

trait CommandTiming {
    fn session_id(&self) -> u32;
    fn effective_lease_us(&self) -> u32;
    fn command_deadline(&self) -> Duration;
    fn command_refresh_interval(&self) -> Duration;
}

impl CommandTiming for MailboxProtocolSpec {
    fn session_id(&self) -> u32 {
        self.session
            .as_deref()
            .and_then(|s| parse_hex_or_u32(s, "session").ok())
            .unwrap_or(0x5254_4C4B)
    }

    fn effective_lease_us(&self) -> u32 {
        self.lease_us.unwrap_or(500_000).clamp(20_000, 1_000_000)
    }

    fn command_deadline(&self) -> Duration {
        let lease = self.effective_lease_us();
        let deadline = match self.command_timeout_us {
            Some(0) => lease,
            Some(timeout) => lease.min(timeout),
            None => lease.min(100_000),
        };
        Duration::from_micros(u64::from(deadline))
    }

    fn command_refresh_interval(&self) -> Duration {
        let deadline = self.command_deadline();
        (deadline / 6)
            .max(Duration::from_millis(4))
            .min(deadline / 4)
            .min(Duration::from_millis(25))
    }
}

pub(super) fn command_deadline(spec: &MailboxProtocolSpec) -> Duration {
    spec.command_deadline()
}

pub(super) fn command_refresh_interval(spec: &MailboxProtocolSpec) -> Duration {
    spec.command_refresh_interval()
}

pub(super) const PROTOCOL_VERSION: u32 = 1;
pub(super) const DEFAULT_MAGIC: u32 = 0x4A4C_4E4B;

pub(super) fn expected_magic(spec: &MailboxProtocolSpec) -> u32 {
    spec.magic
        .as_deref()
        .and_then(|s| parse_hex_or_u32(s, "magic").ok())
        .unwrap_or(DEFAULT_MAGIC)
}

pub(super) fn word(buf: &[u8; 256], offset: usize) -> u32 {
    u32::from_le_bytes(buf[offset..offset + 4].try_into().unwrap_or([0; 4]))
}

pub(super) fn valid_feedback(buf: &[u8; 256]) -> bool {
    word(buf, 100) & 1 == 0
        && word(buf, 120) == RtlinkDaemonState::seqlock_crc(&[&buf[104..120], &buf[124..]])
}

pub(super) fn valid_seqlock_snapshot(buf: &[u8; 256], magic: u32) -> bool {
    word(buf, 0) == magic
        && word(buf, 4) == PROTOCOL_VERSION
        && word(buf, 8) == 256
        && valid_feedback(buf)
}

pub(super) fn owned_by(buf: &[u8; 256], session: u32) -> bool {
    word(buf, 224) == 0x3144_4D43 && word(buf, 232) == session && word(buf, 236) & 2 != 0
}

pub(super) fn has_foreign_owner(buf: &[u8; 256], session: u32) -> bool {
    word(buf, 236) & 2 != 0 && !owned_by(buf, session)
}

pub(super) fn decode_echo_input_power_w(buf: &[u8; 256]) -> Option<f64> {
    if word(buf, 224) != 0x3144_4D43 || (buf[251] & 0x20) == 0 {
        return None;
    }
    let raw = u16::from_le_bytes([buf[238], buf[239]]);
    let val = f64::from(ethercat::float16::decode(raw));
    val.is_finite().then_some(val)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn compute_power_triplet(
    statusword: u16,
    valid_flags: u8,
    vel_rad_s: f64,
    load_trq_nm: Option<f64>,
    em_trq_nm: Option<f64>,
    id_a: f64,
    iq_a: f64,
    phase_resistance_ohm: f64,
    fw_input_power_w: Option<f64>,
) -> (f64, f64, f64) {
    let vel = if vel_rad_s.is_finite() {
        vel_rad_s
    } else {
        0.0
    };
    let drive_active = (statusword & 0x006F) == 0x0027 || (valid_flags & 16) != 0;
    let out_trq = if (valid_flags & 4) != 0 {
        load_trq_nm.filter(|v| v.is_finite()).unwrap_or(0.0)
    } else if (valid_flags & 128) != 0 {
        em_trq_nm.filter(|v| v.is_finite()).unwrap_or(0.0)
    } else {
        load_trq_nm
            .filter(|v| v.is_finite())
            .or_else(|| em_trq_nm.filter(|v| v.is_finite()))
            .unwrap_or(0.0)
    };
    let output_power_w = if !drive_active && vel.abs() < 1e-3 {
        0.0
    } else {
        out_trq * vel
    };
    let input_power_w = if let Some(p_in) = fw_input_power_w.filter(|v| v.is_finite()) {
        if drive_active { p_in } else { 0.0 }
    } else if drive_active {
        let em_trq = em_trq_nm.filter(|v| v.is_finite()).unwrap_or(out_trq);
        let id = if id_a.is_finite() { id_a } else { 0.0 };
        let iq = if iq_a.is_finite() { iq_a } else { 0.0 };
        let r = if phase_resistance_ohm.is_finite() && phase_resistance_ohm > 0.0 {
            phase_resistance_ohm
        } else {
            0.0
        };
        em_trq * vel + 1.5 * (id * id + iq * iq) * r
    } else {
        0.0
    };
    let loss_power_w = input_power_w - output_power_w;
    (input_power_w, output_power_w, loss_power_w)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Request {
    Claim,
    Command,
    Release,
}

impl RtlinkDaemonState {
    pub(super) fn claim_mailbox(
        &mut self,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        let Some(spec) = self
            .profile
            .connection
            .mailbox
            .clone()
            .filter(|m| m.protocol == "seqlock-v1")
        else {
            return Ok(());
        };
        let base = self
            .profile
            .mailbox_base_address()
            .ok_or("当前配置缺少有效的主邮箱地址")?;
        let mut buf = [0; 256];
        read(base, &mut buf[..12]).map_err(|e| format!("读取主邮箱失败 (0x{base:08X}), {e}"))?;
        if word(&buf, 0) != expected_magic(&spec)
            || word(&buf, 4) != PROTOCOL_VERSION
            || word(&buf, 8) != 256
        {
            return Err(format!(
                "设备主邮箱不可用 (0x{base:08X}), 请核对工程与设备固件"
            ));
        }
        if self.profile.connection.sdo_mailbox_address.is_some()
            || self.profile.diagnostics["sdoMailboxAddress"].is_string()
        {
            let params = sdo::address(&self.profile).ok_or("当前配置的参数邮箱地址无效")?;
            sdo::read_header(params, &read)?;
        }

        let start = Instant::now();
        let mut sent: Option<(u32, Instant)> = None;
        while start.elapsed() < Duration::from_millis(1200) {
            read(base + 100, &mut buf[100..])?;
            if !valid_feedback(&buf) {
                continue;
            }
            if word(&buf, 236) & 2 != 0 && !owned_by(&buf, spec.session_id()) {
                return Err("设备已有其他控制会话".into());
            }
            if let Some((publication, sent_at)) = sent {
                if word(&buf, 100) != publication && word(&buf, 112) == self.mbox_commit {
                    if word(&buf, 116) != spec.session_id()
                        || !owned_by(&buf, spec.session_id())
                        || word(&buf, 228) != self.mbox_commit
                        || word(&buf, 248) as u16 != 0
                    {
                        return Err("设备未接受失能握手, 请检查控制模式与会话占用".into());
                    }
                    self.last_mbox_feedback = Some((word(&buf, 100), Instant::now()));
                    self.mbox_storage_busy = false;
                    self.mbox_header.copy_from_slice(&buf[..12]);
                    self.mbox_header_valid = true;
                    self.mbox_request_valid = false;
                    self.mbox_request_refreshed_at = None;
                    self.last_mbox_statusword = word(&buf, 124) as u16;
                    self.last_mbox_accepted_commit = word(&buf, 112);
                    let prev_mode = self.motion_mode();
                    let adopted = i64::from(self.resolve_claim_mode(&buf));
                    self.rxpdo_values.insert("mode".into(), json!(adopted));
                    if adopted != prev_mode {
                        let target = if adopted == -124 { 100.0 } else { 0.0 };
                        self.rxpdo_values.insert("target".into(), json!(target));
                    }
                    self.record_mbox_comm_state(&spec, &buf);
                    self.record_host_capabilities(&buf);
                    return Ok(());
                }
                if sent_at.elapsed() < Duration::from_millis(80) {
                    continue;
                }
            }
            self.write_seqlock_mailbox_command(&write, base, &spec, &buf, Request::Claim, 0.0)?;
            sent = Some((word(&buf, 100), Instant::now()));
        }
        Err(if sent.is_some() {
            "设备未确认本次失能握手, 请检查 J-Link 通信".into()
        } else {
            "未读到校验有效的实时反馈, 请检查 SWD 速率与接线".into()
        })
    }

    pub(super) fn install_flash_parameters(
        &mut self,
        boot: u32,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        progress: &dyn Fn(&crate::jlink::flash::FlashProgressEvent),
    ) -> Result<(), String> {
        let spec = self
            .profile
            .connection
            .mailbox
            .clone()
            .filter(|m| m.protocol == "seqlock-v1")
            .ok_or("缺少失能握手配置")?;
        let base = self
            .profile
            .mailbox_base_address()
            .ok_or("主邮箱地址无效")?;
        let params = sdo::address(&self.profile).ok_or("参数邮箱地址无效")?;
        self.reset_link_commands();
        self.claim_mailbox(&read, &write)?;
        let mut header = [0; 12];
        read(base, &mut header)?;
        let mut last = Instant::now();
        let feedback_timeout = spec.command_deadline().max(Duration::from_millis(500));
        let mut send = |request| {
            let mut buf = [0; 256];
            buf[..12].copy_from_slice(&header);
            let started = Instant::now();
            loop {
                read(base + 100, &mut buf[100..])?;
                if valid_feedback(&buf) {
                    break;
                }
                if started.elapsed() >= feedback_timeout {
                    return Err("未收到有效的失能反馈".into());
                }
            }
            if !owned_by(&buf, spec.session_id()) || word(&buf, 248) as u16 != 0 {
                return Err("设备已失去失能会话".into());
            }
            self.write_seqlock_mailbox_command(&write, base, &spec, &buf, request, 0.)
        };
        let result = sdo::install_project(
            params,
            spec.session_id(),
            boot,
            &read,
            &write,
            || {
                if last.elapsed() >= spec.command_refresh_interval() {
                    send(Request::Claim)?;
                    last = Instant::now();
                }
                Ok(())
            },
            progress,
        );
        let release = send(Request::Release);
        self.last_mbox_feedback = None;
        self.mbox_storage_busy = false;
        self.sdo.reset();
        result.and(release)
    }

    pub(super) fn begin_jlink_session(
        &mut self,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> Result<(), String> {
        self.reset_link_commands();
        self.last_mbox_feedback = None;
        self.mbox_storage_busy = false;
        if let Err(reason) = self.claim_mailbox(read, write) {
            let message = format!("已检测到 J-Link 调试器, 但连接设备失败: {reason}");
            self.push_log("warn", LogSource::Connect, &message);
            return Err(message);
        }
        self.last_hw_error_at = None;
        self.mbox_release_requested = false;
        self.sample_window_started = Instant::now();
        self.sample_window_count = 0;
        self.actual_sample_hz = 0.0;
        let was_connected = self.connected;
        self.connected = true;
        self.hss_session = None;
        self.dmr_fast_session = None;
        self.hss_retry_after = None;
        self.hss_failures = 0;
        if !was_connected {
            self.txpdo_values.clear();
            self.rxpdo_actual_values.clear();
            self.started = Instant::now();
            self.last_scope_t_s = 0.0;
            self.pending_scope_rows.clear();
            self.send_to_rtscope("scope.configure", json!({"action": "clear"}));
        }
        Ok(())
    }

    pub(super) fn seqlock_crc(slices: &[&[u8]]) -> u32 {
        let mut hasher = crc32fast::Hasher::new();
        for slice in slices {
            hasher.update(slice);
        }
        hasher.finalize()
    }

    fn checked_request(
        snapshot: &mut [u8; 256],
        reread: impl FnOnce(&mut [u8]) -> Result<(), String>,
    ) -> bool {
        let valid = |request: &[u8]| {
            let expected = u32::from_le_bytes(request[16..20].try_into().unwrap());
            Self::seqlock_crc(&[&request[..16], &request[20..]]) == expected
        };
        let request = &mut snapshot[12..100];
        if valid(request) {
            return true;
        }
        let mut retry = [0; 88];
        if reread(&mut retry).is_ok() && retry[..4] == request[..4] && valid(&retry) {
            request.copy_from_slice(&retry);
            return true;
        }
        false
    }

    pub(super) fn write_seqlock_mailbox_command(
        &mut self,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        mbox_snapshot: &[u8; 256],
        request: Request,
        now_s: f64,
    ) -> Result<(), String> {
        self.write_seqlock_mailbox_command_inner(
            write,
            mbox_base,
            spec,
            mbox_snapshot,
            request,
            now_s,
            false,
        )
    }

    pub(super) fn write_seqlock_mailbox_command_link(
        &mut self,
        jl: &Link<'_>,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        mbox_snapshot: &[u8; 256],
        request: Request,
        now_s: f64,
    ) -> Result<(), String> {
        let pre_commit = jl.is_hardware();
        self.write_seqlock_mailbox_command_inner(
            |addr, data| jl.write(addr, data),
            mbox_base,
            spec,
            mbox_snapshot,
            request,
            now_s,
            pre_commit,
        )
    }

    fn mailbox_supports_mode(&self, buf: &[u8; 256], mode: i8) -> bool {
        let cap_bit = match mode {
            10 => 1u32 << 12,
            9 => 1u32 << 7,
            -128 => 1u32 << 13,
            1 => 1u32 << 14,
            3 => 1u32 << 15,
            4 => 1u32 << 16,
            6 => 1u32 << 17,
            8 => 1u32 << 18,
            -124 => 1u32 << 21,
            _ => return false,
        };
        let caps = u32::from_le_bytes(buf[252..256].try_into().unwrap());
        if (caps & 0xff00_0000) == 0x4300_0000 {
            return (caps & cap_bit) != 0;
        }
        self.motion_catalog.options.is_empty() || self.motion_catalog.supports_mode(i64::from(mode))
    }

    fn resolve_claim_mode(&self, buf: &[u8; 256]) -> i8 {
        let current = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .filter(|m| (-128..=127).contains(m))
            .map(|m| m as i8);
        if let Some(mode) = current
            && self.mailbox_supports_mode(buf, mode)
        {
            return mode;
        }
        let fb_mode = buf[126] as i8;
        if matches!(fb_mode, 1 | 3 | 4 | 6 | 8 | 9 | 10 | -128 | -124) {
            return fb_mode;
        }
        current.unwrap_or(9)
    }

    #[allow(clippy::too_many_arguments)]
    fn write_seqlock_mailbox_command_inner(
        &mut self,
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        mbox_snapshot: &[u8; 256],
        request: Request,
        now_s: f64,
        odd_pre_commit: bool,
    ) -> Result<(), String> {
        let expected_magic = expected_magic(spec);
        let session_id = spec.session_id();
        let lease_us = spec.effective_lease_us();

        if word(mbox_snapshot, 0) != expected_magic {
            return Err(format!(
                "设备固件通信协议标识不匹配 (0x{:08X}), 请核对工程与固件版本",
                word(mbox_snapshot, 0)
            ));
        }
        if request == Request::Claim {
            self.mbox_commit = word(mbox_snapshot, 112);
        }
        self.mbox_commit = (self.mbox_commit & !1).wrapping_add(2).max(2);
        let cur_statusword = word(mbox_snapshot, 124) as u16;
        let desired_mode = if request == Request::Claim {
            self.resolve_claim_mode(mbox_snapshot)
        } else {
            self.rxpdo_values
                .get("mode")
                .and_then(as_f64)
                .map(|v| v.round() as i64)
                .unwrap_or(9)
                .clamp(-128, 127) as i8
        };

        let awaiting_reset_cw = self
            .fault_reset
            .as_ref()
            .and_then(|reset| reset.awaiting_echo.map(|(_, word)| word));
        let (eff_t, eff_v, eff_q) = if request == Request::Command && awaiting_reset_cw.is_none() {
            self.compute_effective_motion_commands(cur_statusword, now_s)
        } else {
            (0.0, 0.0, 0.0)
        };
        let eff_id = if request == Request::Command && awaiting_reset_cw.is_none() {
            self.sysid_id_command(now_s) as f32
        } else {
            0.0f32
        };
        let (request_code, eff_ctrl, eff_flags, resend_reset_echo, pp_target_override, next_pp) =
            if request == Request::Release {
                (0u32, 0u16, 0u8, false, None, None)
            } else if request == Request::Claim {
                (1u32, 0u16, 0u8, false, None, None)
            } else if let Some(reset_cw) = awaiting_reset_cw {
                (1u32, reset_cw, 0u8, true, None, None)
            } else if let Some(&pulse_cw) = self.pending_ctrl_pulses.front() {
                (1u32, pulse_cw, 0u8, false, None, None)
            } else if let Some(&pulse_fl) = self.pending_flag_pulses.front() {
                (1u32, 6u16, pulse_fl, false, None, None)
            } else {
                let want_cw = self.desired_controlword();
                let stepped_cw = step_cia402_enable(want_cw, cur_statusword, &spec.enable_sequence);
                let (pp_cw, pp_target, next_pp) = self.plan_pp_command(
                    stepped_cw,
                    cur_statusword,
                    desired_mode,
                    eff_t as f32,
                    Instant::now(),
                );
                (1u32, pp_cw, 0u8, false, Some(pp_target), Some(next_pp))
            };

        self.mbox_sequence = self.mbox_sequence.wrapping_add(1);
        let send_tuning = request == Request::Command
            && !resend_reset_echo
            && eff_flags == 0
            && self.pending_tuning_mask != 0;
        let eff_ctrl = if send_tuning {
            eff_ctrl | motion::tuning::CONTROLWORD_TUNING_WRITE
        } else {
            eff_ctrl
        };
        let mut req_buf = [0u8; 100];
        req_buf[12..16].copy_from_slice(&self.mbox_commit.to_le_bytes());
        req_buf[16..20].copy_from_slice(&session_id.to_le_bytes());
        req_buf[20..24].copy_from_slice(&lease_us.to_le_bytes());
        req_buf[24..28].copy_from_slice(&request_code.to_le_bytes());
        req_buf[32..34].copy_from_slice(&eff_ctrl.to_le_bytes());
        req_buf[34] = desired_mode as u8;
        req_buf[35] = eff_flags;
        req_buf[36..40].copy_from_slice(&self.mbox_sequence.to_le_bytes());

        if request == Request::Command {
            let eff_target = if desired_mode == 1 {
                pp_target_override.unwrap_or(eff_t as f32)
            } else {
                eff_t as f32
            };
            let vel_ff = eff_v as f32;
            let trq_ff = eff_q as f32;

            let routed_off = spec
                .target_routing
                .iter()
                .find(|r| r.modes.contains(&i64::from(desired_mode)))
                .map(|r| r.offset)
                .unwrap_or(if desired_mode == -124 { 48 } else { 44 });
            if routed_off >= 40 && routed_off + 4 <= 100 && eff_target.is_finite() {
                req_buf[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
            }
            if routed_off != 44 && vel_ff.is_finite() {
                req_buf[44..48].copy_from_slice(&vel_ff.to_le_bytes());
            }
            if routed_off != 48 && trq_ff.is_finite() {
                req_buf[48..52].copy_from_slice(&trq_ff.to_le_bytes());
            }
            if self.mode_supports_id_target(i64::from(desired_mode))
                && eff_id.is_finite()
                && eff_id != 0.0
            {
                req_buf[52..56].copy_from_slice(&eff_id.to_le_bytes());
            }
            if send_tuning {
                for (i, &val) in self.pending_tuning_values.iter().enumerate() {
                    if i < 8 {
                        let off = 56 + i * 4;
                        req_buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
                    } else if (self.pending_tuning_mask & motion::tuning::TUNING_TORQUE_LIMIT) != 0
                    {
                        req_buf[92..96].copy_from_slice(&val.to_le_bytes());
                    }
                }
                req_buf[88..92].copy_from_slice(&self.pending_tuning_mask.to_le_bytes());
            } else if eff_flags == 0
                && let Some(snd) = self.pending_sound_frame
            {
                for (i, &val) in snd.iter().enumerate() {
                    let off = 80 + i * 4;
                    req_buf[off..off + 4].copy_from_slice(&val.to_le_bytes());
                }
            }
        }

        let crc = Self::seqlock_crc(&[&req_buf[12..28], &req_buf[32..100]]);
        req_buf[28..32].copy_from_slice(&crc.to_le_bytes());

        if odd_pre_commit {
            let odd = self.mbox_commit.wrapping_sub(1);
            write(mbox_base + 12, &odd.to_le_bytes())?;
        }
        write(mbox_base + 16, &req_buf[16..100])?;
        write(mbox_base + 12, &req_buf[12..16])?;
        if request == Request::Command {
            if send_tuning {
                self.pending_tuning_mask = 0;
            } else if eff_flags == 0 && self.pending_sound_frame.is_some() {
                self.sound_frame_dirty = false;
                if (!self.midi.playing || self.midi.paused) && !self.midi.is_live_active() {
                    self.pending_sound_frame = None;
                }
            }
            if resend_reset_echo {
                if let Some(reset) = self.fault_reset.as_mut() {
                    reset.awaiting_echo = Some((self.mbox_commit, eff_ctrl));
                }
            } else {
                if let Some(next_pp) = next_pp {
                    self.pp_setpoint = next_pp;
                }
                let control = self.pending_ctrl_pulses.pop_front();
                if let Some(word) = control
                    && let Some(reset) = self.fault_reset.as_mut()
                {
                    reset.awaiting_echo = Some((self.mbox_commit, word));
                }
                if control.is_none() {
                    self.pending_flag_pulses.pop_front();
                }
                self.last_pulse_step_at = (!self.pending_ctrl_pulses.is_empty()
                    || !self.pending_flag_pulses.is_empty())
                .then(Instant::now);
            }
        }
        Ok(())
    }

    pub fn is_drive_enabled(&self) -> bool {
        let sw = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u32;
        self.connected && (sw & 0x0004) != 0 && (sw & 0x0008) == 0
    }

    pub(super) fn format_ethercat_slaves(slaves: &[ethercat::Slave]) -> Vec<Value> {
        let mut list = Vec::with_capacity(slaves.len());
        for s in slaves {
            let trimmed_name = s.name.trim();
            let title = if trimmed_name.is_empty() {
                format!("从站 #{}", s.position)
            } else {
                format!("#{} · {trimmed_name}", s.position)
            };
            let family = if s.vendor == ethercat_tchl::TCHL_VENDOR_ID {
                "tchl"
            } else if ethercat_huayan::is_huayan_slave_info(s) {
                "huayan"
            } else if ethercat_yita::is_yita_slave_info(s) {
                "yita"
            } else if s.vendor == ethercat_pdo::FSANEO_VENDOR_ID
                && s.product == ethercat_pdo::FSANEO_PRODUCT_CODE
            {
                "fsaneo"
            } else {
                "project"
            };
            let note = if family == "tchl" {
                if s.alias != 0 {
                    format!(
                        "TCHL · 别名 {} · 0x{:04X}:0x{:04X}",
                        s.alias, s.vendor, s.product
                    )
                } else {
                    format!("TCHL · 0x{:04X}:0x{:04X}", s.vendor, s.product)
                }
            } else if family == "huayan" {
                if s.alias != 0 {
                    format!(
                        "华沿 · 别名 {} · 0x{:04X}:0x{:04X}",
                        s.alias, s.vendor, s.product
                    )
                } else {
                    format!("华沿 · 0x{:04X}:0x{:04X}", s.vendor, s.product)
                }
            } else if family == "yita" {
                if s.alias != 0 {
                    format!(
                        "YITA · 别名 {} · 0x{:04X}:0x{:04X}",
                        s.alias, s.vendor, s.product
                    )
                } else {
                    format!("YITA · 0x{:04X}:0x{:04X}", s.vendor, s.product)
                }
            } else if s.alias != 0 {
                format!("别名 {} · 0x{:04X}:0x{:04X}", s.alias, s.vendor, s.product)
            } else {
                format!("0x{:04X}:0x{:04X}", s.vendor, s.product)
            };
            list.push(json!({
                "value": s.position,
                "label": title,
                "note": note,
                "name": trimmed_name,
                "vendor": s.vendor,
                "product": s.product,
                "deviceFamily": family
            }));
        }
        list
    }

    pub fn scan_ethercat_slaves(&mut self) -> Result<usize, String> {
        let nic = self.ethercat_nic.trim().to_owned();
        if nic.is_empty() {
            self.scanned_slaves.clear();
            self.ethercat_slave = 0;
            return Ok(0);
        }
        match ethercat::Master::open(&nic) {
            Ok(master) => {
                let list = Self::format_ethercat_slaves(&master.slaves);
                let count = list.len();
                if !master
                    .slaves
                    .iter()
                    .any(|s| s.position == self.ethercat_slave)
                {
                    self.ethercat_slave = master.slaves.first().map_or(0, |s| s.position);
                }
                self.scanned_slaves = list;
                self.push_log(
                    "info",
                    LogSource::Connect,
                    format!("已在网卡 {nic} 扫描到 {count} 台 EtherCAT 从站"),
                );
                Ok(count)
            }
            Err(e) => {
                self.scanned_slaves.clear();
                self.ethercat_slave = 0;
                self.push_log(
                    "warn",
                    LogSource::Connect,
                    format!("扫描 EtherCAT 从站失败: {e}"),
                );
                Err(e)
            }
        }
    }

    pub(in crate::daemon) fn scan_ethercat_slaves_quiet(&mut self) {
        let nic = self.ethercat_nic.trim().to_owned();
        if nic.is_empty() {
            self.scanned_slaves.clear();
            self.ethercat_slave = 0;
            return;
        }
        let prev_slaves = self.scanned_slaves.clone();
        match ethercat::Master::open(&nic) {
            Ok(master) => {
                let list = Self::format_ethercat_slaves(&master.slaves);
                let count = list.len();
                if !master
                    .slaves
                    .iter()
                    .any(|s| s.position == self.ethercat_slave)
                {
                    self.ethercat_slave = master.slaves.first().map_or(0, |s| s.position);
                }
                let changed = list != prev_slaves;
                self.scanned_slaves = list;
                if changed && count > 0 {
                    self.push_log(
                        "info",
                        LogSource::Connect,
                        format!("已在网卡 {nic} 自动扫描到 {count} 台 EtherCAT 从站"),
                    );
                }
            }
            Err(_) => {
                self.scanned_slaves.clear();
                self.ethercat_slave = 0;
            }
        }
    }

    pub(super) fn record_hardware_sample(&mut self) {
        self.record_hardware_samples(1);
    }

    pub(super) fn record_hardware_samples(&mut self, count: u32) {
        self.observe_fault_reset(Instant::now());
        self.sample_window_count = self.sample_window_count.saturating_add(count);
        let dt = self.sample_window_started.elapsed().as_secs_f64();
        if dt >= 0.22 {
            let inst_hz = f64::from(self.sample_window_count) / dt;
            if self.actual_sample_hz <= 0.1 {
                self.actual_sample_hz = inst_hz;
            } else {
                self.actual_sample_hz = self.actual_sample_hz * 0.45 + inst_hz * 0.55;
            }
            self.sample_window_count = 0;
            self.sample_window_started = Instant::now();
        }
    }

    pub(super) fn desired_command_signature(
        &self,
        cur_statusword: u16,
        spec: &MailboxProtocolSpec,
    ) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        let now_s = self.started.elapsed().as_secs_f64();
        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_statusword, now_s);
        let eff_id = self.sysid_id_command(now_s);
        let want_cw = self.desired_controlword();
        let stepped_cw = step_cia402_enable(want_cw, cur_statusword, &spec.enable_sequence);
        let (pp_cw, pp_target) =
            self.preview_pp_command(stepped_cw, cur_statusword, desired_mode, eff_t as f32);
        pp_cw.hash(&mut h);
        desired_mode.hash(&mut h);
        let sig_t = if desired_mode == 1 {
            f64::from(pp_target)
        } else {
            eff_t
        };
        sig_t.to_bits().hash(&mut h);
        eff_v.to_bits().hash(&mut h);
        eff_q.to_bits().hash(&mut h);
        eff_id.to_bits().hash(&mut h);
        if (cur_statusword & 0x0004) != 0
            && (self.waveform_running
                || self.manual_ramp.running
                || self.trajectory.running
                || self.sysid_sweeping()
                || self.excitation_shape != "none")
            && !(desired_mode == 1 && self.pp_setpoint.phase != motion::PpPhase::Idle)
        {
            self.started.elapsed().as_micros().hash(&mut h);
        }
        if let Some(snd) = self.pending_sound_frame {
            for v in snd {
                v.to_bits().hash(&mut h);
            }
        }
        if self.pending_tuning_mask != 0 {
            self.pending_tuning_mask.hash(&mut h);
            for v in self.pending_tuning_values {
                v.to_bits().hash(&mut h);
            }
        }
        h.finish()
    }

    fn command_due(&self, spec: &MailboxProtocolSpec, signature: u64, now: Instant) -> bool {
        let interval = spec.command_refresh_interval();
        if self
            .fault_reset
            .as_ref()
            .is_some_and(|reset| reset.awaiting_echo.is_some())
        {
            return self
                .last_cmd_write_at
                .is_some_and(|t| now.duration_since(t) >= interval);
        }
        if self.pending_tuning_mask != 0 || self.sound_frame_dirty {
            return true;
        }
        if !self.pending_ctrl_pulses.is_empty() || !self.pending_flag_pulses.is_empty() {
            let spacing = Duration::from_millis(28).min(interval);
            return self
                .last_pulse_step_at
                .is_none_or(|t| now.duration_since(t) >= spacing);
        }
        signature != self.last_cmd_signature
            || self
                .last_cmd_write_at
                .is_none_or(|t| now.duration_since(t) >= interval)
    }

    pub(super) fn decode_mailbox_readback(&mut self, buf: &[u8; 256], request_ok: bool) -> bool {
        self.record_host_capabilities(buf);
        let rx_trq_conv = self.rx_torque_converter();
        let mut got_any = false;
        for entry in &self.profile.pdo.rxpdo {
            let Some(off) = entry.effective_mailbox_offset().map(|v| v as usize) else {
                continue;
            };
            let mut value = buf
                .get(off..)
                .filter(|_| request_ok || !(12..100).contains(&off))
                .and_then(|data| entry.decode_from_slice(data))
                .unwrap_or(f64::NAN);
            if entry.key() == "rx_torque_nm" && value.is_finite() {
                value = rx_trq_conv.current_to_torque(value);
            }
            got_any |= value.is_finite();
            update_value(&mut self.rxpdo_actual_values, entry.key(), value);
        }
        got_any
    }

    fn feedback_silence_deadline(&self, spec: &MailboxProtocolSpec) -> Duration {
        const STORAGE_BUSY_DEADLINE: Duration = Duration::from_secs(6);
        if self.mbox_storage_busy {
            return spec.command_deadline().max(STORAGE_BUSY_DEADLINE);
        }
        let active = self.is_drive_enabled()
            || self.feedback_calibrating()
            || self.running_calibration().is_some();
        if active {
            spec.command_deadline()
                .saturating_mul(2)
                .max(Duration::from_millis(250))
        } else {
            Duration::from_micros(u64::from(spec.effective_lease_us()))
                .max(Duration::from_millis(600))
        }
    }

    fn new_feedback(
        &mut self,
        spec: &MailboxProtocolSpec,
        buf: &[u8; 256],
        now: Instant,
    ) -> Result<bool, String> {
        const HOST_STATUS_STORAGE_BUSY: u32 = 5;
        let (previous, at) = self.last_mbox_feedback.ok_or("尚未确认设备会话")?;
        let header_ok = word(buf, 0) == expected_magic(spec)
            && word(buf, 4) == PROTOCOL_VERSION
            && word(buf, 8) == 256
            && valid_feedback(buf);
        let frame_storage_busy = header_ok && word(buf, 104) == HOST_STATUS_STORAGE_BUSY;
        if frame_storage_busy {
            self.mbox_storage_busy = true;
        }
        if !header_ok || word(buf, 100) == previous {
            let deadline = self.feedback_silence_deadline(spec);
            if self.transport != "virtual" && now.saturating_duration_since(at) >= deadline {
                return Err("设备响应超时, 请检查接线或 SWD 速率".into());
            }
            return Ok(false);
        }
        if !owned_by(buf, spec.session_id()) {
            return Err("固件已失去本次控制会话, 请重新连接".into());
        }
        self.last_mbox_feedback = Some((word(buf, 100), now));
        self.mbox_storage_busy = frame_storage_busy;
        if let Some(reset) = self.fault_reset.as_mut()
            && let Some((commit, control)) = reset.awaiting_echo
            && word(buf, 236) & 1 != 0
            && word(buf, 112) == commit
            && word(buf, 116) == spec.session_id()
            && word(buf, 228) == commit
            && word(buf, 248) as u16 == control
        {
            reset.awaiting_echo = None;
            self.fault_reset_sent();
        }
        Ok(true)
    }

    fn read_mailbox_resilient(
        &mut self,
        jl: &Link<'_>,
        mbox_base: u32,
        buf: &mut [u8; 256],
    ) -> Result<(), String> {
        if self.mbox_header_valid && self.transport != "virtual" {
            buf[..12].copy_from_slice(&self.mbox_header);
            for attempt in 0..3 {
                jl.read(mbox_base + 100, &mut buf[100..])?;
                if valid_feedback(buf) {
                    break;
                }
                if attempt < 2 {
                    let wait_until = Instant::now() + Duration::from_micros(80);
                    while Instant::now() < wait_until {
                        std::hint::spin_loop();
                    }
                }
            }
            let need_request = !self.mbox_request_valid
                || self
                    .mbox_request_refreshed_at
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(120));
            if need_request {
                if jl.read(mbox_base + 12, &mut buf[12..100]).is_ok() {
                    self.mbox_request_cache.copy_from_slice(&buf[12..100]);
                    self.mbox_request_valid = true;
                    self.mbox_request_refreshed_at = Some(Instant::now());
                } else if self.mbox_request_valid {
                    buf[12..100].copy_from_slice(&self.mbox_request_cache);
                }
            } else {
                buf[12..100].copy_from_slice(&self.mbox_request_cache);
            }
            return Ok(());
        }
        jl.read(mbox_base, buf)
    }

    pub(super) fn sync_mailbox_after_swd_change(&mut self, link: &Jlink) {
        let Some(mbox_base) = self.profile.mailbox_base_address() else {
            return;
        };
        let Some(spec) = self.cached_mailbox_spec() else {
            return;
        };
        let jl = Link::Direct(link);
        let mut buf = [0u8; 256];
        if self
            .read_mailbox_resilient(&jl, mbox_base, &mut buf)
            .is_err()
        {
            return;
        }
        if !self.apply_swd_change_feedback_inner(
            &spec,
            mbox_base,
            &buf,
            |addr, data| jl.write(addr, data),
            jl.is_hardware(),
        ) && valid_feedback(&buf)
            && word(&buf, 236) & 2 == 0
            && self.can_auto_reclaim_idle()
        {
            let _ = self.claim_mailbox(
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
            );
        }
    }

    pub(super) fn can_auto_reclaim_idle(&self) -> bool {
        !self.is_drive_enabled()
            && !self.feedback_calibrating()
            && self.running_calibration().is_none()
            && self.fault_reset.is_none()
            && !self.gravity_running()
            && self.jog_deadline.is_none()
            && self.rxpdo_values.get("controlword").and_then(as_f64) != Some(15.0)
    }

    #[cfg(test)]
    fn apply_swd_change_feedback(
        &mut self,
        spec: &MailboxProtocolSpec,
        mbox_base: u32,
        buf: &[u8; 256],
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
    ) -> bool {
        self.apply_swd_change_feedback_inner(spec, mbox_base, buf, write, false)
    }

    fn apply_swd_change_feedback_inner(
        &mut self,
        spec: &MailboxProtocolSpec,
        mbox_base: u32,
        buf: &[u8; 256],
        write: impl Fn(u32, &[u8]) -> Result<(), String>,
        odd_pre_commit: bool,
    ) -> bool {
        let Some((previous, _)) = self.last_mbox_feedback else {
            return false;
        };
        let header_ok = word(buf, 0) == expected_magic(spec)
            && word(buf, 4) == PROTOCOL_VERSION
            && word(buf, 8) == 256
            && valid_feedback(buf);
        let pub_seq = word(buf, 100);
        if !header_ok || pub_seq == previous || !owned_by(buf, spec.session_id()) {
            return false;
        }
        let now = Instant::now();
        self.last_mbox_feedback = Some((pub_seq, now));
        self.last_mbox_statusword = word(buf, 124) as u16;
        self.last_mbox_accepted_commit = word(buf, 112);
        self.record_mbox_comm_state(spec, buf);
        let cmd_sig = self.desired_command_signature(self.last_mbox_statusword, spec);
        let awaiting_reset_echo = self
            .fault_reset
            .as_ref()
            .is_some_and(|reset| reset.awaiting_echo.is_some());
        if !awaiting_reset_echo {
            let now_s = self.started.elapsed().as_secs_f64();
            if self
                .write_seqlock_mailbox_command_inner(
                    write,
                    mbox_base,
                    spec,
                    buf,
                    Request::Command,
                    now_s,
                    odd_pre_commit,
                )
                .is_ok()
            {
                self.last_cmd_write_at = Some(Instant::now());
                self.last_cmd_signature = cmd_sig;
                self.mbox_request_valid = false;
            }
        }
        true
    }

    pub(super) fn refresh_mailbox_keepalive_if_due(
        &mut self,
        jl: &Link<'_>,
        now_s: f64,
    ) -> Result<bool, String> {
        let Some(mbox_base) = self.profile.mailbox_base_address() else {
            return Ok(false);
        };
        let Some(spec) = self.cached_mailbox_spec() else {
            return Ok(false);
        };
        if !self.mbox_header_valid || self.keepalive_paused() {
            return Ok(false);
        }
        let interval = spec.command_refresh_interval();
        if self
            .last_cmd_write_at
            .is_some_and(|t| t.elapsed() < interval)
        {
            return Ok(false);
        }
        let mut buf = [0u8; 256];
        buf[..12].copy_from_slice(&self.mbox_header);
        buf[124..126].copy_from_slice(&self.last_mbox_statusword.to_le_bytes());
        let cmd_sig = self.desired_command_signature(self.last_mbox_statusword, &spec);
        self.write_seqlock_mailbox_command_link(
            jl,
            mbox_base,
            &spec,
            &buf,
            Request::Command,
            now_s,
        )?;
        self.last_cmd_write_at = Some(Instant::now());
        self.last_cmd_signature = cmd_sig;
        self.mbox_request_valid = false;
        Ok(true)
    }

    pub(super) fn tick_seqlock_mailbox(&mut self, jl: &Link<'_>, now_s: f64) -> Result<(), String> {
        self.tick_seqlock_mailbox_inner(jl, now_s, true)
    }

    fn log_session_recovery(&mut self, level: &str, message: String) {
        let should_log = self
            .last_session_loss_log_at
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(1500));
        if should_log {
            self.last_session_loss_log_at = Some(Instant::now());
            self.push_log(level, LogSource::Connect, message);
        }
    }

    pub(super) fn record_mbox_comm_state(&mut self, spec: &MailboxProtocolSpec, buf: &[u8; 256]) {
        self.last_mbox_status = Some(word(buf, 104));
        self.last_mbox_source = Some(word(buf, 108));
        self.last_mbox_echo_flags = word(buf, 236) & 0xff;
        self.mbox_owned = owned_by(buf, spec.session_id());
        self.mbox_foreign_owner = (self.last_mbox_echo_flags & 2) != 0 && !self.mbox_owned;
    }

    pub(super) fn phase_resistance_ohm_hint(&self) -> f64 {
        const OHM_PER_MILLIOHM: f64 = 1e-3;
        self.sdo_values
            .get("sdo.1102")
            .and_then(as_f64)
            .filter(|v| v.is_finite() && *v > 0.0)
            .map(|mohm| mohm * OHM_PER_MILLIOHM)
            .unwrap_or(0.0)
    }

    pub(super) fn update_derived_power_channels(&mut self, fw_input_power_w: Option<f64>) -> bool {
        let mut has_in = false;
        let mut has_out = false;
        let mut has_loss = false;
        for entry in &self.profile.pdo.txpdo {
            match entry.key() {
                "input_power_w" => has_in = true,
                "output_power_w" => has_out = true,
                "loss_power_w" => has_loss = true,
                _ => {}
            }
        }
        if !has_in && !has_out && !has_loss {
            return false;
        }
        let statusword = self
            .txpdo_values
            .get("statusword")
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0) as u16;
        let valid_flags = self
            .txpdo_values
            .get("valid_flags")
            .copied()
            .filter(|v| v.is_finite())
            .unwrap_or(0.0) as u8;
        let vel = self
            .txpdo_values
            .get("output_velocity_rad_s")
            .copied()
            .unwrap_or(0.0);
        let load_trq = self.txpdo_values.get("load_torque_nm").copied();
        let em_trq = self.txpdo_values.get("em_torque_nm").copied();
        let id_a = self.txpdo_values.get("id_a").copied().unwrap_or(0.0);
        let iq_a = self.txpdo_values.get("iq_a").copied().unwrap_or(0.0);
        let r_ohm = self.phase_resistance_ohm_hint();
        let (p_in, p_out, p_loss) = compute_power_triplet(
            statusword,
            valid_flags,
            vel,
            load_trq,
            em_trq,
            id_a,
            iq_a,
            r_ohm,
            fw_input_power_w,
        );
        if has_in {
            update_value(&mut self.txpdo_values, "input_power_w", p_in);
        }
        if has_out {
            update_value(&mut self.txpdo_values, "output_power_w", p_out);
        }
        if has_loss {
            update_value(&mut self.txpdo_values, "loss_power_w", p_loss);
        }
        true
    }

    fn decode_tx_feedback(
        &mut self,
        jl: &Link<'_>,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        buf: &mut [u8; 256],
        now_s: f64,
        emit_scope_sample: bool,
    ) {
        let pub_seq = word(buf, 100);
        self.last_mbox_statusword = word(buf, 124) as u16;
        self.last_mbox_accepted_commit = word(buf, 112);
        self.last_mbox_param_seq = word(buf, 184);
        self.record_mbox_comm_state(spec, buf);
        update_value(&mut self.txpdo_values, "valid_flags", f64::from(buf[127]));
        let mut got_any = false;
        for entry in &self.profile.pdo.txpdo {
            if word(buf, 184) != 0 && entry.key() == "completed_calibrations" {
                continue;
            }
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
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
        update_value(
            &mut self.txpdo_values,
            "error_code",
            f64::from(feedback_error(buf)),
        );
        let request_ok = Self::checked_request(buf, |out| jl.read(mbox_base + 12, out));
        if request_ok {
            self.mbox_request_cache.copy_from_slice(&buf[12..100]);
            self.mbox_request_valid = true;
        }
        got_any |= self.decode_mailbox_readback(buf, request_ok);
        if word(buf, 184) == 0 {
            for (i, id) in rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..]
                .iter()
                .enumerate()
            {
                update_value(
                    &mut self.txpdo_values,
                    id,
                    f64::from(word(buf, 192 + i * 4)),
                );
            }
            let angle = f32::from_bits(word(buf, 212));
            if angle.is_finite() {
                update_value(
                    &mut self.txpdo_values,
                    "electrical_angle_rad",
                    f64::from(angle),
                );
            }
        } else if (self.last_mbox_statusword & 0x0008) == 0 {
            for id in &rt_shared::drive_error::FAULT_WORD_SIGNAL_IDS[1..] {
                if self.txpdo_values.contains_key(*id) {
                    update_value(&mut self.txpdo_values, id, 0.0);
                }
            }
        }
        let fw_power = decode_echo_input_power_w(buf);
        got_any |= self.update_derived_power_channels(fw_power);
        if got_any {
            self.observe_motion_feedback(Instant::now(), Some(pub_seq));
            if emit_scope_sample {
                self.record_hardware_sample();
                self.queue_scope_sample(now_s);
            }
        }
        self.observe_pp_feedback(
            self.last_mbox_statusword,
            Some(buf[126] as i8),
            Some(u16::from_le_bytes([buf[248], buf[249]])),
            Instant::now(),
        );
        self.revoke_faulted_enable(self.last_mbox_statusword);
    }

    fn revoke_active_session_on_timeout(&mut self) {
        self.reset_motion_commands();
        self.workflow_states.clear();
        self.workflow_active_variant.clear();
        self.workflow_scatter.clear();
        self.archive.cancel();
        self.finish_fault_reset(Err("控制会话已超时, 已撤销复位并保持在线".into()));
    }

    fn recover_mailbox_error(
        &mut self,
        jl: &Link<'_>,
        mbox_base: u32,
        spec: &MailboxProtocolSpec,
        buf: &mut [u8; 256],
        now_s: f64,
        emit_scope_sample: bool,
        err: String,
    ) -> Result<bool, String> {
        let was_active_before = !self.can_auto_reclaim_idle();
        let last_cmd_write_before = self.last_cmd_write_at;
        let header_ok = word(buf, 0) == expected_magic(spec)
            && word(buf, 4) == PROTOCOL_VERSION
            && word(buf, 8) == 256
            && valid_feedback(buf);
        if header_ok {
            self.decode_tx_feedback(jl, mbox_base, spec, buf, now_s, emit_scope_sample);
        }
        let foreign_owner =
            header_ok && (word(buf, 236) & 2) != 0 && !owned_by(buf, spec.session_id());
        if foreign_owner {
            if was_active_before || !self.can_auto_reclaim_idle() {
                self.revoke_active_session_on_timeout();
            }
            self.log_session_recovery(
                "error",
                "设备已被其他控制会话占用, 已撤销本地使能并保持在线监测".into(),
            );
            self.last_mbox_feedback = Some((word(buf, 100), Instant::now()));
            self.mbox_recovery_since = None;
            self.mbox_reclaim_needed = false;
            self.revision += 1;
            return Ok(false);
        }

        let lost_owner = header_ok && (word(buf, 236) & 2) == 0;
        let was_active = was_active_before || !self.can_auto_reclaim_idle();
        if was_active {
            self.revoke_active_session_on_timeout();
        }
        if lost_owner {
            let status_code = word(buf, 104);
            if status_code == 4 {
                self.comm_timeout_count = self.comm_timeout_count.saturating_add(1);
                self.last_comm_fault_status = Some(4);
            } else if status_code == 3 {
                self.comm_invalid_count = self.comm_invalid_count.saturating_add(1);
                self.last_comm_fault_status = Some(3);
            } else {
                self.last_comm_fault_status = Some(status_code);
            }
            let reason = match status_code {
                4 => "指令超时",
                3 => "指令无效",
                0 => "会话复位",
                _ => "会话失效",
            };
            let accepted = word(buf, 112);
            let age_text = last_cmd_write_before
                .or(self.last_cmd_write_at)
                .map(|t| format!("{} ms", t.elapsed().as_millis()))
                .unwrap_or_else(|| "-".into());
            let (level, msg) = if was_active {
                (
                    "error",
                    format!(
                        "指令超时或无效 ({reason}, commit {}/{accepted}, 间隔 {age_text}), 已撤销使能并保持连接自动重握",
                        self.mbox_commit
                    ),
                )
            } else {
                (
                    "warn",
                    format!(
                        "空闲会话已过期 ({reason}, commit {}/{accepted}, 间隔 {age_text}), 正在自动重新握手",
                        self.mbox_commit
                    ),
                )
            };
            self.log_session_recovery(level, msg);
        } else {
            self.comm_timeout_count = self.comm_timeout_count.saturating_add(1);
            self.last_comm_fault_status = Some(4);
            self.mbox_owned = false;
            self.log_session_recovery(
                "error",
                "设备反馈响应超时, 已保持连接并尝试自动恢复通信".into(),
            );
            if let Some((prev, _)) = self.last_mbox_feedback {
                self.last_mbox_feedback = Some((prev, Instant::now()));
            }
        }

        if lost_owner
            && !self.keepalive_paused()
            && self
                .claim_mailbox(
                    |addr, out| jl.read(addr, out),
                    |addr, data| jl.write(addr, data),
                )
                .is_ok()
        {
            self.comm_reclaim_count = self.comm_reclaim_count.saturating_add(1);
            self.last_cmd_write_at = Some(Instant::now());
            self.mbox_reclaim_needed = false;
            self.mbox_recovery_since = None;
            self.revision += 1;
            if self.read_mailbox_resilient(jl, mbox_base, buf).is_ok() {
                return Ok(self
                    .new_feedback(spec, buf, Instant::now())
                    .unwrap_or(false));
            }
            return Ok(false);
        }

        self.mbox_reclaim_needed = true;
        let started = *self.mbox_recovery_since.get_or_insert_with(Instant::now);
        self.revision += 1;
        if started.elapsed() >= Duration::from_secs(8) {
            return Err(err);
        }
        Ok(false)
    }

    pub(super) fn tick_seqlock_mailbox_inner(
        &mut self,
        jl: &Link<'_>,
        now_s: f64,
        emit_scope_sample: bool,
    ) -> Result<(), String> {
        let Some(mbox_base) = self.profile.mailbox_base_address() else {
            return Ok(());
        };
        let Some(spec) = self.cached_mailbox_spec() else {
            return Ok(());
        };
        let mut buf = [0u8; 256];
        self.read_mailbox_resilient(jl, mbox_base, &mut buf)?;
        let fresh = match self.new_feedback(&spec, &buf, Instant::now()) {
            Ok(fresh) => {
                if fresh {
                    self.mbox_recovery_since = None;
                    self.mbox_reclaim_needed = false;
                }
                fresh
            }
            Err(err) => self.recover_mailbox_error(
                jl,
                mbox_base,
                &spec,
                &mut buf,
                now_s,
                emit_scope_sample,
                err,
            )?,
        };
        if self.mbox_reclaim_needed {
            return Ok(());
        }
        if fresh {
            self.decode_tx_feedback(jl, mbox_base, &spec, &mut buf, now_s, emit_scope_sample);
        }

        let statusword = self.last_mbox_statusword;
        if !fresh && self.mbox_header_valid {
            buf[..12].copy_from_slice(&self.mbox_header);
            buf[124..126].copy_from_slice(&statusword.to_le_bytes());
        }
        self.step_midi();

        let audio_streaming = self.audio.is_active() || self.audio.mic_active;
        let cmd_sig = self.desired_command_signature(statusword, &spec);
        let refresh_interval = spec.command_refresh_interval();
        let audio_keepalive_due = audio_streaming
            && self
                .last_cmd_write_at
                .is_none_or(|t| t.elapsed() >= refresh_interval.min(Duration::from_millis(15)));
        let unacked_retry = fresh
            && self.mbox_commit >= 2
            && self.last_mbox_accepted_commit != self.mbox_commit
            && self
                .last_cmd_write_at
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(12));
        if !self.keepalive_paused()
            && (self.command_due(&spec, cmd_sig, Instant::now())
                || audio_keepalive_due
                || unacked_retry)
        {
            self.write_seqlock_mailbox_command_link(
                jl,
                mbox_base,
                &spec,
                &buf,
                Request::Command,
                now_s,
            )?;
            self.last_cmd_write_at = Some(Instant::now());
            self.last_cmd_signature = cmd_sig;
            self.mbox_request_valid = false;
        }

        let audio_started = Instant::now();
        {
            let pcm_addr = self.pcm_stream_addr();
            let drive_en = self.is_drive_enabled();
            let sys_vol = self.system_volume.gain();
            let amp_a = self.midi.amplitude_a * self.midi.volume * sys_vol;
            let axis_mode = self.midi.axis_mode;
            let loop_en = self.midi.loop_enabled;
            let curr_lim = self.midi_current_limit_a();
            let mut audio_state = std::mem::take(&mut self.audio);
            let mut keepalive_cb = || -> Result<(), String> {
                if self
                    .last_cmd_write_at
                    .is_none_or(|t| t.elapsed() >= refresh_interval.min(Duration::from_millis(15)))
                {
                    self.write_seqlock_mailbox_command_link(
                        jl,
                        mbox_base,
                        &spec,
                        &buf,
                        Request::Command,
                        now_s,
                    )?;
                    self.last_cmd_write_at = Some(Instant::now());
                    self.last_cmd_signature = cmd_sig;
                    self.mbox_request_valid = false;
                }
                Ok(())
            };
            let audio_res = audio_state.tick_jlink_with_keepalive(
                pcm_addr,
                drive_en,
                amp_a,
                axis_mode,
                loop_en,
                curr_lim,
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
                &mut keepalive_cb,
            );
            self.audio = audio_state;
            match audio_res {
                Ok(true) => {
                    if let Some(err) = self.audio.last_error.clone() {
                        self.push_log("warn", LogSource::Sound, err);
                    }
                    self.revision += 1;
                }
                Ok(false) => {}
                Err(e) => {
                    self.audio.stop();
                    self.audio.last_error = Some(format!("音频推流通信失败: {e}"));
                    self.push_log("warn", LogSource::Sound, format!("音频推流通信失败: {e}"));
                    self.revision += 1;
                }
            }
        }
        let audio_heavy_tick =
            audio_streaming && audio_started.elapsed() >= Duration::from_millis(4);

        if !self.keepalive_paused()
            && self
                .last_cmd_write_at
                .is_some_and(|t| t.elapsed() >= refresh_interval)
        {
            self.write_seqlock_mailbox_command(
                |addr, data| jl.write(addr, data),
                mbox_base,
                &spec,
                &buf,
                Request::Command,
                now_s,
            )?;
            self.last_cmd_write_at = Some(Instant::now());
            self.last_cmd_signature = cmd_sig;
            self.mbox_request_valid = false;
        }

        let mut ran_aux_io = false;
        if (self.sdo.running() || self.sdo.has_pending_probe())
            && let Some(base) = sdo::address(&self.profile)
        {
            let prev_gen = self.sdo.generation;
            self.sdo.tick(
                base,
                spec.session_id(),
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
            );
            if self.sdo.generation != prev_gen {
                self.sync_tuning_pdo_from_sdo();
            }
            ran_aux_io = true;
        } else if !audio_heavy_tick
            && self.last_diag_poll_at.is_none_or(|t| {
                let interval = if self.fault_reset.is_some() {
                    Duration::from_millis(40)
                } else if audio_streaming {
                    Duration::from_millis(500)
                } else {
                    Duration::from_millis(250)
                };
                t.elapsed() >= interval
            })
        {
            self.diagnostics.poll_via_raw(
                &self.profile,
                |addr, out| jl.read(addr, out),
                |addr, data| jl.write(addr, data),
            );
            self.last_diag_poll_at = Some(Instant::now());
            ran_aux_io = true;
        }

        if ran_aux_io
            && self
                .last_cmd_write_at
                .is_some_and(|t| t.elapsed() >= refresh_interval)
        {
            self.write_seqlock_mailbox_command(
                |addr, data| jl.write(addr, data),
                mbox_base,
                &spec,
                &buf,
                Request::Command,
                now_s,
            )?;
            self.last_cmd_write_at = Some(Instant::now());
            self.last_cmd_signature = cmd_sig;
            self.mbox_request_valid = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feedback(publication: u32, commit: u32, session: u32) -> [u8; 256] {
        let mut b = [0; 256];
        for (offset, value) in [
            (0, 0x4A4C_4E4B),
            (4, 1),
            (8, 256),
            (12, 0xf001_48b2),
            (100, publication),
            (112, commit),
            (116, session),
            (224, 0x3144_4D43),
            (228, commit),
            (232, session),
            (236, if session != 0 { 3 } else { 0 }),
        ] {
            b[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        let crc = RtlinkDaemonState::seqlock_crc(&[&b[104..120], &b[124..]]);
        b[120..124].copy_from_slice(&crc.to_le_bytes());
        b
    }

    #[test]
    fn programming_releases_a_disabled_session_when_parameter_io_fails() {
        use std::cell::{Cell, RefCell};
        let profile = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
        let mut state = RtlinkDaemonState::initialize(Some(&profile), None);
        let base = state.profile.mailbox_base_address().unwrap();
        let params = sdo::address(&state.profile).unwrap();
        let owner = state
            .profile
            .connection
            .mailbox
            .as_ref()
            .unwrap()
            .session_id();
        state.pending_ctrl_pulses.push_back(15);
        state.pending_flag_pulses.push_back(128);
        state.rxpdo_values.insert("controlword".into(), json!(15));
        let commit = Cell::new(0);
        let sent = RefCell::new(Vec::new());
        let request = RefCell::new([0u8; 256]);
        let result = state.install_flash_parameters(
            42,
            |addr, out| {
                if addr == params {
                    for (chunk, v) in
                        out.as_chunks_mut::<4>()
                            .0
                            .iter_mut()
                            .zip([0x3152_4150u32, 1, 42, 512, 0])
                    {
                        chunk.copy_from_slice(&v.to_le_bytes());
                    }
                    return Ok(());
                }
                let id = if commit.get() == 0 { 0 } else { owner };
                let reply = feedback(2 + commit.get(), commit.get(), id);
                let offset = (addr - base) as usize;
                out.copy_from_slice(&reply[offset..offset + out.len()]);
                Ok(())
            },
            |addr, bytes| {
                if addr == params + 20 {
                    return Err("模拟参数通信中断".into());
                }
                let offset = (addr - base) as usize;
                let mut buf = request.borrow_mut();
                buf[offset..offset + bytes.len()].copy_from_slice(bytes);
                if offset == 12 {
                    assert_eq!(word(&buf, 32) & 0xff00_ffff, 0);
                    assert_eq!(buf[40..100], [0; 60]);
                    sent.borrow_mut().push(word(&buf, 24));
                    commit.set(word(&buf, 12));
                }
                Ok(())
            },
            &|_| {},
        );
        assert_eq!(result.unwrap_err(), "模拟参数通信中断");
        assert_eq!(sent.borrow().first(), Some(&1));
        assert_eq!(sent.borrow().last(), Some(&0));
        assert!(!state.connected && state.last_mbox_feedback.is_none());
        assert!(state.pending_ctrl_pulses.is_empty() && state.pending_flag_pulses.is_empty());
    }

    #[test]
    fn reconnect_uses_accepted_commit_and_requires_its_own_disabled_echo() {
        use std::cell::{Cell, RefCell};
        let profile = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
        let mut s = RtlinkDaemonState::initialize(Some(&profile), None);
        let spec = s.profile.connection.mailbox.clone().unwrap();
        let base = s.profile.mailbox_base_address().unwrap();
        let params = sdo::address(&s.profile).unwrap();
        for (accepted, next, confirm) in [
            (0, 2, false),
            (0, 2, true),
            (42, 44, true),
            (0xffff_fffe, 2, true),
        ] {
            s.mbox_commit = 0xf001_48b2;
            s.rxpdo_values.insert("controlword".into(), json!(15));
            s.rxpdo_values.insert("target".into(), json!(0.441));
            s.pending_ctrl_pulses.push_back(15);
            s.pending_flag_pulses.push_back(128);
            s.pending_sound_frame = Some([1.0; 5]);
            let request = RefCell::new([0; 256]);
            let polls = Cell::new(0);
            let result = s.begin_jlink_session(
                |addr, out| {
                    if addr == base {
                        out.copy_from_slice(&feedback(2, accepted, 0)[..12]);
                    } else if addr == params {
                        for (chunk, w) in out.as_chunks_mut::<4>().0.iter_mut().zip([
                            0x3152_4150u32,
                            1,
                            2,
                            512,
                            0,
                        ]) {
                            chunk.copy_from_slice(&w.to_le_bytes());
                        }
                    } else {
                        assert_eq!(addr, base + 100);
                        let poll = polls.get();
                        polls.set(poll + 1);
                        let mut b = match poll {
                            0 | 1 => feedback(2, accepted, 0),
                            2 => feedback(4, accepted, 0),
                            3 => feedback(6, next, if confirm { spec.session_id() } else { 0 }),
                            _ => panic!("unexpected poll"),
                        };
                        if poll == 0 {
                            b[115] ^= 0xf0;
                        }
                        out.copy_from_slice(&b[100..]);
                    }
                    Ok(())
                },
                |addr, data| {
                    assert_eq!(polls.get(), 2);
                    let offset = (addr - base) as usize;
                    let mut b = request.borrow_mut();
                    b[offset..offset + data.len()].copy_from_slice(data);
                    if offset == 12 {
                        assert_eq!(word(&b, 12), next);
                        assert_eq!(word(&b, 24), 1);
                        assert_eq!(word(&b, 32) & 0xff00_ffff, 0);
                        assert_eq!(b[40..100], [0; 60]);
                        assert!(RtlinkDaemonState::checked_request(&mut b, |_| panic!()));
                    }
                    Ok(())
                },
            );
            assert_eq!(result.is_ok(), confirm, "{result:?}");
            assert_eq!(s.connected, confirm);
            assert_eq!(s.rxpdo_values["controlword"], 6);
            assert_eq!(s.rxpdo_values["mode"], -124);
            assert_eq!(s.rxpdo_values["target"], 100.0);
            assert!(s.pending_ctrl_pulses.is_empty() && s.pending_flag_pulses.is_empty());
            assert!(s.pending_sound_frame.is_none());
            assert_eq!(polls.get(), 4);
            s.end_link();
        }
    }

    #[test]
    fn one_clear_command_transmits_a_complete_reset_and_keeps_feedback_authoritative() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.txpdo_values.insert("fault_bits".into(), 2147483648.);
        s.txpdo_values.insert("statusword".into(), 8.);
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("target".into(), json!(0.397));
        s.pending_flag_pulses.push_back(1);
        let (tx, rx) = std::sync::mpsc::channel();
        s.begin_fault_reset(Some(tx)).unwrap();
        assert!(s.begin_fault_reset(None).is_err());
        assert!(s.pending_flag_pulses.is_empty());
        assert_eq!(s.txpdo_values["fault_bits"], 2147483648.);
        assert_eq!(s.rxpdo_values["target"], 0.0);
        assert_eq!(s.rxpdo_values["controlword"], 6);
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        let frame = feedback(2, 4, spec.session_id());
        let buf = std::cell::RefCell::new([0u8; 100]);
        s.last_mbox_feedback = Some((2, Instant::now()));
        assert!(
            s.write_seqlock_mailbox_command(
                |off, _| {
                    if off == 12 {
                        Err("failed commit".into())
                    } else {
                        Ok(())
                    }
                },
                0,
                &spec,
                &frame,
                Request::Command,
                0.
            )
            .is_err()
        );
        assert_eq!(s.pending_ctrl_pulses, [6, 128, 6]);
        for (i, word) in [6u16, 128, 6].into_iter().enumerate() {
            s.write_seqlock_mailbox_command(
                |off, data| {
                    buf.borrow_mut()[off as usize..off as usize + data.len()].copy_from_slice(data);
                    Ok(())
                },
                0,
                &spec,
                &frame,
                Request::Command,
                0.,
            )
            .unwrap();
            let publication = 4 + i as u32 * 4;
            let now = Instant::now();
            let stale = feedback(
                publication,
                s.mbox_commit.wrapping_sub(2),
                spec.session_id(),
            );
            assert!(s.new_feedback(&spec, &stale, now).unwrap());
            assert!(!s.command_due(&spec, 1, now + Duration::from_millis(50)));
            let mut ack = feedback(publication + 2, s.mbox_commit, spec.session_id());
            ack[248..250].copy_from_slice(&word.to_le_bytes());
            let checksum = RtlinkDaemonState::seqlock_crc(&[&ack[104..120], &ack[124..]]);
            ack[120..124].copy_from_slice(&checksum.to_le_bytes());
            assert!(s.new_feedback(&spec, &ack, now).unwrap());
            assert_eq!(s.fault_reset.as_ref().unwrap().awaiting_echo, None);
            assert_eq!(buf.borrow()[32..34], word.to_le_bytes());
            assert_eq!(&buf.borrow()[40..], &[0; 60]);
            assert!(rx.try_recv().is_err());
        }
        let t = Instant::now();
        s.txpdo_values.insert("statusword".into(), 33.);
        s.txpdo_values.insert("fault_bits".into(), 0.);
        s.observe_fault_reset(t);
        assert!(rx.try_recv().is_err());
        s.observe_fault_reset(t + Duration::from_millis(45));
        assert_eq!(rx.try_recv().unwrap(), Ok(()));
        assert!(s.fault_reset.is_none());
    }

    #[test]
    fn unified_error_reads_the_16_bit_error_code_field() {
        let mut buf = [0; 256];
        buf[188..190].copy_from_slice(&2u16.to_le_bytes());
        assert_eq!(feedback_error(&buf), 0);
        buf[190..192].copy_from_slice(&0x060eu16.to_le_bytes());
        assert_eq!(feedback_error(&buf), 0x060e);
    }

    #[test]
    fn stale_corrupt_or_foreign_feedback_never_renews_the_session() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        let start = Instant::now();
        s.last_mbox_feedback = Some((2, start));
        let now = start + Duration::from_millis(1);
        let live = feedback(4, 2, spec.session_id());
        let mut bad = live;
        bad[112] ^= 0x40;
        for b in [
            bad,
            feedback(2, 2, spec.session_id()),
            feedback(5, 2, spec.session_id()),
        ] {
            assert!(!s.new_feedback(&spec, &b, now).unwrap());
        }
        assert!(s.new_feedback(&spec, &feedback(4, 2, 0), now).is_err());
        assert_eq!(s.last_mbox_feedback, Some((2, start)));
        let idle_deadline = s.feedback_silence_deadline(&spec);
        assert!(idle_deadline >= Duration::from_millis(600));
        assert!(
            !s.new_feedback(&spec, &bad, start + spec.command_deadline())
                .unwrap()
        );
        assert!(s.new_feedback(&spec, &bad, start + idle_deadline).is_err());

        s.connected = true;
        s.txpdo_values.insert("statusword".into(), 0x27 as f64);
        let active_deadline = s.feedback_silence_deadline(&spec);
        assert_eq!(active_deadline, Duration::from_millis(250));
        assert!(
            s.new_feedback(&spec, &bad, start + active_deadline)
                .is_err()
        );
        s.connected = false;

        let mut busy = feedback(2, 2, spec.session_id());
        busy[104..108].copy_from_slice(&5u32.to_le_bytes());
        let crc = RtlinkDaemonState::seqlock_crc(&[&busy[104..120], &busy[124..]]);
        busy[120..124].copy_from_slice(&crc.to_le_bytes());
        let resumed = start + Duration::from_secs(2);
        assert!(!s.new_feedback(&spec, &busy, resumed).unwrap());
        assert!(
            !s.new_feedback(&spec, &feedback(3, 2, spec.session_id()), resumed)
                .unwrap()
        );
        assert!(
            s.new_feedback(&spec, &busy, start + Duration::from_secs(6))
                .is_err()
        );
        assert!(s.new_feedback(&spec, &live, resumed).unwrap());
        assert_eq!(s.last_mbox_feedback, Some((4, resumed)));
        assert!(!s.mbox_storage_busy);
        assert!(
            s.new_feedback(
                &spec,
                &feedback(6, 2, spec.session_id()),
                resumed + Duration::from_millis(120)
            )
            .unwrap()
        );
        assert!(
            s.new_feedback(
                &spec,
                &bad,
                resumed + Duration::from_millis(120) + idle_deadline
            )
            .is_err()
        );
    }

    #[test]
    fn hold_sends_unwrapped_position_and_zero_feedforward_in_the_same_request() {
        use std::cell::RefCell;
        let spec: MailboxProtocolSpec = serde_json::from_value(json!({
            "targetRouting":[{"modes":[1,8,-128],"offset":40}], "enableSequence":[6,7,15]
        }))
        .unwrap();
        for mode in [1, 8, -128] {
            let mut s = RtlinkDaemonState::initialize(None, None);
            s.connected = true;
            s.rxpdo_values.insert("mode".into(), json!(mode));
            s.rxpdo_values.insert("controlword".into(), json!(15));
            s.rxpdo_values.insert("target".into(), json!(1.));
            s.rxpdo_values.insert("velocity_ff".into(), json!(2.));
            s.rxpdo_values.insert("torque_ff".into(), json!(3.));
            s.txpdo_values.insert("statusword".into(), 39.);
            s.txpdo_values.insert("valid_flags".into(), 239.);
            s.txpdo_values
                .insert("output_position_rad".into(), -260.098);
            s.observe_motion_feedback(Instant::now(), None);
            s.reset_target(&json!({"expectedMode":mode})).unwrap();
            let mut snapshot = feedback(2, 2, spec.session_id());
            snapshot[124..126].copy_from_slice(&39u16.to_le_bytes());
            snapshot[126] = mode as u8;
            snapshot[248..250].copy_from_slice(&15u16.to_le_bytes());
            for frame in 0..3 {
                if mode == 1 && frame == 2 {
                    s.observe_pp_feedback(0x1027, Some(1), Some(0x3f), Instant::now());
                    snapshot[124..126].copy_from_slice(&0x1027u16.to_le_bytes());
                    snapshot[248..250].copy_from_slice(&0x3fu16.to_le_bytes());
                }
                let packet = RefCell::new([0u8; 100]);
                s.write_seqlock_mailbox_command(
                    |offset, data| {
                        let start = offset as usize;
                        packet.borrow_mut()[start..start + data.len()].copy_from_slice(data);
                        Ok(())
                    },
                    0,
                    &spec,
                    &snapshot,
                    Request::Command,
                    0.,
                )
                .unwrap();
                let bytes = packet.into_inner();
                let control: u16 = if mode == 1 && frame < 2 { 0x3f } else { 15 };
                assert_eq!(bytes[32..34], control.to_le_bytes());
                assert_eq!(bytes[34] as i8, mode);
                assert_eq!(bytes[40..44], (-260.098_f32).to_le_bytes());
                assert_eq!(bytes[44..52], [0; 8]);
            }
        }
    }

    fn request_with_position(commit: u32) -> [u8; 256] {
        let mut buf = [0u8; 256];
        buf[12..16].copy_from_slice(&commit.to_le_bytes());
        buf[40..44].copy_from_slice(&1.8196244_f32.to_le_bytes());
        let crc = RtlinkDaemonState::seqlock_crc(&[&buf[12..28], &buf[32..100]]);
        buf[28..32].copy_from_slice(&crc.to_le_bytes());
        buf
    }

    #[test]
    fn request_crc_retries_corruption_but_never_splices_other_commits() {
        let good = request_with_position(22);
        let mut buf = good;
        assert!(RtlinkDaemonState::checked_request(&mut buf, |_| panic!(
            "unneeded read"
        )));
        buf[43] ^= 0x20;
        assert!(RtlinkDaemonState::checked_request(&mut buf, |out| {
            out.copy_from_slice(&good[12..100]);
            Ok(())
        }));
        assert_eq!(buf, good);
        buf[43] ^= 0x20;
        let bad = buf;
        for retry in [request_with_position(24), bad] {
            assert!(!RtlinkDaemonState::checked_request(&mut buf, |out| {
                out.copy_from_slice(&retry[12..100]);
                Ok(())
            }));
            assert_eq!(buf, bad);
        }
        assert!(!RtlinkDaemonState::checked_request(&mut buf, |_| Err(
            "offline".into()
        )));
    }

    #[test]
    fn missing_position_readback_keeps_feedback_echo_and_channel_layout() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        state.rxpdo_actual_values.clear();
        state.profile.pdo.rxpdo = serde_json::from_value(json!([
            {"name":"rx_output_position_rad","type":"f32","binding":{"mailboxOffset":40}},
            {"name":"rx_controlword","type":"u16","binding":{"mailboxOffset":248}}
        ]))
        .unwrap();
        let mut buf = request_with_position(22);
        buf[248..250].copy_from_slice(&6_u16.to_le_bytes());
        state.decode_mailbox_readback(&buf, true);
        assert!(state.rxpdo_actual_values["rx_output_position_rad"] > 1.8);
        state.decode_mailbox_readback(&buf, false);
        assert!(state.rxpdo_actual_values["rx_output_position_rad"].is_nan());
        assert!(json!(state.rxpdo_actual_values)["rx_output_position_rad"].is_null());
        assert_eq!(state.rxpdo_actual_values["rx_controlword"], 6.);
        assert_eq!(state.rxpdo_actual_values.len(), 2);
    }

    #[test]
    fn fresh_drive_fault_cancels_motion_without_rearming_or_clearing_faults() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("target".into(), json!(0.397));
        s.rxpdo_values.insert("velocity_ff".into(), json!(0.2));
        s.rxpdo_values.insert("torque_ff".into(), json!(0.4));
        s.txpdo_values.insert("fault_bits".into(), 2147483648.0);
        s.waveform_running = true;
        s.excitation_shape = "sine".into();
        s.pending_sound_frame = Some([1.0; 5]);
        s.revoke_faulted_enable(0x27);
        assert_eq!(s.rxpdo_values["controlword"], 15);
        assert_eq!(s.rxpdo_values["target"], 0.397);
        s.revoke_faulted_enable(0x08);
        let revision = s.revision;
        assert!(s.pending_ctrl_pulses.is_empty());
        assert_eq!(s.txpdo_values["fault_bits"], 2147483648.0);
        assert!(s.connected && !s.waveform_running && s.pending_sound_frame.is_none());
        assert_eq!(s.excitation_shape, "none");
        s.pending_ctrl_pulses.extend([128, 128, 6]);
        s.revoke_faulted_enable(0x08);
        s.revoke_faulted_enable(0x21);
        assert_eq!(s.revision, revision);
        assert_eq!(s.pending_ctrl_pulses, [128, 128, 6]);
        assert_eq!(s.rxpdo_values["controlword"], 6);
        for key in ["target", "velocity_ff", "torque_ff"] {
            assert_eq!(s.rxpdo_values[key], 0.0);
        }
    }

    #[test]
    fn command_refresh_respects_both_deadlines_and_legacy_profiles() {
        for (fields, expected) in [
            (json!({"leaseUs": 500_000}), Duration::from_millis(100) / 6),
            (
                json!({"leaseUs": 500_000, "commandTimeoutUs": 100_000}),
                Duration::from_millis(100) / 6,
            ),
            (
                json!({"leaseUs": 500_000, "commandTimeoutUs": 30_000}),
                Duration::from_millis(5),
            ),
            (
                json!({"leaseUs": 60_000, "commandTimeoutUs": 100_000}),
                Duration::from_millis(10),
            ),
            (
                json!({"leaseUs": 60_000, "commandTimeoutUs": 0}),
                Duration::from_millis(10),
            ),
            (
                json!({"leaseUs": 500_000, "commandTimeoutUs": 0}),
                Duration::from_millis(25),
            ),
            (json!({"leaseUs": 10_000}), Duration::from_millis(4)),
        ] {
            let spec: MailboxProtocolSpec = serde_json::from_value(fields).unwrap();
            assert_eq!(spec.command_refresh_interval(), expected);
        }
    }

    #[test]
    fn unchanged_commands_refresh_under_jitter_without_skipping_pulse_spacing() {
        let mut state = RtlinkDaemonState::new(None, None);
        let spec = MailboxProtocolSpec {
            command_timeout_us: Some(100_000),
            ..Default::default()
        };
        let start = Instant::now();
        let signature = state.last_cmd_signature;
        state.last_cmd_write_at = Some(start);
        assert!(state.command_due(&spec, signature ^ 1, start));
        assert!(!state.command_due(&spec, signature, start + Duration::from_millis(16)));
        assert!(state.command_due(&spec, signature, start + Duration::from_millis(17)));
        for poll in 1..=120 {
            let now = start + Duration::from_micros(10_738 * poll);
            assert!(
                now.duration_since(state.last_cmd_write_at.unwrap()) < Duration::from_millis(30)
            );
            if state.command_due(&spec, signature, now) {
                state.last_cmd_write_at = Some(now);
            }
        }
        state.pending_flag_pulses.push_back(1);
        state.last_pulse_step_at = Some(start);
        state.last_cmd_write_at = None;
        assert!(!state.command_due(&spec, signature ^ 1, start + Duration::from_millis(16)));
        assert!(state.command_due(&spec, signature, start + Duration::from_millis(17)));
    }

    #[test]
    fn fault_reset_resends_awaited_echo_keepalive_without_popping_queue() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.txpdo_values.insert("fault_bits".into(), 8.0);
        s.txpdo_values.insert("statusword".into(), 8.0);
        s.begin_fault_reset(None).unwrap();
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        let frame = feedback(2, 4, spec.session_id());
        let buf = std::cell::RefCell::new([0u8; 100]);
        let start = Instant::now();
        s.write_seqlock_mailbox_command(
            |off, data| {
                buf.borrow_mut()[off as usize..off as usize + data.len()].copy_from_slice(data);
                Ok(())
            },
            0,
            &spec,
            &frame,
            Request::Command,
            0.0,
        )
        .unwrap();
        s.last_cmd_write_at = Some(start);
        let first_commit = s.mbox_commit;
        assert_eq!(s.pending_ctrl_pulses, [128, 6]);
        assert_eq!(
            s.fault_reset.as_ref().unwrap().awaiting_echo,
            Some((first_commit, 6))
        );
        assert!(!s.command_due(&spec, 1, start + Duration::from_millis(10)));
        assert!(s.command_due(&spec, 1, start + spec.command_refresh_interval()));

        s.write_seqlock_mailbox_command(
            |off, data| {
                buf.borrow_mut()[off as usize..off as usize + data.len()].copy_from_slice(data);
                Ok(())
            },
            0,
            &spec,
            &frame,
            Request::Command,
            0.02,
        )
        .unwrap();
        assert_eq!(s.pending_ctrl_pulses, [128, 6]);
        assert_eq!(u16::from_le_bytes([buf.borrow()[32], buf.borrow()[33]]), 6);
        assert_eq!(s.mbox_commit, first_commit.wrapping_add(2));
        assert_eq!(
            s.fault_reset.as_ref().unwrap().awaiting_echo,
            Some((s.mbox_commit, 6))
        );
    }

    #[test]
    fn seqlock_mailbox_latches_active_sound_frame_and_clears_after_stop_pulse() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.midi.playing = true;
        let frame = [9.0_f32, 14_000_018.0, 440.0, 0.5, 80_000.0];
        s.pending_sound_frame = Some(frame);
        s.sound_frame_dirty = true;
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        let snap = feedback(2, 4, spec.session_id());
        let written = std::cell::RefCell::new([0u8; 100]);
        let write = |addr: u32, data: &[u8]| {
            let off = addr as usize;
            written.borrow_mut()[off..off + data.len()].copy_from_slice(data);
            Ok(())
        };

        let sig_before = s.desired_command_signature(0x27, &spec);
        s.write_seqlock_mailbox_command(write, 0, &spec, &snap, Request::Command, 0.0)
            .unwrap();
        assert_eq!(s.pending_sound_frame, Some(frame));
        assert!(!s.sound_frame_dirty);
        assert_eq!(s.desired_command_signature(0x27, &spec), sig_before);
        for (i, expected) in frame.iter().enumerate() {
            let off = 80 + i * 4;
            let got = f32::from_le_bytes(written.borrow()[off..off + 4].try_into().unwrap());
            assert_eq!(got, *expected);
        }

        s.midi.pause();
        let stop_frame = s.midi.step_mailbox_sound(0.004, 5.0).unwrap();
        s.pending_sound_frame = Some(stop_frame);
        s.sound_frame_dirty = true;
        s.write_seqlock_mailbox_command(write, 0, &spec, &snap, Request::Command, 0.01)
            .unwrap();
        assert!(s.pending_sound_frame.is_none());
        assert!(!s.sound_frame_dirty);
    }

    #[test]
    fn seqlock_mailbox_retains_live_keyboard_sound_frame_while_track_stopped() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.midi.playing = false;
        s.midi.live_note_on(69, 100);
        assert!(s.midi.is_live_active());
        let settings_frame = s.midi.step_live_mailbox_sound(0.004, 5.0).unwrap();
        s.pending_sound_frame = Some(settings_frame);
        s.sound_frame_dirty = true;
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        let snap = feedback(2, 4, spec.session_id());
        let write = |_addr: u32, _data: &[u8]| Ok(());

        s.write_seqlock_mailbox_command(write, 0, &spec, &snap, Request::Command, 0.0)
            .unwrap();
        assert_eq!(s.pending_sound_frame, Some(settings_frame));
        assert!(!s.sound_frame_dirty);

        let chord_frame = s.midi.step_live_mailbox_sound(0.004, 5.0).unwrap();
        s.pending_sound_frame = Some(chord_frame);
        s.sound_frame_dirty = true;
        s.write_seqlock_mailbox_command(write, 0, &spec, &snap, Request::Command, 0.005)
            .unwrap();
        assert_eq!(s.pending_sound_frame, Some(chord_frame));
        assert!(!s.sound_frame_dirty);

        s.midi.live_all_off();
        let stop_frame = s.midi.step_live_mailbox_sound(0.004, 5.0).unwrap();
        assert!(!s.midi.is_live_active());
        s.pending_sound_frame = Some(stop_frame);
        s.sound_frame_dirty = true;
        s.write_seqlock_mailbox_command(write, 0, &spec, &snap, Request::Command, 0.01)
            .unwrap();
        assert!(s.pending_sound_frame.is_none());
    }

    #[test]
    fn swd_change_sync_refreshes_only_live_owned_feedback() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        let stale = Instant::now() - spec.command_deadline() - Duration::from_millis(50);
        s.last_mbox_feedback = Some((2, stale));
        let writes = std::cell::Cell::new(0u32);
        let write = |_addr: u32, _data: &[u8]| {
            writes.set(writes.get() + 1);
            Ok(())
        };

        assert!(!s.apply_swd_change_feedback(&spec, 0, &feedback(2, 2, spec.session_id()), write));
        assert!(!s.apply_swd_change_feedback(&spec, 0, &feedback(4, 2, 0), write));
        assert_eq!(s.last_mbox_feedback, Some((2, stale)));
        assert_eq!(writes.get(), 0);

        assert!(s.apply_swd_change_feedback(&spec, 0, &feedback(4, 2, spec.session_id()), write));
        let (pub_seq, refreshed_at) = s.last_mbox_feedback.unwrap();
        assert_eq!(pub_seq, 4);
        assert!(refreshed_at.elapsed() < spec.command_deadline());
        assert!(s.last_cmd_write_at.is_some());
        assert!(writes.get() >= 1);
    }

    #[test]
    fn active_session_timeout_revokes_enable_and_recovers_without_disconnect() {
        let mut s = RtlinkDaemonState::initialize(None, None);
        s.connected = true;
        s.mbox_header_valid = true;
        s.mbox_header = [0x4B, 0x4E, 0x4C, 0x4A, 1, 0, 0, 0, 0, 1, 0, 0];
        s.rxpdo_values.insert("controlword".into(), json!(15));
        s.rxpdo_values.insert("target".into(), json!(1.5));
        s.txpdo_values.insert("statusword".into(), 0x27 as f64);
        s.last_cmd_write_at = Some(Instant::now() - Duration::from_millis(120));
        let mut spec = MailboxProtocolSpec::default();
        spec.protocol = "seqlock-v1".into();
        s.profile.connection.mailbox = Some(spec.clone());
        s.profile.connection.mailbox_address = Some("0x0".into());
        s.last_mbox_feedback = Some((2, Instant::now()));

        let mut lost = feedback(4, 2, 0);
        lost[104..108].copy_from_slice(&4u32.to_le_bytes());
        lost[124..126].copy_from_slice(&0x0008u16.to_le_bytes());
        lost[190..192].copy_from_slice(&0x0304u16.to_le_bytes());
        let crc = RtlinkDaemonState::seqlock_crc(&[&lost[104..120], &lost[124..]]);
        lost[120..124].copy_from_slice(&crc.to_le_bytes());

        let mem = std::cell::RefCell::new(lost);
        let dev_session = spec.session_id();
        let read = |addr: u32, out: &mut [u8]| {
            let off = addr as usize;
            out.copy_from_slice(&mem.borrow()[off..off + out.len()]);
            Ok(())
        };
        let write = |addr: u32, data: &[u8]| {
            let off = addr as usize;
            let mut b = mem.borrow_mut();
            b[off..off + data.len()].copy_from_slice(data);
            if off == 12 {
                let commit = u32::from_le_bytes(b[12..16].try_into().unwrap());
                let mut claimed = feedback(6, commit, dev_session);
                claimed[104..108].copy_from_slice(&1u32.to_le_bytes());
                claimed[124..126].copy_from_slice(&0x0008u16.to_le_bytes());
                claimed[190..192].copy_from_slice(&0x0304u16.to_le_bytes());
                claimed[248..250].copy_from_slice(&0u16.to_le_bytes());
                let c = RtlinkDaemonState::seqlock_crc(&[&claimed[104..120], &claimed[124..]]);
                claimed[120..124].copy_from_slice(&c.to_le_bytes());
                *b = claimed;
            }
            Ok(())
        };

        let mut snap = lost;
        let res = s.recover_mailbox_error(
            &Link::Virtual(&virtual_device::VirtualActuator::new(0x4000, 0x1000)),
            0,
            &spec,
            &mut snap,
            0.0,
            false,
            "固件已失去本次控制会话, 请重新连接".into(),
        );
        assert!(res.is_ok());
        assert!(s.connected);
        assert_eq!(s.rxpdo_values["controlword"], 6);
        assert_eq!(s.rxpdo_values["target"], 0.0);
        assert_eq!(s.txpdo_values["error_code"], 0x0304 as f64);
        let timeout_log = s
            .logs
            .iter()
            .find(|l| l.message.contains("指令超时或无效"))
            .expect("active timeout must log error with elapsed age");
        assert_eq!(timeout_log.level, "error");
        assert!(!timeout_log.message.contains("间隔 -"));
        assert!(timeout_log.message.contains(" ms)"));
        let comm_before = s.communication_snapshot();
        assert_eq!(comm_before["statusCode"], 4);
        assert_eq!(comm_before["timeoutCount"], 1);
        assert_eq!(comm_before["invalidCount"], 0);
        assert_eq!(comm_before["reclaimCount"], 0);
        assert_eq!(comm_before["lastFaultStatus"], 4);
        assert_eq!(comm_before["owned"], false);
        assert_eq!(comm_before["reclaiming"], true);

        let mut reclaimed = lost;
        s.profile.connection.mailbox = Some(spec.clone());
        s.profile.connection.mailbox_address = Some("0x0".into());
        s.mbox_reclaim_needed = false;
        s.mbox_recovery_since = None;
        s.rxpdo_values.insert("controlword".into(), json!(15));
        assert!(s.claim_mailbox(read, write).is_ok());
        assert_eq!(s.last_mbox_feedback.map(|(p, _)| p), Some(6));
        let comm_after = s.communication_snapshot();
        assert_eq!(comm_after["statusCode"], 1);
        assert_eq!(comm_after["owned"], true);
        assert_eq!(comm_after["reclaiming"], false);
        assert_eq!(comm_after["lastFaultStatus"], 4);
        assert_eq!(comm_after["timeoutCount"], 1);

        let mut invalid = feedback(8, 2, 0);
        invalid[104..108].copy_from_slice(&3u32.to_le_bytes());
        let invalid_crc = RtlinkDaemonState::seqlock_crc(&[&invalid[104..120], &invalid[124..]]);
        invalid[120..124].copy_from_slice(&invalid_crc.to_le_bytes());
        let res_inline = s.recover_mailbox_error(
            &Link::Virtual(&virtual_device::VirtualActuator::new(0, 0x1000)),
            0,
            &spec,
            &mut invalid,
            0.0,
            false,
            "固件已失去本次控制会话, 请重新连接".into(),
        );
        assert!(res_inline.is_ok());
        let comm_inline = s.communication_snapshot();
        assert_eq!(comm_inline["statusCode"], 1);
        assert_eq!(comm_inline["invalidCount"], 1);
        assert_eq!(comm_inline["reclaimCount"], 1);
        assert_eq!(comm_inline["lastFaultStatus"], 3);
        assert_eq!(comm_inline["owned"], true);
        assert_eq!(comm_inline["reclaiming"], false);
        let _ = &mut reclaimed;
    }

    #[test]
    fn claim_mailbox_adopts_device_feedback_mode_when_rxpdo_mode_is_unsupported() {
        let profile = crate::project_profiles::yita_dir().join("YITA_100P_C.rtlink.json");
        let mut s = RtlinkDaemonState::initialize(Some(&profile), None);
        let spec = s.profile.connection.mailbox.clone().unwrap();
        let base = s.profile.mailbox_base_address().unwrap();
        let params = sdo::address(&s.profile).unwrap();
        s.rxpdo_values.insert("mode".into(), json!(-99));

        let mut initial = feedback(2, 10, 0);
        initial[126] = 3u8;
        let crc = RtlinkDaemonState::seqlock_crc(&[&initial[104..120], &initial[124..]]);
        initial[120..124].copy_from_slice(&crc.to_le_bytes());
        let mem = std::cell::RefCell::new(initial);
        let dev_session = spec.session_id();

        s.begin_jlink_session(
            |addr, out| {
                if addr == params {
                    for (chunk, w) in
                        out.as_chunks_mut::<4>()
                            .0
                            .iter_mut()
                            .zip([0x3152_4150u32, 1, 2, 512, 0])
                    {
                        chunk.copy_from_slice(&w.to_le_bytes());
                    }
                } else {
                    let off = (addr - base) as usize;
                    out.copy_from_slice(&mem.borrow()[off..off + out.len()]);
                }
                Ok(())
            },
            |addr, data| {
                let off = (addr - base) as usize;
                let mut b = mem.borrow_mut();
                b[off..off + data.len()].copy_from_slice(data);
                if off == 12 {
                    let mode = b[34] as i8;
                    assert_eq!(mode, 3);
                    let commit = u32::from_le_bytes(b[12..16].try_into().unwrap());
                    let mut claimed = feedback(4, commit, dev_session);
                    claimed[126] = 3u8;
                    let c = RtlinkDaemonState::seqlock_crc(&[&claimed[104..120], &claimed[124..]]);
                    claimed[120..124].copy_from_slice(&c.to_le_bytes());
                    *b = claimed;
                }
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(s.rxpdo_values["mode"], 3);
    }
}
