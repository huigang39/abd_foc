pub(super) mod log;
use super::*;
use crate::device_sn;
use std::{
    io,
    sync::{OnceLock, mpsc},
};

pub(super) mod characteristics;
mod codec;
mod database;
mod export;
mod history;
pub use history::recording_history;
#[cfg(test)]
mod tests;
pub use export::{recordings, recordings_to};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

enum Message {
    Connected(String),
    Event(LogEntry),
    Snapshot {
        action: String,
        source: String,
        entries: Vec<Value>,
    },
    Block {
        channel_version: u64,
        channels: Arc<[String]>,
        first: i64,
        values: Vec<f64>,
    },
    Curve {
        workflow: String,
        variant: Option<String>,
        first: i64,
        end: i64,
        friction: Option<Value>,
        spec: archive::Descriptor,
    },
}

type FrictionKey = ([u32; 5], [u32; 2], Option<u64>);
type FrictionReports = BTreeMap<FrictionKey, Value>;

fn bits(value: &Value) -> Option<u32> {
    let x = value.as_f64()? as f32;
    x.is_finite().then(|| x.to_bits())
}

fn remember_friction(reports: &mut FrictionReports, report: &Value) -> Option<()> {
    if let Some(points) = report["temperatures"].as_array() {
        for point in points {
            remember_friction(reports, point);
        }
        return Some(());
    }
    let samples = report["samples"].as_array()?;
    if samples.is_empty()
        || report["sampleCount"]
            .as_u64()
            .is_some_and(|n| n != samples.len() as u64)
        || !samples
            .iter()
            .all(|xy| xy[0].is_number() && xy[1].is_number())
    {
        return None;
    }
    let steady = [
        bits(&report["coulomb"])?,
        bits(&report["viscous"])?,
        bits(&report["positive"])?,
        bits(&report["negative"])?,
        bits(&report["width"])?,
    ];
    let dynamic = [
        bits(&report["lugre"]["sigma0"])?,
        bits(&report["lugre"]["sigma1"])?,
    ];
    reports.insert(
        (steady, dynamic, report["targetC"].as_u64()),
        report.clone(),
    );
    Some(())
}

pub(super) struct DeviceSession {
    pub sn: Option<String>,
    pub model: String,
    pub unit_sn: String,
    pub db_path: PathBuf,
    pub dir: PathBuf,
    pub id: i64,
    pub count: i64,
    friction_reports: FrictionReports,
    channel_version: u64,
    channels: Arc<[String]>,
    buffer: Vec<f64>,
    tx: Option<mpsc::SyncSender<Message>>,
    recycle_rx: mpsc::Receiver<Vec<f64>>,
    recycle_return: mpsc::SyncSender<Vec<f64>>,
    dropped_blocks: std::sync::atomic::AtomicU64,
    error: Arc<OnceLock<String>>,
    worker: Option<thread::JoinHandle<()>>,
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::MetadataExt::file_attributes(meta) & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

fn checked_directory(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    let meta = fs::symlink_metadata(path)?;
    if linked(&meta) || !meta.is_dir() {
        return Err(io::Error::other("设备记录目录不能使用链接"));
    }
    Ok(())
}

impl DeviceSession {
    fn open(
        db_path: &Path,
        dir: PathBuf,
        model: &str,
        sn: Option<&str>,
        project: &str,
        transport: &str,
    ) -> Result<Self> {
        let store = database::Store::open(db_path, model, sn, project, transport)?;
        let id = store.id;
        let friction_reports = store.friction_reports()?;
        let (tx, rx) = mpsc::sync_channel(2048);
        let (recycle_tx, recycle_rx) = mpsc::sync_channel(32);
        let recycle_return = recycle_tx.clone();
        let error = Arc::new(OnceLock::new());
        let writer_error = error.clone();
        let worker = thread::Builder::new()
            .name("device-sqlite".into())
            .spawn(move || store.run(rx, recycle_tx, writer_error))?;
        Ok(Self {
            sn: sn.map(str::to_owned),
            model: model.to_owned(),
            unit_sn: sn.unwrap_or(device_sn::UNASSIGNED).to_owned(),
            db_path: db_path.to_path_buf(),
            dir,
            id,
            count: 0,
            friction_reports,
            channel_version: 0,
            channels: Arc::from([] as [String; 0]),
            buffer: Vec::new(),
            tx: Some(tx),
            recycle_rx,
            recycle_return,
            dropped_blocks: std::sync::atomic::AtomicU64::new(0),
            error,
            worker: Some(worker),
        })
    }

