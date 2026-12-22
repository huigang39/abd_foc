pub(super) mod batch;
use super::*;

impl RtlinkDaemonState {
    pub(super) fn resolve_scope_port(&mut self) -> Option<u16> {
        if let Some(p) = self.scope_port {
            return Some(p);
        }
        if cfg!(test)
            || self
                .scope_checked
                .is_some_and(|last| last.elapsed() < Duration::from_millis(250))
        {
            return None;
        }
        self.scope_checked = Some(Instant::now());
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

    pub(super) fn send_to_rtscope(&mut self, method: &'static str, mut params: Value) {
        if let Some(obj) = params.as_object_mut() {
            obj.entry("quiet").or_insert(json!(true));
        }
        if self.pending_scope_rpcs.len() >= 32 {
            self.pending_scope_rpcs.pop_front();
        }
        self.pending_scope_rpcs.push_back((method, params));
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

    pub(super) fn push_frame_to_rtscope(&mut self, t_s: f64) {
        let mut names = Vec::new();
        let mut channels = Vec::new();
        let mut values = Vec::new();
        for (k, v) in &self.txpdo_values {
            names.push(k.clone());
            channels.push(rt_shared::contracts::SampleChannelMeta {
                name: k.clone(),
                unit: self.channel_unit(k),
            });
            values.push(*v);
        }
        if channels.is_empty() {
            return;
        }
        if let Some(session) = &mut self.device_session {
            let mut row = vec![t_s];
            row.extend_from_slice(&values);
            session.sample(&names, &row);
        }
        self.scope_channel_version = self.scope_channel_version.max(1);
        self.scope_batch_seq = self.scope_batch_seq.wrapping_add(1).max(1);
        self.send_to_rtscope(
            "scope.ingest",
            json!({
                "schemaVersion": rt_shared::contracts::SAMPLE_BATCH_SCHEMA_VERSION,
                "channelVersion": self.scope_channel_version,
                "seq": self.scope_batch_seq,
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
            "scope.configure",
            json!({
                "action": "open_model",
                "modelId": model_id,
                "committed": committed,
                "params": params_map,
                "measuredScatter": scatter
            }),
        );
    }
}
