use super::*;
use rt_shared::contracts::SampleChannelMeta;
use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_LAYOUT_GEN: AtomicU64 = AtomicU64::new(1);

fn next_layout_gen() -> u64 {
    NEXT_LAYOUT_GEN.fetch_add(1, Ordering::Relaxed)
}

#[derive(Clone, Debug)]
pub struct TrackedValueMap {
    inner: BTreeMap<String, f64>,
    layout_gen: u64,
}

impl Default for TrackedValueMap {
    fn default() -> Self {
        Self {
            inner: BTreeMap::new(),
            layout_gen: next_layout_gen(),
        }
    }
}

impl PartialEq for TrackedValueMap {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl PartialEq<BTreeMap<String, f64>> for TrackedValueMap {
    fn eq(&self, other: &BTreeMap<String, f64>) -> bool {
        &self.inner == other
    }
}

impl Deref for TrackedValueMap {
    type Target = BTreeMap<String, f64>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<'a> IntoIterator for &'a TrackedValueMap {
    type Item = (&'a String, &'a f64);
    type IntoIter = std::collections::btree_map::Iter<'a, String, f64>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.iter()
    }
}

impl From<BTreeMap<String, f64>> for TrackedValueMap {
    fn from(inner: BTreeMap<String, f64>) -> Self {
        Self {
            inner,
            layout_gen: next_layout_gen(),
        }
    }
}

impl serde::Serialize for TrackedValueMap {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.inner.serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for TrackedValueMap {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let inner = BTreeMap::<String, f64>::deserialize(deserializer)?;
        Ok(Self::from(inner))
    }
}

impl TrackedValueMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn layout_gen(&self) -> u64 {
        self.layout_gen
    }

    fn bump_gen(&mut self) {
        self.layout_gen = next_layout_gen();
    }

    pub fn insert(&mut self, key: String, value: f64) -> Option<f64> {
        let prev = self.inner.insert(key, value);
        if prev.is_none() {
            self.bump_gen();
        }
        prev
    }

    pub fn set_or_insert(&mut self, key: &str, value: f64) {
        if let Some(slot) = self.inner.get_mut(key) {
            *slot = value;
        } else {
            self.inner.insert(key.to_owned(), value);
            self.bump_gen();
        }
    }

    pub fn insert_if_absent(&mut self, key: &str, value: f64) {
        if !self.inner.contains_key(key) {
            self.inner.insert(key.to_owned(), value);
            self.bump_gen();
        }
    }

    pub fn remove<Q>(&mut self, key: &Q) -> Option<f64>
    where
        String: std::borrow::Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let prev = self.inner.remove(key);
        if prev.is_some() {
            self.bump_gen();
        }
        prev
    }

    pub fn clear(&mut self) {
        if !self.inner.is_empty() {
            self.inner.clear();
            self.bump_gen();
        }
    }

    pub fn replace_map(&mut self, next: BTreeMap<String, f64>) {
        let same_keys = self.inner.len() == next.len() && self.inner.keys().eq(next.keys());
        self.inner = next;
        if !same_keys {
            self.bump_gen();
        }
    }
}

#[derive(Default)]
pub(in crate::daemon) struct Layout {
    pub(in crate::daemon) channels: Vec<String>,
    pub(in crate::daemon) channels_arc: Arc<[String]>,
    pub(in crate::daemon) channel_meta: Arc<[SampleChannelMeta]>,
    tx_layout_gen: u64,
    rx_layout_gen: u64,
    profile_rev: u64,
    host_len: usize,
    suppress_host: bool,
    zhifang_mask: u8,
    rx: Vec<(String, bool)>,
    host: Vec<usize>,
}

impl Layout {
    #[inline]
    fn matches_gen(
        &self,
        tx_gen: u64,
        rx_gen: u64,
        profile_rev: u64,
        host_len: usize,
        suppress_host: bool,
        zhifang_mask: u8,
    ) -> bool {
        self.tx_layout_gen == tx_gen
            && self.rx_layout_gen == rx_gen
            && self.profile_rev == profile_rev
            && self.host_len == host_len
            && self.suppress_host == suppress_host
            && self.zhifang_mask == zhifang_mask
    }

