use rt_shared::device_sn;
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
    sync::OnceLock,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const SDO_CATALOG_JSON: &str = include_str!("../../../../shared/catalog/sdo.json");

#[derive(Clone, Debug)]
pub(super) struct SdoParamCategory {
    pub layer_title: &'static str,
    pub page_title: &'static str,
    pub icon: &'static str,
    pub section_title: String,
    pub page_order: usize,
    pub order: usize,
}

fn sdo_page_meta(page_id: &str) -> (usize, &'static str, &'static str, &'static str) {
    match page_id {
        "actuator" => (0, "硬件", "执行器", "actuator"),
        "board" => (1, "硬件", "驱动板", "board"),
        "algo-current" => (2, "算法", "电流环", "algo-current"),
        "app-control" => (3, "算法", "控制环", "app-control"),
        "algo-modulation" => (4, "算法", "调制器", "algo-modulation"),
        "algo-observer" => (5, "算法", "观测器", "algo-observer"),
        "algo-compensator" => (6, "算法", "补偿器", "algo-compensator"),
        "algo-filter" => (7, "算法", "滤波器", "algo-filter"),
        "app-calibration" => (8, "算法", "校准", "app-calibration"),
        "app-scheduler" => (9, "应用", "调度器", "app-scheduler"),
        "app-state" => (10, "应用", "状态机", "app-state"),
        "app-communication" => (11, "应用", "通信", "app-communication"),
        "app-fault" => (12, "应用", "故障", "app-fault"),
        _ => (99, "应用", "其他", "sliders"),
    }
}

fn sdo_category_table() -> &'static HashMap<u16, SdoParamCategory> {
    static TABLE: OnceLock<HashMap<u16, SdoParamCategory>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut map = HashMap::new();
        let Ok(sections) = serde_json::from_str::<Vec<Value>>(SDO_CATALOG_JSON) else {
            return map;
        };
        let mut seq = 0usize;
        for sec in sections {
            let page_id = sec["displayPage"]
                .as_str()
                .or_else(|| sec["page"].as_str())
                .unwrap_or("");
            let (page_order, layer_title, page_title, icon) = sdo_page_meta(page_id);
            let section_title = sec["title"].as_str().unwrap_or(page_title).to_owned();
            for item in sec["items"].as_array().into_iter().flatten() {
                if let Some(hex) = item["index"].as_str()
                    && let Ok(code) = u16::from_str_radix(hex.trim(), 16)
                {
                    map.insert(
                        code,
                        SdoParamCategory {
                            layer_title,
                            page_title,
                            icon,
                            section_title: section_title.clone(),
                            page_order,
                            order: seq,
                        },
                    );
                    seq += 1;
                }
            }
        }
        map
    })
}

pub(super) fn parse_sdo_index(index: &str) -> Option<u16> {
    let hex = index
        .trim()
        .strip_prefix("0x")
        .or_else(|| index.trim().strip_prefix("0X"))
        .unwrap_or(index.trim());
    u16::from_str_radix(hex, 16).ok()
}

pub(super) fn classify_sdo_index(index: &str) -> Option<&'static SdoParamCategory> {
    let code = parse_sdo_index(index)?;
    sdo_category_table().get(&code)
}

pub(super) fn snapshot_to_sdo_rows(snap: &ParamSnapshotRow) -> Vec<Value> {
    let mut ordered: Vec<(usize, usize, Value)> = snap
        .entries
        .iter()
        .enumerate()
        .map(|(entry_idx, entry)| {
            let (p_ord, item_ord, layer, page, icon, group) = classify_sdo_index(&entry.index)
                .map(|c| {
                    (
                        c.page_order,
                        c.order,
                        c.layer_title,
                        c.page_title,
                        c.icon,
                        c.section_title.as_str(),
                    )
                })
                .unwrap_or((
                    99,
                    10_000 + entry_idx,
                    "应用",
                    "其他",
                    "sliders",
                    "其他参数",
                ));
            let row = serde_json::json!({
                "id": entry.id,
                "index": entry.index,
                "label": entry.name,
                "value": entry.value,
                "unit": entry.unit,
                "layer": layer,
                "page": page,
                "icon": icon,
                "group": group,
            });
            (p_ord, item_ord, row)
        })
        .collect();
    ordered.sort_by_key(|(p_ord, item_ord, _)| (*p_ord, *item_ord));
    ordered.into_iter().map(|(_, _, row)| row).collect()
}