    pub fn saved_friction(&self, entries: &[Value]) -> Option<&Value> {
        if self.friction_reports.is_empty() {
            return None;
        }
        let parameter = |id: &str| {
            let e = entries
                .iter()
                .find(|e| e["id"] == id && e["preview"] != true)?;
            bits(&e["activeValue"]).or_else(|| bits(&e["value"]))
        };
        let steady = [
            parameter("sdo.E201")?,
            parameter("sdo.E202")?,
            parameter("sdo.E205")?,
            parameter("sdo.E206")?,
            parameter("sdo.E207")?,
        ];
        let dynamic = [parameter("sdo.E208")?, parameter("sdo.E209")?];
        self.friction_reports.get(&(steady, dynamic, None))
    }

    pub fn thermal_report(&self, saved: &[Value], current: &Value) -> Value {
        let mut points = Vec::new();
        for target in [30, 50, 70] {
            if let Some(point) = current["temperatures"]
                .as_array()
                .and_then(|v| v.iter().find(|p| p["targetC"] == target))
            {
                points.push(point.clone());
                continue;
            }
            let Some(p) = saved.iter().find(|p| p["targetC"] == target) else {
                continue;
            };
            let capture = || {
                let steady = [
                    bits(&p["coulomb"])?,
                    bits(&p["viscous"])?,
                    bits(&p["positive"])?,
                    bits(&p["negative"])?,
                    bits(&p["width"])?,
                ];
                let dynamic = [bits(&p["lugre"]["sigma0"])?, bits(&p["lugre"]["sigma1"])?];
                let raw = self
                    .friction_reports
                    .get(&(steady, dynamic, p["targetC"].as_u64()))?;
                ((raw["meanC"].as_f64()? - p["meanC"].as_f64()?).abs() < 0.006).then_some(raw)
            };
            points.push(capture().unwrap_or(p).clone());
        }
        let mut view = points
            .iter()
            .find(|p| p["targetC"] == current["targetC"])
            .or_else(|| points.first())
            .cloned()
            .unwrap_or_default();
        if view.is_object() {
            view["temperatures"] = Value::Array(points);
        }
        view
    }

    pub fn error(&self) -> Option<&str> {
        self.error.get().map(String::as_str)
    }

    fn send(&self, msg: Message) {
        if let Some(tx) = &self.tx
            && let Err(e) = tx.try_send(msg)
        {
            match e {
                mpsc::TrySendError::Full(Message::Block { mut values, .. }) => {
                    values.clear();
                    let _ = self.recycle_return.try_send(values);
                    self.dropped_blocks
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                mpsc::TrySendError::Full(_) => {
                    self.dropped_blocks
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                mpsc::TrySendError::Disconnected(_) => {
                    let _ = self.error.set("设备记录线程已退出".into());
                }
            }
        }
    }
    pub fn record(&self, entry: &LogEntry) {
        self.send(Message::Event(entry.clone()));
    }

    fn take_block(&mut self) -> Option<Message> {
        if self.buffer.is_empty() {
            return None;
        }
        let mut replacement = self.recycle_rx.try_recv().unwrap_or_default();
        replacement.clear();
        let values = std::mem::replace(&mut self.buffer, replacement);
        let first = self.count - (values.len() / (self.channels.len() + 1)) as i64;
        Some(Message::Block {
            channel_version: self.channel_version,
            channels: Arc::clone(&self.channels),
            first,
            values,
        })
    }

    fn flush(&mut self) {
        if let Some(block) = self.take_block() {
            self.send(block);
        }
    }

    fn push_sample_row(&mut self, row: &[f64]) {
        debug_assert_eq!(row.len(), self.channels.len() + 1);
        let needed = codec::ROWS * row.len();
        if self.buffer.is_empty() && self.buffer.capacity() < needed {
            self.buffer.reserve(needed - self.buffer.capacity());
        }
        self.buffer.extend_from_slice(row);
        self.count += 1;
        if self.buffer.len() >= needed || row[0] - self.buffer[0] >= 1. {
            self.flush();
        }
    }

    pub fn sample_versioned(&mut self, version: u64, channels: &Arc<[String]>, row: &[f64]) {
        if self.error.get().is_some() {
            return;
        }
        let effective_version = version.max(1);
        if self.channel_version != effective_version {
            if !self.channels.is_empty() && self.channels.as_ref() != channels.as_ref() {
                self.flush();
            }
            self.channel_version = effective_version;
            self.channels = Arc::clone(channels);
        }
        self.push_sample_row(row);
    }

    pub fn sample(&mut self, channels: &[String], row: &[f64]) {
        if self.error.get().is_some() {
            return;
        }
        if self.channels.as_ref() != channels {
            self.flush();
            self.channel_version = self.channel_version.wrapping_add(1).max(1);
            self.channels = Arc::from(channels);
        }
        self.push_sample_row(row);
    }

    pub fn save_curve(
        &mut self,
        workflow: String,
        variant: Option<String>,
        first: i64,
        end: i64,
        friction: Option<Value>,
        spec: archive::Descriptor,
    ) {
        self.flush();
        if self.error.get().is_none() {
            if let Some(report) = &friction {
                remember_friction(&mut self.friction_reports, report);
            }
            self.send(Message::Curve {
                workflow,
                variant,
                first,
                end,
                friction,
                spec,
            });
        }
    }

    fn close(&mut self) {
        let last = self.take_block();
        if let Some(tx) = self.tx.take()
            && let Some(block) = last
            && tx.send(block).is_err()
        {
            let _ = self.error.set("示波器尾部数据未保存".into());
        }
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            let _ = self.error.set("设备记录线程异常退出".into());
        }
    }
}

impl Drop for DeviceSession {
    fn drop(&mut self) {
        self.close();
    }
}

impl RtlinkDaemonState {
    pub(super) fn recording_error(&self) -> Option<&str> {
        self.device_session
            .as_ref()
            .and_then(DeviceSession::error)
            .or(self.last_recording_error.as_deref())
    }

