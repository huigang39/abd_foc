use super::*;

impl RtlinkDaemonState {
    pub(super) fn resolve_scope_port(&mut self) -> Option<u16> {
        if let Some(p) = self.scope_port {
            return Some(p);
        }
        if cfg!(test) {
            return None;
        }
        let disc = std::env::temp_dir()
            .join("rtscope")
            .join("rtscope-daemon.json");
        if let Ok(bytes) = fs::read(disc)
            && let Ok(doc) = serde_json::from_slice::<Value>(&bytes)
            && let Some(port) = doc["port"].as_u64().and_then(|p| u16::try_from(p).ok())
        {
            self.scope_port = Some(port);
            return Some(port);
        }
        None
    }

    pub(super) fn send_to_rtscope(&mut self, method: &str, params: Value) {
        let Some(port) = self.resolve_scope_port() else {
            return;
        };
        let Ok(mut stream) = TcpStream::connect_timeout(
            &SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(80),
        ) else {
            self.scope_port = None;
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_millis(80)));
        let _ = stream.set_write_timeout(Some(Duration::from_millis(80)));
        let msg = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params
        });
        if writeln!(stream, "{msg}").is_ok() && stream.flush().is_ok() {
            let mut reader = BufReader::new(stream);
            let mut ack = String::new();
            let _ = reader.read_line(&mut ack);
        }
    }

    pub(super) fn build_host_command_preview_packet(&self, now_s: f64) -> [u8; 100] {
        let mut req_buf = [0u8; 100];
        let cur_statusword = self.txpdo_values.get("statusword").copied().unwrap_or(0.0) as u16;
        let desired_mode = self
            .rxpdo_values
            .get("mode")
            .and_then(as_f64)
            .map(|v| v.round() as i64)
            .unwrap_or(9)
            .clamp(-128, 127) as i8;
        let want_cw = self
            .rxpdo_values
            .get("controlword")
            .and_then(as_f64)
            .map(|v| v.round().clamp(0.0, 65535.0) as u16)
            .unwrap_or(6);
        req_buf[32..34].copy_from_slice(&want_cw.to_le_bytes());
        req_buf[34] = desired_mode as u8;

        let (eff_t, eff_v, eff_q) = self.compute_effective_motion_commands(cur_statusword, now_s);
        let eff_target = eff_t as f32;
        let vel_ff = eff_v as f32;
        let trq_ff = eff_q as f32;

        let routed_off = self
            .profile
            .connection
            .mailbox
            .as_ref()
            .and_then(|spec| {
                spec.target_routing
                    .iter()
                    .find(|r| r.modes.contains(&i64::from(desired_mode)))
                    .map(|r| r.offset)
            })
            .unwrap_or(44);
        if routed_off >= 40 && routed_off + 4 <= 100 && eff_target.is_finite() {
            req_buf[routed_off..routed_off + 4].copy_from_slice(&eff_target.to_le_bytes());
        }
        if routed_off != 44 && vel_ff.is_finite() {
            req_buf[44..48].copy_from_slice(&vel_ff.to_le_bytes());
        }
        if routed_off != 48 && trq_ff.is_finite() {
            req_buf[48..52].copy_from_slice(&trq_ff.to_le_bytes());
        }
        req_buf
    }

    pub fn compute_host_command_values(&self) -> BTreeMap<String, f64> {
        let now_s = self.started.elapsed().as_secs_f64();
        let req_buf = self.build_host_command_preview_packet(now_s);
        let mut out = BTreeMap::new();
        for entry in &self.profile.pdo.host_commands {
            if let Some(off) = entry.effective_mailbox_offset() {
                let off_usize = off as usize;
                if off_usize < req_buf.len()
                    && let Some(val) = entry.decode_from_slice(&req_buf[off_usize..])
                {
                    out.insert(entry.key().to_owned(), val);
                    continue;
                }
            }
            if let Some(val) = self
                .rxpdo_values
                .get(entry.key())
                .or_else(|| entry.default_value.as_ref())
                .and_then(as_f64)
            {
                out.insert(entry.key().to_owned(), val);
            }
        }
        out
    }

    pub(super) fn queue_scope_sample(&mut self, t_s: f64) {
        if self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty() {
            return;
        }
        let host_cmds = self.compute_host_command_values();
        let total_chs = self.txpdo_values.len() + self.rxpdo_actual_values.len() + host_cmds.len();
        if self.pending_scope_channels.len() != total_chs {
            let mut chs: Vec<String> = Vec::with_capacity(total_chs);
            chs.extend(self.txpdo_values.keys().cloned());
            for k in self.rxpdo_actual_values.keys() {
                if !chs.contains(k) {
                    chs.push(k.clone());
                }
            }
            for k in host_cmds.keys() {
                if !chs.contains(k) {
                    chs.push(k.clone());
                }
            }
            self.pending_scope_channels = chs;
            self.pending_scope_rows.clear();
        }
        let mut row = Vec::with_capacity(1 + self.pending_scope_channels.len());
        row.push(t_s);
        for k in &self.pending_scope_channels {
            let v = self
                .txpdo_values
                .get(k)
                .copied()
                .or_else(|| self.rxpdo_actual_values.get(k).copied())
                .or_else(|| host_cmds.get(k).copied())
                .unwrap_or(f64::NAN);
            row.push(v);
        }
        if self.pending_scope_rows.len() >= 4096 {
            self.pending_scope_rows.drain(0..1024);
        }
        self.pending_scope_rows.push(row);
    }

    pub(super) fn push_frame_to_rtscope(&mut self, t_s: f64) {
        let mut channels = Vec::new();
        let mut values = Vec::new();
        for (k, v) in &self.txpdo_values {
            channels.push(k.clone());
            values.push(*v);
        }
        if channels.is_empty() {
            return;
        }
        self.send_to_rtscope(
            "scope.ingest",
            json!({
                "source": "rtlink",
                "t": t_s,
                "channels": channels,
                "values": values
            }),
        );
    }

    pub(super) fn notify_scope_model(&mut self, wf_id: &str, model_id: &str, committed: bool) {
        let mut params_map = serde_json::Map::new();
        for (k, v) in &self.sdo_values {
            if let Some(f) = as_f64(v) {
                params_map.insert(k.clone(), json!(f));
            }
        }
        let scatter = self
            .workflow_scatter
            .get(wf_id)
            .cloned()
            .unwrap_or_default();
        self.send_to_rtscope(
            "scope.open_model",
            json!({
                "modelId": model_id,
                "committed": committed,
                "params": params_map,
                "measuredScatter": scatter
            }),
        );
    }
}