    fn build(
        tx: &TrackedValueMap,
        rx: &TrackedValueMap,
        profile_rev: u64,
        suppress_host: bool,
        host: &[ObjectEntry],
        zhifang_mask: u8,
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
        for (zf_id, _) in bench::zhifang_channels_for_mask(zhifang_mask) {
            channels.push(zf_id.to_owned());
        }
        let channels_arc: Arc<[String]> = channels.clone().into();
        let channel_meta: Arc<[SampleChannelMeta]> = channels
            .iter()
            .map(|name| {
                bench::zhifang_channel_meta(name)
                    .unwrap_or_else(|| SampleChannelMeta::named(name.clone(), unit_for(name)))
            })
            .collect::<Vec<_>>()
            .into();
        Self {
            channels,
            channels_arc,
            channel_meta,
            tx_layout_gen: tx.layout_gen(),
            rx_layout_gen: rx.layout_gen(),
            profile_rev,
            host_len: host.len(),
            suppress_host,
            zhifang_mask,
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

    pub(in crate::daemon) fn take_with_recycle(&mut self, recycled: Option<Vec<f64>>) -> Self {
        let replacement = if let Some(mut buf) = recycled {
            buf.clear();
            buf
        } else {
            Vec::new()
        };
        let data = std::mem::replace(&mut self.data, replacement);
        let stride = self.stride;
        Self { data, stride }
    }

    pub(in crate::daemon) fn extend_from_other(&mut self, other: &Self) {
        if self.stride == other.stride && self.stride > 0 {
            self.data.extend_from_slice(&other.data);
        }
    }

    pub(in crate::daemon) fn restore_unqueued(&mut self, mut unqueued: Self) {
        if self.data.is_empty() {
            *self = unqueued;
        } else if unqueued.stride == self.stride && self.stride > 0 {
            unqueued.data.append(&mut self.data);
            self.data = unqueued.data;
        }
    }

    pub(in crate::daemon) fn into_vec(self) -> Vec<f64> {
        self.data
    }

    fn append(&mut self, width: usize, t_s: f64) -> usize {
        if self.len() >= 32_768 {
            self.data.drain(..8_192 * self.stride);
        }
        self.stride = width + 1;
        if self.data.capacity() < self.stride * 512 {
            self.data.reserve(self.stride * 512 - self.data.capacity());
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
    fn host_command_value(&self, entry: &ObjectEntry, packet: &[u8]) -> Option<f64> {
        let raw = host_value(entry, packet, &self.rxpdo_values)?;
        match entry.key() {
            "cmd_torque_nm" if !self.effort_is_torque_nm() => {
                Some(self.current_a_to_output_torque_nm(raw))
            }
            "cmd_iq_a" if self.effort_is_torque_nm() => {
                Some(self.output_torque_nm_to_current_a(raw))
            }
            _ => Some(raw),
        }
    }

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
        if let Some(huayan) = &self.huayan_active {
            let mut out = BTreeMap::new();
            out.insert("cmd_output_position_rad".into(), huayan.last_rx_phys.0);
            out.insert("cmd_output_velocity_rad_s".into(), huayan.last_rx_phys.1);
            out.insert("cmd_torque_nm".into(), huayan.last_rx_phys.2);
            out.insert("cmd_mode".into(), f64::from(huayan.last_rx.mode));
            out.insert(
                "cmd_controlword".into(),
                f64::from(huayan.last_rx.controlword),
            );
            return out;
        }
        if let Some(yita) = &self.yita_active {
            let mut out = BTreeMap::new();
            out.insert("cmd_output_position_rad".into(), yita.last_rx_phys.0);
            out.insert("cmd_output_velocity_rad_s".into(), yita.last_rx_phys.1);
            out.insert("cmd_torque_nm".into(), yita.last_rx_phys.2);
            out.insert("cmd_mode".into(), f64::from(yita.last_rx.mode));
            out.insert(
                "cmd_controlword".into(),
                f64::from(yita.last_rx.controlword),
            );
            return out;
        }
        if let Some(fsa) = &self.fsa_active {
            return fsa.host_commands_map();
        }
        if let Some(co) = &self.canopen_active {
            return co.host_commands_map();
        }
        let packet = self.build_host_command_preview_packet(self.started.elapsed().as_secs_f64());
        self.profile
            .pdo
            .host_commands
            .iter()
            .filter_map(|entry| {
                self.host_command_value(entry, &packet)
                    .map(|v| (entry.key().to_owned(), v))
            })
            .collect()
    }

    pub(in crate::daemon) fn channel_unit(&self, key: &str) -> String {
        if let Some(unit) = bench::zhifang_channel_unit(key) {
            return unit.to_owned();
        }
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
        if let Some(huayan) = &self.huayan_active
            && let Some(unit) = huayan
                .txpdo_entries
                .iter()
                .chain(huayan.rxpdo_entries.iter())
                .chain(huayan.host_command_entries.iter())
                .find(|entry| entry["id"].as_str() == Some(key))
                .and_then(|entry| entry["unit"].as_str())
                .filter(|u| !u.is_empty())
        {
            return unit.to_owned();
        }
        if let Some(yita) = &self.yita_active
            && let Some(unit) = yita
                .txpdo_entries
                .iter()
                .chain(yita.rxpdo_entries.iter())
                .chain(yita.host_command_entries.iter())
                .find(|entry| entry["id"].as_str() == Some(key))
                .and_then(|entry| entry["unit"].as_str())
                .filter(|u| !u.is_empty())
        {
            return unit.to_owned();
        }
        if let Some(fsa) = &self.fsa_active
            && let Some(unit) = fsa
                .txpdo_entries
                .iter()
                .chain(fsa.rxpdo_entries.iter())
                .chain(fsa.host_command_entries.iter())
                .find(|entry| entry["id"].as_str() == Some(key))
                .and_then(|entry| entry["unit"].as_str())
                .filter(|u| !u.is_empty())
        {
            return unit.to_owned();
        }
        if let Some(co) = &self.canopen_active
            && let Some(unit) = co
                .txpdo_entries
                .iter()
                .chain(co.rxpdo_entries.iter())
                .chain(co.host_command_entries.iter())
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

    #[inline]
    fn rebuild_scope_layout_if_needed(&mut self, zhifang_mask: u8) {
        let suppress_host = (self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty())
            || self.tchl_active.is_some()
            || self.huayan_active.is_some()
            || self.yita_active.is_some()
            || self.fsa_active.is_some()
            || self.canopen_active.is_some()
            || self.external_device.is_some();
        let commands: &[ObjectEntry] = if suppress_host {
            &[]
        } else {
            &self.profile.pdo.host_commands
        };
        let tx = &self.txpdo_values;
        let rx = &self.rxpdo_actual_values;
        if self.scope_layout.matches_gen(
            tx.layout_gen(),
            rx.layout_gen(),
            self.profile_revision,
            commands.len(),
            suppress_host,
            zhifang_mask,
        ) {
            return;
        }
        let next = Layout::build(
            tx,
            rx,
            self.profile_revision,
            suppress_host,
            commands,
            zhifang_mask,
            |key| self.channel_unit(key),
        );
        let same_columns =
            !self.scope_layout.channels.is_empty() && self.scope_layout.channels == next.channels;
        self.scope_layout = next;
        if !same_columns {
            self.scope_channel_version = self.scope_channel_version.wrapping_add(1).max(1);
            self.pending_scope_rows.clear();
        }
    }

    pub(in crate::daemon) fn clamp_monotonic_scope_time(
        &self,
        candidate_t_s: f64,
        wall_s: f64,
        min_step: f64,
    ) -> f64 {
        let aligned = if !candidate_t_s.is_finite() || (candidate_t_s - wall_s).abs() > 1.0 {
            wall_s
        } else {
            candidate_t_s
        };
        if self.last_scope_t_s > 0.0 {
            aligned.max(self.last_scope_t_s + min_step)
        } else {
            aligned.max(0.0)
        }
    }

    pub(in crate::daemon) fn queue_scope_sample(&mut self, t_s: f64) {
        let zf = self.bench.latest_zhifang_scope();
        let zf_mask = zf.map_or(0, |s| s.mask);
        if self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty() && zf_mask == 0 {
            return;
        }
        self.rebuild_scope_layout_if_needed(zf_mask);
        let host_packet = (!self.scope_layout.host.is_empty())
            .then(|| self.build_host_command_preview_packet(t_s));
        let start = self
            .pending_scope_rows
            .append(self.scope_layout.channels.len(), t_s);
        self.pending_scope_rows
            .data
            .extend(self.txpdo_values.values().copied());
        self.pending_scope_rows.data.extend(
            self.rxpdo_actual_values
                .values()
                .zip(&self.scope_layout.rx)
                .filter_map(|(&v, (_, include))| include.then_some(v)),
        );
        if let Some(ref packet) = host_packet {
            let has_commands = !(self.txpdo_values.is_empty()
                && self.rxpdo_actual_values.is_empty())
                && self.tchl_active.is_none()
                && self.huayan_active.is_none()
                && self.yita_active.is_none()
                && self.fsa_active.is_none()
                && self.canopen_active.is_none()
                && self.external_device.is_none();
            if has_commands {
                for idx_pos in 0..self.scope_layout.host.len() {
                    let idx = self.scope_layout.host[idx_pos];
                    let val = self
                        .host_command_value(&self.profile.pdo.host_commands[idx], packet)
                        .unwrap_or(f64::NAN);
                    self.pending_scope_rows.data.push(val);
                }
            }
        }
        let rows = &mut self.pending_scope_rows;
        if let Some(zf_sample) = zf {
            zf_sample.append_values(&mut rows.data);
        }
        debug_assert_eq!(rows.data.len() - start, rows.stride);
        self.last_scope_t_s = self.last_scope_t_s.max(t_s);
        if let Some(session) = &mut self.device_session {
            session.sample_versioned(
                self.scope_channel_version,
                &self.scope_layout.channels_arc,
                &rows.data[start..],
            );
        }
        self.ingest_sysid_from_state(t_s);
    }

    pub(in crate::daemon) fn snapshot_scope_row_template(&mut self, t_s: f64) -> Option<Vec<f64>> {
        let zf = self.bench.latest_zhifang_scope();
        let zf_mask = zf.map_or(0, |s| s.mask);
        if self.txpdo_values.is_empty() && self.rxpdo_actual_values.is_empty() && zf_mask == 0 {
            return None;
        }
        self.rebuild_scope_layout_if_needed(zf_mask);
        let tx = &self.txpdo_values;
        let rx = &self.rxpdo_actual_values;
        let commands: &[ObjectEntry] = if (tx.is_empty() && rx.is_empty())
            || self.tchl_active.is_some()
            || self.huayan_active.is_some()
            || self.yita_active.is_some()
            || self.fsa_active.is_some()
            || self.canopen_active.is_some()
            || self.external_device.is_some()
        {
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
                self.host_command_value(&commands[idx], &packet)
                    .unwrap_or(f64::NAN)
            }));
        }
        if let Some(zf_sample) = zf {
            zf_sample.append_values(&mut row);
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
            session.sample_versioned(
                self.scope_channel_version,
                &self.scope_layout.channels_arc,
                &rows.data[start..],
            );
        }
        self.ingest_sysid_from_scope_row(t_s, values);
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
        let v1 = state.scope_channel_version;
        state.txpdo_values.insert("shared".into(), 6.);
        state.queue_scope_sample(2.);
        assert_eq!(state.scope_channel_version, v1);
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
        assert_ne!(state.scope_channel_version, v1);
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

    #[test]
    fn monotonic_scope_time_clamps_crystal_skew_across_fallback() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        state.last_scope_t_s = 86_404.32;
        let clamped = state.clamp_monotonic_scope_time(86_400.00, 86_400.00, 1e-6);
        assert!(clamped > 86_404.32);
    }

    #[test]
    fn zhifang_bench_channels_stream_standalone_and_alongside_dut_channels() {
        let mut state = RtlinkDaemonState::initialize(None, None);
        let dut = state.dut_safety_snapshot();
        {
            let mut rig = state.bench.zhifang.lock().unwrap();
            let snap = rig.connect(None, true, dut).unwrap();
            bench::store_zhifang_scope(&state.bench.zhifang_scope, &snap);
        }
        state.queue_scope_sample(0.5);
        assert_eq!(
            state.scope_layout.channels,
            [
                "zhifang_position_deg",
                "zhifang_speed_rpm",
                "zhifang_torque_nm",
                "zhifang_target_pos_deg",
                "zhifang_target_spd_rpm",
                "zhifang_target_torq_nm",
                "zhifang_load_enabled",
                "zhifang_cylinder_locked"
            ]
        );
        assert_eq!(state.pending_scope_rows.len(), 1);

        state.txpdo_values.insert("iq_a".into(), 2.5);
        state.queue_scope_sample(0.6);
        assert_eq!(state.scope_layout.channels[0], "iq_a");
        assert!(
            state
                .scope_layout
                .channels
                .contains(&"zhifang_speed_rpm".to_owned())
        );
        assert_eq!(state.pending_scope_rows.len(), 1);
    }
}