pub(super) const TESTS_DIR: &str = "tests";
pub(super) const BACKUPS_DIR: &str = "backups";
pub(super) const CAPTURES_DIR: &str = "captures";
pub(super) const DOCS_DIR: &str = "docs";
pub(super) const SHARED_DOCS_DIR: &str = "_docs";
const DOC_REFS_FILE: &str = "_refs.json";
const MAX_SESSIONS: i64 = 200;
const MAX_EVENTS: i64 = 500;
const MAX_SNAPSHOTS: i64 = 100;
const MAX_CALIBRATIONS: i64 = 200;
const MAX_SCOPE_SESSIONS: i64 = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ModelSeed {
    pub name: String,
    pub project_path: Option<PathBuf>,
    pub root_dir: PathBuf,
    pub units_root: PathBuf,
    pub mcu_hint: String,
    pub is_external: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShelfModel {
    pub name: String,
    pub project_path: Option<PathBuf>,
    pub project_dir: PathBuf,
    pub units_root: PathBuf,
    pub is_external: bool,
    pub actuator_name: String,
    pub mcu: String,
    pub board_model: String,
    pub rated_current_a: Option<f64>,
    pub max_current_a: Option<f64>,
    pub reducer_ratio: Option<f64>,
    pub rated_output_torque_nm: Option<f64>,
    pub max_output_torque_nm: Option<f64>,
    pub encoder_name: String,
    pub encoder_detail: String,
    pub torque_sensor: Option<String>,
    pub torque_sensor_range_nm: Option<f64>,
    pub units: Vec<ShelfUnitSummary>,
    pub docs: Vec<ModelDocRecord>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ModelDocKind {
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Image,
    Cad,
    Archive,
    Text,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ModelDocRecord {
    pub file_name: String,
    pub ext: String,
    pub path: PathBuf,
    pub kind: ModelDocKind,
    pub bytes: u64,
    pub modified_epoch_sec: u64,
    pub formatted_time: String,
    pub sha256: Option<String>,
    pub shared_ref_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ImportedModelDoc {
    pub file_name: String,
    pub path: PathBuf,
    pub shared_reused: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DeleteDocOutcome {
    DeletedFile,
    RemovedReference,
}

impl ModelDocRecord {
    pub fn is_previewable_image(&self) -> bool {
        matches!(
            self.ext.to_ascii_lowercase().as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
        )
    }
}

impl ShelfModel {
    pub fn assigned_unit_count(&self) -> usize {
        self.units.iter().filter(|u| !u.is_unassigned).count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ShelfUnitSummary {
    pub sn: String,
    pub is_unassigned: bool,
    pub dir: PathBuf,
    pub session_count: u64,
    pub event_count: u64,
    pub error_event_count: u64,
    pub param_snapshot_count: u64,
    pub calibration_count: u64,
    pub db_file_count: usize,
    pub scope_block_count: u64,
    pub scope_sample_count: u64,
    pub test_report_count: usize,
    pub latest_test_verdict: Option<String>,
    pub latest_test_summary: String,
    pub backup_count: usize,
    pub screenshot_count: usize,
    pub recording_count: usize,
    pub total_bytes: u64,
    pub last_activity: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct UnitDetail {
    pub model_name: String,
    pub sn: String,
    pub is_unassigned: bool,
    pub dir: PathBuf,
    pub total_bytes: u64,
    pub last_activity: String,
    pub test_reports: Vec<SavedTestReport>,
    pub captures: Vec<CaptureRecord>,
    pub calibrations: Vec<CalibrationRow>,
    pub backups: Vec<BackupRecord>,
    pub db_files: Vec<DbFileInfo>,
    pub sessions: Vec<SessionRow>,
    pub events: Vec<EventRow>,
    pub param_snapshots: Vec<ParamSnapshotRow>,
    pub scope_sessions: Vec<ScopeSessionRow>,
    pub scope_layouts: Vec<ScopeLayoutRow>,
    pub total_sessions: u64,
    pub total_events: u64,
    pub total_error_events: u64,
    pub total_param_snapshots: u64,
    pub total_calibrations: u64,
    pub total_scope_blocks: u64,
    pub total_scope_samples: u64,
    pub load_errors: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SavedTestReport {
    pub file_name: String,
    pub path: PathBuf,
    pub timestamp_epoch_sec: u64,
    pub formatted_time: String,
    pub suite_title: String,
    pub project: String,
    pub mcu: String,
    pub transport: String,
    pub device_sn: String,
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub skipped: usize,
    pub pending: usize,
    pub required_pending: usize,
    pub optional_pending: usize,
    pub verdict: String,
    pub items: Vec<TestReportItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct TestReportAttachment {
    pub file_name: String,
    pub path: PathBuf,
    pub kind: String,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct TestReportItem {
    pub id: String,
    pub group: String,
    pub title: String,
    pub mode: String,
    pub optional: bool,
    pub status: String,
    pub overridden: bool,
    pub seconds: f64,
    pub criteria: String,
    pub detail: String,
    pub note: String,
    pub attachments: Vec<TestReportAttachment>,
    pub metrics_summary: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct CalibrationRow {
    pub id: i64,
    pub session_id: i64,
    pub recorded_at: String,
    pub workflow: String,
    pub title: String,
    pub variant: Option<String>,
    pub first_row: i64,
    pub end_row: i64,
    pub samples: i64,
    pub columns: Vec<String>,
    pub friction_summary: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CaptureMediaKind {
    Screenshot,
    Recording,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CaptureRecord {
    pub file_name: String,
    pub path: PathBuf,
    pub kind: CaptureMediaKind,
    pub bytes: u64,
    pub modified_epoch_sec: u64,
    pub formatted_time: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct BackupRecord {
    pub name: String,
    pub file_count: usize,
    pub total_bytes: u64,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DbFileInfo {
    pub key: &'static str,
    pub label: &'static str,
    pub rel_path: &'static str,
    pub exists: bool,
    pub bytes: u64,
    pub summary: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct SessionRow {
    pub id: i64,
    pub sn: Option<String>,
    pub project: String,
    pub transport: String,
    pub started_at: String,
    pub connected_at: Option<String>,
    pub ended_at: Option<String>,
    pub samples: i64,
    pub recording_error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct EventRow {
    pub id: i64,
    pub session_id: i64,
    pub recorded_at: String,
    pub time_s: Option<f64>,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ParamSnapshotRow {
    pub id: i64,
    pub session_id: i64,
    pub recorded_at: String,
    pub action: String,
    pub source: String,
    pub entries: Vec<ParamEntry>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ParamEntry {
    pub id: String,
    pub index: String,
    pub name: String,
    pub value: String,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ScopeSessionRow {
    pub session_id: i64,
    pub started_at: String,
    pub blocks: i64,
    pub samples: i64,
    pub start_s: Option<f64>,
    pub end_s: Option<f64>,
    pub duration_s: Option<f64>,
    pub channels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct ScopeLayoutRow {
    pub id: i64,
    pub channels: Vec<String>,
}

pub(super) fn resolve_devices_dir(code_state: &Value) -> Option<PathBuf> {
    if let Some(dir) = code_state["devicesDir"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
    {
        return Some(PathBuf::from(dir));
    }
    let from_project = |path_str: &str| -> Option<PathBuf> {
        let project_dir = Path::new(path_str).parent()?;
        let parent = project_dir.parent()?;
        if parent.file_name().is_some_and(|n| n == "projects") {
            return Some(parent.parent()?.join("devices"));
        }
        None
    };
    if let Some(path_str) = code_state["projectPath"].as_str().filter(|s| !s.is_empty())
        && let Some(dir) = from_project(path_str)
    {
        return Some(dir);
    }
    if let Some(items) = code_state["presets"]["workspaceProjects"].as_array() {
        for item in items {
            if let Some(path_str) = item["path"].as_str().filter(|s| !s.is_empty())
                && let Some(dir) = from_project(path_str)
            {
                return Some(dir);
            }
        }
    }
    None
}

pub(super) fn collect_model_seeds(code_state: &Value) -> Vec<ModelSeed> {
    let mut by_key: BTreeMap<String, ModelSeed> = BTreeMap::new();
    if let Some(items) = code_state["presets"]["workspaceProjects"].as_array() {
        for item in items {
            let Some(path_str) = item["path"].as_str().filter(|s| !s.is_empty()) else {
                continue;
            };
            let path = PathBuf::from(path_str);
            let root_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
            let units_root = root_dir.join("devices");
            let name = item["value"]
                .as_str()
                .or_else(|| item["label"].as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .unwrap_or_else(|| stem_from_project_path(&path));
            let mcu_hint = item["note"].as_str().unwrap_or("").to_owned();
            by_key.insert(
                name.to_ascii_lowercase(),
                ModelSeed {
                    name,
                    project_path: Some(path),
                    root_dir,
                    units_root,
                    mcu_hint,
                    is_external: false,
                },
            );
        }
    }
    if let Some(path_str) = code_state["projectPath"].as_str().filter(|s| !s.is_empty()) {
        let path = PathBuf::from(path_str);
        let root_dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let units_root = root_dir.join("devices");
        let name = code_state["projectName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| stem_from_project_path(&path));
        let mcu_hint = code_state["project"]["board"]["mcu"]
            .as_str()
            .unwrap_or("")
            .to_owned();
        by_key
            .entry(name.to_ascii_lowercase())
            .or_insert(ModelSeed {
                name,
                project_path: Some(path),
                root_dir,
                units_root,
                mcu_hint,
                is_external: false,
            });
    }
    by_key.into_values().collect()
}

fn discover_external_seeds(devices_dir: &Path, existing_keys: &HashSet<String>) -> Vec<ModelSeed> {
    let Ok(rd) = fs::read_dir(devices_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<(String, PathBuf)> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let name = e.file_name().to_str()?.to_owned();
            if name == SHARED_DOCS_DIR || name.starts_with('.') {
                return None;
            }
            Some((name, e.path()))
        })
        .collect();
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    let mut seen = existing_keys.clone();
    for (folder, path) in dirs {
        let mut display = folder.clone();
        if seen.contains(&display.to_ascii_lowercase()) {
            display = format!("{folder} (非工程)");
        }
        if !seen.insert(display.to_ascii_lowercase()) {
            continue;
        }
        out.push(ModelSeed {
            name: display,
            project_path: None,
            root_dir: path.clone(),
            units_root: path,
            mcu_hint: String::new(),
            is_external: true,
        });
    }
    out
}

fn merge_seeds(seeds: &[ModelSeed], devices_dir: Option<&Path>) -> Vec<ModelSeed> {
    let mut all = seeds.to_vec();
    if let Some(dir) = devices_dir {
        let existing: HashSet<String> = all.iter().map(|s| s.name.to_ascii_lowercase()).collect();
        all.extend(discover_external_seeds(dir, &existing));
    }
    all
}

fn stem_from_project_path(path: &Path) -> String {
    let file = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("project");
    rt_shared::project::clean_base_stem(path)
        .or_else(|| file.strip_suffix(".json"))
        .unwrap_or(file)
        .to_owned()
}

pub(super) fn shelf_fingerprint(seeds: &[ModelSeed], devices_dir: Option<&Path>) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    fn hash_meta(h: &mut DefaultHasher, path: &Path) {
        if let Ok(meta) = fs::metadata(path) {
            meta.len().hash(h);
            if let Ok(modified) = meta.modified()
                && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
            {
                dur.as_secs().hash(h);
                dur.subsec_nanos().hash(h);
            }
        }
    }

    fn hash_dir_entries(h: &mut DefaultHasher, dir: &Path) {
        hash_meta(h, dir);
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut names: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_str()?.to_owned();
                Some((name, e.path()))
            })
            .collect();
        names.sort_by(|a, b| a.0.cmp(&b.0));
        names.len().hash(h);
        for (name, path) in names {
            name.hash(h);
            hash_meta(h, &path);
        }
    }

    let mut h = DefaultHasher::new();
    let mut shared_roots = BTreeSet::new();
    if let Some(dir) = devices_dir {
        hash_dir_entries(&mut h, dir);
        shared_roots.insert(dir.to_path_buf());
    }
    let all_seeds = merge_seeds(seeds, devices_dir);
    for seed in &all_seeds {
        seed.name.hash(&mut h);
        seed.is_external.hash(&mut h);
        if let Some(project_path) = &seed.project_path {
            hash_meta(&mut h, project_path);
        }
        if let Some(root) = seed.root_dir.parent() {
            shared_roots.insert(root.to_path_buf());
        }
        hash_dir_entries(&mut h, &seed.root_dir.join(DOCS_DIR));
        hash_meta(&mut h, &seed.units_root);
        let Ok(rd) = fs::read_dir(&seed.units_root) else {
            continue;
        };
        let mut unit_dirs: Vec<(String, PathBuf)> = rd
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .filter_map(|e| Some((e.file_name().to_str()?.to_owned(), e.path())))
            .collect();
        unit_dirs.sort_by(|a, b| a.0.cmp(&b.0));
        unit_dirs.len().hash(&mut h);
        for (sn, udir) in unit_dirs {
            sn.hash(&mut h);
            hash_meta(&mut h, &udir);
            for rel in [
                "logs/logs.sqlite3",
                "logs/logs.sqlite3-wal",
                "parameters/parameters.sqlite3",
                "parameters/parameters.sqlite3-wal",
                "calibration/calibration.sqlite3",
                "calibration/calibration.sqlite3-wal",
                "scope/scope.sqlite3",
                "scope/scope.sqlite3-wal",
            ] {
                hash_meta(&mut h, &udir.join(rel));
            }
            hash_dir_entries(&mut h, &udir.join(TESTS_DIR));
            hash_dir_entries(&mut h, &udir.join(CAPTURES_DIR));
            hash_dir_entries(&mut h, &udir.join(BACKUPS_DIR));
        }
    }
    for root in shared_roots {
        hash_dir_entries(&mut h, &root.join(SHARED_DOCS_DIR));
    }
    h.finish()
}

#[cfg(test)]
pub(super) fn scan_models(seeds: &[ModelSeed], devices_dir: Option<&Path>) -> Vec<ShelfModel> {
    scan_models_with_prev(seeds, devices_dir, &[])
}

pub(super) fn scan_models_with_prev(
    seeds: &[ModelSeed],
    devices_dir: Option<&Path>,
    prev: &[ShelfModel],
) -> Vec<ShelfModel> {
    let all_seeds = merge_seeds(seeds, devices_dir);
    let mut models: Vec<ShelfModel> = all_seeds
        .iter()
        .map(|seed| {
            let prev_units = prev
                .iter()
                .find(|m| m.name == seed.name)
                .map(|m| m.units.as_slice())
                .unwrap_or(&[]);
            scan_single_model(seed, prev_units)
        })
        .collect();
    let mut blob_counts: HashMap<PathBuf, usize> = HashMap::new();
    for model in &models {
        let mut seen_in_model: HashSet<PathBuf> = HashSet::new();
        for doc in &model.docs {
            if doc.sha256.is_some() && seen_in_model.insert(doc.path.clone()) {
                *blob_counts.entry(doc.path.clone()).or_insert(0) += 1;
            }
        }
    }
    for model in &mut models {
        for doc in &mut model.docs {
            if doc.sha256.is_some() {
                doc.shared_ref_count = blob_counts.get(&doc.path).copied().unwrap_or(1);
            }
        }
    }
    models.sort_by(|a, b| {
        let a_tier = model_sort_tier(a);
        let b_tier = model_sort_tier(b);
        a_tier.cmp(&b_tier).then_with(|| a.name.cmp(&b.name))
    });
    models
}

fn model_sort_tier(model: &ShelfModel) -> u8 {
    if model.assigned_unit_count() > 0 {
        0
    } else if !model.units.is_empty() {
        1
    } else {
        2
    }
}

fn external_group_meta(folder: &str) -> (&'static str, &'static str, &'static str) {
    match folder {
        "FSANeo" => ("FSANeo 关节模组", "EtherCAT", "FSANeo"),
        "TCHL" => ("TCHL 伺服驱动", "EtherCAT", "TCHL"),
        "ld_torque" => ("蓝点力矩传感器", "Serial", "串口 / RS-485"),
        "smh_torque" => ("三木禾力矩传感器", "Serial", "串口 / RS-485"),
        "serial" => ("串口外部设备", "Serial", "串口"),
        "ethercat" => ("EtherCAT 从站", "EtherCAT", "EtherCAT"),
        _ => ("非工程连接设备", "", "未归属工程"),
    }
}

fn scan_single_model(seed: &ModelSeed, prev_units: &[ShelfUnitSummary]) -> ShelfModel {
    if seed.is_external {
        let folder_name = seed
            .root_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&seed.name);
        let (actuator_name, mcu, board_model) = external_group_meta(folder_name);
        let units = scan_units(&seed.units_root, true, prev_units);
        let docs = load_model_docs(&seed.root_dir);
        return ShelfModel {
            name: seed.name.clone(),
            project_path: None,
            project_dir: seed.root_dir.clone(),
            units_root: seed.units_root.clone(),
            is_external: true,
            actuator_name: actuator_name.to_owned(),
            mcu: mcu.to_owned(),
            board_model: board_model.to_owned(),
            rated_current_a: None,
            max_current_a: None,
            reducer_ratio: None,
            rated_output_torque_nm: None,
            max_output_torque_nm: None,
            encoder_name: "—".into(),
            encoder_detail: String::new(),
            torque_sensor: None,
            torque_sensor_range_nm: None,
            units,
            docs,
        };
    }
    let project_dir = seed.root_dir.clone();
    let doc = seed
        .project_path
        .as_deref()
        .and_then(|p| fs::read(p).ok())
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .unwrap_or(Value::Null);
    let actuator_name = doc["actuator"]["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| seed.name.clone());
    let mcu = doc["board"]["mcu"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| seed.mcu_hint.clone());
    let raw_board_name = doc["board"]["name"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let raw_board_model = doc["board"]["boardModel"]
        .as_str()
        .filter(|s| !s.is_empty())
        .unwrap_or("");
    let board_model = if raw_board_name.starts_with("NEO_") {
        strip_neo_board_suffix(raw_board_name).to_owned()
    } else if !raw_board_model.is_empty() && !raw_board_model.eq_ignore_ascii_case("NEO") {
        raw_board_model.to_owned()
    } else if !raw_board_name.is_empty() {
        raw_board_name.to_owned()
    } else {
        raw_board_model.to_owned()
    };
    let rated_current_a = doc["board"]["power"]["ratedCurrentA"]
        .as_f64()
        .or_else(|| doc["actuator"]["motor"]["ratedCurrentA"].as_f64());
    let max_current_a = doc["board"]["power"]["maxCurrentA"]
        .as_f64()
        .or_else(|| doc["actuator"]["motor"]["maxCurrentA"].as_f64());
    let reducer_ratio = doc["actuator"]["reducer"]["ratio"].as_f64();
    let rated_output_torque_nm = doc["actuator"]["reducer"]["ratedOutputTorqueNm"].as_f64();
    let max_output_torque_nm = doc["actuator"]["reducer"]["maxOutputTorqueNm"].as_f64();
    let (encoder_name, encoder_detail) = parse_encoder_info(&doc["actuator"]["sensors"]);
    let torque_node = &doc["actuator"]["sensors"]["torqueSensor"];
    let torque_present = torque_node["torqueCapability"].as_str() == Some("present");
    let torque_sensor = torque_present.then(|| {
        let raw = torque_node["torqueSensorModel"]
            .as_str()
            .or_else(|| torque_node["model"].as_str())
            .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
            .unwrap_or("已配置");
        format_torque_sensor_label(raw)
    });
    let torque_sensor_range_nm = torque_present
        .then(|| {
            torque_node["torqueSensorRangeNm"]
                .as_f64()
                .filter(|v| v.is_finite() && *v > 0.0)
                .or_else(|| {
                    doc["firmware"]["modules"]["app-control"]["parameters"]["torqueLimitNm"]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                })
                .or(max_output_torque_nm.filter(|v| v.is_finite() && *v > 0.0))
        })
        .flatten();
    let units = scan_units(&seed.units_root, false, prev_units);
    let docs = load_model_docs(&project_dir);
    ShelfModel {
        name: seed.name.clone(),
        project_path: seed.project_path.clone(),
        project_dir,
        units_root: seed.units_root.clone(),
        is_external: false,
        actuator_name,
        mcu,
        board_model,
        rated_current_a,
        max_current_a,
        reducer_ratio,
        rated_output_torque_nm,
        max_output_torque_nm,
        encoder_name,
        encoder_detail,
        torque_sensor,
        torque_sensor_range_nm,
        units,
        docs,
    }
}

fn format_encoder_brand(raw: &str) -> String {
    if raw.starts_with("MC_ENCODER_GW") {
        "弓望".into()
    } else if raw.starts_with("MC_ENCODER_JG") {
        "金刚".into()
    } else {
        raw.strip_prefix("MC_ENCODER_").unwrap_or(raw).to_owned()
    }
}

fn parse_encoder_info(sensors: &Value) -> (String, String) {
    let m_node = &sensors["motorEncoder"];
    let o_node = &sensors["outputEncoder"];
    let m_present = m_node["encoderCapability"].as_str() == Some("present");
    let o_present = o_node["outputEncoderCapability"].as_str() == Some("present");
    let m_model = m_present
        .then(|| {
            m_node["motorEncoderModel"]
                .as_str()
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        })
        .flatten();
    let o_model = o_present
        .then(|| {
            o_node["outputEncoderModel"]
                .as_str()
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none"))
        })
        .flatten();
    let m_bits = m_present.then(|| m_node["encoderBits"].as_u64()).flatten();
    let o_bits = o_present
        .then(|| o_node["outputEncoderBits"].as_u64())
        .flatten();

    let name = match (m_model, o_model) {
        (Some(m), Some(o)) => {
            let mb = format_encoder_brand(m);
            let ob = format_encoder_brand(o);
            if mb == ob { mb } else { format!("{mb} / {ob}") }
        }
        (Some(m), None) => format_encoder_brand(m),
        (None, Some(o)) => format_encoder_brand(o),
        (None, None) => "无".into(),
    };

    let mut details = Vec::new();
    if m_present {
        details.push(match m_bits {
            Some(b) => format!("电机轴 {b} bit"),
            None => "电机轴".into(),
        });
    }
    if o_present {
        details.push(match o_bits {
            Some(b) => format!("输出轴 {b} bit"),
            None => "输出轴".into(),
        });
    }
    (name, details.join(" · "))
}

fn strip_neo_board_suffix(name: &str) -> &str {
    for suffix in ["_KW", "_LD", "_SMH", "_XH"] {
        if let Some(stem) = name.strip_suffix(suffix) {
            return stem;
        }
    }
    name
}

fn format_torque_sensor_label(raw: &str) -> String {
    match raw {
        "MC_TOR_SENSOR_KW" | "KW" => "坤维".into(),
        "MC_TOR_SENSOR_LD" | "LD" => "蓝点".into(),
        "MC_TOR_SENSOR_SMH" | "SMH" => "三木禾".into(),
        "MC_TOR_SENSOR_XH" | "XH" => "星汇".into(),
        other => other
            .strip_prefix("MC_TOR_SENSOR_")
            .unwrap_or(other)
            .to_owned(),
    }
}

fn scan_units(
    devices_root: &Path,
    skip_docs_dir: bool,
    prev_units: &[ShelfUnitSummary],
) -> Vec<ShelfUnitSummary> {
    let Ok(entries) = fs::read_dir(devices_root) else {
        return Vec::new();
    };
    let mut units = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if skip_docs_dir
            && (name == SHARED_DOCS_DIR
                || (name.eq_ignore_ascii_case(DOCS_DIR)
                    && !path.join("logs/logs.sqlite3").is_file()))
        {
            continue;
        }
        let is_unassigned = name == device_sn::UNASSIGNED;
        if !is_unassigned && !matches!(device_sn::normalize(&name), Ok(Some(sn)) if sn == name) {
            continue;
        }
        let prev = prev_units.iter().find(|u| u.sn == name);
        units.push(scan_unit_summary(&path, &name, is_unassigned, prev));
    }
    units.sort_by(|a, b| compare_unit_sn(&a.sn, a.is_unassigned, &b.sn, b.is_unassigned));
    units
}

fn scan_unit_summary(
    dir: &Path,
    sn: &str,
    is_unassigned: bool,
    prev: Option<&ShelfUnitSummary>,
) -> ShelfUnitSummary {
    let logs_path = dir.join("logs").join("logs.sqlite3");
    let params_path = dir.join("parameters").join("parameters.sqlite3");
    let cal_path = dir.join("calibration").join("calibration.sqlite3");
    let scope_path = dir.join(device_sn::SCOPE_DIR).join("scope.sqlite3");
    let db_file_count = [&logs_path, &params_path, &cal_path, &scope_path]
        .iter()
        .filter(|p| p.is_file())
        .count();

    let mut session_count = 0u64;
    let mut event_count = 0u64;
    let mut error_event_count = 0u64;
    let mut last_activity = String::new();

    if logs_path.is_file() {
        if let Ok(db) = open_ro_db(&logs_path) {
            session_count = query_u64_opt(&db, "SELECT COUNT(*) FROM sessions")
                .unwrap_or_else(|| prev.map_or(0, |p| p.session_count));
            event_count = query_u64_opt(&db, "SELECT COUNT(*) FROM events")
                .unwrap_or_else(|| prev.map_or(0, |p| p.event_count));
            error_event_count = query_u64_opt(
                &db,
                "SELECT COUNT(*) FROM events WHERE level IN ('error','danger')",
            )
            .unwrap_or_else(|| prev.map_or(0, |p| p.error_event_count));
            if let Some(ts) = query_string(&db, "SELECT MAX(started_at) FROM sessions") {
                update_latest_ts(&mut last_activity, &ts);
            }
        } else if let Some(p) = prev {
            session_count = p.session_count;
            event_count = p.event_count;
            error_event_count = p.error_event_count;
            update_latest_ts(&mut last_activity, &p.last_activity);
        }
    }

    let param_snapshot_count = if params_path.is_file() {
        open_ro_db(&params_path)
            .ok()
            .and_then(|db| query_u64_opt(&db, "SELECT COUNT(*) FROM snapshots"))
            .unwrap_or_else(|| prev.map_or(0, |p| p.param_snapshot_count))
    } else {
        0
    };

    let calibration_count = if cal_path.is_file() {
        open_ro_db(&cal_path)
            .ok()
            .and_then(|db| {
                if let Some(ts) = query_string(&db, "SELECT MAX(recorded_at) FROM runs") {
                    update_latest_ts(&mut last_activity, &ts);
                }
                query_u64_opt(&db, "SELECT COUNT(*) FROM runs")
            })
            .unwrap_or_else(|| prev.map_or(0, |p| p.calibration_count))
    } else {
        0
    };

    let (scope_block_count, scope_sample_count) = if scope_path.is_file() {
        open_ro_db(&scope_path)
            .ok()
            .and_then(|db| {
                let blocks = query_u64_opt(&db, "SELECT COUNT(*) FROM blocks")?;
                let samples = query_u64_opt(&db, "SELECT COALESCE(SUM(nrows), 0) FROM blocks")?;
                Some((blocks, samples))
            })
            .unwrap_or_else(|| prev.map_or((0, 0), |p| (p.scope_block_count, p.scope_sample_count)))
    } else {
        (0, 0)
    };

    let reports = load_test_reports(&dir.join(TESTS_DIR));
    let test_report_count = reports.len();
    let (latest_test_verdict, latest_test_summary) = if let Some(first) = reports.first() {
        update_latest_ts(&mut last_activity, &first.formatted_time);
        (
            Some(first.verdict.clone()),
            format!("{}/{} 通过", first.passed, first.total),
        )
    } else {
        (None, String::new())
    };

    let backup_count = fs::read_dir(dir.join(BACKUPS_DIR))
        .ok()
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
                .count()
        })
        .unwrap_or(0);

    let captures = load_captures(&dir.join(CAPTURES_DIR));
    let screenshot_count = captures
        .iter()
        .filter(|c| c.kind == CaptureMediaKind::Screenshot)
        .count();
    let recording_count = captures
        .iter()
        .filter(|c| c.kind == CaptureMediaKind::Recording)
        .count();
    if let Some(first) = captures.first() {
        update_latest_ts(&mut last_activity, &first.formatted_time);
    }

    let total_bytes = dir_total_bytes(dir);
    if last_activity.is_empty()
        && let Ok(meta) = fs::metadata(dir)
        && let Ok(modified) = meta.modified()
        && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
    {
        last_activity = format_epoch_utc(dur.as_secs());
    }

    ShelfUnitSummary {
        sn: sn.to_owned(),
        is_unassigned,
        dir: dir.to_path_buf(),
        session_count,
        event_count,
        error_event_count,
        param_snapshot_count,
        calibration_count,
        db_file_count,
        scope_block_count,
        scope_sample_count,
        test_report_count,
        latest_test_verdict,
        latest_test_summary,
        backup_count,
        screenshot_count,
        recording_count,
        total_bytes,
        last_activity,
    }
}

pub(super) fn load_unit_detail(model_name: &str, dir: &Path, sn: &str) -> UnitDetail {
    let is_unassigned = sn == device_sn::UNASSIGNED;
    let mut load_errors = Vec::new();
    let mut last_activity = String::new();

    let test_reports = load_test_reports(&dir.join(TESTS_DIR));
    if let Some(first) = test_reports.first() {
        update_latest_ts(&mut last_activity, &first.formatted_time);
    }

    let captures = load_captures(&dir.join(CAPTURES_DIR));
    if let Some(first) = captures.first() {
        update_latest_ts(&mut last_activity, &first.formatted_time);
    }

    let backups = load_backups(&dir.join(BACKUPS_DIR));

    let logs_path = dir.join("logs").join("logs.sqlite3");
    let params_path = dir.join("parameters").join("parameters.sqlite3");
    let cal_path = dir.join("calibration").join("calibration.sqlite3");
    let scope_path = dir.join(device_sn::SCOPE_DIR).join("scope.sqlite3");

    let mut sessions = Vec::new();
    let mut events = Vec::new();
    let mut total_sessions = 0u64;
    let mut total_events = 0u64;
    let mut total_error_events = 0u64;
    let mut session_started_map: BTreeMap<i64, String> = BTreeMap::new();

    if logs_path.is_file() {
        match open_ro_db(&logs_path) {
            Ok(db) => {
                total_sessions = query_u64(&db, "SELECT COUNT(*) FROM sessions");
                total_events = query_u64(&db, "SELECT COUNT(*) FROM events");
                total_error_events = query_u64(
                    &db,
                    "SELECT COUNT(*) FROM events WHERE level IN ('error','danger')",
                );
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, sn, project, transport, started_at, connected_at, ended_at, samples, recording_error \
                     FROM sessions ORDER BY id DESC LIMIT ?1",
                ) && let Ok(rows) = stmt.query_map([MAX_SESSIONS], |r| {
                    Ok(SessionRow {
                        id: r.get(0)?,
                        sn: r.get(1)?,
                        project: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        transport: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        started_at: format_iso_ts(&r.get::<_, Option<String>>(4)?.unwrap_or_default()),
                        connected_at: r.get::<_, Option<String>>(5)?.map(|s| format_iso_ts(&s)),
                        ended_at: r.get::<_, Option<String>>(6)?.map(|s| format_iso_ts(&s)),
                        samples: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                        recording_error: r.get(8)?,
                    })
                }) {
                    for row in rows.flatten() {
                        update_latest_ts(&mut last_activity, &row.started_at);
                        session_started_map.insert(row.id, row.started_at.clone());
                        sessions.push(row);
                    }
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, session_id, recorded_at, time_s, level, source, message \
                     FROM events ORDER BY id DESC LIMIT ?1",
                ) && let Ok(rows) = stmt.query_map([MAX_EVENTS], |r| {
                    Ok(EventRow {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        recorded_at: format_iso_ts(
                            &r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        ),
                        time_s: r.get(3)?,
                        level: r
                            .get::<_, Option<String>>(4)?
                            .unwrap_or_else(|| "info".into()),
                        source: r.get::<_, Option<String>>(5)?.unwrap_or_default(),
                        message: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
                    })
                }) {
                    events.extend(rows.flatten());
                }
            }
            Err(err) => load_errors.push(format!("logs.sqlite3: {err}")),
        }
    }

    let mut param_snapshots = Vec::new();
    let mut total_param_snapshots = 0u64;
    if params_path.is_file() {
        match open_ro_db(&params_path) {
            Ok(db) => {
                total_param_snapshots = query_u64(&db, "SELECT COUNT(*) FROM snapshots");
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, session_id, recorded_at, action, source, entries_json \
                     FROM snapshots ORDER BY id DESC LIMIT ?1",
                ) && let Ok(rows) = stmt.query_map([MAX_SNAPSHOTS], |r| {
                    let entries_raw: String = r.get::<_, Option<String>>(5)?.unwrap_or_default();
                    Ok(ParamSnapshotRow {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        recorded_at: format_iso_ts(
                            &r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        ),
                        action: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        source: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                        entries: parse_param_entries(&entries_raw),
                    })
                }) {
                    for row in rows.flatten() {
                        update_latest_ts(&mut last_activity, &row.recorded_at);
                        param_snapshots.push(row);
                    }
                }
            }
            Err(err) => load_errors.push(format!("parameters.sqlite3: {err}")),
        }
    }

    let mut calibrations = Vec::new();
    let mut total_calibrations = 0u64;
    if cal_path.is_file() {
        match open_ro_db(&cal_path) {
            Ok(db) => {
                total_calibrations = query_u64(&db, "SELECT COUNT(*) FROM runs");
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, session_id, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json \
                     FROM runs ORDER BY id DESC LIMIT ?1",
                ) && let Ok(rows) = stmt.query_map([MAX_CALIBRATIONS], |r| {
                    let workflow: String = r.get::<_, Option<String>>(3)?.unwrap_or_default();
                    let first_row: i64 = r.get::<_, Option<i64>>(5)?.unwrap_or(0);
                    let end_row: i64 = r.get::<_, Option<i64>>(6)?.unwrap_or(0);
                    let friction_raw: Option<String> = r.get(7)?;
                    let curve_raw: Option<String> = r.get(8)?;
                    let (title, columns) = parse_curve_meta(&workflow, curve_raw.as_deref());
                    let friction_summary = friction_raw.as_deref().and_then(summarize_friction_json);
                    Ok(CalibrationRow {
                        id: r.get(0)?,
                        session_id: r.get(1)?,
                        recorded_at: format_iso_ts(&r.get::<_, Option<String>>(2)?.unwrap_or_default()),
                        workflow,
                        title,
                        variant: r.get(4)?,
                        first_row,
                        end_row,
                        samples: (end_row - first_row).max(0),
                        columns,
                        friction_summary,
                    })
                }) {
                    for row in rows.flatten() {
                        update_latest_ts(&mut last_activity, &row.recorded_at);
                        calibrations.push(row);
                    }
                }
            }
            Err(err) => load_errors.push(format!("calibration.sqlite3: {err}")),
        }
    }

    let mut scope_sessions = Vec::new();
    let mut scope_layouts = Vec::new();
    let mut total_scope_blocks = 0u64;
    let mut total_scope_samples = 0u64;
    if scope_path.is_file() {
        match open_ro_db(&scope_path) {
            Ok(db) => {
                total_scope_blocks = query_u64(&db, "SELECT COUNT(*) FROM blocks");
                total_scope_samples = query_u64(&db, "SELECT COALESCE(SUM(nrows), 0) FROM blocks");
                let mut layout_map: BTreeMap<i64, Vec<String>> = BTreeMap::new();
                if let Ok(mut stmt) =
                    db.prepare("SELECT id, channels_json FROM layouts ORDER BY id")
                    && let Ok(rows) = stmt.query_map([], |r| {
                        let id: i64 = r.get(0)?;
                        let raw: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
                        let channels =
                            serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default();
                        Ok((id, channels))
                    })
                {
                    for (id, channels) in rows.flatten() {
                        layout_map.insert(id, channels.clone());
                        scope_layouts.push(ScopeLayoutRow { id, channels });
                    }
                }
                let mut session_channels: BTreeMap<i64, Vec<String>> = BTreeMap::new();
                if let Ok(mut stmt) = db.prepare(
                    "SELECT DISTINCT session_id, layout_id FROM blocks ORDER BY session_id DESC, layout_id ASC",
                ) && let Ok(rows) = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)))
                {
                    for (sid, lid) in rows.flatten() {
                        let entry = session_channels.entry(sid).or_default();
                        if let Some(chs) = layout_map.get(&lid) {
                            for ch in chs {
                                if !entry.contains(ch) {
                                    entry.push(ch.clone());
                                }
                            }
                        }
                    }
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT session_id, COUNT(*), COALESCE(SUM(nrows), 0), MIN(start_s), MAX(end_s) \
                     FROM blocks GROUP BY session_id ORDER BY session_id DESC LIMIT ?1",
                ) && let Ok(rows) = stmt.query_map([MAX_SCOPE_SESSIONS], |r| {
                    let sid: i64 = r.get(0)?;
                    let start_s: Option<f64> = r.get(3)?;
                    let end_s: Option<f64> = r.get(4)?;
                    Ok(ScopeSessionRow {
                        session_id: sid,
                        started_at: session_started_map.get(&sid).cloned().unwrap_or_default(),
                        blocks: r.get(1)?,
                        samples: r.get(2)?,
                        start_s,
                        end_s,
                        duration_s: start_s.zip(end_s).map(|(a, b)| (b - a).max(0.0)),
                        channels: session_channels.remove(&sid).unwrap_or_default(),
                    })
                }) {
                    scope_sessions.extend(rows.flatten());
                }
            }
            Err(err) => load_errors.push(format!("scope.sqlite3: {err}")),
        }
    }

    let tests_bytes = dir_total_bytes(&dir.join(TESTS_DIR));
    let tests_summary = if !backups.is_empty() {
        format!("{} 份报告 · {} 组备份", test_reports.len(), backups.len())
    } else if let Some(first) = test_reports.first() {
        let verdict = match first.verdict.as_str() {
            "pass" => "通过",
            "fail" => "失败",
            _ => "未完成",
        };
        format!("{} 份报告 · {verdict}", test_reports.len())
    } else {
        "0 份报告".to_owned()
    };
    let capture_shots = captures
        .iter()
        .filter(|c| c.kind == CaptureMediaKind::Screenshot)
        .count();
    let capture_recs = captures
        .iter()
        .filter(|c| c.kind == CaptureMediaKind::Recording)
        .count();
    let capture_bytes: u64 = captures.iter().map(|c| c.bytes).sum();

    let db_files = vec![
        DbFileInfo {
            key: "tests",
            label: "测试",
            rel_path: "tests/",
            exists: !test_reports.is_empty() || !backups.is_empty(),
            bytes: tests_bytes,
            summary: tests_summary,
        },
        DbFileInfo {
            key: "captures",
            label: "截屏录屏",
            rel_path: "captures/",
            exists: !captures.is_empty(),
            bytes: capture_bytes,
            summary: format!("{capture_shots} 截屏 · {capture_recs} 录屏"),
        },
        DbFileInfo {
            key: "parameters",
            label: "参数",
            rel_path: "parameters/parameters.sqlite3",
            exists: params_path.is_file(),
            bytes: file_len(&params_path),
            summary: format!("{total_param_snapshots} 份快照"),
        },
        DbFileInfo {
            key: "calibrations",
            label: "校准",
            rel_path: "calibration/calibration.sqlite3",
            exists: cal_path.is_file(),
            bytes: file_len(&cal_path),
            summary: format!("{total_calibrations} 次校准"),
        },
        DbFileInfo {
            key: "logs",
            label: "日志",
            rel_path: "logs/logs.sqlite3",
            exists: logs_path.is_file(),
            bytes: file_len(&logs_path),
            summary: format!("{total_sessions} 会话 · {total_events} 事件"),
        },
        DbFileInfo {
            key: "scope",
            label: "示波器",
            rel_path: "scope/scope.sqlite3",
            exists: scope_path.is_file(),
            bytes: file_len(&scope_path),
            summary: format!(
                "{total_scope_blocks} 块 · {} 点",
                format_compact_count(total_scope_samples)
            ),
        },
    ];

    let total_bytes = dir_total_bytes(dir);
    if last_activity.is_empty()
        && let Ok(meta) = fs::metadata(dir)
        && let Ok(modified) = meta.modified()
        && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
    {
        last_activity = format_epoch_utc(dur.as_secs());
    }

    UnitDetail {
        model_name: model_name.to_owned(),
        sn: sn.to_owned(),
        is_unassigned,
        dir: dir.to_path_buf(),
        total_bytes,
        last_activity,
        test_reports,
        captures,
        calibrations,
        backups,
        db_files,
        sessions,
        events,
        param_snapshots,
        scope_sessions,
        scope_layouts,
        total_sessions,
        total_events,
        total_error_events,
        total_param_snapshots,
        total_calibrations,
        total_scope_blocks,
        total_scope_samples,
        load_errors,
    }
}

pub(super) fn create_unit_dir(
    units_root: &Path,
    is_external: bool,
    raw_sn: &str,
) -> Result<String, String> {
    let sn = device_sn::normalize(raw_sn)?.ok_or_else(|| "请输入有效的设备编号 (SN)".to_owned())?;
    if is_external
        && (sn.eq_ignore_ascii_case(DOCS_DIR) || sn.eq_ignore_ascii_case(SHARED_DOCS_DIR))
    {
        return Err("此名称与资料目录冲突, 请更换设备编号 (SN)".to_owned());
    }
    let unit_dir = units_root.join(sn);
    fs::create_dir_all(unit_dir.join(TESTS_DIR))
        .map_err(|e| format!("创建设备编号目录失败: {e}"))?;
    Ok(sn.to_owned())
}

pub(crate) fn allocate_test_report_stem(
    unit_dir: &Path,
    ts: u64,
) -> Result<(PathBuf, String), String> {
    let tests_dir = unit_dir.join(TESTS_DIR);
    fs::create_dir_all(&tests_dir).map_err(|e| format!("创建测试目录失败: {e}"))?;
    let stamp = format_epoch_filename(ts);
    let mut stem = format!("report-{stamp}");
    let mut seq = 1u32;
    while tests_dir.join(format!("{stem}.json")).exists() {
        stem = format!("report-{stamp}-{seq}");
        seq += 1;
    }
    Ok((tests_dir, stem))
}

pub(crate) fn save_test_report_with_stem(
    tests_dir: &Path,
    stem: &str,
    report_json: &Value,
    report_md: &str,
) -> Result<(PathBuf, PathBuf), String> {
    fs::create_dir_all(tests_dir).map_err(|e| format!("创建测试目录失败: {e}"))?;
    let json_path = tests_dir.join(format!("{stem}.json"));
    let md_path = tests_dir.join(format!("{stem}.md"));
    let pretty = serde_json::to_string_pretty(report_json).map_err(|e| e.to_string())?;
    fs::write(&json_path, format!("{pretty}\n")).map_err(|e| format!("写入测试 JSON 失败: {e}"))?;
    fs::write(&md_path, report_md).map_err(|e| format!("写入测试 Markdown 失败: {e}"))?;
    Ok((json_path, md_path))
}

#[cfg(test)]
pub(crate) fn save_test_report_to_unit(
    unit_dir: &Path,
    report_json: &Value,
    report_md: &str,
) -> Result<(PathBuf, PathBuf), String> {
    let ts = report_json["timestampEpochSec"]
        .as_u64()
        .unwrap_or_else(now_epoch_secs);
    let (tests_dir, stem) = allocate_test_report_stem(unit_dir, ts)?;
    save_test_report_with_stem(&tests_dir, &stem, report_json, report_md)
}

pub(super) fn import_test_report(unit_dir: &Path, source_path: &Path) -> Result<PathBuf, String> {
    let bytes = fs::read(source_path).map_err(|e| format!("读取报告文件失败: {e}"))?;
    let doc: Value =
        serde_json::from_slice(&bytes).map_err(|e| format!("报告 JSON 解析失败: {e}"))?;
    if !is_test_report_doc(&doc) {
        return Err("不是有效的测试报告 JSON (需包含 summary 和 items)".into());
    }
    let tests_dir = unit_dir.join(TESTS_DIR);
    fs::create_dir_all(&tests_dir).map_err(|e| format!("创建测试目录失败: {e}"))?;
    let base_stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("imported-report");
    let mut candidate = tests_dir.join(format!("{base_stem}.json"));
    let mut seq = 1u32;
    while candidate.exists() {
        candidate = tests_dir.join(format!("{base_stem}-{seq}.json"));
        seq += 1;
    }
    fs::write(&candidate, bytes).map_err(|e| format!("写入测试目录失败: {e}"))?;
    Ok(candidate)
}

fn is_test_report_doc(doc: &Value) -> bool {
    doc["items"].is_array() && doc["summary"].is_object()
}

fn load_test_reports(tests_dir: &Path) -> Vec<SavedTestReport> {
    let Ok(entries) = fs::read_dir(tests_dir) else {
        return Vec::new();
    };
    let mut reports = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file()
            || !path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        {
            continue;
        }
        let Ok(bytes) = fs::read(&path) else {
            continue;
        };
        let Ok(doc) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if !is_test_report_doc(&doc) {
            continue;
        }
        if let Some(report) = parse_test_report(&path, &doc) {
            reports.push(report);
        }
    }
    reports.sort_by(|a, b| {
        b.timestamp_epoch_sec
            .cmp(&a.timestamp_epoch_sec)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    reports
}

fn parse_test_report(path: &Path, doc: &Value) -> Option<SavedTestReport> {
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("report.json")
        .to_owned();
    let ts = doc["timestampEpochSec"].as_u64().unwrap_or_else(|| {
        fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0)
    });
    let sum = &doc["summary"];
    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let items: Vec<TestReportItem> = doc["items"]
        .as_array()?
        .iter()
        .map(|it| {
            let attachments = it["attachments"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|a| {
                            let raw_path = a["path"].as_str()?;
                            let resolved = {
                                let p = PathBuf::from(raw_path);
                                if p.is_absolute() { p } else { base_dir.join(p) }
                            };
                            let file_name = a["fileName"]
                                .as_str()
                                .map(str::to_owned)
                                .or_else(|| {
                                    resolved
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .map(str::to_owned)
                                })
                                .unwrap_or_else(|| "attachment".into());
                            let kind = a["kind"].as_str().unwrap_or("file").to_owned();
                            let bytes = a["bytes"].as_u64().unwrap_or(0);
                            Some(TestReportAttachment {
                                file_name,
                                path: resolved,
                                kind,
                                bytes,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            TestReportItem {
                id: it["id"].as_str().unwrap_or("").to_owned(),
                group: it["group"].as_str().unwrap_or("").to_owned(),
                title: it["title"]
                    .as_str()
                    .or_else(|| it["id"].as_str())
                    .unwrap_or("")
                    .to_owned(),
                mode: it["mode"].as_str().unwrap_or("").to_owned(),
                optional: it["optional"].as_bool().unwrap_or(false),
                status: it["status"].as_str().unwrap_or("pending").to_owned(),
                overridden: it["overridden"].as_bool().unwrap_or(false),
                seconds: it["seconds"].as_f64().unwrap_or(0.0),
                criteria: it["criteria"].as_str().unwrap_or("").to_owned(),
                detail: it["detail"].as_str().unwrap_or("").to_owned(),
                note: it["note"].as_str().unwrap_or("").to_owned(),
                attachments,
                metrics_summary: summarize_json_object(&it["metrics"]),
            }
        })
        .collect();
    let total = sum["total"]
        .as_u64()
        .map(|v| v as usize)
        .unwrap_or(items.len());
    let passed = sum["passed"].as_u64().unwrap_or(0) as usize;
    let failed = sum["failed"].as_u64().unwrap_or(0) as usize;
    let skipped = sum["skipped"].as_u64().unwrap_or(0) as usize;
    let pending = sum["pending"].as_u64().unwrap_or(0) as usize;
    let required_pending = sum["requiredPending"].as_u64().unwrap_or(0) as usize;
    let optional_pending = sum["optionalPending"].as_u64().unwrap_or(0) as usize;
    let verdict = if failed > 0 {
        "fail".to_owned()
    } else if required_pending > 0 || (passed == 0 && pending > 0) {
        "incomplete".to_owned()
    } else {
        "pass".to_owned()
    };
    Some(SavedTestReport {
        file_name,
        path: path.to_path_buf(),
        timestamp_epoch_sec: ts,
        formatted_time: if ts > 0 {
            format_epoch_utc(ts)
        } else {
            "—".into()
        },
        suite_title: doc["suiteTitle"]
            .as_str()
            .unwrap_or("实机验收测试")
            .to_owned(),
        project: doc["project"].as_str().unwrap_or("").to_owned(),
        mcu: doc["mcu"].as_str().unwrap_or("").to_owned(),
        transport: doc["transport"].as_str().unwrap_or("").to_owned(),
        device_sn: doc["deviceSn"].as_str().unwrap_or("").to_owned(),
        total,
        passed,
        failed,
        skipped,
        pending,
        required_pending,
        optional_pending,
        verdict,
        items,
    })
}

fn classify_capture_ext(ext: &str) -> Option<CaptureMediaKind> {
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" => Some(CaptureMediaKind::Screenshot),
        "mp4" | "mov" | "webm" | "mkv" | "avi" => Some(CaptureMediaKind::Recording),
        _ => None,
    }
}

pub(super) fn load_captures(captures_dir: &Path) -> Vec<CaptureRecord> {
    let Ok(entries) = fs::read_dir(captures_dir) else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let Some(kind) = classify_capture_ext(ext) else {
            continue;
        };
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata().ok();
        let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let modified_epoch_sec = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let formatted_time = if modified_epoch_sec > 0 {
            format_epoch_utc(modified_epoch_sec)
        } else {
            "—".into()
        };
        records.push(CaptureRecord {
            file_name,
            path,
            kind,
            bytes,
            modified_epoch_sec,
            formatted_time,
        });
    }
    records.sort_by(|a, b| {
        b.modified_epoch_sec
            .cmp(&a.modified_epoch_sec)
            .then_with(|| b.file_name.cmp(&a.file_name))
    });
    records
}

pub(super) fn import_capture(unit_dir: &Path, source_path: &Path) -> Result<PathBuf, String> {
    let ext = source_path
        .extension()
        .and_then(|s| s.to_str())
        .filter(|e| classify_capture_ext(e).is_some())
        .ok_or_else(|| "仅支持 PNG, JPG, WebP, BMP 图片或 MP4, MOV, WebM 视频".to_owned())?;
    if !source_path.is_file() {
        return Err("所选文件不存在".to_owned());
    }
    let captures_dir = unit_dir.join(CAPTURES_DIR);
    fs::create_dir_all(&captures_dir).map_err(|e| format!("创建截屏录屏目录失败: {e}"))?;
    let stem = source_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("capture");
    let mut dest = captures_dir.join(format!("{stem}.{ext}"));
    let mut seq = 1u32;
    while dest.exists() {
        dest = captures_dir.join(format!("{stem}_{seq}.{ext}"));
        seq += 1;
    }
    fs::copy(source_path, &dest).map_err(|e| format!("导入媒体文件失败: {e}"))?;
    Ok(dest)
}

pub(super) fn delete_capture(unit_dir: &Path, path: &Path) -> Result<(), String> {
    let captures_dir = unit_dir.join(CAPTURES_DIR);
    let canon_dir =
        fs::canonicalize(&captures_dir).map_err(|e| format!("无法访问截屏录屏目录: {e}"))?;
    let canon_file = fs::canonicalize(path).map_err(|e| format!("无法定位待删除文件: {e}"))?;
    if !canon_file.starts_with(&canon_dir) || !canon_file.is_file() {
        return Err("仅允许删除当前样品目录下的截屏或录屏文件".to_owned());
    }
    fs::remove_file(&canon_file).map_err(|e| format!("删除文件失败: {e}"))
}

fn classify_doc_ext(ext: &str) -> ModelDocKind {
    match ext.to_ascii_lowercase().as_str() {
        "pdf" => ModelDocKind::Pdf,
        "doc" | "docx" | "odt" | "rtf" | "wps" => ModelDocKind::Document,
        "xls" | "xlsx" | "csv" | "ods" => ModelDocKind::Spreadsheet,
        "ppt" | "pptx" | "odp" => ModelDocKind::Presentation,
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "svg" => ModelDocKind::Image,
        "step" | "stp" | "iges" | "igs" | "dxf" | "dwg" | "stl" | "3mf" | "sch" | "pcb"
        | "kicad_sch" | "kicad_pcb" => ModelDocKind::Cad,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" => ModelDocKind::Archive,
        "md" | "txt" | "json" | "yaml" | "yml" | "xml" | "toml" | "ini" | "log" | "eds" | "esi" => {
            ModelDocKind::Text
        }
        _ => ModelDocKind::Other,
    }
}

fn default_doc_manifest_version() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct ModelDocRef {
    file_name: String,
    blob: String,
    sha256: String,
    #[serde(default)]
    added_at: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModelDocManifest {
    #[serde(default = "default_doc_manifest_version")]
    version: u32,
    #[serde(default)]
    docs: Vec<ModelDocRef>,
}

pub(super) fn shared_docs_dir(project_dir: &Path) -> PathBuf {
    project_dir
        .parent()
        .unwrap_or(project_dir)
        .join(SHARED_DOCS_DIR)
}

pub(super) fn preferred_docs_dir(project_dir: &Path, docs: &[ModelDocRecord]) -> PathBuf {
    let docs_dir = project_dir.join(DOCS_DIR);
    let has_local_file = docs.iter().any(|d| d.sha256.is_none());
    let has_shared_file = docs.iter().any(|d| d.sha256.is_some());
    if !has_local_file && has_shared_file {
        let shared = shared_docs_dir(project_dir);
        if shared.is_dir() {
            return shared;
        }
    }
    if docs_dir.is_dir() {
        docs_dir
    } else {
        project_dir.to_path_buf()
    }
}

fn is_ignored_doc_name(name: &str) -> bool {
    name == DOC_REFS_FILE
        || name.starts_with("~$")
        || name.eq_ignore_ascii_case(".ds_store")
        || name.eq_ignore_ascii_case("thumbs.db")
        || name.eq_ignore_ascii_case("desktop.ini")
}

fn is_safe_single_name(name: &str) -> bool {
    if name.is_empty() || name == DOC_REFS_FILE {
        return false;
    }
    let mut comps = Path::new(name).components();
    matches!(
        (comps.next(), comps.next()),
        (Some(Component::Normal(_)), None)
    )
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn sha256_bytes(bytes: &[u8]) -> String {
    hex_encode(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref())
}

fn sha256_file(path: &Path) -> Result<(String, u64), String> {
    let mut file = fs::File::open(path).map_err(|e| format!("读取资料文件失败: {e}"))?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("读取资料文件失败: {e}"))?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
        total += n as u64;
    }
    Ok((hex_encode(ctx.finish().as_ref()), total))
}

fn now_epoch_sec() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_doc_manifest(docs_dir: &Path) -> ModelDocManifest {
    let path = docs_dir.join(DOC_REFS_FILE);
    fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ModelDocManifest>(&bytes).ok())
        .unwrap_or_default()
}

fn write_doc_manifest(docs_dir: &Path, manifest: &ModelDocManifest) -> Result<(), String> {
    let manifest_path = docs_dir.join(DOC_REFS_FILE);
    if manifest.docs.is_empty() {
        if manifest_path.exists() {
            fs::remove_file(&manifest_path).map_err(|e| format!("更新型号资料索引失败: {e}"))?;
        }
        let _ = fs::remove_dir(docs_dir);
        return Ok(());
    }
    fs::create_dir_all(docs_dir).map_err(|e| format!("创建型号资料目录失败: {e}"))?;
    let json = serde_json::to_string_pretty(manifest)
        .map_err(|e| format!("序列化型号资料索引失败: {e}"))?;
    fs::write(&manifest_path, json).map_err(|e| format!("保存型号资料索引失败: {e}"))
}

pub(super) fn load_model_docs(project_dir: &Path) -> Vec<ModelDocRecord> {
    let docs_dir = project_dir.join(DOCS_DIR);
    let shared_dir = shared_docs_dir(project_dir);
    let mut records = Vec::new();
    let mut seen_names = HashSet::new();

    let manifest = read_doc_manifest(&docs_dir);
    for entry in manifest.docs {
        if !is_safe_single_name(&entry.file_name) || !is_safe_single_name(&entry.blob) {
            continue;
        }
        let blob_path = shared_dir.join(&entry.blob);
        let Ok(meta) = fs::metadata(&blob_path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if !seen_names.insert(entry.file_name.to_lowercase()) {
            continue;
        }
        let ext = Path::new(&entry.file_name)
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_owned();
        let kind = classify_doc_ext(&ext);
        let bytes = meta.len();
        let modified_epoch_sec = if entry.added_at > 0 {
            entry.added_at
        } else {
            meta.modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0)
        };
        let formatted_time = if modified_epoch_sec > 0 {
            format_epoch_utc(modified_epoch_sec)
        } else {
            "—".into()
        };
        records.push(ModelDocRecord {
            file_name: entry.file_name,
            ext,
            path: blob_path,
            kind,
            bytes,
            modified_epoch_sec,
            formatted_time,
            sha256: Some(entry.sha256),
            shared_ref_count: 1,
        });
    }

    if let Ok(entries) = fs::read_dir(&docs_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_doc_name(&file_name) || !seen_names.insert(file_name.to_lowercase()) {
                continue;
            }
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_owned();
            let kind = classify_doc_ext(&ext);
            let meta = entry.metadata().ok();
            let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_epoch_sec = meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let formatted_time = if modified_epoch_sec > 0 {
                format_epoch_utc(modified_epoch_sec)
            } else {
                "—".into()
            };
            records.push(ModelDocRecord {
                file_name,
                ext,
                path,
                kind,
                bytes,
                modified_epoch_sec,
                formatted_time,
                sha256: None,
                shared_ref_count: 1,
            });
        }
    }

    records.sort_by(|a, b| {
        b.modified_epoch_sec
            .cmp(&a.modified_epoch_sec)
            .then_with(|| a.file_name.to_lowercase().cmp(&b.file_name.to_lowercase()))
    });
    records
}

fn sanitize_doc_file_name(raw_name: &str) -> (String, String) {
    let base = Path::new(raw_name)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(raw_name)
        .trim();
    let cleaned: String = base
        .chars()
        .filter(|c| {
            !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() {
        return ("document".into(), String::new());
    }
    let p = Path::new(cleaned);
    let stem = p
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("document")
        .to_owned();
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .unwrap_or("")
        .to_owned();
    (stem, ext)
}

fn format_doc_name(stem: &str, ext: &str, suffix: Option<u32>) -> String {
    match (suffix, ext.is_empty()) {
        (None, true) => stem.to_owned(),
        (None, false) => format!("{stem}.{ext}"),
        (Some(n), true) => format!("{stem}_{n}"),
        (Some(n), false) => format!("{stem}_{n}.{ext}"),
    }
}

fn unique_doc_path(dir: &Path, raw_name: &str) -> PathBuf {
    let (stem, ext) = sanitize_doc_file_name(raw_name);
    let mut candidate = dir.join(format_doc_name(&stem, &ext, None));
    let mut seq = 1u32;
    while candidate.exists()
        || candidate
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(DOC_REFS_FILE))
    {
        candidate = dir.join(format_doc_name(&stem, &ext, Some(seq)));
        seq += 1;
    }
    candidate
}

fn unique_model_doc_name(docs_dir: &Path, manifest: &ModelDocManifest, raw_name: &str) -> String {
    let mut taken: HashSet<String> = manifest
        .docs
        .iter()
        .map(|d| d.file_name.to_lowercase())
        .collect();
    taken.insert(DOC_REFS_FILE.to_owned());
    if let Ok(entries) = fs::read_dir(docs_dir) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|t| t.is_file()) {
                taken.insert(entry.file_name().to_string_lossy().to_lowercase());
            }
        }
    }
    let (stem, ext) = sanitize_doc_file_name(raw_name);
    let mut candidate = format_doc_name(&stem, &ext, None);
    let mut seq = 1u32;
    while taken.contains(&candidate.to_lowercase()) {
        candidate = format_doc_name(&stem, &ext, Some(seq));
        seq += 1;
    }
    candidate
}

fn find_current_model_doc_by_hash(
    project_dir: &Path,
    sha256: &str,
    byte_len: u64,
) -> Option<String> {
    let docs_dir = project_dir.join(DOCS_DIR);
    let shared_dir = shared_docs_dir(project_dir);
    let manifest = read_doc_manifest(&docs_dir);
    for entry in &manifest.docs {
        if entry.sha256 == sha256
            && is_safe_single_name(&entry.blob)
            && shared_dir.join(&entry.blob).is_file()
        {
            return Some(entry.file_name.clone());
        }
    }
    if let Ok(entries) = fs::read_dir(&docs_dir) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_doc_name(&file_name) {
                continue;
            }
            if entry.metadata().ok().is_some_and(|m| m.len() == byte_len)
                && sha256_file(&entry.path())
                    .ok()
                    .is_some_and(|(h, _)| h == sha256)
            {
                return Some(file_name);
            }
        }
    }
    None
}

fn find_shared_blob_by_hash(shared_dir: &Path, sha256: &str, byte_len: u64) -> Option<String> {
    let entries = fs::read_dir(shared_dir).ok()?;
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_doc_name(&name) || !is_safe_single_name(&name) {
            continue;
        }
        if entry.metadata().ok().is_some_and(|m| m.len() == byte_len)
            && sha256_file(&entry.path())
                .ok()
                .is_some_and(|(h, _)| h == sha256)
        {
            return Some(name);
        }
    }
    None
}

fn promote_sibling_legacy_docs(
    project_dir: &Path,
    blob_name: &str,
    sha256: &str,
    byte_len: u64,
) -> bool {
    let Some(projects_root) = project_dir.parent() else {
        return false;
    };
    let canon_self = fs::canonicalize(project_dir).ok();
    let Ok(siblings) = fs::read_dir(projects_root) else {
        return false;
    };
    let mut promoted = false;
    for sib in siblings.flatten() {
        if !sib.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if sib.file_name() == SHARED_DOCS_DIR {
            continue;
        }
        let sib_dir = sib.path();
        if canon_self
            .as_ref()
            .zip(fs::canonicalize(&sib_dir).ok().as_ref())
            .is_some_and(|(a, b)| a == b)
            || sib_dir == project_dir
        {
            continue;
        }
        let sib_docs = sib_dir.join(DOCS_DIR);
        let Ok(doc_entries) = fs::read_dir(&sib_docs) else {
            continue;
        };
        let mut manifest = read_doc_manifest(&sib_docs);
        let mut to_remove = Vec::new();
        for entry in doc_entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if is_ignored_doc_name(&file_name) || !is_safe_single_name(&file_name) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.len() != byte_len {
                continue;
            }
            let path = entry.path();
            if sha256_file(&path).ok().is_some_and(|(h, _)| h == sha256) {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or_else(now_epoch_sec);
                if !manifest
                    .docs
                    .iter()
                    .any(|d| d.file_name.eq_ignore_ascii_case(&file_name))
                {
                    manifest.docs.push(ModelDocRef {
                        file_name,
                        blob: blob_name.to_owned(),
                        sha256: sha256.to_owned(),
                        added_at: mtime,
                    });
                }
                to_remove.push(path);
            }
        }
        if !to_remove.is_empty() && write_doc_manifest(&sib_docs, &manifest).is_ok() {
            for old_path in to_remove {
                let _ = fs::remove_file(old_path);
            }
            promoted = true;
        }
    }
    promoted
}

fn count_blob_references(project_dir: &Path, blob_name: &str) -> usize {
    let Some(projects_root) = project_dir.parent() else {
        return read_doc_manifest(&project_dir.join(DOCS_DIR))
            .docs
            .iter()
            .filter(|d| d.blob == blob_name)
            .count();
    };
    let Ok(entries) = fs::read_dir(projects_root) else {
        return 0;
    };
    let mut total = 0usize;
    for entry in entries.flatten() {
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        if entry.file_name() == SHARED_DOCS_DIR {
            continue;
        }
        let manifest = read_doc_manifest(&entry.path().join(DOCS_DIR));
        total += manifest.docs.iter().filter(|d| d.blob == blob_name).count();
    }
    total
}

fn import_model_doc_with_writer(
    project_dir: &Path,
    raw_name: &str,
    sha256: String,
    byte_len: u64,
    write_blob: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<ImportedModelDoc, String> {
    if let Some(existing) = find_current_model_doc_by_hash(project_dir, &sha256, byte_len) {
        return Err(format!("当前型号已存在相同资料: {existing}"));
    }
    let shared_dir = shared_docs_dir(project_dir);
    let (blob_name, mut reused) =
        if let Some(existing_blob) = find_shared_blob_by_hash(&shared_dir, &sha256, byte_len) {
            (existing_blob, true)
        } else {
            fs::create_dir_all(&shared_dir).map_err(|e| format!("创建共享资料目录失败: {e}"))?;
            let dest = unique_doc_path(&shared_dir, raw_name);
            write_blob(&dest)?;
            let name = dest
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or_else(|| "共享资料文件名无效".to_owned())?
                .to_owned();
            (name, false)
        };
    if promote_sibling_legacy_docs(project_dir, &blob_name, &sha256, byte_len) {
        reused = true;
    }
    let docs_dir = project_dir.join(DOCS_DIR);
    let mut manifest = read_doc_manifest(&docs_dir);
    let display_name = unique_model_doc_name(&docs_dir, &manifest, raw_name);
    manifest.docs.push(ModelDocRef {
        file_name: display_name.clone(),
        blob: blob_name.clone(),
        sha256,
        added_at: now_epoch_sec(),
    });
    write_doc_manifest(&docs_dir, &manifest)?;
    Ok(ImportedModelDoc {
        file_name: display_name,
        path: shared_dir.join(blob_name),
        shared_reused: reused,
    })
}

pub(super) fn import_model_doc(
    project_dir: &Path,
    source_path: &Path,
) -> Result<ImportedModelDoc, String> {
    if source_path.is_dir() {
        return Err("暂不支持直接上传文件夹, 请选择具体文件".to_owned());
    }
    if !source_path.is_file() {
        return Err("所选资料文件不存在".to_owned());
    }
    let docs_dir = project_dir.join(DOCS_DIR);
    if let (Ok(canon_docs), Ok(canon_src)) =
        (fs::canonicalize(&docs_dir), fs::canonicalize(source_path))
        && canon_src.parent() == Some(canon_docs.as_path())
    {
        return Err("该文件已在当前型号资料目录中".to_owned());
    }
    let raw_name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let (sha256, byte_len) = sha256_file(source_path)?;
    import_model_doc_with_writer(project_dir, raw_name, sha256, byte_len, |dest| {
        fs::copy(source_path, dest)
            .map(|_| ())
            .map_err(|e| format!("复制资料文件失败: {e}"))
    })
}

pub(super) fn import_model_doc_bytes(
    project_dir: &Path,
    raw_name: &str,
    bytes: &[u8],
) -> Result<ImportedModelDoc, String> {
    let sha256 = sha256_bytes(bytes);
    let byte_len = bytes.len() as u64;
    import_model_doc_with_writer(project_dir, raw_name, sha256, byte_len, |dest| {
        fs::write(dest, bytes).map_err(|e| format!("保存资料文件失败: {e}"))
    })
}

pub(super) fn delete_model_doc(
    project_dir: &Path,
    path: &Path,
) -> Result<DeleteDocOutcome, String> {
    let docs_dir = project_dir.join(DOCS_DIR);
    let canon_dir =
        fs::canonicalize(&docs_dir).map_err(|e| format!("无法访问型号资料目录: {e}"))?;
    let parent = path
        .parent()
        .ok_or_else(|| "仅允许删除当前型号资料目录下的文件".to_owned())?;
    let canon_parent =
        fs::canonicalize(parent).map_err(|_| "仅允许删除当前型号资料目录下的文件".to_owned())?;
    if canon_parent != canon_dir {
        return Err("仅允许删除当前型号资料目录下的文件".to_owned());
    }
    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|name| is_safe_single_name(name))
        .ok_or_else(|| "仅允许删除当前型号资料目录下的文件".to_owned())?;

    let mut manifest = read_doc_manifest(&docs_dir);
    if let Some(pos) = manifest.docs.iter().position(|d| d.file_name == file_name) {
        let removed = manifest.docs.remove(pos);
        write_doc_manifest(&docs_dir, &manifest)?;
        if is_safe_single_name(&removed.blob)
            && count_blob_references(project_dir, &removed.blob) == 0
        {
            let shared_dir = shared_docs_dir(project_dir);
            let blob_path = shared_dir.join(&removed.blob);
            if blob_path.is_file() {
                fs::remove_file(&blob_path).map_err(|e| format!("删除资料文件失败: {e}"))?;
            }
            let _ = fs::remove_dir(&shared_dir);
            return Ok(DeleteDocOutcome::DeletedFile);
        }
        return Ok(DeleteDocOutcome::RemovedReference);
    }

    let canon_file = fs::canonicalize(path).map_err(|e| format!("无法定位待删除资料: {e}"))?;
    if !canon_file.starts_with(&canon_dir) || !canon_file.is_file() {
        return Err("仅允许删除当前型号资料目录下的文件".to_owned());
    }
    fs::remove_file(&canon_file).map_err(|e| format!("删除资料文件失败: {e}"))?;
    let _ = fs::remove_dir(&docs_dir);
    Ok(DeleteDocOutcome::DeletedFile)
}

fn load_backups(backups_dir: &Path) -> Vec<BackupRecord> {
    let Ok(entries) = fs::read_dir(backups_dir) else {
        return Vec::new();
    };
    let mut records = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !entry.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let mut file_count = 0usize;
        let mut total_bytes = 0u64;
        for f in fs::read_dir(&path).into_iter().flatten().flatten() {
            if let Ok(meta) = f.metadata()
                && meta.is_file()
            {
                file_count += 1;
                total_bytes += meta.len();
            }
        }
        let summary = fs::read(path.join("verification.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .map(|doc| summarize_json_object(&doc))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("{file_count} 个备份文件"));
        records.push(BackupRecord {
            name,
            file_count,
            total_bytes,
            summary,
        });
    }
    records.sort_by(|a, b| b.name.cmp(&a.name));
    records
}

fn parse_enum_code(val: &Value) -> Option<i64> {
    match val {
        Value::Bool(b) => Some(i64::from(*b)),
        Value::Number(n) => n
            .as_i64()
            .or_else(|| n.as_u64().and_then(|u| i64::try_from(u).ok()))
            .or_else(|| {
                n.as_f64()
                    .filter(|f| f.is_finite() && f.fract() == 0.0)
                    .map(|f| f as i64)
            }),
        Value::String(s) => {
            let trimmed = s.trim();
            trimmed.parse::<i64>().ok().or_else(|| {
                trimmed
                    .parse::<f64>()
                    .ok()
                    .filter(|f| f.is_finite() && f.fract() == 0.0)
                    .map(|f| f as i64)
            })
        }
        _ => None,
    }
}

fn resolve_sdo_enum_label(code: u16, val: &Value) -> Option<&'static str> {
    let id = parse_enum_code(val)?;
    match code {
        0x110B | 0x2201 => match id {
            0 => Some("无"),
            _ => u8::try_from(id)
                .ok()
                .and_then(rt_shared::model::status::ntc_model_label),
        },
        0x1207 => match id {
            0 => Some("无"),
            _ => u8::try_from(id)
                .ok()
                .and_then(rt_shared::model::status::torque_sensor_label),
        },
        0x1203 => match id {
            0 => Some("关闭"),
            1 => Some("残余力矩记忆"),
            2 => Some("动态滞回"),
            _ => None,
        },
        0x210C | 0x3103 | 0x420C => match id {
            0 => Some("关闭"),
            1 => Some("开启"),
            _ => None,
        },
        0x3104 => match id {
            0 => Some("强拖"),
            1 => Some("有感"),
            2 => Some("无感"),
            _ => None,
        },
        0x6101 => match id {
            1 => Some("磁链"),
            2 => Some("滑模"),
            _ => None,
        },
        0x6102 => match id {
            0 => Some("强拖"),
            1 => Some("高频注入"),
            _ => None,
        },
        _ => None,
    }
}

fn normalize_sdo_param_name(code: Option<u16>, raw: &str) -> String {
    let trimmed = raw.trim();
    match code {
        Some(0x1203) => return "上报补偿".into(),
        Some(0x9202) if trimmed.contains("峰值") => return "强拖峰值速度".into(),
        _ => {}
    }
    for (open, close) in [('(', ')'), ('\u{ff08}', '\u{ff09}')] {
        if let Some(without_close) = trimmed.strip_suffix(close)
            && let Some(pos) = without_close.rfind(open)
        {
            let prefix = without_close[..pos].trim_end();
            if !prefix.is_empty() {
                return prefix.to_owned();
            }
        }
    }
    trimmed.to_owned()
}

fn parse_param_entries(raw: &str) -> Vec<ParamEntry> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    items
        .into_iter()
        .map(|it| {
            let index = it["index"].as_str().unwrap_or("").to_owned();
            let code = parse_sdo_index(&index);
            let raw_name = it["name"]
                .as_str()
                .or_else(|| it["id"].as_str())
                .unwrap_or("");
            let value = code
                .and_then(|c| resolve_sdo_enum_label(c, &it["value"]))
                .map(str::to_owned)
                .unwrap_or_else(|| format_json_scalar(&it["value"]));
            ParamEntry {
                id: it["id"].as_str().unwrap_or("").to_owned(),
                index,
                name: normalize_sdo_param_name(code, raw_name),
                value,
                unit: it["unit"].as_str().unwrap_or("").to_owned(),
            }
        })
        .collect()
}

fn parse_curve_meta(workflow: &str, raw: Option<&str>) -> (String, Vec<String>) {
    let default_title = workflow_display_name(workflow).to_owned();
    let Some(raw) = raw else {
        return (default_title, Vec::new());
    };
    let Ok(doc) = serde_json::from_str::<Value>(raw) else {
        return (default_title, Vec::new());
    };
    let title = doc["title"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or(default_title);
    let columns = doc["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|c| {
            c["label"]
                .as_str()
                .or_else(|| c["id"].as_str())
                .map(str::to_owned)
        })
        .collect();
    (title, columns)
}

fn workflow_display_name(workflow: &str) -> &str {
    match workflow {
        "encoder_joint" => "编码器校准",
        "electrical_zero" => "电角度零位校准",
        "friction_id" => "摩擦辨识",
        "torque_ripple" => "负载力矩倍频辨识",
        "load_torque_zero" => "力矩传感器零位校准",
        other => other,
    }
}

fn summarize_friction_json(raw: &str) -> Option<String> {
    let doc: Value = serde_json::from_str(raw).ok()?;
    let mut parts = Vec::new();
    for (key, label) in [
        ("coulombPos", "正库仑"),
        ("coulombNeg", "负库仑"),
        ("viscousPos", "正粘滞"),
        ("viscousNeg", "负粘滞"),
        ("stiffness", "刚度"),
        ("damping", "阻尼"),
        ("r2", "R2"),
    ] {
        if let Some(v) = doc[key].as_f64() {
            parts.push(format!("{label} {v:.4}"));
        }
    }
    if parts.is_empty() {
        let fallback = summarize_json_object(&doc);
        (!fallback.is_empty()).then_some(fallback)
    } else {
        Some(parts.join(" · "))
    }
}

fn summarize_json_object(val: &Value) -> String {
    let Some(map) = val.as_object() else {
        return String::new();
    };
    let mut parts = Vec::new();
    for (k, v) in map.iter().take(6) {
        if v.is_null() || v.is_object() || v.is_array() {
            continue;
        }
        parts.push(format!("{k}={}", format_json_scalar(v)));
    }
    parts.join(", ")
}

fn format_json_scalar(val: &Value) -> String {
    match val {
        Value::Null => "—".into(),
        Value::Bool(b) => if *b { "true" } else { "false" }.into(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else if let Some(f) = n.as_f64() {
                format_compact_float(f)
            } else {
                n.to_string()
            }
        }
        Value::String(s) => s.clone(),
        _ => val.to_string(),
    }
}

fn format_compact_float(v: f64) -> String {
    if !v.is_finite() {
        return "—".into();
    }
    crate::ui::format::format_smart_num(v)
}

fn open_ro_db(path: &Path) -> Result<Connection, String> {
    if !path.is_file() {
        return Err("文件不存在".into());
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| e.to_string())?;
    let _ = db.busy_timeout(Duration::from_millis(600));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");
    Ok(db)
}

fn query_u64_opt(db: &Connection, sql: &str) -> Option<u64> {
    db.query_row(sql, [], |r| r.get::<_, i64>(0))
        .ok()
        .map(|v| v.max(0) as u64)
}

fn query_u64(db: &Connection, sql: &str) -> u64 {
    query_u64_opt(db, sql).unwrap_or(0)
}

fn query_string(db: &Connection, sql: &str) -> Option<String> {
    db.query_row(sql, [], |r| r.get::<_, Option<String>>(0))
        .ok()
        .flatten()
        .map(|s| format_iso_ts(&s))
}

fn update_latest_ts(slot: &mut String, candidate: &str) {
    let trimmed = candidate.trim();
    if !trimmed.is_empty() && trimmed != "—" && trimmed > slot.as_str() {
        *slot = trimmed.to_owned();
    }
}

pub(super) fn format_iso_ts(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 19 {
        s.chars().take(19).collect::<String>().replace('T', " ")
    } else {
        s.to_owned()
    }
}

pub(super) fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.2} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub(super) fn format_compact_count(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 10_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn file_len(path: &Path) -> u64 {
    fs::metadata(path).map(|m| m.len()).unwrap_or(0)
}

fn dir_total_bytes(root: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let p = entry.path();
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file()
                && let Ok(meta) = entry.metadata()
            {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

#[cfg(test)]
fn now_epoch_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn civil_from_days(days_since_epoch: i64) -> (i64, u32, u32) {
    let z = days_since_epoch + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    (year, m as u32, d as u32)
}

pub(super) fn format_epoch_utc(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02}")
}

fn format_epoch_filename(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}{month:02}{day:02}-{hour:02}{min:02}{sec:02}")
}

fn compare_unit_sn(a: &str, a_unassigned: bool, b: &str, b_unassigned: bool) -> Ordering {
    a_unassigned
        .cmp(&b_unassigned)
        .then_with(|| natural_cmp(a, b))
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut ia = a.chars().peekable();
    let mut ib = b.chars().peekable();
    loop {
        match (ia.peek(), ib.peek()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(&c) = ia.peek()
                    && c.is_ascii_digit()
                {
                    na.push(c);
                    ia.next();
                }
                let mut nb = String::new();
                while let Some(&c) = ib.peek()
                    && c.is_ascii_digit()
                {
                    nb.push(c);
                    ib.next();
                }
                let pa = na.trim_start_matches('0');
                let pb = nb.trim_start_matches('0');
                let cmp = pa.len().cmp(&pb.len()).then_with(|| pa.cmp(pb));
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
            (Some(_), Some(_)) => {
                let ca = ia.next().unwrap().to_ascii_lowercase();
                let cb = ib.next().unwrap().to_ascii_lowercase();
                if ca != cb {
                    return ca.cmp(&cb);
                }
            }
        }
    }
}

pub(super) fn distinct_report_groups(report: &SavedTestReport) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in &report.items {
        if !item.group.is_empty() && seen.insert(item.group.clone()) {
            out.push(item.group.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_project(root: &Path, name: &str, mcu: &str, sensor: Option<&str>) -> PathBuf {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{name}.rtcode.json"));
        let torque = match sensor {
            Some(model) => json!({
                "torqueCapability": "present",
                "torqueSensorModel": model,
                "torqueSensorInterface": "rs485"
            }),
            None => json!({"torqueCapability": "absent"}),
        };
        let doc = json!({
            "schema": "actuator-project/v1",
            "schemaVersion": 1,
            "name": name,
            "board": {
                "mcu": mcu,
                "boardModel": "NEO",
                "power": { "busVoltageV": 48.0, "ratedCurrentA": 10.0, "maxCurrentA": 30.0 }
            },
            "actuator": {
                "motor": { "ratedCurrentA": 10.5, "maxCurrentA": 32.0 },
                "reducer": { "ratio": 51.0, "ratedOutputTorqueNm": 25.0, "maxOutputTorqueNm": 50.0 },
                "sensors": { "torqueSensor": torque }
            }
        });
        fs::write(&file, doc.to_string()).unwrap();
        file
    }

    fn populate_unit_dbs(unit_dir: &Path, sn: &str, project: &str) {
        fs::create_dir_all(unit_dir.join("logs")).unwrap();
        fs::create_dir_all(unit_dir.join("parameters")).unwrap();
        fs::create_dir_all(unit_dir.join("calibration")).unwrap();
        fs::create_dir_all(unit_dir.join("scope")).unwrap();

        let logs = Connection::open(unit_dir.join("logs/logs.sqlite3")).unwrap();
        logs.execute_batch(
            "CREATE TABLE sessions (id INTEGER PRIMARY KEY, sn TEXT, project TEXT NOT NULL, transport TEXT NOT NULL, started_at TEXT NOT NULL, connected_at TEXT, ended_at TEXT, samples INTEGER NOT NULL DEFAULT 0, recording_error TEXT);
             CREATE TABLE events (id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL, recorded_at TEXT NOT NULL, time_s REAL, level TEXT, source TEXT, message TEXT);
             INSERT INTO sessions VALUES (1001, '1', 'NEO_75H_KW', 'jlink', '2026-12-20T10:00:00+08:00', '2026-12-20T10:00:01+08:00', '2026-12-20T10:05:00+08:00', 500, NULL);
             INSERT INTO events VALUES (1, 1001, '2026-12-20 10:00:01', 0.1, 'info', 'device', 'connected');
             INSERT INTO events VALUES (2, 1001, '2026-12-20 10:01:30', 90.0, 'warn', 'connect', 'retry');
             INSERT INTO events VALUES (3, 1001, '2026-12-20 10:02:00', 120.0, 'error', 'device', 'overvoltage');",
        )
        .unwrap();
        let _ = (sn, project);

        let params = Connection::open(unit_dir.join("parameters/parameters.sqlite3")).unwrap();
        params
            .execute_batch(
                "CREATE TABLE snapshots (id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL, recorded_at TEXT NOT NULL, action TEXT, source TEXT, entries_json TEXT NOT NULL);
                 INSERT INTO snapshots VALUES (10, 1001, '2026-12-20T10:00:02+08:00', 'sdo.refresh', 'firmware', '[{\"id\":\"sdo.1101\",\"index\":\"0x1101\",\"name\":\"相电阻\",\"value\":0.15,\"unit\":\"Ω\"}]');",
            )
            .unwrap();

        let cal = Connection::open(unit_dir.join("calibration/calibration.sqlite3")).unwrap();
        cal.execute_batch(
            "CREATE TABLE runs (id INTEGER PRIMARY KEY, session_id INTEGER NOT NULL, recorded_at TEXT NOT NULL, workflow TEXT NOT NULL, variant TEXT, first_row INTEGER NOT NULL, end_row INTEGER NOT NULL, friction_json TEXT, curve_json TEXT);
             INSERT INTO runs VALUES (5, 1001, '2026-12-20T10:01:00+08:00', 'electrical_zero', NULL, 10, 210, NULL, '{\"title\":\"电角度零位校准\",\"columns\":[{\"id\":\"iq_a\",\"label\":\"q 轴电流\"}]}');",
        )
        .unwrap();

        let scope = Connection::open(unit_dir.join("scope/scope.sqlite3")).unwrap();
        scope
            .execute_batch(
                "CREATE TABLE layouts (id INTEGER PRIMARY KEY, channels_json TEXT NOT NULL UNIQUE);
                 CREATE TABLE blocks (session_id INTEGER NOT NULL, first_row INTEGER NOT NULL, nrows INTEGER NOT NULL, start_s REAL, end_s REAL, layout_id INTEGER NOT NULL, codec TEXT NOT NULL, payload BLOB NOT NULL, PRIMARY KEY (session_id, first_row)) WITHOUT ROWID;
                 INSERT INTO layouts VALUES (1, '[\"bus_voltage_v\",\"iq_a\"]');
                 INSERT INTO blocks VALUES (1001, 0, 500, 1.0, 3.5, 1, 'v1', X'00');",
            )
            .unwrap();
    }

    #[test]
    fn scans_models_sorts_units_naturally_and_reads_all_databases() {
        let tmp = tempfile::tempdir().unwrap();
        let p_a = make_project(tmp.path(), "NEO_45E", "STM32H745", None);
        let p_b = make_project(tmp.path(), "NEO_75H_KW", "STM32H745", Some("KW"));
        let b_dir = p_b.parent().unwrap();
        populate_unit_dbs(&b_dir.join("devices/10"), "10", "NEO_75H_KW");
        populate_unit_dbs(&b_dir.join("devices/2"), "2", "NEO_75H_KW");
        populate_unit_dbs(
            &b_dir.join("devices/_unassigned"),
            "_unassigned",
            "NEO_75H_KW",
        );

        let report = json!({
            "schema": "abd-foc-hardware-test-report/v1",
            "timestampEpochSec": 1_797_767_200u64,
            "suiteTitle": "实机验收测试",
            "project": "NEO_75H_KW",
            "mcu": "STM32H745",
            "transport": "jlink",
            "deviceSn": "2",
            "summary": { "total": 2, "passed": 2, "failed": 0, "skipped": 0, "pending": 0, "requiredPending": 0, "optionalPending": 0, "ok": true },
            "items": [
                { "id": "comm_pdo_test", "group": "comm", "title": "PDO 通信", "mode": "auto", "optional": false, "status": "pass", "overridden": false, "seconds": 0.4, "criteria": "200 Hz", "detail": "200 Hz ok", "note": "", "metrics": { "hz": 200 } },
                { "id": "comm_sdo_test", "group": "comm", "title": "SDO 通信", "mode": "auto", "optional": false, "status": "pass", "overridden": false, "seconds": 0.2, "criteria": "rw", "detail": "ok", "note": "", "metrics": null }
            ]
        });
        save_test_report_to_unit(&b_dir.join("devices/2"), &report, "# Report").unwrap();

        let code = json!({
            "projectName": "NEO_45E",
            "projectPath": p_a,
            "presets": {
                "workspaceProjects": [
                    { "value": "NEO_45E", "path": p_a, "label": "NEO_45E", "note": "STM32H745" },
                    { "value": "NEO_75H_KW", "path": p_b, "label": "NEO_75H_KW", "note": "STM32H745" }
                ]
            }
        });
        let seeds = collect_model_seeds(&code);
        let models = scan_models(&seeds, None);
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].name, "NEO_75H_KW");
        assert_eq!(models[0].torque_sensor.as_deref(), Some("坤维"));
        let sns: Vec<&str> = models[0].units.iter().map(|u| u.sn.as_str()).collect();
        assert_eq!(sns, vec!["2", "10", "_unassigned"]);
        assert_eq!(models[0].units[0].test_report_count, 1);
        assert_eq!(models[0].units[0].db_file_count, 4);
        assert_eq!(
            models[0].units[0].latest_test_verdict.as_deref(),
            Some("pass")
        );

        let motor_r = classify_sdo_index("0x1101").expect("0x1101 should classify");
        assert_eq!(motor_r.page_title, "执行器");
        assert_eq!(motor_r.section_title, "电机参数");
        let cur_bw = classify_sdo_index("0x3102").expect("0x3102 should classify");
        assert_eq!(cur_bw.page_title, "电流环");
        assert_eq!(cur_bw.section_title, "电流环");

        let detail = load_unit_detail("NEO_75H_KW", &b_dir.join("devices/2"), "2");
        assert_eq!(detail.test_reports.len(), 1);
        assert_eq!(detail.test_reports[0].passed, 2);
        assert_eq!(detail.total_sessions, 1);
        assert_eq!(detail.total_events, 3);
        assert_eq!(detail.total_error_events, 1);
        assert_eq!(detail.total_param_snapshots, 1);
        assert_eq!(detail.param_snapshots[0].entries.len(), 1);
        assert_eq!(detail.calibrations.len(), 1);
        assert_eq!(detail.calibrations[0].samples, 200);
        assert_eq!(detail.scope_sessions.len(), 1);
        assert_eq!(detail.scope_sessions[0].samples, 500);
        assert_eq!(detail.scope_layouts.len(), 1);
    }

    #[test]
    fn creates_unit_dir_and_imports_report() {
        let tmp = tempfile::tempdir().unwrap();
        let sn = create_unit_dir(&tmp.path().join("devices"), false, "  SN-009 ").unwrap();
        assert_eq!(sn, "SN-009");
        assert!(tmp.path().join("devices/SN-009/tests").is_dir());

        let src = tmp.path().join("ext-report.json");
        fs::write(
            &src,
            json!({
                "summary": { "total": 1, "passed": 1, "failed": 0, "skipped": 0, "pending": 0, "requiredPending": 0, "optionalPending": 0 },
                "items": [{ "id": "x", "title": "X", "status": "pass" }]
            })
            .to_string(),
        )
        .unwrap();
        let imported = import_test_report(&tmp.path().join("devices/SN-009"), &src).unwrap();
        assert!(imported.is_file());
        let reports = load_test_reports(&tmp.path().join("devices/SN-009/tests"));
        assert_eq!(reports.len(), 1);

        let png_src = tmp.path().join("shot.png");
        let mp4_src = tmp.path().join("clip.mp4");
        fs::write(&png_src, b"pngdata").unwrap();
        fs::write(&mp4_src, b"mp4data").unwrap();
        let unit_dir = tmp.path().join("devices/SN-009");
        let imp_png = import_capture(&unit_dir, &png_src).unwrap();
        let imp_mp4 = import_capture(&unit_dir, &mp4_src).unwrap();
        assert!(imp_png.is_file() && imp_mp4.is_file());

        let detail = load_unit_detail("M", &unit_dir, "SN-009");
        assert_eq!(detail.captures.len(), 2);
        assert_eq!(
            detail
                .captures
                .iter()
                .filter(|c| c.kind == CaptureMediaKind::Screenshot)
                .count(),
            1
        );
        assert_eq!(
            detail
                .captures
                .iter()
                .filter(|c| c.kind == CaptureMediaKind::Recording)
                .count(),
            1
        );

        delete_capture(&unit_dir, &imp_png).unwrap();
        assert_eq!(load_captures(&unit_dir.join(CAPTURES_DIR)).len(), 1);
    }

    #[test]
    fn imports_lists_fingerprints_and_deletes_model_docs() {
        let tmp = tempfile::tempdir().unwrap();
        let proj_path = make_project(tmp.path(), "NEO_75H_LD", "STM32H745", Some("LD"));
        let proj_dir = proj_path.parent().unwrap();
        let seeds = vec![ModelSeed {
            name: "NEO_75H_LD".into(),
            project_path: Some(proj_path.clone()),
            root_dir: proj_dir.to_path_buf(),
            units_root: proj_dir.join("devices"),
            mcu_hint: "STM32H745".into(),
            is_external: false,
        }];
        let fp_empty = shelf_fingerprint(&seeds, None);

        let src_dir = tmp.path().join("external");
        fs::create_dir_all(&src_dir).unwrap();
        let pdf_src = src_dir.join("用户手册 v1.pdf");
        let png_src = src_dir.join("pinout.png");
        let sub_dir = src_dir.join("folder");
        fs::create_dir_all(&sub_dir).unwrap();
        fs::write(&pdf_src, b"%PDF-1.7 manual").unwrap();
        fs::write(&png_src, b"png").unwrap();

        let saved_pdf = import_model_doc(proj_dir, &pdf_src).unwrap();
        assert!(!saved_pdf.shared_reused);
        assert!(import_model_doc(proj_dir, &pdf_src).is_err());
        let saved_pdf_v2 =
            import_model_doc_bytes(proj_dir, "用户手册 v1.pdf", b"%PDF-1.7 manual v2").unwrap();
        assert!(!saved_pdf_v2.shared_reused);
        let saved_png = import_model_doc(proj_dir, &png_src).unwrap();
        let saved_bytes = import_model_doc_bytes(proj_dir, "BOM.xlsx", b"xlsx").unwrap();
        assert!(import_model_doc(proj_dir, &sub_dir).is_err());
        assert!(import_model_doc(proj_dir, &saved_pdf.path).is_err());

        fs::write(proj_dir.join(DOCS_DIR).join("~$temp.docx"), b"lock").unwrap();

        let fp_after = shelf_fingerprint(&seeds, None);
        assert_ne!(fp_empty, fp_after);

        let models = scan_models(&seeds, None);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].docs.len(), 4);
        assert!(
            models[0]
                .docs
                .iter()
                .any(|d| d.file_name == "用户手册 v1.pdf" && d.kind == ModelDocKind::Pdf)
        );
        assert!(
            models[0]
                .docs
                .iter()
                .any(|d| d.file_name == "用户手册 v1_1.pdf")
        );
        assert!(
            models[0]
                .docs
                .iter()
                .any(|d| d.file_name == "pinout.png" && d.is_previewable_image())
        );
        assert!(
            models[0]
                .docs
                .iter()
                .any(|d| d.file_name == "BOM.xlsx" && d.kind == ModelDocKind::Spreadsheet)
        );

        assert!(delete_model_doc(proj_dir, &pdf_src).is_err());
        assert!(delete_model_doc(proj_dir, &proj_dir.join(DOCS_DIR).join(DOC_REFS_FILE)).is_err());
        assert_eq!(
            delete_model_doc(
                proj_dir,
                &proj_dir.join(DOCS_DIR).join(&saved_pdf_v2.file_name)
            )
            .unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert_eq!(
            delete_model_doc(
                proj_dir,
                &proj_dir.join(DOCS_DIR).join(&saved_png.file_name)
            )
            .unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert_eq!(
            delete_model_doc(
                proj_dir,
                &proj_dir.join(DOCS_DIR).join(&saved_bytes.file_name)
            )
            .unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert_eq!(load_model_docs(proj_dir).len(), 1);
    }

    #[test]
    fn deduplicates_identical_docs_across_models_and_gcs_on_last_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let p_a = make_project(tmp.path(), "NEO_75H_LD", "STM32H745", Some("LD"));
        let p_b = make_project(tmp.path(), "NEO_65H_LD", "STM32H745", Some("LD"));
        let p_c = make_project(tmp.path(), "NEO_55H_LD", "STM32H745", Some("LD"));
        let dir_a = p_a.parent().unwrap();
        let dir_b = p_b.parent().unwrap();
        let dir_c = p_c.parent().unwrap();
        let seeds = vec![
            ModelSeed {
                name: "NEO_75H_LD".into(),
                project_path: Some(p_a.clone()),
                root_dir: dir_a.to_path_buf(),
                units_root: dir_a.join("devices"),
                mcu_hint: "STM32H745".into(),
                is_external: false,
            },
            ModelSeed {
                name: "NEO_65H_LD".into(),
                project_path: Some(p_b.clone()),
                root_dir: dir_b.to_path_buf(),
                units_root: dir_b.join("devices"),
                mcu_hint: "STM32H745".into(),
                is_external: false,
            },
            ModelSeed {
                name: "NEO_55H_LD".into(),
                project_path: Some(p_c.clone()),
                root_dir: dir_c.to_path_buf(),
                units_root: dir_c.join("devices"),
                mcu_hint: "STM32H745".into(),
                is_external: false,
            },
        ];

        let src_dir = tmp.path().join("external");
        fs::create_dir_all(&src_dir).unwrap();
        let sensor_pdf = src_dir.join("蓝点力矩传感器.pdf");
        let renamed_copy = src_dir.join("蓝点传感器副本.pdf");
        let diff_same_name = src_dir.join("diff").join("蓝点力矩传感器.pdf");
        fs::create_dir_all(diff_same_name.parent().unwrap()).unwrap();
        fs::write(&sensor_pdf, b"%PDF-1.7 shared-torque-sensor-bytes").unwrap();
        fs::write(&renamed_copy, b"%PDF-1.7 shared-torque-sensor-bytes").unwrap();
        fs::write(&diff_same_name, b"%PDF-1.7 different-revision-bytes").unwrap();

        let legacy_file = dir_a.join(DOCS_DIR).join("弓望编码器.pdf");
        fs::create_dir_all(legacy_file.parent().unwrap()).unwrap();
        fs::write(&legacy_file, b"%PDF-1.7 legacy-encoder-doc").unwrap();
        let legacy_src = src_dir.join("弓望编码器.pdf");
        fs::write(&legacy_src, b"%PDF-1.7 legacy-encoder-doc").unwrap();

        let first = import_model_doc(dir_a, &sensor_pdf).unwrap();
        assert!(!first.shared_reused);
        let second = import_model_doc(dir_b, &sensor_pdf).unwrap();
        assert!(second.shared_reused);
        assert_eq!(first.path, second.path);

        let third = import_model_doc(dir_c, &renamed_copy).unwrap();
        assert!(third.shared_reused);
        assert_eq!(third.path, first.path);
        assert_eq!(third.file_name, "蓝点传感器副本.pdf");

        let rev2 = import_model_doc(dir_b, &diff_same_name).unwrap();
        assert!(!rev2.shared_reused);
        assert_ne!(rev2.path, first.path);
        assert_eq!(rev2.file_name, "蓝点力矩传感器_1.pdf");

        let promoted = import_model_doc(dir_b, &legacy_src).unwrap();
        assert!(promoted.shared_reused);
        assert!(!legacy_file.exists());
        assert!(promoted.path.is_file());

        let shared_files: Vec<_> = fs::read_dir(shared_docs_dir(dir_a))
            .unwrap()
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .collect();
        assert_eq!(shared_files.len(), 3);

        let models = scan_models(&seeds, None);
        let find_doc = |model: &str, name: &str| {
            models
                .iter()
                .find(|m| m.name == model)
                .unwrap()
                .docs
                .iter()
                .find(|d| d.file_name == name)
                .unwrap()
                .clone()
        };
        assert_eq!(
            find_doc("NEO_75H_LD", "蓝点力矩传感器.pdf").shared_ref_count,
            3
        );
        assert_eq!(
            find_doc("NEO_65H_LD", "蓝点力矩传感器.pdf").shared_ref_count,
            3
        );
        assert_eq!(
            find_doc("NEO_55H_LD", "蓝点传感器副本.pdf").shared_ref_count,
            3
        );
        assert_eq!(find_doc("NEO_75H_LD", "弓望编码器.pdf").shared_ref_count, 2);
        assert_eq!(find_doc("NEO_65H_LD", "弓望编码器.pdf").shared_ref_count, 2);

        assert_eq!(
            delete_model_doc(dir_a, &dir_a.join(DOCS_DIR).join("蓝点力矩传感器.pdf")).unwrap(),
            DeleteDocOutcome::RemovedReference
        );
        assert!(first.path.is_file());
        assert_eq!(
            delete_model_doc(dir_b, &dir_b.join(DOCS_DIR).join("蓝点力矩传感器.pdf")).unwrap(),
            DeleteDocOutcome::RemovedReference
        );
        assert!(first.path.is_file());
        assert_eq!(
            delete_model_doc(dir_c, &dir_c.join(DOCS_DIR).join("蓝点传感器副本.pdf")).unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert!(!first.path.exists());
    }

    #[test]
    fn resolves_sdo_enum_values_and_strips_parenthetical_param_hints() {
        let raw = json!([
            {"id": "sdo.110B", "index": "0x110B", "name": "NTC 型号", "value": 1.0, "unit": ""},
            {"id": "sdo.2201", "index": "0x2201", "name": "NTC 型号", "value": 2.0, "unit": ""},
            {"id": "sdo.1207", "index": "0x1207", "name": "力矩传感器型号", "value": 1.0, "unit": ""},
            {"id": "sdo.1203", "index": "0x1203", "name": "上报补偿 (0关 1记忆 2滞回)", "value": 0.0, "unit": ""},
            {"id": "sdo.1203", "index": "0x1203", "name": "上报补偿 (0关 1记忆 2滞回)", "value": 2, "unit": ""},
            {"id": "sdo.210C", "index": "0x210C", "name": "每次使能前采集零偏", "value": 0, "unit": ""},
            {"id": "sdo.3103", "index": "0x3103", "name": "电压前馈", "value": 1, "unit": ""},
            {"id": "sdo.420C", "index": "0x420C", "name": "力矩闭环", "value": 1, "unit": ""},
            {"id": "sdo.6101", "index": "0x6101", "name": "观测器", "value": 2.0, "unit": ""},
            {"id": "sdo.6102", "index": "0x6102", "name": "零速启动", "value": 1.0, "unit": ""},
            {"id": "sdo.4207", "index": "0x4207", "name": "指令低通(0 关闭)", "value": 0.0, "unit": "Hz"},
            {"id": "sdo.4208", "index": "0x4208", "name": "测量低通(0 默认200)", "value": 200.0, "unit": "Hz"},
            {"id": "sdo.6204", "index": "0x6204", "name": "补偿变化率(0 自动)", "value": 128.0, "unit": "N*m/s"},
            {"id": "sdo.8301", "index": "0x8301", "name": "力矩比例增益(0 关闭)", "value": 0.0, "unit": ""},
            {"id": "sdo.9202", "index": "0x9202", "name": "强拖速度(峰值)", "value": 0.5, "unit": "rad/s"}
        ])
        .to_string();

        let entries = parse_param_entries(&raw);
        let pairs: Vec<(&str, &str)> = entries
            .iter()
            .map(|e| (e.name.as_str(), e.value.as_str()))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("NTC 型号", "PT5-25E2"),
                ("NTC 型号", "NCP15XV103J03RC"),
                ("力矩传感器型号", "蓝点"),
                ("上报补偿", "关闭"),
                ("上报补偿", "动态滞回"),
                ("每次使能前采集零偏", "关闭"),
                ("电压前馈", "开启"),
                ("力矩闭环", "开启"),
                ("观测器", "滑模"),
                ("零速启动", "高频注入"),
                ("指令低通", "0"),
                ("测量低通", "200"),
                ("补偿变化率", "128"),
                ("力矩比例增益", "0"),
                ("强拖峰值速度", "0.5"),
            ]
        );

        let snap = ParamSnapshotRow {
            id: 16,
            session_id: 1,
            recorded_at: "2026-12-21 18:48:24".into(),
            action: "sdo.read".into(),
            source: "firmware".into(),
            entries,
        };
        let rows = snapshot_to_sdo_rows(&snap);
        assert_eq!(rows[0]["index"], "0x110B");
        assert_eq!(rows[0]["layer"], "硬件");
        assert_eq!(rows[0]["page"], "执行器");
        assert_eq!(rows[0]["icon"], "actuator");
        assert_eq!(rows[0]["group"], "电机参数");
        assert_eq!(rows[0]["value"], "PT5-25E2");
        let residual = rows.iter().find(|r| r["index"] == "0x1203").unwrap();
        assert_eq!(residual["label"], "上报补偿");
        assert_eq!(residual["group"], "力矩传感器");
    }

    #[test]
    fn scans_external_non_project_devices_and_tracks_fingerprint() {
        let tmp = tempfile::tempdir().unwrap();
        let projects_root = tmp.path().join("projects");
        let devices_root = tmp.path().join("devices");
        let proj_path = make_project(&projects_root, "NEO_45E", "STM32H745", None);
        populate_unit_dbs(&devices_root.join("FSANeo/4"), "4", "FSANeo");
        populate_unit_dbs(
            &devices_root.join("New FOC/_unassigned"),
            "_unassigned",
            "New FOC",
        );
        fs::create_dir_all(devices_root.join("FSANeo/docs")).unwrap();
        fs::create_dir_all(devices_root.join("_docs")).unwrap();

        let code_inferred = json!({
            "projectName": "NEO_45E",
            "projectPath": proj_path,
            "presets": {
                "workspaceProjects": [
                    { "value": "NEO_45E", "path": proj_path, "label": "NEO_45E", "note": "STM32H745" }
                ]
            }
        });
        assert_eq!(
            resolve_devices_dir(&code_inferred).as_deref(),
            Some(devices_root.as_path())
        );

        let code_explicit = json!({
            "projectName": "New FOC",
            "devicesDir": devices_root,
            "presets": { "workspaceProjects": [] }
        });
        assert_eq!(
            resolve_devices_dir(&code_explicit).as_deref(),
            Some(devices_root.as_path())
        );

        let seeds = collect_model_seeds(&code_inferred);
        let fp_before = shelf_fingerprint(&seeds, Some(&devices_root));
        let models = scan_models(&seeds, Some(&devices_root));
        assert_eq!(models.len(), 3);

        let fsaneo = models.iter().find(|m| m.name == "FSANeo").unwrap();
        assert!(fsaneo.is_external);
        assert!(fsaneo.project_path.is_none());
        assert_eq!(fsaneo.units_root, devices_root.join("FSANeo"));
        assert_eq!(fsaneo.units.len(), 1);
        assert_eq!(fsaneo.units[0].sn, "4");
        assert_eq!(fsaneo.units[0].session_count, 1);

        let unsaved = models.iter().find(|m| m.name == "New FOC").unwrap();
        assert!(unsaved.is_external);
        assert_eq!(unsaved.units.len(), 1);
        assert!(unsaved.units[0].is_unassigned);

        assert!(create_unit_dir(&fsaneo.units_root, true, "docs").is_err());
        let added = create_unit_dir(&fsaneo.units_root, true, "5").unwrap();
        assert_eq!(added, "5");
        assert!(devices_root.join("FSANeo/5/tests").is_dir());

        let fp_after = shelf_fingerprint(&seeds, Some(&devices_root));
        assert_ne!(fp_before, fp_after);
    }
}
