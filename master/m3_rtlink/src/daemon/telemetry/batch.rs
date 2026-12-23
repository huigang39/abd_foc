use super::*;
use rt_shared::contracts::SampleChannelMeta;

#[derive(Default)]
pub(in crate::daemon) struct Layout {
    pub(in crate::daemon) channels: Vec<String>,
    pub(in crate::daemon) channel_meta: Arc<[SampleChannelMeta]>,
    tx_count: usize,
    rx: Vec<(String, bool)>,
    host: Vec<usize>,
}

impl Layout {
    fn matches(&self, tx: &BTreeMap<String, f64>, rx: &BTreeMap<String, f64>) -> bool {
        self.tx_count == tx.len()
            && self.rx.len() == rx.len()
            && tx.keys().eq(&self.channels[..self.tx_count])
            && rx.keys().eq(self.rx.iter().map(|(key, _)| key))
    }

    fn build(
        tx: &BTreeMap<String, f64>,
        rx: &BTreeMap<String, f64>,
        host: &[ObjectEntry],
        unit_for: impl Fn(&str) -> String,
    ) -> Self {
        let mut channels: Vec<_> = tx.keys().cloned().collect();
        let rx_fields = rx
            .keys()
            .map(|k| {
                let include = !tx.contains_key(k);
                if include {
                    channels.push(k.clone());
                }
                (k.clone(), include)
            })
            .collect();
        let mut by_key = BTreeMap::new();
        for (idx, entry) in host.iter().enumerate() {
            let key = entry.key();
            if !tx.contains_key(key) && !rx.contains_key(key) {
                by_key.insert(key, idx);
            }
        }
        channels.extend(by_key.keys().map(|k| (*k).to_owned()));
        let channel_meta: Arc<[SampleChannelMeta]> = channels
            .iter()
            .map(|name| SampleChannelMeta {
                name: name.clone(),
                unit: unit_for(name),
            })
            .collect::<Vec<_>>()
            .into();
        Self {
            channels,
            channel_meta,
            tx_count: tx.len(),
            rx: rx_fields,
            host: by_key.into_values().collect(),
        }
    }
}

#[derive(Default)]
pub(in crate::daemon) struct Rows {
    data: Vec<f64>,
    stride: usize,
}

impl Rows {
    pub(in crate::daemon) fn clear(&mut self) {
        self.data.clear();
    }

    pub(in crate::daemon) fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub(in crate::daemon) fn len(&self) -> usize {
        self.data.len() / self.stride.max(1)
    }

    pub(in crate::daemon) fn raw_data(&self) -> (&[f64], usize) {
        (&self.data, self.stride)
    }

    fn append(&mut self, width: usize, t_s: f64) -> usize {
        if self.len() >= 32_768 {
            self.data.drain(..8_192 * self.stride);
        }
        self.stride = width + 1;
        if self.data.capacity() < self.stride * 512 {
            self.data.reserve(self.stride * 512);
        }
        let start = self.data.len();
        self.data.push(t_s);
        start
    }
}

impl serde::Serialize for Rows {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.data.chunks_exact(self.stride.max(1)))
    }
}

fn host_value(
    entry: &ObjectEntry,
    packet: &[u8],
    commands: &BTreeMap<String, Value>,
) -> Option<f64> {
    entry
        .effective_mailbox_offset()
        .and_then(|offset| packet.get(offset as usize..))
        .and_then(|data| entry.decode_from_slice(data))
        .or_else(|| {
            commands
                .get(entry.key())
                .or(entry.default_value.as_ref())
                .and_then(as_f64)
        })
}