    pub(super) fn mark_connected(&mut self) {
        if let Some(session) = &self.device_session {
            self.scope_session_dir = Some(session.dir.clone());
            session.send(Message::Connected(chrono::Local::now().to_rfc3339()));
        }
    }

    pub(super) fn finish_records(&mut self) {
        if let Some(mut session) = self.device_session.take() {
            session.close();
            let dropped = session
                .dropped_blocks
                .load(std::sync::atomic::Ordering::Relaxed);
            if dropped > 0 {
                self.push_log(
                    "warn",
                    LogSource::Rtlink,
                    format!(
                        "磁盘瞬时繁忙期间跳过了 {dropped} 个采样数据块, 其余连续记录已完整保存"
                    ),
                );
            }
            if let Some(err) = session.error() {
                self.last_recording_error = Some(err.to_owned());
                self.push_log("error", LogSource::Rtlink, err);
            }
        }
    }

    pub(super) fn record_parameter_entries(&self, action: &str, source: &str, all: &[Value]) {
        let Some(session) = &self.device_session else {
            return;
        };
        let entries: Vec<_> = all
            .iter()
            .filter(|item| item["preview"] != true)
            .map(|item| {
                json!({
                    "id": item["id"],
                    "index": item["index"],
                    "name": item["name"],
                    "value": item["value"],
                    "unit": item["unit"]
                })
            })
            .collect();
        if !entries.is_empty() {
            session.send(Message::Snapshot {
                action: action.into(),
                source: source.into(),
                entries,
            });
        }
    }

    pub(super) fn record_parameters(&self, action: &str, state: &Value) {
        let Some(source @ ("firmware" | "profile" | "coe" | "device")) =
            state["sdoSource"].as_str()
        else {
            return;
        };
        let Some(all) = state["sdoEntries"].as_array() else {
            return;
        };
        self.record_parameter_entries(action, source, all);
    }

    fn unsaved_project_folder(&self) -> String {
        let trimmed = self.profile.name.trim();
        if !trimmed.is_empty()
            && rt_shared::fs_util::validate_safe_component(trimmed, "工程名称").is_ok()
        {
            trimmed.to_owned()
        } else {
            "New FOC".to_owned()
        }
    }

    pub(super) fn project_device_root(&self) -> PathBuf {
        if self.profile.project_unsaved {
            return self
                .external_devices_base()
                .join(self.unsaved_project_folder());
        }
        self.profile
            .base_dir
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("rtlink"))
            .join("devices")
    }

    pub(super) fn external_devices_base(&self) -> PathBuf {
        if let Some(dir) = &self.profile.devices_dir {
            return dir.clone();
        }
        if let Some(base) = &self.profile.base_dir {
            if let Some(parent) = base.parent()
                && parent.file_name().is_some_and(|n| n == "projects")
                && let Some(workspace_root) = parent.parent()
            {
                return workspace_root.join("devices");
            }
            return base.join("external_devices");
        }
        std::env::temp_dir().join("rtlink").join("devices")
    }