impl RtlinkDaemonState {
    pub fn compute_host_command_values(&self) -> BTreeMap<String, f64> {
        if let Some(dev) = &self.external_device {
            return dev.host_command_values();
        }
        if !self.connected && self.transport == "serial" {
            return BTreeMap::new();
        }
        if let Some(tchl) = &self.tchl_active {
            let mut out = BTreeMap::new();
            out.insert("cmd_output_position_rad".into(), tchl.last_rx_phys.0);
            out.insert("cmd_output_velocity_rad_s".into(), tchl.last_rx_phys.1);
            out.insert("cmd_torque_nm".into(), tchl.last_rx_phys.2);
            out.insert("cmd_mode".into(), f64::from(tchl.last_rx.mode));
            out.insert(
                "cmd_controlword".into(),
                f64::from(tchl.last_rx.controlword),
            );
            return out;
        }
        let packet = self.build_host_command_preview_packet(self.started.elapsed().as_secs_f64());
        self.profile
            .pdo
            .host_commands
            .iter()
            .filter_map(|entry| {
                host_value(entry, &packet, &self.rxpdo_values).map(|v| (entry.key().to_owned(), v))
            })
            .collect()
    }

    pub(in crate::daemon) fn channel_unit(&self, key: &str) -> String {
        if let Some(dev) = &self.external_device {
            let unit = dev.channel_unit(key);
            if !unit.is_empty() {
                return unit;
            }
        }
        if let Some(tchl) = &self.tchl_active
            && let Some(unit) = tchl
                .txpdo_entries
                .iter()
                .chain(tchl.rxpdo_entries.iter())
                .chain(tchl.host_command_entries.iter())
                .find(|entry| entry["id"].as_str() == Some(key))
                .and_then(|entry| entry["unit"].as_str())
                .filter(|u| !u.is_empty())
        {
            return unit.to_owned();
        }
        self.profile
            .pdo
            .txpdo
            .iter()
            .chain(self.profile.pdo.rxpdo.iter())
            .chain(self.profile.pdo.host_commands.iter())
            .find(|entry| entry.key() == key)
            .and_then(|entry| entry.unit.clone())
            .unwrap_or_default()
    }

    fn rebuild_scope_layout_if_needed(&mut self) {
        let tx = &self.txpdo_values;
        let rx = &self.rxpdo_actual_values;
        if self.scope_layout.matches(tx, rx) {
            return;
        }
        let commands: &[ObjectEntry] =
            if self.tchl_active.is_some() || self.external_device.is_some() {
                &[]
            } else {
                &self.profile.pdo.host_commands
            };
        let next = Layout::build(tx, rx, commands, |key| self.channel_unit(key));
        self.scope_layout = next;
        self.scope_channel_version = self.scope_channel_version.wrapping_add(1).max(1);
        self.pending_scope_rows.clear();
    }

    pub(in crate::daemon) fn queue_scope_sample(&mut self, t_s: f64) {
        if self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty() {
            return;
        }
        self.rebuild_scope_layout_if_needed();
        let tx = &self.txpdo_values;
        let rx = &self.rxpdo_actual_values;
        let commands: &[ObjectEntry] =
            if self.tchl_active.is_some() || self.external_device.is_some() {
                &[]
            } else {
                &self.profile.pdo.host_commands
            };
        let layout = &self.scope_layout;
        let packet = (!layout.host.is_empty()).then(|| self.build_host_command_preview_packet(t_s));
        let rows = &mut self.pending_scope_rows;
        let start = rows.append(layout.channels.len(), t_s);
        rows.data.extend(tx.values().copied());
        rows.data.extend(
            rx.values()
                .zip(&layout.rx)
                .filter_map(|(&v, (_, include))| include.then_some(v)),
        );
        if let Some(packet) = packet {
            rows.data.extend(layout.host.iter().map(|&idx| {
                host_value(&commands[idx], &packet, &self.rxpdo_values).unwrap_or(f64::NAN)
            }));
        }
        debug_assert_eq!(rows.data.len() - start, rows.stride);
        self.last_scope_t_s = self.last_scope_t_s.max(t_s);
        if let Some(session) = &mut self.device_session {
            session.sample(&layout.channels, &rows.data[start..]);
        }
    }