    pub(super) fn records_db_path(&self) -> PathBuf {
        if let Some(dir) = &self.profile.data_dir {
            return dir.join(device_sn::DB_FILE);
        }
        if let Some(dir) = &self.profile.devices_dir {
            let data_dir = if dir
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("devices"))
                && let Some(parent) = dir.parent()
            {
                parent.join(device_sn::DATA_DIR)
            } else {
                dir.join(device_sn::DATA_DIR)
            };
            return data_dir.join(device_sn::DB_FILE);
        }
        if let Some(base) = &self.profile.base_dir {
            if let Some(parent) = base.parent()
                && parent.file_name().is_some_and(|n| n == "projects")
                && let Some(workspace_root) = parent.parent()
            {
                return workspace_root
                    .join(device_sn::DATA_DIR)
                    .join(device_sn::DB_FILE);
            }
            return base.join(device_sn::DATA_DIR).join(device_sn::DB_FILE);
        }
        std::env::temp_dir()
            .join("rtlink")
            .join(device_sn::DATA_DIR)
            .join(device_sn::DB_FILE)
    }

    pub(super) fn project_model_key(&self) -> String {
        if self.profile.project_unsaved {
            self.unsaved_project_folder()
        } else if !self.profile.name.trim().is_empty() {
            self.profile.name.clone()
        } else {
            "New FOC".to_owned()
        }
    }

    fn selected_scanned_slave(&self) -> Option<&Value> {
        if self.ethercat_slave > 0 {
            self.scanned_slaves
                .iter()
                .find(|s| s["value"].as_u64() == Some(u64::from(self.ethercat_slave)))
                .or_else(|| self.scanned_slaves.first())
        } else {
            self.scanned_slaves.first()
        }
    }