    pub(in crate::daemon) fn snapshot_scope_row_template(&mut self, t_s: f64) -> Option<Vec<f64>> {
        if self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty() {
            return None;
        }
        self.rebuild_scope_layout_if_needed();
        let tx = &self.txpdo_values;
        let rx = &self.rxpdo_actual_values;
        let commands: &[ObjectEntry] =
            if self.tchl_active.is_some() || self.external_device.is_some() {
                &[]
            } else {
                &self.profile.pdo.host_commands
            };
        let layout = &self.scope_layout;
        let packet = (!layout.host.is_empty()).then(|| self.build_host_command_preview_packet(t_s));
        let mut row = Vec::with_capacity(layout.channels.len());
        row.extend(tx.values().copied());
        row.extend(
            rx.values()
                .zip(&layout.rx)
                .filter_map(|(&v, (_, include))| include.then_some(v)),
        );
        if let Some(packet) = packet {
            row.extend(layout.host.iter().map(|&idx| {
                host_value(&commands[idx], &packet, &self.rxpdo_values).unwrap_or(f64::NAN)
            }));
        }
        Some(row)
    }

    pub(in crate::daemon) fn queue_scope_row_fast(&mut self, t_s: f64, values: &[f64]) {
        let width = self.scope_layout.channels.len();
        if width == 0 || values.len() != width {
            return;
        }
        let rows = &mut self.pending_scope_rows;
        let start = rows.append(width, t_s);
        rows.data.extend_from_slice(values);
        debug_assert_eq!(rows.data.len() - start, rows.stride);
        self.last_scope_t_s = self.last_scope_t_s.max(t_s);
        if let Some(session) = &mut self.device_session {
            session.sample(&self.scope_layout.channels, &rows.data[start..]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_layout_deduplicates_sources_and_tracks_equal_size_key_changes() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        state.profile.pdo.host_commands = serde_json::from_value(json!([
            {"name":"shared"}, {"name":"mode_alias","type":"i8","binding":{"mailboxOffset":34}},
            {"name":"extra"}, {"name":"absent"}
        ]))
        .unwrap();
        state.rxpdo_values.insert("mode".into(), json!(3));
        state.rxpdo_values.insert("extra".into(), json!(-1));
        state.txpdo_values.insert("shared".into(), 5.);
        state.rxpdo_actual_values.insert("shared".into(), 4.);
        state.rxpdo_actual_values.insert("observed".into(), 9.);
        state.queue_scope_sample(1.);
        state.txpdo_values.insert("shared".into(), 6.);
        state.queue_scope_sample(2.);
        assert_eq!(
            state.scope_layout.channels,
            ["shared", "observed", "absent", "extra", "mode_alias"]
        );
        assert_eq!(
            json!(state.pending_scope_rows),
            json!([[1., 5., 9., null, -1., 3.], [2., 6., 9., null, -1., 3.]])
        );
        state.rxpdo_actual_values.remove("observed");
        state.rxpdo_actual_values.insert("new".into(), 11.);
        state.queue_scope_sample(3.);
        assert_eq!(state.scope_layout.channels[1], "new");
        assert_eq!(
            json!(state.pending_scope_rows),
            json!([[3., 6., 11., null, -1., 3.]])
        );
    }

    #[test]
    fn rows_remain_aligned_after_eviction_and_reuse() {
        let mut rows = Rows::default();
        assert_eq!(json!(rows), json!([]));
        for n in 0..32_769 {
            rows.append(1, n as f64);
            rows.data.push(-(n as f64));
        }
        assert_eq!(rows.len(), 24_577);
        assert_eq!(&rows.data[..2], &[8192., -8192.]);
        rows.clear();
        rows.append(2, 1.);
        rows.data.extend([2., 3.]);
        assert_eq!(json!(rows), json!([[1., 2., 3.]]));
    }
}