    pub(super) fn resolve_custom_model_target(
        &self,
        raw_model: &str,
    ) -> (PathBuf, String, String, bool) {
        let trimmed = raw_model.trim();
        let safe_folder: String = trimmed
            .chars()
            .map(|c| {
                if r#"\/:*?"<>|"#.contains(c) || c.is_control() {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let folder = if safe_folder.trim().is_empty() {
            "custom_device".to_owned()
        } else {
            safe_folder.trim().trim_end_matches('.').to_owned()
        };
        if !self.profile.name.trim().is_empty()
            && trimmed.eq_ignore_ascii_case(self.profile.name.trim())
        {
            return (
                self.project_device_root(),
                self.project_model_key(),
                trimmed.to_owned(),
                true,
            );
        }
        if let Some(base) = &self.profile.base_dir
            && let Some(projects_dir) = base.parent()
            && projects_dir.file_name().is_some_and(|n| n == "projects")
        {
            let sibling = projects_dir.join(&folder);
            if sibling.is_dir() {
                return (
                    sibling.join("devices"),
                    trimmed.to_owned(),
                    trimmed.to_owned(),
                    false,
                );
            }
        }
        (
            self.external_devices_base().join(&folder),
            trimmed.to_owned(),
            trimmed.to_owned(),
            false,
        )
    }

    pub(super) fn active_device_target(&self) -> (PathBuf, String, String, bool) {
        if let Some(tchl) = &self.tchl_active {
            return (
                self.external_devices_base().join("TCHL"),
                "TCHL".to_owned(),
                tchl.info.display_model(),
                false,
            );
        }
        if let Some(huayan) = &self.huayan_active {
            return (
                self.external_devices_base().join("Huayan"),
                "Huayan".to_owned(),
                huayan.info.display_model(),
                false,
            );
        }
        if let Some(yita) = &self.yita_active {
            return (
                self.external_devices_base().join("YITA"),
                "YITA".to_owned(),
                yita.info.display_model(),
                false,
            );
        }
        if let Some(fsa) = &self.fsa_active {
            let dir = if fsa.protocol == crate::ethernet::EthernetProtocol::FsaV3 {
                "FSA_v3"
            } else {
                "FSA_v2"
            };
            if let Some(hw_model) = fsa.device.effective_model() {
                return (
                    self.external_devices_base().join(dir),
                    hw_model.to_owned(),
                    hw_model.to_owned(),
                    false,
                );
            }
            if let Some(custom) = self
                .active_device_model_override
                .as_deref()
                .and_then(crate::ethernet::clean_device_model)
            {
                return (
                    self.external_devices_base().join(dir),
                    custom.to_owned(),
                    custom.to_owned(),
                    false,
                );
            }
            return (
                self.external_devices_base().join(dir),
                dir.to_owned(),
                fsa.protocol.label().to_owned(),
                false,
            );
        }
        if let Some(co) = &self.canopen_active {
            let hw_name = crate::ethernet::clean_device_model(&co.device_name)
                .filter(|s| !s.starts_with("CANopen 节点"));
            if let Some(name) = hw_name {
                return (
                    self.external_devices_base().join("CANopen"),
                    name.to_owned(),
                    name.to_owned(),
                    false,
                );
            }
            if let Some(custom) = self
                .active_device_model_override
                .as_deref()
                .and_then(crate::ethernet::clean_device_model)
            {
                return (
                    self.external_devices_base().join("CANopen"),
                    custom.to_owned(),
                    custom.to_owned(),
                    false,
                );
            }
            return (
                self.external_devices_base().join("CANopen"),
                "CANopen".to_owned(),
                co.device_name.clone(),
                false,
            );
        }
        if let Some(custom) = self
            .active_device_model_override
            .as_deref()
            .and_then(crate::ethernet::clean_device_model)
        {
            return self.resolve_custom_model_target(custom);
        }
        if let Some(dev) = &self.external_device {
            let desc = dev.descriptor();
            return (
                self.external_devices_base().join(desc.id),
                desc.id.to_owned(),
                desc.label.to_owned(),
                false,
            );
        }
        if self.transport == "serial" {
            let (id, label) = external_device::descriptor(&self.serial_settings.device_id).map_or(
                (self.serial_settings.device_id.as_str(), "串口设备"),
                |d| (d.id, d.label),
            );
            let folder = if id.trim().is_empty() { "serial" } else { id };
            return (
                self.external_devices_base().join(folder),
                folder.to_owned(),
                label.to_owned(),
                false,
            );
        }
        if self.transport == "ethernet" && self.ethernet_protocol == "ethercat" {
            if let Some(slave) = self.selected_scanned_slave() {
                let family = slave["deviceFamily"].as_str().unwrap_or("");
                let vendor = slave["vendor"].as_u64();
                let raw_name = slave["name"].as_str().unwrap_or("").trim();
                if family == "tchl" || vendor == Some(u64::from(ethercat_tchl::TCHL_VENDOR_ID)) {
                    let label = if raw_name.is_empty() {
                        "TCHL 关节模组".to_owned()
                    } else {
                        format!("TCHL ({raw_name})")
                    };
                    return (
                        self.external_devices_base().join("TCHL"),
                        "TCHL".to_owned(),
                        label,
                        false,
                    );
                }
                if family == "huayan" {
                    let label = if raw_name.is_empty() {
                        "华沿关节模组".to_owned()
                    } else {
                        format!("华沿 ({raw_name})")
                    };
                    return (
                        self.external_devices_base().join("Huayan"),
                        "Huayan".to_owned(),
                        label,
                        false,
                    );
                }
                if family == "yita" {
                    let label = if raw_name.is_empty()
                        || ethercat_yita::is_default_yita_object_name(raw_name)
                    {
                        "YITA 关节模组".to_owned()
                    } else {
                        format!("YITA ({raw_name})")
                    };
                    return (
                        self.external_devices_base().join("YITA"),
                        "YITA".to_owned(),
                        label,
                        false,
                    );
                }
                if family == "fsaneo" {
                    let label = if raw_name.is_empty() {
                        "FSANeo".to_owned()
                    } else {
                        format!("FSANeo ({raw_name})")
                    };
                    return (
                        self.external_devices_base().join("FSANeo"),
                        "FSANeo".to_owned(),
                        label,
                        false,
                    );
                }
                if self.connected && self.ethercat_pdo_unsupported {
                    let label = if raw_name.is_empty() {
                        "EtherCAT 从站".to_owned()
                    } else {
                        raw_name.to_owned()
                    };
                    return (
                        self.external_devices_base().join("ethercat"),
                        "ethercat".to_owned(),
                        label,
                        false,
                    );
                }
            } else if self.connected && self.ethercat_pdo_unsupported {
                return (
                    self.external_devices_base().join("ethercat"),
                    "ethercat".to_owned(),
                    "EtherCAT 从站".to_owned(),
                    false,
                );
            }
        }
        (
            self.project_device_root(),
            self.project_model_key(),
            self.profile.name.clone(),
            true,
        )
    }

    pub(super) fn device_root(&self) -> PathBuf {
        self.active_device_target().0
    }

    pub(super) fn device_model_key(&self) -> String {
        self.active_device_target().1
    }

    pub(super) fn device_target_name(&self) -> String {
        self.active_device_target().2
    }

    pub(super) fn device_project_bound(&self) -> bool {
        self.active_device_target().3
    }

    pub(super) fn validate_device_sn(&self, value: &Value) -> std::result::Result<(), String> {
        let input = match value {
            Value::Null => "",
            Value::String(sn) => sn,
            _ => return Err("设备 SN 应为文本".into()),
        };
        device_sn::normalize(input)?;
        Ok(())
    }

    pub(super) fn begin_records(&mut self, value: &Value) -> std::result::Result<(), String> {
        let (root, model, target_name, _) = self.active_device_target();
        self.begin_records_for(value, &root, &model, &target_name)
    }

    pub(super) fn ensure_records_for(
        &mut self,
        value: &Value,
        root: &Path,
        model: &str,
        target_name: &str,
    ) -> std::result::Result<(), String> {
        if self.device_session.is_some() {
            return Ok(());
        }
        self.begin_records_for(value, root, model, target_name)
    }

    pub(super) fn begin_records_for(
        &mut self,
        value: &Value,
        root: &Path,
        model: &str,
        target_name: &str,
    ) -> std::result::Result<(), String> {
        let input = match value {
            Value::Null => "",
            Value::String(sn) => sn,
            _ => return Err("设备 SN 应为文本".into()),
        };
        let sn = device_sn::normalize(input)?;
        let db_path = self.records_db_path();
        let logical_dir = root.join(sn.unwrap_or(device_sn::UNASSIGNED));
        let session = DeviceSession::open(
            &db_path,
            logical_dir,
            model,
            sn,
            target_name,
            &self.transport,
        )
        .map_err(|e| format!("无法打开设备记录数据库 {}, {e}", db_path.display()))?;
        self.device_session = Some(session);
        self.last_recording_error = None;
        self.last_device_faults = (
            [0; rt_shared::drive_error::FAULT_WORD_COUNT],
            [0; rt_shared::drive_error::FAULT_WORD_COUNT],
            0,
        );
        self.last_gw_cal_seq = None;
        self.gw_cal_armed = false;
        self.push_log(
            "info",
            LogSource::Connect,
            format!(
                "目标 {} · 设备 SN {} · {}",
                target_name,
                sn.unwrap_or("未填写"),
                db_path.display()
            ),
        );
        Ok(())
    }

    pub(super) fn track_device_faults(&mut self) {
        if !self.connected || self.device_session.is_none() {
            return;
        }
        let (mut faults, warnings) = self.effective_fault_and_warning_masks();
        let mut error = self
            .txpdo_values
            .get("error_code")
            .copied()
            .unwrap_or_default() as u16;
        if self.is_aligning_calibration() {
            let electrical_offset = self.electrical_offset_slot();
            let offset_only = rt_shared::drive_error::words_only_slot(&faults, electrical_offset);
            rt_shared::drive_error::words_clear_slot(&mut faults, electrical_offset);
            if offset_only && !rt_shared::drive_error::words_any(&faults) {
                error = 0;
            }
        }
        let next = (faults, warnings, error);
        if self.last_device_faults != next {
            self.last_device_faults = next;
            let level = if rt_shared::drive_error::words_any(&faults) || error != 0 {
                "error"
            } else if rt_shared::drive_error::words_any(&warnings) {
                "warn"
            } else {
                "info"
            };
            self.push_log(
                level,
                LogSource::Device,
                rt_shared::drive_error::describe_with_diagnostics(
                    self.active_diagnostics_profile(),
                    error,
                    &faults,
                    &warnings,
                ),
            );
        }
    }

    pub(super) fn track_gw_calibration_report(&mut self) {
        if !self.connected || !self.diagnostics.has_frame() {
            return;
        }
        let report = self.diagnostics.gw_calibration_report().cloned();
        let seq = report.as_ref().map_or(0, |r| r.sequence);
        let prev = match self.last_gw_cal_seq {
            Some(prev_seq) => prev_seq,
            None => {
                self.last_gw_cal_seq = Some(seq);
                if !self.gw_cal_armed || seq == 0 {
                    return;
                }
                0
            }
        };
        if seq == 0 || seq == prev {
            return;
        }
        self.last_gw_cal_seq = Some(seq);
        self.gw_cal_armed = false;
        if let Some(report) = report {
            for (level, message) in report.format_log_entries() {
                self.push_log(level, LogSource::Calibration, message);
            }
        }
    }
}
