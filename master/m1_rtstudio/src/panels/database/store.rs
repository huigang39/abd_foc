use rt_shared::device_sn;
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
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
        "algo-control" => (3, "算法", "控制环", "algo-control"),
        "algo-modulation" => (4, "算法", "调制器", "algo-modulation"),
        "algo-observer" => (5, "算法", "观测器", "algo-observer"),
        "algo-compensator" => (6, "算法", "补偿器", "algo-compensator"),
        "algo-filter" => (7, "算法", "滤波器", "algo-filter"),
        "algo-calibration" => (8, "算法", "校准", "algo-calibration"),
        "app-scheduler" => (9, "应用", "调度器", "app-scheduler"),
        "app-state" => (10, "应用", "状态机", "app-state"),
        "app-communication" => (11, "应用", "通信", "app-communication"),
        "app-fault" => (12, "应用", "故障", "app-fault"),
        "calibration-data" => (8, "算法", "校准", "algo-calibration"),
        "other" => (99, "应用", "其他", "database"),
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
            let page_id = sec["page"].as_str().unwrap_or("");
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
pub(super) struct DatabaseModel {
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
    pub units: Vec<DatabaseUnitSummary>,
    pub docs: Vec<ModelDocRecord>,
    pub records_db_path: PathBuf,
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
    pub sha256: String,
    pub kind: ModelDocKind,
    pub bytes: u64,
    pub modified_epoch_sec: u64,
    pub formatted_time: String,
    pub shared_ref_count: usize,
    pub blob_cached: bool,
    pub uploaded_by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ImportedModelDoc {
    pub file_name: String,
    pub sha256: String,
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

impl DatabaseModel {
    pub fn assigned_unit_count(&self) -> usize {
        self.units.iter().filter(|u| !u.is_unassigned).count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct DatabaseUnitSummary {
    pub sn: String,
    pub mcu_uid: Option<String>,
    pub label: Option<String>,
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
    pub mcu_uid: Option<String>,
    pub label: Option<String>,
    pub is_unassigned: bool,
    pub dir: PathBuf,
    pub records_db_path: PathBuf,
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
    pub suite_kind: String,
    pub suite_label: String,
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
    pub blocks_local_cached: bool,
    pub blocks_remote_ready: bool,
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
    pub uploaded_by: Option<String>,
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
    pub blocks_local_cached: bool,
    pub blocks_remote_ready: bool,
    pub uploaded_by: Option<String>,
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

fn discover_db_model_names(db_path: &Path) -> Vec<String> {
    if !db_path.is_file() {
        return Vec::new();
    }
    let Ok(db) = open_ro_db(db_path) else {
        return Vec::new();
    };
    let mut names = BTreeMap::<String, String>::new();
    for sql in [
        "SELECT DISTINCT model FROM units WHERE deleted_at IS NULL",
        "SELECT DISTINCT model FROM sessions WHERE deleted_at IS NULL",
        "SELECT DISTINCT model_name FROM model_docs WHERE deleted_at IS NULL",
    ] {
        let Ok(mut stmt) = db.prepare(sql) else {
            continue;
        };
        let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) else {
            continue;
        };
        for name in rows.flatten() {
            let trimmed = name.trim();
            if !trimmed.is_empty() {
                names
                    .entry(trimmed.to_ascii_lowercase())
                    .or_insert_with(|| trimmed.to_owned());
            }
        }
    }
    names.into_values().collect()
}

fn discover_external_seeds(
    devices_dir: Option<&Path>,
    existing_keys: &HashSet<String>,
    db_path: Option<&Path>,
) -> Vec<ModelSeed> {
    let mut candidates: BTreeMap<String, (String, PathBuf)> = BTreeMap::new();
    let fallback_base = devices_dir
        .map(Path::to_path_buf)
        .or_else(|| db_path.and_then(|p| p.parent().map(Path::to_path_buf)));
    if let Some(dir) = devices_dir
        && let Ok(rd) = fs::read_dir(dir)
    {
        for e in rd.flatten() {
            if !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Some(name) = e.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if name.starts_with('.') {
                continue;
            }
            candidates.insert(name.to_ascii_lowercase(), (name, e.path()));
        }
    }
    if let Some(db) = db_path {
        for model in discover_db_model_names(db) {
            let key = model.to_ascii_lowercase();
            if existing_keys.contains(&key) || candidates.contains_key(&key) {
                continue;
            }
            let path = fallback_base
                .as_ref()
                .map(|base| base.join(&model))
                .unwrap_or_else(|| PathBuf::from(&model));
            candidates.insert(key, (model, path));
        }
    }
    let mut dirs: Vec<(String, PathBuf)> = candidates.into_values().collect();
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

fn merge_seeds(
    seeds: &[ModelSeed],
    devices_dir: Option<&Path>,
    db_path: Option<&Path>,
) -> Vec<ModelSeed> {
    let mut all = seeds.to_vec();
    let existing: HashSet<String> = all.iter().map(|s| s.name.to_ascii_lowercase()).collect();
    all.extend(discover_external_seeds(devices_dir, &existing, db_path));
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

pub(super) fn database_fingerprint(seeds: &[ModelSeed], devices_dir: Option<&Path>) -> u64 {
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
    if let Some(dir) = devices_dir {
        hash_dir_entries(&mut h, dir);
    }
    let db_path = resolve_records_db_path(seeds, devices_dir);
    let all_seeds = merge_seeds(seeds, devices_dir, db_path.as_deref());
    for seed in &all_seeds {
        seed.name.hash(&mut h);
        seed.is_external.hash(&mut h);
        if let Some(project_path) = &seed.project_path {
            hash_meta(&mut h, project_path);
        }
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
            hash_dir_entries(&mut h, &udir.join(TESTS_DIR));
            hash_dir_entries(&mut h, &udir.join(CAPTURES_DIR));
            hash_dir_entries(&mut h, &udir.join(BACKUPS_DIR));
        }
    }
    if let Some(db_path) = db_path {
        hash_meta(&mut h, &db_path);
        hash_meta(&mut h, &db_path.with_extension("sqlite3-wal"));
        hash_meta(&mut h, &db_path.with_extension("sqlite3-shm"));
        if db_path.is_file()
            && let Ok(db) = open_ro_db(&db_path)
        {
            for sql in [
                "SELECT COUNT(*), COALESCE(MAX(id), 0) FROM model_docs WHERE deleted_at IS NULL",
                "SELECT COUNT(*), COALESCE(MAX(updated_at), 0) FROM units WHERE deleted_at IS NULL",
                "SELECT COUNT(*), COALESCE(MAX(updated_at), 0) FROM sessions WHERE deleted_at IS NULL",
                "SELECT COALESCE(SUM(blocks_total), 0), COALESCE(SUM(samples), 0) FROM sessions WHERE deleted_at IS NULL",
                "SELECT COALESCE(MAX(id), 0), COALESCE(MAX(session_id), 0) FROM events",
                "SELECT COALESCE(MAX(id), 0), COALESCE(MAX(session_id), 0) FROM snapshots",
                "SELECT COALESCE(MAX(id), 0), COALESCE(MAX(session_id), 0) FROM runs",
                "SELECT COALESCE(MAX(id), 0), COALESCE(MAX(first_row), 0) FROM blocks",
            ] {
                if let Ok((a, b)) = db.query_row(sql, [], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?))
                }) {
                    a.hash(&mut h);
                    b.hash(&mut h);
                }
            }
            if let Ok((a, b)) = db.query_row(
                "SELECT COUNT(*), COALESCE(MAX(updated_at), '') FROM device_uids",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            ) {
                a.hash(&mut h);
                b.hash(&mut h);
            }
            for key in ["last_sync_at", "last_pull_seq", "username", "server_url"] {
                if let Ok(val) =
                    db.query_row("SELECT value FROM sync_state WHERE key = ?1", [key], |r| {
                        r.get::<_, String>(0)
                    })
                {
                    val.hash(&mut h);
                }
            }
        }
    }
    h.finish()
}

#[cfg(test)]
pub(super) fn scan_models(seeds: &[ModelSeed], devices_dir: Option<&Path>) -> Vec<DatabaseModel> {
    scan_models_with_prev(seeds, devices_dir, &[])
}

pub(super) fn scan_models_with_prev(
    seeds: &[ModelSeed],
    devices_dir: Option<&Path>,
    prev: &[DatabaseModel],
) -> Vec<DatabaseModel> {
    let shared_db = resolve_records_db_path(seeds, devices_dir);
    let all_seeds = merge_seeds(seeds, devices_dir, shared_db.as_deref());
    let mut docs_by_model = shared_db
        .as_deref()
        .map(load_all_model_docs)
        .unwrap_or_default();
    let mut units_by_model = shared_db
        .as_deref()
        .map(load_all_unit_db_summaries)
        .unwrap_or_default();
    let mut models: Vec<DatabaseModel> = all_seeds
        .iter()
        .map(|seed| {
            let prev_units = prev
                .iter()
                .find(|m| m.name == seed.name)
                .map(|m| m.units.as_slice())
                .unwrap_or(&[]);
            let key = seed.name.to_ascii_lowercase();
            let docs = docs_by_model.remove(&key).unwrap_or_default();
            let db_units = units_by_model.remove(&key).unwrap_or_default();
            let records_db_path = shared_db.clone().unwrap_or_else(|| {
                seed.root_dir
                    .join(device_sn::DATA_DIR)
                    .join(device_sn::DB_FILE)
            });
            scan_single_model(seed, prev_units, docs, &db_units, records_db_path)
        })
        .collect();
    models.sort_by(|a, b| {
        let a_tier = model_sort_tier(a);
        let b_tier = model_sort_tier(b);
        a_tier.cmp(&b_tier).then_with(|| a.name.cmp(&b.name))
    });
    models
}

fn model_sort_tier(model: &DatabaseModel) -> u8 {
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
        "FSA_V3" => ("FSA v3 以太网执行器", "Ethernet (FSA v3)", "FSA v3"),
        "FSA_V2" => ("FSA v2 以太网执行器", "Ethernet (FSA v2)", "FSA v2"),
        "CANopen" => ("CANopen 伺服驱动", "CANopen", "CiA 402"),
        "TCHL" => ("TCHL 伺服驱动", "EtherCAT", "TCHL"),
        "Huayan" => ("华沿关节模组", "EtherCAT", "Huayan"),
        "YITA" | "YT" => ("YITA 关节模组", "EtherCAT", "YITA"),
        "ld_torque" => ("蓝点力矩传感器", "串口", "串口 / RS-485"),
        "smh_torque" => ("三木禾力矩传感器", "串口", "串口 / RS-485"),
        "serial" => ("串口外部设备", "串口", "串口"),
        "ethercat" | "ethernet" => ("以太网外部设备", "以太网", "EtherCAT / Ethernet"),
        _ => ("非工程连接设备", "", "未归属工程"),
    }
}

fn scan_single_model(
    seed: &ModelSeed,
    prev_units: &[DatabaseUnitSummary],
    docs: Vec<ModelDocRecord>,
    db_units: &BTreeMap<String, UnitDbSummary>,
    records_db_path: PathBuf,
) -> DatabaseModel {
    if seed.is_external {
        let folder_name = seed
            .root_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(&seed.name);
        let (actuator_name, mcu, board_model) = external_group_meta(folder_name);
        let units = scan_units(&seed.units_root, db_units, prev_units);
        return DatabaseModel {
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
            records_db_path,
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
    } else if !raw_board_model.is_empty() && !raw_board_model.eq_ignore_ascii_case("FFTAI") {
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
                    doc["firmware"]["modules"]["algo-control"]["parameters"]["torqueLimitNm"]
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                })
                .or(max_output_torque_nm.filter(|v| v.is_finite() && *v > 0.0))
        })
        .flatten();
    let units = scan_units(&seed.units_root, db_units, prev_units);
    DatabaseModel {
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
        records_db_path,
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
        other => other
            .strip_prefix("MC_TOR_SENSOR_")
            .unwrap_or(other)
            .to_owned(),
    }
}

#[derive(Default)]
struct UnitDbSummary {
    mcu_uid: Option<String>,
    label: Option<String>,
    session_count: u64,
    event_count: u64,
    error_event_count: u64,
    param_snapshot_count: u64,
    calibration_count: u64,
    scope_block_count: u64,
    scope_sample_count: u64,
    db_bytes: u64,
    last_activity: String,
    has_db_rows: bool,
}

fn load_all_unit_db_summaries(db_path: &Path) -> HashMap<String, BTreeMap<String, UnitDbSummary>> {
    let mut by_model: HashMap<String, BTreeMap<String, UnitDbSummary>> = HashMap::new();
    if !db_path.is_file() {
        return by_model;
    }
    let Ok(db) = open_ro_db(db_path) else {
        return by_model;
    };

    if let Ok(mut stmt) =
        db.prepare("SELECT model, unit_sn, created_at FROM units WHERE deleted_at IS NULL")
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })
    {
        for (model, sn, created_at) in rows.flatten() {
            let entry = by_model
                .entry(model.to_ascii_lowercase())
                .or_default()
                .entry(sn)
                .or_default();
            entry.has_db_rows = true;
            if !created_at.is_empty() {
                update_latest_ts(&mut entry.last_activity, &format_iso_ts(&created_at));
            }
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT model, unit_sn, COUNT(*), MAX(started_at),
                COALESCE(SUM(CASE WHEN blocks_local_cached = 0 AND blocks_total > 0 THEN blocks_total ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN blocks_local_cached = 0 AND blocks_total > 0 THEN samples ELSE 0 END), 0),
                COALESCE(SUM(CASE WHEN blocks_local_cached = 0 AND blocks_total > 0 THEN blocks_bytes ELSE 0 END), 0)
         FROM sessions
         WHERE deleted_at IS NULL
         GROUP BY model, unit_sn",
    ) && let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?.max(0) as u64,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, i64>(4)?.max(0) as u64,
            r.get::<_, i64>(5)?.max(0) as u64,
            r.get::<_, i64>(6)?.max(0) as u64,
        ))
    }) {
        for (model, sn, count, latest, rem_blocks, rem_samples, rem_bytes) in rows.flatten() {
            let entry = by_model
                .entry(model.to_ascii_lowercase())
                .or_default()
                .entry(sn)
                .or_default();
            entry.session_count = count;
            entry.scope_block_count = entry.scope_block_count.saturating_add(rem_blocks);
            entry.scope_sample_count = entry.scope_sample_count.saturating_add(rem_samples);
            entry.db_bytes = entry.db_bytes.saturating_add(rem_bytes);
            entry.has_db_rows = true;
            if let Some(ts) = latest {
                update_latest_ts(&mut entry.last_activity, &format_iso_ts(&ts));
            }
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT s.model, s.unit_sn, COUNT(*),
                COALESCE(SUM(CASE WHEN e.level IN ('error','danger') THEN 1 ELSE 0 END), 0),
                COALESCE(SUM(LENGTH(COALESCE(e.message, ''))), 0)
         FROM events e
         JOIN sessions s ON s.id = e.session_id
         WHERE s.deleted_at IS NULL
         GROUP BY s.model, s.unit_sn",
    ) && let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?.max(0) as u64,
            r.get::<_, i64>(3)?.max(0) as u64,
            r.get::<_, i64>(4)?.max(0) as u64,
        ))
    }) {
        for (model, sn, events, errors, bytes) in rows.flatten() {
            let entry = by_model
                .entry(model.to_ascii_lowercase())
                .or_default()
                .entry(sn)
                .or_default();
            entry.event_count = events;
            entry.error_event_count = errors;
            entry.db_bytes = entry.db_bytes.saturating_add(bytes);
            entry.has_db_rows = true;
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT s.model, s.unit_sn, COUNT(*), COALESCE(SUM(LENGTH(sn.entries_json)), 0)
         FROM snapshots sn
         JOIN sessions s ON s.id = sn.session_id
         WHERE s.deleted_at IS NULL
         GROUP BY s.model, s.unit_sn",
    ) && let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?.max(0) as u64,
            r.get::<_, i64>(3)?.max(0) as u64,
        ))
    }) {
        for (model, sn, count, bytes) in rows.flatten() {
            let entry = by_model
                .entry(model.to_ascii_lowercase())
                .or_default()
                .entry(sn)
                .or_default();
            entry.param_snapshot_count = count;
            entry.db_bytes = entry.db_bytes.saturating_add(bytes);
            entry.has_db_rows = true;
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT s.model, s.unit_sn, COUNT(*), MAX(r.recorded_at),
                COALESCE(SUM(LENGTH(COALESCE(r.friction_json, '')) + LENGTH(COALESCE(r.curve_json, ''))), 0)
         FROM runs r
         JOIN sessions s ON s.id = r.session_id
         WHERE s.deleted_at IS NULL
         GROUP BY s.model, s.unit_sn",
    ) && let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?.max(0) as u64,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, i64>(4)?.max(0) as u64,
        ))
    }) {
        for (model, sn, count, latest, bytes) in rows.flatten() {
            let entry = by_model
                .entry(model.to_ascii_lowercase())
                .or_default()
                .entry(sn)
                .or_default();
            entry.calibration_count = count;
            entry.db_bytes = entry.db_bytes.saturating_add(bytes);
            entry.has_db_rows = true;
            if let Some(ts) = latest {
                update_latest_ts(&mut entry.last_activity, &format_iso_ts(&ts));
            }
        }
    }

    if let Ok(mut stmt) = db.prepare(
        "SELECT s.model, s.unit_sn, COUNT(*), COALESCE(SUM(b.nrows), 0), COALESCE(SUM(b.payload_bytes), 0)
         FROM blocks b
         JOIN sessions s ON s.id = b.session_id
         WHERE s.deleted_at IS NULL
         GROUP BY s.model, s.unit_sn",
    ) && let Ok(rows) = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?.max(0) as u64,
            r.get::<_, i64>(3)?.max(0) as u64,
            r.get::<_, i64>(4)?.max(0) as u64,
        ))
    }) {
        for (model, sn, blocks, samples, bytes) in rows.flatten() {
            let entry = by_model
                .entry(model.to_ascii_lowercase())
                .or_default()
                .entry(sn)
                .or_default();
            entry.scope_block_count = entry.scope_block_count.saturating_add(blocks);
            entry.scope_sample_count = entry.scope_sample_count.saturating_add(samples);
            entry.db_bytes = entry.db_bytes.saturating_add(bytes);
            entry.has_db_rows = true;
        }
    }

    let uid_rows: Vec<(String, String, String, String, String)> = if let Ok(mut stmt) = db.prepare(
        "SELECT model, unit_sn, mcu_uid, label, updated_at
         FROM device_uids
         ORDER BY updated_at DESC",
    ) {
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .ok()
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    } else if let Ok(mut stmt) = db.prepare(
        "SELECT model, unit_sn, mcu_uid, updated_at
         FROM device_uids
         ORDER BY updated_at DESC",
    ) {
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                String::new(),
                r.get::<_, String>(3)?,
            ))
        })
        .ok()
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    } else {
        Vec::new()
    };
    for (model, sn, mcu_uid, raw_label, updated_at) in uid_rows {
        let entry = by_model
            .entry(model.to_ascii_lowercase())
            .or_default()
            .entry(sn)
            .or_default();
        if entry.mcu_uid.is_none() && !mcu_uid.trim().is_empty() {
            entry.mcu_uid = Some(mcu_uid);
        }
        if entry.label.is_none() {
            entry.label = device_sn::normalize(&raw_label)
                .ok()
                .flatten()
                .and_then(|lbl| device_sn::distinct_label(Some(lbl), entry.mcu_uid.as_deref()))
                .map(str::to_owned);
        }
        entry.has_db_rows = true;
        if !updated_at.is_empty() {
            update_latest_ts(&mut entry.last_activity, &format_iso_ts(&updated_at));
        }
    }

    by_model
}

fn scan_units(
    devices_root: &Path,
    db_units: &BTreeMap<String, UnitDbSummary>,
    prev_units: &[DatabaseUnitSummary],
) -> Vec<DatabaseUnitSummary> {
    let mut sn_set = BTreeSet::new();
    for sn in db_units.keys() {
        let is_unassigned = sn == device_sn::UNASSIGNED;
        if is_unassigned || matches!(device_sn::normalize(sn), Ok(Some(norm)) if norm == sn) {
            sn_set.insert(sn.clone());
        }
    }
    if let Ok(entries) = fs::read_dir(devices_root) {
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let is_unassigned = name == device_sn::UNASSIGNED;
            if is_unassigned || matches!(device_sn::normalize(&name), Ok(Some(sn)) if sn == name) {
                sn_set.insert(name);
            }
        }
    }
    let mut units = Vec::new();
    for name in sn_set {
        let is_unassigned = name == device_sn::UNASSIGNED;
        let path = devices_root.join(&name);
        let db_summary = db_units.get(&name);
        let prev = prev_units.iter().find(|u| u.sn == name);
        units.push(scan_unit_summary(
            &path,
            &name,
            is_unassigned,
            db_summary,
            prev,
        ));
    }
    units.sort_by(|a, b| compare_unit_sn(&a.sn, a.is_unassigned, &b.sn, b.is_unassigned));
    units
}

fn scan_unit_summary(
    dir: &Path,
    sn: &str,
    is_unassigned: bool,
    db_summary: Option<&UnitDbSummary>,
    _prev: Option<&DatabaseUnitSummary>,
) -> DatabaseUnitSummary {
    let (
        session_count,
        event_count,
        error_event_count,
        param_snapshot_count,
        calibration_count,
        scope_block_count,
        scope_sample_count,
        db_bytes,
        mut last_activity,
        db_file_count,
    ) = match db_summary {
        Some(s) => (
            s.session_count,
            s.event_count,
            s.error_event_count,
            s.param_snapshot_count,
            s.calibration_count,
            s.scope_block_count,
            s.scope_sample_count,
            s.db_bytes,
            s.last_activity.clone(),
            usize::from(s.has_db_rows),
        ),
        None => (0, 0, 0, 0, 0, 0, 0, 0, String::new(), 0),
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

    let total_bytes = dir_total_bytes(dir).saturating_add(db_bytes);
    if last_activity.is_empty()
        && let Ok(meta) = fs::metadata(dir)
        && let Ok(modified) = meta.modified()
        && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
    {
        last_activity = format_epoch_utc(dur.as_secs());
    }

    let mcu_uid = db_summary
        .and_then(|s| s.mcu_uid.clone())
        .or_else(|| (!is_unassigned && device_sn::is_uid_key(sn)).then(|| sn.to_owned()));
    let label = db_summary.and_then(|s| s.label.clone());

    DatabaseUnitSummary {
        sn: sn.to_owned(),
        mcu_uid,
        label,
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

pub(super) fn load_unit_detail(
    db_path: &Path,
    model_name: &str,
    dir: &Path,
    sn: &str,
) -> UnitDetail {
    let is_unassigned = sn == device_sn::UNASSIGNED;
    let mut mcu_uid = (!is_unassigned && device_sn::is_uid_key(sn)).then(|| sn.to_owned());
    let mut label: Option<String> = None;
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

    let mut sessions = Vec::new();
    let mut events = Vec::new();
    let mut total_sessions = 0u64;
    let mut total_events = 0u64;
    let mut total_error_events = 0u64;
    let mut log_bytes = 0u64;
    let mut session_started_map: BTreeMap<i64, String> = BTreeMap::new();

    let mut param_snapshots = Vec::new();
    let mut total_param_snapshots = 0u64;
    let mut param_bytes = 0u64;

    let mut calibrations = Vec::new();
    let mut total_calibrations = 0u64;
    let mut cal_bytes = 0u64;

    let mut scope_sessions = Vec::new();
    let mut scope_layouts = Vec::new();
    let mut total_scope_blocks = 0u64;
    let mut total_scope_samples = 0u64;
    let mut scope_bytes = 0u64;

    if db_path.is_file() {
        match open_ro_db(db_path) {
            Ok(db) => {
                let uid_row: Option<(String, String)> = db
                    .query_row(
                        "SELECT mcu_uid, label FROM device_uids
                         WHERE model = ?1 AND unit_sn = ?2
                         ORDER BY updated_at DESC LIMIT 1",
                        params![model_name, sn],
                        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
                    )
                    .optional()
                    .ok()
                    .flatten()
                    .or_else(|| {
                        db.query_row(
                            "SELECT mcu_uid FROM device_uids
                             WHERE model = ?1 AND unit_sn = ?2
                             ORDER BY updated_at DESC LIMIT 1",
                            params![model_name, sn],
                            |r| Ok((r.get::<_, String>(0)?, String::new())),
                        )
                        .optional()
                        .ok()
                        .flatten()
                    });
                if let Some((uid, raw_label)) = uid_row {
                    if !uid.trim().is_empty() {
                        mcu_uid = Some(uid);
                    }
                    label = device_sn::normalize(&raw_label)
                        .ok()
                        .flatten()
                        .and_then(|lbl| device_sn::distinct_label(Some(lbl), mcu_uid.as_deref()))
                        .map(str::to_owned);
                }
                total_sessions = db
                    .query_row(
                        "SELECT COUNT(*) FROM sessions WHERE model = ?1 AND unit_sn = ?2 AND deleted_at IS NULL",
                        params![model_name, sn],
                        |r| r.get::<_, i64>(0),
                    )
                    .map(|v| v.max(0) as u64)
                    .unwrap_or(0);
                if let Ok((cnt, errs, bytes)) = db.query_row(
                    "SELECT COUNT(*),
                            COALESCE(SUM(CASE WHEN e.level IN ('error','danger') THEN 1 ELSE 0 END), 0),
                            COALESCE(SUM(LENGTH(COALESCE(e.message, ''))), 0)
                     FROM events e
                     JOIN sessions s ON s.id = e.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL",
                    params![model_name, sn],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?.max(0) as u64,
                            r.get::<_, i64>(1)?.max(0) as u64,
                            r.get::<_, i64>(2)?.max(0) as u64,
                        ))
                    },
                ) {
                    total_events = cnt;
                    total_error_events = errs;
                    log_bytes = bytes;
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, sn, project, transport, started_at, connected_at, ended_at, samples, recording_error, uploaded_by_username
                     FROM sessions
                     WHERE model = ?1 AND unit_sn = ?2 AND deleted_at IS NULL
                     ORDER BY id DESC LIMIT ?3",
                ) && let Ok(rows) = stmt.query_map(params![model_name, sn, MAX_SESSIONS], |r| {
                    Ok(SessionRow {
                        id: r.get(0)?,
                        sn: r.get(1)?,
                        project: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                        transport: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                        started_at: format_iso_ts(
                            &r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                        ),
                        connected_at: r.get::<_, Option<String>>(5)?.map(|s| format_iso_ts(&s)),
                        ended_at: r.get::<_, Option<String>>(6)?.map(|s| format_iso_ts(&s)),
                        samples: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                        recording_error: r.get(8)?,
                        uploaded_by: r.get(9)?,
                    })
                }) {
                    for row in rows.flatten() {
                        update_latest_ts(&mut last_activity, &row.started_at);
                        session_started_map.insert(row.id, row.started_at.clone());
                        sessions.push(row);
                    }
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT e.id, e.session_id, e.recorded_at, e.time_s, e.level, e.source, e.message
                     FROM events e
                     JOIN sessions s ON s.id = e.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                     ORDER BY e.id DESC LIMIT ?3",
                ) && let Ok(rows) = stmt.query_map(params![model_name, sn, MAX_EVENTS], |r| {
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

                if let Ok((cnt, bytes)) = db.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(LENGTH(sn.entries_json)), 0)
                     FROM snapshots sn
                     JOIN sessions s ON s.id = sn.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL",
                    params![model_name, sn],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?.max(0) as u64,
                            r.get::<_, i64>(1)?.max(0) as u64,
                        ))
                    },
                ) {
                    total_param_snapshots = cnt;
                    param_bytes = bytes;
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT sn.id, sn.session_id, sn.recorded_at, sn.action, sn.source, sn.entries_json
                     FROM snapshots sn
                     JOIN sessions s ON s.id = sn.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                     ORDER BY sn.id DESC LIMIT ?3",
                ) && let Ok(rows) = stmt.query_map(params![model_name, sn, MAX_SNAPSHOTS], |r| {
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

                if let Ok((cnt, bytes)) = db.query_row(
                    "SELECT COUNT(*),
                            COALESCE(SUM(LENGTH(COALESCE(r.friction_json, '')) + LENGTH(COALESCE(r.curve_json, ''))), 0)
                     FROM runs r
                     JOIN sessions s ON s.id = r.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL",
                    params![model_name, sn],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?.max(0) as u64,
                            r.get::<_, i64>(1)?.max(0) as u64,
                        ))
                    },
                ) {
                    total_calibrations = cnt;
                    cal_bytes = bytes;
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT r.id, r.session_id, r.recorded_at, r.workflow, r.variant, r.first_row, r.end_row,
                            r.friction_json, r.curve_json, s.blocks_local_cached, s.blocks_remote_ready
                     FROM runs r
                     JOIN sessions s ON s.id = r.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                     ORDER BY r.id DESC LIMIT ?3",
                ) && let Ok(rows) =
                    stmt.query_map(params![model_name, sn, MAX_CALIBRATIONS], |r| {
                        let workflow: String = r.get::<_, Option<String>>(3)?.unwrap_or_default();
                        let first_row: i64 = r.get::<_, Option<i64>>(5)?.unwrap_or(0);
                        let end_row: i64 = r.get::<_, Option<i64>>(6)?.unwrap_or(0);
                        let friction_raw: Option<String> = r.get(7)?;
                        let curve_raw: Option<String> = r.get(8)?;
                        let (title, columns) = parse_curve_meta(&workflow, curve_raw.as_deref());
                        let friction_summary =
                            friction_raw.as_deref().and_then(summarize_friction_json);
                        Ok(CalibrationRow {
                            id: r.get(0)?,
                            session_id: r.get(1)?,
                            recorded_at: format_iso_ts(
                                &r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                            ),
                            workflow,
                            title,
                            variant: r.get(4)?,
                            first_row,
                            end_row,
                            samples: (end_row - first_row).max(0),
                            columns,
                            friction_summary,
                            blocks_local_cached: r.get::<_, i64>(9).unwrap_or(1) != 0,
                            blocks_remote_ready: r.get::<_, i64>(10).unwrap_or(0) != 0,
                        })
                    })
                {
                    for row in rows.flatten() {
                        update_latest_ts(&mut last_activity, &row.recorded_at);
                        calibrations.push(row);
                    }
                }

                if let Ok((blocks, samples, bytes)) = db.query_row(
                    "SELECT COUNT(*), COALESCE(SUM(b.nrows), 0), COALESCE(SUM(b.payload_bytes), 0)
                     FROM blocks b
                     JOIN sessions s ON s.id = b.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL",
                    params![model_name, sn],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?.max(0) as u64,
                            r.get::<_, i64>(1)?.max(0) as u64,
                            r.get::<_, i64>(2)?.max(0) as u64,
                        ))
                    },
                ) {
                    total_scope_blocks = blocks;
                    total_scope_samples = samples;
                    scope_bytes = bytes;
                }
                if let Ok((r_blocks, r_samples, r_bytes)) = db.query_row(
                    "SELECT COALESCE(SUM(blocks_total), 0), COALESCE(SUM(samples), 0), COALESCE(SUM(blocks_bytes), 0)
                     FROM sessions
                     WHERE model = ?1 AND unit_sn = ?2 AND deleted_at IS NULL
                       AND blocks_local_cached = 0 AND blocks_total > 0",
                    params![model_name, sn],
                    |r| {
                        Ok((
                            r.get::<_, i64>(0)?.max(0) as u64,
                            r.get::<_, i64>(1)?.max(0) as u64,
                            r.get::<_, i64>(2)?.max(0) as u64,
                        ))
                    },
                ) {
                    total_scope_blocks = total_scope_blocks.saturating_add(r_blocks);
                    total_scope_samples = total_scope_samples.saturating_add(r_samples);
                    scope_bytes = scope_bytes.saturating_add(r_bytes);
                }
                let mut layout_map: BTreeMap<i64, Vec<String>> = BTreeMap::new();
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, channels_json FROM layouts
                     WHERE id IN (
                         SELECT DISTINCT b.layout_id
                         FROM blocks b
                         JOIN sessions s ON s.id = b.session_id
                         WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                     )
                     ORDER BY id",
                ) && let Ok(rows) = stmt.query_map(params![model_name, sn], |r| {
                    let id: i64 = r.get(0)?;
                    let raw: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
                    let channels = serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default();
                    Ok((id, channels))
                }) {
                    for (id, channels) in rows.flatten() {
                        layout_map.insert(id, channels.clone());
                        scope_layouts.push(ScopeLayoutRow { id, channels });
                    }
                }
                let mut session_channels: BTreeMap<i64, Vec<String>> = BTreeMap::new();
                if let Ok(mut stmt) = db.prepare(
                    "SELECT DISTINCT b.session_id, b.layout_id
                     FROM blocks b
                     JOIN sessions s ON s.id = b.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                     ORDER BY b.session_id DESC, b.layout_id ASC",
                ) && let Ok(rows) = stmt.query_map(params![model_name, sn], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
                }) {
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
                let mut local_agg: BTreeMap<i64, (i64, i64, Option<f64>, Option<f64>)> =
                    BTreeMap::new();
                if let Ok(mut stmt) = db.prepare(
                    "SELECT b.session_id, COUNT(*), COALESCE(SUM(b.nrows), 0), MIN(b.start_s), MAX(b.end_s)
                     FROM blocks b
                     JOIN sessions s ON s.id = b.session_id
                     WHERE s.model = ?1 AND s.unit_sn = ?2 AND s.deleted_at IS NULL
                     GROUP BY b.session_id",
                ) && let Ok(rows) = stmt.query_map(params![model_name, sn], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<f64>>(3)?,
                        r.get::<_, Option<f64>>(4)?,
                    ))
                }) {
                    for (sid, cnt, samples, s0, s1) in rows.flatten() {
                        local_agg.insert(sid, (cnt, samples, s0, s1));
                    }
                }
                if let Ok(mut stmt) = db.prepare(
                    "SELECT id, started_at, blocks_total, samples, blocks_local_cached, blocks_remote_ready, uploaded_by_username
                     FROM sessions
                     WHERE model = ?1 AND unit_sn = ?2 AND deleted_at IS NULL
                       AND (blocks_total > 0 OR EXISTS (SELECT 1 FROM blocks b WHERE b.session_id = sessions.id))
                     ORDER BY id DESC LIMIT ?3",
                ) && let Ok(rows) =
                    stmt.query_map(params![model_name, sn, MAX_SCOPE_SESSIONS], |r| {
                        let sid: i64 = r.get(0)?;
                        let started_raw: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
                        let s_blocks: i64 = r.get(2)?;
                        let s_samples: i64 = r.get(3)?;
                        let local_cached: bool = r.get::<_, i64>(4).unwrap_or(1) != 0;
                        let remote_ready: bool = r.get::<_, i64>(5).unwrap_or(0) != 0;
                        let uploaded_by: Option<String> = r.get(6)?;
                        let (blocks, samples, start_s, end_s) =
                            if let Some(&(cnt, sm, s0, s1)) = local_agg.get(&sid) {
                                (cnt, sm, s0, s1)
                            } else {
                                (s_blocks, s_samples, None, None)
                            };
                        let started_at = session_started_map
                            .get(&sid)
                            .cloned()
                            .unwrap_or_else(|| format_iso_ts(&started_raw));
                        Ok(ScopeSessionRow {
                            session_id: sid,
                            started_at,
                            blocks,
                            samples,
                            start_s,
                            end_s,
                            duration_s: start_s.zip(end_s).map(|(a, b)| (b - a).max(0.0)),
                            channels: session_channels.remove(&sid).unwrap_or_default(),
                            blocks_local_cached: local_cached || local_agg.contains_key(&sid),
                            blocks_remote_ready: remote_ready,
                            uploaded_by,
                        })
                    })
                {
                    scope_sessions.extend(rows.flatten());
                }
            }
            Err(err) => load_errors.push(format!("{}: {err}", device_sn::DB_FILE)),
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
            rel_path: device_sn::DB_FILE,
            exists: total_param_snapshots > 0,
            bytes: param_bytes,
            summary: format!("{total_param_snapshots} 份快照"),
        },
        DbFileInfo {
            key: "calibrations",
            label: "校准",
            rel_path: device_sn::DB_FILE,
            exists: total_calibrations > 0,
            bytes: cal_bytes,
            summary: format!("{total_calibrations} 次校准"),
        },
        DbFileInfo {
            key: "logs",
            label: "日志",
            rel_path: device_sn::DB_FILE,
            exists: total_sessions > 0 || total_events > 0,
            bytes: log_bytes,
            summary: format!("{total_sessions} 会话 · {total_events} 事件"),
        },
        DbFileInfo {
            key: "scope",
            label: "示波器",
            rel_path: device_sn::DB_FILE,
            exists: total_scope_blocks > 0,
            bytes: scope_bytes,
            summary: format!(
                "{total_scope_blocks} 块 · {} 点",
                format_compact_count(total_scope_samples)
            ),
        },
    ];

    let total_bytes = dir_total_bytes(dir)
        .saturating_add(log_bytes)
        .saturating_add(param_bytes)
        .saturating_add(cal_bytes)
        .saturating_add(scope_bytes);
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
        mcu_uid,
        label,
        is_unassigned,
        dir: dir.to_path_buf(),
        records_db_path: db_path.to_path_buf(),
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

pub(super) fn register_unit(
    db_path: &Path,
    model_name: &str,
    raw_sn: &str,
) -> Result<String, String> {
    let sn = device_sn::normalize(raw_sn)?.ok_or_else(|| "请输入有效的设备编号 (SN)".to_owned())?;
    let model = model_name.trim();
    if model.is_empty() {
        return Err("型号名称无效".to_owned());
    }
    let conn = open_records_db_rw(db_path)?;
    let now = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    let ts_ms = rt_shared::cloud_sync::now_ms();
    conn.execute(
        "INSERT INTO units(model, unit_sn, created_at, updated_at, deleted_at, synced_at)
         VALUES (?1, ?2, ?3, ?4, NULL, NULL)
         ON CONFLICT(model, unit_sn) DO UPDATE
         SET deleted_at = NULL, updated_at = excluded.updated_at, synced_at = NULL",
        params![model, sn, now, ts_ms],
    )
    .map_err(|e| format!("写入设备编号失败: {e}"))?;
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
                metrics_summary: summarize_report_item_metrics(it),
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
    let suite_kind = doc["suiteKind"].as_str().unwrap_or("").to_owned();
    let suite_label = doc["suiteLabel"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| match suite_kind.as_str() {
            "release" => "发版测试".into(),
            "characteristic" => "特性测试".into(),
            "factory" => "出厂测试".into(),
            _ => String::new(),
        });
    Some(SavedTestReport {
        file_name,
        path: path.to_path_buf(),
        timestamp_epoch_sec: ts,
        formatted_time: if ts > 0 {
            format_epoch_utc(ts)
        } else {
            "—".into()
        },
        suite_kind,
        suite_label,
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

fn summarize_report_item_metrics(it: &Value) -> String {
    if it["metrics"].is_object() {
        return summarize_json_object(&it["metrics"]);
    }
    if let Some(kpis) = it["kpis"].as_array() {
        let mut parts: Vec<String> = kpis
            .iter()
            .take(4)
            .filter_map(|k| {
                let lbl = k["label"].as_str()?.trim();
                let val = k["value"].as_str()?.trim();
                if lbl.is_empty() || val.is_empty() {
                    return None;
                }
                let unit = k["unit"].as_str().unwrap_or("").trim();
                if unit.is_empty() {
                    Some(format!("{lbl}={val}"))
                } else {
                    Some(format!("{lbl}={val} {unit}"))
                }
            })
            .collect();
        if let Some(pts) = it["points"].as_array().filter(|p| !p.is_empty()) {
            parts.push(format!("{} 采样点", pts.len()));
        }
        return parts.join(" · ");
    }
    String::new()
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

pub(super) fn delete_test_report(unit_dir: &Path, report_path: &Path) -> Result<(), String> {
    let tests_dir = unit_dir.join(TESTS_DIR);
    let canon_dir =
        fs::canonicalize(&tests_dir).map_err(|e| format!("无法访问测试报告目录: {e}"))?;
    let canon_file =
        fs::canonicalize(report_path).map_err(|e| format!("无法定位待删除报告: {e}"))?;
    let is_json = canon_file
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    if !canon_file.starts_with(&canon_dir) || !canon_file.is_file() || !is_json {
        return Err("仅允许删除当前样品测试目录下的报告 JSON 文件".to_owned());
    }
    fs::remove_file(&canon_file).map_err(|e| format!("删除测试报告失败: {e}"))?;
    let companion_md = canon_file.with_extension("md");
    if companion_md.is_file() && companion_md.starts_with(&canon_dir) {
        let _ = fs::remove_file(&companion_md);
    }
    Ok(())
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

pub(super) fn resolve_records_db_path(
    seeds: &[ModelSeed],
    devices_dir: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(dir) = devices_dir {
        let data_dir = if dir
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("devices"))
            && let Some(parent) = dir.parent()
        {
            parent.join(device_sn::DATA_DIR)
        } else {
            dir.join(device_sn::DATA_DIR)
        };
        return Some(data_dir.join(device_sn::DB_FILE));
    }
    for seed in seeds.iter().filter(|s| !s.is_external) {
        if let Some(parent) = seed.root_dir.parent()
            && parent
                .file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("projects"))
            && let Some(workspace) = parent.parent()
        {
            return Some(workspace.join(device_sn::DATA_DIR).join(device_sn::DB_FILE));
        }
    }
    if let Some(seed) = seeds.iter().find(|s| !s.is_external) {
        let base = if seed
            .root_dir
            .file_name()
            .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&seed.name))
        {
            seed.root_dir
                .parent()
                .unwrap_or(&seed.root_dir)
                .to_path_buf()
        } else {
            seed.root_dir.clone()
        };
        return Some(base.join(device_sn::DATA_DIR).join(device_sn::DB_FILE));
    }
    None
}

pub(crate) fn resolve_records_db_from_code_state(code_state: &Value) -> Option<PathBuf> {
    if let Some(dir) = code_state["dataDir"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
    {
        return Some(PathBuf::from(dir).join(device_sn::DB_FILE));
    }
    let seeds = collect_model_seeds(code_state);
    let devices_dir = resolve_devices_dir(code_state);
    resolve_records_db_path(&seeds, devices_dir.as_deref())
}

pub(super) fn preferred_docs_reveal_target(db_path: &Path) -> PathBuf {
    if db_path.is_file() {
        db_path.to_path_buf()
    } else if let Some(parent) = db_path.parent().filter(|p| p.is_dir()) {
        parent.to_path_buf()
    } else {
        db_path.to_path_buf()
    }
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

fn open_records_db_rw(db_path: &Path) -> Result<Connection, String> {
    rt_shared::cloud_sync::open_rw(db_path)
}

fn build_doc_record(
    file_name: String,
    sha256: String,
    bytes: u64,
    modified_epoch_sec: u64,
    shared_ref_count: usize,
    blob_cached: bool,
    uploaded_by: Option<String>,
) -> ModelDocRecord {
    let ext = Path::new(&file_name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_owned();
    let kind = classify_doc_ext(&ext);
    let formatted_time = if modified_epoch_sec > 0 {
        format_epoch_utc(modified_epoch_sec)
    } else {
        "—".into()
    };
    ModelDocRecord {
        file_name,
        ext,
        sha256,
        kind,
        bytes,
        modified_epoch_sec,
        formatted_time,
        shared_ref_count: shared_ref_count.max(1),
        blob_cached,
        uploaded_by,
    }
}

fn load_all_model_docs(db_path: &Path) -> HashMap<String, Vec<ModelDocRecord>> {
    let mut by_model: HashMap<String, Vec<ModelDocRecord>> = HashMap::new();
    if !db_path.is_file() {
        return by_model;
    }
    let Ok(db) = open_ro_db(db_path) else {
        return by_model;
    };
    let Ok(mut stmt) = db.prepare(
        "SELECT
            m.model_name,
            m.file_name,
            m.sha256,
            b.bytes,
            m.added_at,
            (SELECT COUNT(DISTINCT m2.model_name) FROM model_docs m2 WHERE m2.sha256 = m.sha256 AND m2.deleted_at IS NULL),
            b.data IS NOT NULL,
            m.uploaded_by_username
        FROM model_docs m
        JOIN doc_blobs b ON b.sha256 = m.sha256
        WHERE m.deleted_at IS NULL
        ORDER BY m.added_at DESC, m.file_name COLLATE NOCASE ASC",
    ) else {
        return by_model;
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?.max(0) as u64,
            row.get::<_, i64>(4)?.max(0) as u64,
            row.get::<_, i64>(5)?.max(1) as usize,
            row.get::<_, i64>(6).unwrap_or(1) != 0,
            row.get::<_, Option<String>>(7)?,
        ))
    }) else {
        return by_model;
    };
    for row in rows.flatten() {
        let (model_name, file_name, sha256, bytes, added_at, ref_count, blob_cached, uploaded_by) =
            row;
        by_model
            .entry(model_name.to_ascii_lowercase())
            .or_default()
            .push(build_doc_record(
                file_name,
                sha256,
                bytes,
                added_at,
                ref_count,
                blob_cached,
                uploaded_by,
            ));
    }
    by_model
}

#[cfg(test)]
pub(super) fn load_model_docs(db_path: &Path, model_name: &str) -> Vec<ModelDocRecord> {
    load_all_model_docs(db_path)
        .remove(&model_name.to_ascii_lowercase())
        .unwrap_or_default()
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

fn unique_model_doc_name(taken: &HashSet<String>, raw_name: &str) -> String {
    let (stem, ext) = sanitize_doc_file_name(raw_name);
    let mut candidate = format_doc_name(&stem, &ext, None);
    let mut seq = 1u32;
    while taken.contains(&candidate.to_lowercase()) {
        candidate = format_doc_name(&stem, &ext, Some(seq));
        seq += 1;
    }
    candidate
}

fn import_model_doc_inner(
    db_path: &Path,
    model_name: &str,
    raw_name: &str,
    bytes: &[u8],
) -> Result<ImportedModelDoc, String> {
    let model = model_name.trim();
    if model.is_empty() {
        return Err("型号名称无效".to_owned());
    }
    let sha256 = sha256_bytes(bytes);
    let byte_len = bytes.len() as i64;
    let now = now_epoch_sec() as i64;

    let mut conn = open_records_db_rw(db_path)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| format!("开启资料写入事务失败: {e}"))?;

    let existing_same: Option<String> = tx
        .query_row(
            "SELECT file_name FROM model_docs WHERE model_name = ?1 AND sha256 = ?2 AND deleted_at IS NULL",
            params![model, &sha256],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("检查重复资料失败: {e}"))?;
    if let Some(existing) = existing_same {
        return Err(format!("当前型号已存在相同资料: {existing}"));
    }

    let existing_blob: Option<bool> = tx
        .query_row(
            "SELECT data IS NOT NULL FROM doc_blobs WHERE sha256 = ?1",
            params![&sha256],
            |r| Ok(r.get::<_, i64>(0)? != 0),
        )
        .optional()
        .map_err(|e| format!("检查共享资料数据失败: {e}"))?;

    let blob_exists = existing_blob.is_some();
    match existing_blob {
        None => {
            tx.execute(
                "INSERT INTO doc_blobs(sha256, bytes, created_at, data) VALUES (?1, ?2, ?3, ?4)",
                params![&sha256, byte_len, now, bytes],
            )
            .map_err(|e| format!("写入资料二进制数据失败: {e}"))?;
        }
        Some(false) => {
            tx.execute(
                "UPDATE doc_blobs SET data = ?1, bytes = ?2 WHERE sha256 = ?3",
                params![bytes, byte_len, &sha256],
            )
            .map_err(|e| format!("回填资料二进制数据失败: {e}"))?;
        }
        Some(true) => {}
    }

    let mut taken = HashSet::new();
    {
        let mut stmt = tx
            .prepare(
                "SELECT file_name FROM model_docs WHERE model_name = ?1 AND deleted_at IS NULL",
            )
            .map_err(|e| format!("读取型号已有资料列表失败: {e}"))?;
        let names = stmt
            .query_map(params![model], |row| row.get::<_, String>(0))
            .map_err(|e| format!("查询型号已有资料列表失败: {e}"))?;
        for name in names.flatten() {
            taken.insert(name.to_lowercase());
        }
    }

    let display_name = unique_model_doc_name(&taken, raw_name);
    let doc_uuid = rt_shared::cloud_sync::new_uuid_v7();
    let updated_at = rt_shared::cloud_sync::now_ms();
    tx.execute(
        "INSERT INTO model_docs(doc_uuid, model_name, file_name, sha256, added_at, updated_at, deleted_at, synced_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL)",
        params![doc_uuid, model, &display_name, &sha256, now, updated_at],
    )
    .map_err(|e| format!("保存型号资料关联失败: {e}"))?;

    tx.commit()
        .map_err(|e| format!("提交资料数据库事务失败: {e}"))?;

    Ok(ImportedModelDoc {
        file_name: display_name,
        sha256,
        shared_reused: blob_exists,
    })
}

pub(super) fn import_model_doc(
    db_path: &Path,
    model_name: &str,
    source_path: &Path,
) -> Result<ImportedModelDoc, String> {
    if source_path.is_dir() {
        return Err("暂不支持直接上传文件夹, 请选择具体文件".to_owned());
    }
    if !source_path.is_file() {
        return Err("所选资料文件不存在".to_owned());
    }
    let raw_name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("document");
    let bytes = fs::read(source_path).map_err(|e| format!("读取资料文件失败: {e}"))?;
    import_model_doc_inner(db_path, model_name, raw_name, &bytes)
}

pub(super) fn import_model_doc_bytes(
    db_path: &Path,
    model_name: &str,
    raw_name: &str,
    bytes: &[u8],
) -> Result<ImportedModelDoc, String> {
    import_model_doc_inner(db_path, model_name, raw_name, bytes)
}

pub(super) fn delete_model_doc(
    db_path: &Path,
    model_name: &str,
    file_name: &str,
) -> Result<DeleteDocOutcome, String> {
    if !db_path.is_file() {
        return Err("资料数据库不存在".to_owned());
    }
    let mut conn = open_records_db_rw(db_path)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| format!("开启资料删除事务失败: {e}"))?;

    let (doc_id, sha256, was_synced): (i64, String, bool) = tx
        .query_row(
            "SELECT id, sha256, synced_at IS NOT NULL FROM model_docs
             WHERE model_name = ?1 AND file_name = ?2 AND deleted_at IS NULL",
            params![model_name, file_name],
            |row| Ok((row.get(0)?, row.get(1)?, row.get::<_, i64>(2)? != 0)),
        )
        .optional()
        .map_err(|e| format!("查询待删除资料失败: {e}"))?
        .ok_or_else(|| "未找到待删除的资料记录".to_owned())?;

    if was_synced {
        let ts_ms = rt_shared::cloud_sync::now_ms();
        tx.execute(
            "UPDATE model_docs SET deleted_at = ?1, updated_at = ?1, synced_at = NULL WHERE id = ?2",
            params![ts_ms, doc_id],
        )
        .map_err(|e| format!("标记资料已删除失败: {e}"))?;
    } else {
        tx.execute("DELETE FROM model_docs WHERE id = ?1", [doc_id])
            .map_err(|e| format!("删除资料引用失败: {e}"))?;
    }

    let remaining_active: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM model_docs WHERE sha256 = ?1 AND deleted_at IS NULL",
            params![&sha256],
            |row| row.get(0),
        )
        .map_err(|e| format!("统计资料引用数失败: {e}"))?;
    let remaining_any: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM model_docs WHERE sha256 = ?1",
            params![&sha256],
            |row| row.get(0),
        )
        .map_err(|e| format!("统计资料总引用数失败: {e}"))?;

    let outcome = if remaining_active == 0 {
        if remaining_any == 0 {
            tx.execute("DELETE FROM doc_blobs WHERE sha256 = ?1", params![&sha256])
                .map_err(|e| format!("回收资料二进制数据失败: {e}"))?;
        } else {
            tx.execute(
                "UPDATE doc_blobs SET data = NULL WHERE sha256 = ?1 AND synced_at IS NOT NULL",
                params![&sha256],
            )
            .map_err(|e| format!("清理资料本地缓存失败: {e}"))?;
        }
        DeleteDocOutcome::DeletedFile
    } else {
        DeleteDocOutcome::RemovedReference
    };

    tx.commit()
        .map_err(|e| format!("提交资料删除事务失败: {e}"))?;
    Ok(outcome)
}

fn sqlite_table_exists(tx: &rusqlite::Transaction<'_>, table: &str) -> bool {
    tx.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [table],
        |_| Ok(()),
    )
    .is_ok()
}

fn remove_session_in_tx(
    tx: &rusqlite::Transaction<'_>,
    session_id: i64,
    was_synced: bool,
    ts_ms: i64,
    now_iso: &str,
) -> Result<(), String> {
    for sql in [
        "DELETE FROM blocks WHERE session_id = ?1",
        "DELETE FROM events WHERE session_id = ?1",
        "DELETE FROM snapshots WHERE session_id = ?1",
        "DELETE FROM runs WHERE session_id = ?1",
    ] {
        tx.execute(sql, [session_id])
            .map_err(|e| format!("清理会话关联记录失败: {e}"))?;
    }
    if was_synced {
        tx.execute(
            "UPDATE sessions
             SET deleted_at = ?1,
                 updated_at = ?1,
                 synced_at = NULL,
                 blocks_local_cached = 0,
                 ended_at = COALESCE(ended_at, ?2)
             WHERE id = ?3",
            params![ts_ms, now_iso, session_id],
        )
        .map_err(|e| format!("标记会话已删除失败: {e}"))?;
    } else {
        tx.execute("DELETE FROM sessions WHERE id = ?1", [session_id])
            .map_err(|e| format!("删除会话记录失败: {e}"))?;
    }
    Ok(())
}

fn gc_doc_blob_in_tx(tx: &rusqlite::Transaction<'_>, sha256: &str) -> Result<(), String> {
    let remaining_active: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM model_docs WHERE sha256 = ?1 AND deleted_at IS NULL",
            params![sha256],
            |row| row.get(0),
        )
        .map_err(|e| format!("统计资料引用数失败: {e}"))?;
    if remaining_active > 0 {
        return Ok(());
    }
    let remaining_any: i64 = tx
        .query_row(
            "SELECT COUNT(*) FROM model_docs WHERE sha256 = ?1",
            params![sha256],
            |row| row.get(0),
        )
        .map_err(|e| format!("统计资料总引用数失败: {e}"))?;
    if remaining_any == 0 {
        tx.execute("DELETE FROM doc_blobs WHERE sha256 = ?1", params![sha256])
            .map_err(|e| format!("回收资料二进制数据失败: {e}"))?;
    } else {
        tx.execute(
            "UPDATE doc_blobs SET data = NULL WHERE sha256 = ?1 AND synced_at IS NOT NULL",
            params![sha256],
        )
        .map_err(|e| format!("清理资料本地缓存失败: {e}"))?;
    }
    Ok(())
}

fn dir_contains_project_file(dir: &Path) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.to_ascii_lowercase().ends_with(".rtcode.json"))
    })
}

pub(super) fn delete_session(db_path: &Path, session_id: i64) -> Result<(), String> {
    if !db_path.is_file() {
        return Err("设备记录数据库不存在".to_owned());
    }
    let mut conn = open_records_db_rw(db_path)?;
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|e| format!("开启会话删除事务失败: {e}"))?;
    let was_synced: bool = tx
        .query_row(
            "SELECT synced_at IS NOT NULL FROM sessions WHERE id = ?1 AND deleted_at IS NULL",
            [session_id],
            |row| Ok(row.get::<_, i64>(0)? != 0),
        )
        .optional()
        .map_err(|e| format!("查询待删除会话失败: {e}"))?
        .ok_or_else(|| "未找到待删除的会话记录".to_owned())?;
    let ts_ms = rt_shared::cloud_sync::now_ms();
    let now_iso = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    remove_session_in_tx(&tx, session_id, was_synced, ts_ms, &now_iso)?;
    tx.commit()
        .map_err(|e| format!("提交会话删除事务失败: {e}"))
}

pub(super) fn delete_unit(
    db_path: &Path,
    model_name: &str,
    unit_sn: &str,
    units_root: &Path,
    unit_dir: &Path,
) -> Result<(), String> {
    let model = model_name.trim();
    if model.is_empty() {
        return Err("型号名称无效".to_owned());
    }
    let valid_sn = unit_sn == device_sn::UNASSIGNED
        || matches!(device_sn::normalize(unit_sn), Ok(Some(norm)) if norm == unit_sn);
    if !valid_sn {
        return Err("样品编号无效".to_owned());
    }

    if db_path.is_file() {
        let mut conn = open_records_db_rw(db_path)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("开启样品删除事务失败: {e}"))?;
        let ts_ms = rt_shared::cloud_sync::now_ms();
        let now_iso = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        let sessions: Vec<(i64, bool)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, synced_at IS NOT NULL FROM sessions
                     WHERE model = ?1 COLLATE NOCASE AND unit_sn = ?2 AND deleted_at IS NULL",
                )
                .map_err(|e| format!("查询样品会话失败: {e}"))?;
            let rows = stmt
                .query_map(params![model, unit_sn], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? != 0))
                })
                .map_err(|e| format!("读取样品会话失败: {e}"))?;
            rows.flatten().collect()
        };
        for (sid, was_synced) in sessions {
            remove_session_in_tx(&tx, sid, was_synced, ts_ms, &now_iso)?;
        }

        let unit_synced: Option<bool> = tx
            .query_row(
                "SELECT synced_at IS NOT NULL FROM units
                 WHERE model = ?1 COLLATE NOCASE AND unit_sn = ?2 AND deleted_at IS NULL",
                params![model, unit_sn],
                |r| Ok(r.get::<_, i64>(0)? != 0),
            )
            .optional()
            .map_err(|e| format!("查询样品注册记录失败: {e}"))?;
        match unit_synced {
            Some(true) => {
                tx.execute(
                    "UPDATE units
                     SET deleted_at = ?1, updated_at = ?1, synced_at = NULL
                     WHERE model = ?2 COLLATE NOCASE AND unit_sn = ?3",
                    params![ts_ms, model, unit_sn],
                )
                .map_err(|e| format!("标记样品已删除失败: {e}"))?;
            }
            Some(false) => {
                tx.execute(
                    "DELETE FROM units WHERE model = ?1 COLLATE NOCASE AND unit_sn = ?2",
                    params![model, unit_sn],
                )
                .map_err(|e| format!("删除样品记录失败: {e}"))?;
            }
            None => {}
        }

        if sqlite_table_exists(&tx, "device_uids") {
            tx.execute(
                "DELETE FROM device_uids
                 WHERE model = ?1 COLLATE NOCASE AND (unit_sn = ?2 OR mcu_uid = ?2)",
                params![model, unit_sn],
            )
            .map_err(|e| format!("清理设备 UID 绑定失败: {e}"))?;
        }

        tx.commit()
            .map_err(|e| format!("提交样品删除事务失败: {e}"))?;
    }

    if unit_dir.exists() {
        let canon_root =
            fs::canonicalize(units_root).map_err(|e| format!("无法访问型号样品目录: {e}"))?;
        let canon_unit =
            fs::canonicalize(unit_dir).map_err(|e| format!("无法定位样品目录: {e}"))?;
        if canon_unit == canon_root
            || !canon_unit.starts_with(&canon_root)
            || dir_contains_project_file(&canon_unit)
        {
            return Err("样品目录路径校验未通过, 已拒绝删除".to_owned());
        }
        fs::remove_dir_all(&canon_unit).map_err(|e| format!("删除样品目录失败: {e}"))?;
    }

    Ok(())
}

pub(super) fn delete_model_records(
    db_path: &Path,
    model_name: &str,
    units_root: &Path,
    _is_external: bool,
) -> Result<(), String> {
    let model = model_name.trim();
    if model.is_empty() {
        return Err("型号名称无效".to_owned());
    }

    if db_path.is_file() {
        let mut conn = open_records_db_rw(db_path)?;
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| format!("开启型号记录删除事务失败: {e}"))?;
        let ts_ms = rt_shared::cloud_sync::now_ms();
        let now_iso = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);

        let docs: Vec<(i64, String, bool)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, sha256, synced_at IS NOT NULL FROM model_docs
                     WHERE model_name = ?1 COLLATE NOCASE AND deleted_at IS NULL",
                )
                .map_err(|e| format!("查询型号资料失败: {e}"))?;
            let rows = stmt
                .query_map([model], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? != 0,
                    ))
                })
                .map_err(|e| format!("读取型号资料失败: {e}"))?;
            rows.flatten().collect()
        };
        let mut affected_shas = BTreeSet::new();
        for (doc_id, sha256, was_synced) in docs {
            if was_synced {
                tx.execute(
                    "UPDATE model_docs
                     SET deleted_at = ?1, updated_at = ?1, synced_at = NULL
                     WHERE id = ?2",
                    params![ts_ms, doc_id],
                )
                .map_err(|e| format!("标记型号资料已删除失败: {e}"))?;
            } else {
                tx.execute("DELETE FROM model_docs WHERE id = ?1", [doc_id])
                    .map_err(|e| format!("删除型号资料失败: {e}"))?;
            }
            affected_shas.insert(sha256);
        }
        for sha in affected_shas {
            gc_doc_blob_in_tx(&tx, &sha)?;
        }

        let sessions: Vec<(i64, bool)> = {
            let mut stmt = tx
                .prepare(
                    "SELECT id, synced_at IS NOT NULL FROM sessions
                     WHERE model = ?1 COLLATE NOCASE AND deleted_at IS NULL",
                )
                .map_err(|e| format!("查询型号会话失败: {e}"))?;
            let rows = stmt
                .query_map([model], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)? != 0))
                })
                .map_err(|e| format!("读取型号会话失败: {e}"))?;
            rows.flatten().collect()
        };
        for (sid, was_synced) in sessions {
            remove_session_in_tx(&tx, sid, was_synced, ts_ms, &now_iso)?;
        }

        tx.execute(
            "DELETE FROM units
             WHERE model = ?1 COLLATE NOCASE AND deleted_at IS NULL AND synced_at IS NULL",
            [model],
        )
        .map_err(|e| format!("删除型号未同步样品记录失败: {e}"))?;
        tx.execute(
            "UPDATE units
             SET deleted_at = ?1, updated_at = ?1, synced_at = NULL
             WHERE model = ?2 COLLATE NOCASE AND deleted_at IS NULL AND synced_at IS NOT NULL",
            params![ts_ms, model],
        )
        .map_err(|e| format!("标记型号样品已删除失败: {e}"))?;

        if sqlite_table_exists(&tx, "device_uids") {
            tx.execute(
                "DELETE FROM device_uids WHERE model = ?1 COLLATE NOCASE",
                [model],
            )
            .map_err(|e| format!("清理型号 UID 绑定失败: {e}"))?;
        }

        tx.commit()
            .map_err(|e| format!("提交型号记录删除事务失败: {e}"))?;
    }

    if units_root.exists() {
        let canon =
            fs::canonicalize(units_root).map_err(|e| format!("无法访问型号记录目录: {e}"))?;
        if canon.parent().is_none() || dir_contains_project_file(&canon) {
            return Err("拒绝删除包含工程配置文件的目录".to_owned());
        }
        fs::remove_dir_all(&canon).map_err(|e| format!("删除型号本地记录目录失败: {e}"))?;
    }

    Ok(())
}

pub(super) fn read_model_doc_bytes(db_path: &Path, sha256: &str) -> Result<Vec<u8>, String> {
    if !db_path.is_file() {
        return Err("资料数据库不存在".to_owned());
    }
    let cached: Option<Option<Vec<u8>>> = {
        let conn = open_ro_db(db_path).map_err(|e| format!("打开资料数据库失败: {e}"))?;
        conn.query_row(
            "SELECT data FROM doc_blobs WHERE sha256 = ?1",
            params![sha256],
            |row| row.get::<_, Option<Vec<u8>>>(0),
        )
        .optional()
        .map_err(|e| format!("读取资料内容失败: {e}"))?
    };
    match cached {
        Some(Some(bytes)) => Ok(bytes),
        Some(None) => {
            let cfg = rt_shared::cloud_sync::load_config(db_path)?;
            if !cfg.is_logged_in() {
                return Err("该资料仅保存在云端, 请先登录云端账户后自动拉取".to_owned());
            }
            let _ = rt_shared::cloud_sync::fetch_doc_blob(db_path, &cfg, sha256)?;
            let conn = open_ro_db(db_path).map_err(|e| format!("打开资料数据库失败: {e}"))?;
            conn.query_row(
                "SELECT data FROM doc_blobs WHERE sha256 = ?1",
                params![sha256],
                |row| row.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()
            .map_err(|e| format!("读取云端缓存资料失败: {e}"))?
            .flatten()
            .ok_or_else(|| "下载云端资料后未能读取内容".to_owned())
        }
        None => Err("数据库中未找到该资料内容".to_owned()),
    }
}

pub(super) fn ensure_session_blocks_cached(
    db_path: &Path,
    session_id: i64,
) -> Result<bool, String> {
    if !db_path.is_file() {
        return Ok(false);
    }
    let state: Option<(i64, i64, i64)> = {
        let conn = open_ro_db(db_path).map_err(|e| format!("打开数据库失败: {e}"))?;
        conn.query_row(
            "SELECT blocks_local_cached, blocks_remote_ready, blocks_total FROM sessions WHERE id = ?1",
            [session_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .map_err(|e| format!("查询会话缓存状态失败: {e}"))?
    };
    let Some((cached, remote_ready, total)) = state else {
        return Ok(false);
    };
    if cached != 0 || total <= 0 {
        return Ok(false);
    }
    if remote_ready == 0 {
        return Err("该会话波形尚未上传至云端".to_owned());
    }
    let cfg = rt_shared::cloud_sync::load_config(db_path)?;
    if !cfg.is_logged_in() {
        return Err("该波形仅保存在云端, 请先登录云端账户后按需拉取".to_owned());
    }
    rt_shared::cloud_sync::fetch_session_blocks(db_path, &cfg, session_id)
}

pub(super) fn ensure_calibration_blocks_cached(
    db_path: &Path,
    calibration_id: i64,
) -> Result<bool, String> {
    if !db_path.is_file() {
        return Ok(false);
    }
    let session_id: Option<i64> = {
        let conn = open_ro_db(db_path).map_err(|e| format!("打开数据库失败: {e}"))?;
        conn.query_row(
            "SELECT session_id FROM runs WHERE id = ?1",
            [calibration_id],
            |r| r.get(0),
        )
        .optional()
        .map_err(|e| format!("查询校准关联会话失败: {e}"))?
    };
    let Some(sid) = session_id else {
        return Ok(false);
    };
    ensure_session_blocks_cached(db_path, sid)
}

pub(super) fn export_model_doc(
    db_path: &Path,
    sha256: &str,
    dest_path: &Path,
) -> Result<(), String> {
    let bytes = read_model_doc_bytes(db_path, sha256)?;
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建导出目录失败: {e}"))?;
    }
    fs::write(dest_path, bytes).map_err(|e| format!("写入导出文件失败: {e}"))
}

pub(super) fn materialize_model_doc(
    db_path: &Path,
    sha256: &str,
    file_name: &str,
) -> Result<PathBuf, String> {
    let hash_hex: String = sha256
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .take(16)
        .collect();
    if hash_hex.len() < 8 {
        return Err("资料校验摘要无效".to_owned());
    }
    let (stem, ext) = sanitize_doc_file_name(file_name);
    let safe_name = format_doc_name(&stem, &ext, None);
    let cache_dir = std::env::temp_dir()
        .join("rtstudio-docs-cache")
        .join(hash_hex);
    let cached_path = cache_dir.join(&safe_name);

    if cached_path.is_file()
        && sha256_file(&cached_path)
            .ok()
            .is_some_and(|(h, _)| h == sha256)
    {
        return Ok(cached_path);
    }

    let bytes = read_model_doc_bytes(db_path, sha256)?;
    fs::create_dir_all(&cache_dir).map_err(|e| format!("创建资料预览缓存目录失败: {e}"))?;
    let mut tmp = tempfile::NamedTempFile::new_in(&cache_dir)
        .map_err(|e| format!("创建临时文件失败: {e}"))?;
    std::io::Write::write_all(&mut tmp, &bytes).map_err(|e| format!("写入资料缓存失败: {e}"))?;
    if tmp.persist(&cached_path).is_err()
        && !(cached_path.is_file()
            && sha256_file(&cached_path)
                .ok()
                .is_some_and(|(h, _)| h == sha256))
    {
        fs::write(&cached_path, &bytes).map_err(|e| format!("落盘资料缓存失败: {e}"))?;
    }
    Ok(cached_path)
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
        0x110B | 0x2301 => match id {
            0 => Some("无"),
            _ => u8::try_from(id)
                .ok()
                .and_then(rt_shared::model::status::ntc_model_label),
        },
        0x1401 => match id {
            0 => Some("无"),
            _ => u8::try_from(id)
                .ok()
                .and_then(rt_shared::model::status::torque_sensor_label),
        },
        0x1404 => match id {
            0 => Some("关闭"),
            1 => Some("残余力矩记忆"),
            2 => Some("动态滞回"),
            _ => None,
        },
        0x2106 | 0x2108 | 0x3103 | 0x4202 => match id {
            0 => Some("关闭"),
            1 => Some("开启"),
            _ => None,
        },
        0x3104 => match id {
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
    if code == Some(0x1404) {
        return "上报补偿".into();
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
        "friction_id" => "摩擦与齿槽辨识",
        "harmonic_reducer_torque_ripple" => "谐波减速机力矩倍频辨识",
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
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let _ = db.busy_timeout(Duration::from_millis(2000));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");
    Ok(db)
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
                "boardModel": "FFTAI",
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

    fn populate_unit_dbs(db_path: &Path, model: &str, sn: &str, session_id: i64) {
        let conn = open_records_db_rw(db_path).unwrap();
        let sn_col: Option<&str> = (sn != device_sn::UNASSIGNED).then_some(sn);
        let session_uuid = rt_shared::cloud_sync::new_uuid_v7();
        conn.execute(
            "INSERT OR IGNORE INTO units(model, unit_sn, created_at, updated_at) VALUES (?1, ?2, '2026-12-20T10:00:00+08:00', 1)",
            params![model, sn],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sessions(
                id, session_uuid, origin_machine, model, unit_sn, sn, project, transport,
                started_at, connected_at, ended_at, samples, recording_error, updated_at,
                blocks_total, blocks_bytes, blocks_remote_ready, blocks_local_cached
             ) VALUES (?1, ?2, 'test-pc', ?3, ?4, ?5, ?3, 'jlink', '2026-12-20T10:00:00+08:00', '2026-12-20T10:00:01+08:00', '2026-12-20T10:05:00+08:00', 500, NULL, 1, 1, 1, 0, 1)",
            params![session_id, session_uuid, model, sn, sn_col],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO events(session_id, recorded_at, time_s, level, source, message) VALUES (?1, '2026-12-20 10:00:01', 0.1, 'info', 'device', 'connected')",
            [session_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO events(session_id, recorded_at, time_s, level, source, message) VALUES (?1, '2026-12-20 10:01:30', 90.0, 'warn', 'connect', 'retry')",
            [session_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO events(session_id, recorded_at, time_s, level, source, message) VALUES (?1, '2026-12-20 10:02:00', 120.0, 'error', 'device', 'overvoltage')",
            [session_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO snapshots(session_id, recorded_at, action, source, entries_json) VALUES (?1, '2026-12-20T10:00:02+08:00', 'sdo.refresh', 'firmware', '[{\"id\":\"sdo.1101\",\"index\":\"0x1101\",\"name\":\"相电阻\",\"value\":0.15,\"unit\":\"Ω\"}]')",
            [session_id],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO runs(session_id, recorded_at, workflow, variant, first_row, end_row, friction_json, curve_json) VALUES (?1, '2026-12-20T10:01:00+08:00', 'electrical_zero', NULL, 10, 210, NULL, '{\"title\":\"电角度零位校准\",\"columns\":[{\"id\":\"iq_a\",\"label\":\"q 轴电流\"}]}')",
            [session_id],
        )
        .unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO layouts(id, channels_json) VALUES (1, '[\"bus_voltage_v\",\"iq_a\"]')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO blocks(session_id, first_row, nrows, start_s, end_s, layout_id, codec, payload_bytes, payload) VALUES (?1, 0, 500, 1.0, 3.5, 1, 'v1', 1, X'00')",
            [session_id],
        )
        .unwrap();
    }

    #[test]
    fn scans_models_sorts_units_naturally_and_reads_all_databases() {
        let tmp = tempfile::tempdir().unwrap();
        let p_a = make_project(tmp.path(), "NEO_45E", "STM32H745", None);
        let p_b = make_project(tmp.path(), "NEO_75H_KW", "STM32H745", Some("KW"));
        let b_dir = p_b.parent().unwrap();
        let db_path = tmp
            .path()
            .join(device_sn::DATA_DIR)
            .join(device_sn::DB_FILE);
        populate_unit_dbs(&db_path, "NEO_75H_KW", "10", 1001);
        populate_unit_dbs(&db_path, "NEO_75H_KW", "2", 1002);
        populate_unit_dbs(&db_path, "NEO_75H_KW", "_unassigned", 1003);

        let report = json!({
            "schema": "abd-foc-hardware-test-report/v1",
            "timestampEpochSec": 1_797_767_200u64,
            "suiteTitle": "实机验收测试",
            "project": "NEO_75H_KW",
            "mcu": "STM32H745",
            "transport": "debugger",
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
        assert_eq!(models[0].units[0].db_file_count, 1);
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

        let detail = load_unit_detail(&db_path, "NEO_75H_KW", &b_dir.join("devices/2"), "2");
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
    fn registers_unit_without_dir_and_imports_report() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp
            .path()
            .join(device_sn::DATA_DIR)
            .join(device_sn::DB_FILE);
        let sn = register_unit(&db_path, "M", "  SN-009 ").unwrap();
        assert_eq!(sn, "SN-009");
        assert!(db_path.is_file());
        assert!(!tmp.path().join("devices/SN-009").exists());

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

        let detail = load_unit_detail(&db_path, "M", &unit_dir, "SN-009");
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
        let db_path = resolve_records_db_path(&seeds, None).unwrap();
        assert_eq!(
            db_path,
            tmp.path()
                .join(device_sn::DATA_DIR)
                .join(device_sn::DB_FILE)
        );
        let fp_empty = database_fingerprint(&seeds, None);
        assert!(!db_path.exists());

        let src_dir = tmp.path().join("external");
        fs::create_dir_all(&src_dir).unwrap();
        let pdf_src = src_dir.join("用户手册 v1.pdf");
        let png_src = src_dir.join("pinout.png");
        let sub_dir = src_dir.join("folder");
        fs::create_dir_all(&sub_dir).unwrap();
        fs::write(&pdf_src, b"%PDF-1.7 manual").unwrap();
        fs::write(&png_src, b"png").unwrap();

        let saved_pdf = import_model_doc(&db_path, "NEO_75H_LD", &pdf_src).unwrap();
        assert!(!saved_pdf.shared_reused);
        assert!(import_model_doc(&db_path, "NEO_75H_LD", &pdf_src).is_err());
        let saved_pdf_v2 = import_model_doc_bytes(
            &db_path,
            "NEO_75H_LD",
            "用户手册 v1.pdf",
            b"%PDF-1.7 manual v2",
        )
        .unwrap();
        assert!(!saved_pdf_v2.shared_reused);
        let saved_png = import_model_doc(&db_path, "NEO_75H_LD", &png_src).unwrap();
        let saved_bytes =
            import_model_doc_bytes(&db_path, "NEO_75H_LD", "BOM.xlsx", b"xlsx").unwrap();
        assert!(import_model_doc(&db_path, "NEO_75H_LD", &sub_dir).is_err());

        let fp_after = database_fingerprint(&seeds, None);
        assert_ne!(fp_empty, fp_after);

        let models = scan_models(&seeds, None);
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].records_db_path, db_path);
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

        let materialized =
            materialize_model_doc(&db_path, &saved_pdf.sha256, &saved_pdf.file_name).unwrap();
        assert_eq!(fs::read(&materialized).unwrap(), b"%PDF-1.7 manual");
        let materialized_again =
            materialize_model_doc(&db_path, &saved_pdf.sha256, &saved_pdf.file_name).unwrap();
        assert_eq!(materialized, materialized_again);

        let exported_path = tmp.path().join("out").join("manual-export.pdf");
        export_model_doc(&db_path, &saved_pdf.sha256, &exported_path).unwrap();
        assert_eq!(fs::read(&exported_path).unwrap(), b"%PDF-1.7 manual");

        assert!(delete_model_doc(&db_path, "NEO_75H_LD", "missing.pdf").is_err());
        assert_eq!(
            delete_model_doc(&db_path, "NEO_75H_LD", &saved_pdf_v2.file_name).unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert_eq!(
            delete_model_doc(&db_path, "NEO_75H_LD", &saved_png.file_name).unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert_eq!(
            delete_model_doc(&db_path, "NEO_75H_LD", &saved_bytes.file_name).unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert_eq!(load_model_docs(&db_path, "NEO_75H_LD").len(), 1);
    }

    #[test]
    fn deduplicates_identical_docs_across_models_and_gcs_on_last_delete() {
        let tmp = tempfile::tempdir().unwrap();
        let projects_root = tmp.path().join("projects");
        let devices_root = tmp.path().join("devices");
        let data_root = tmp.path().join(device_sn::DATA_DIR);
        let p_a = make_project(&projects_root, "NEO_75H_LD", "STM32H745", Some("LD"));
        let p_b = make_project(&projects_root, "NEO_65H_LD", "STM32H745", Some("LD"));
        let p_c = make_project(&projects_root, "NEO_55H_LD", "STM32H745", Some("LD"));
        let db_path = data_root.join(device_sn::DB_FILE);
        populate_unit_dbs(&db_path, "FSANeo", "4", 2001);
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
        assert_eq!(
            resolve_records_db_path(&seeds, Some(&devices_root)).unwrap(),
            db_path
        );

        let src_dir = tmp.path().join("external");
        fs::create_dir_all(&src_dir).unwrap();
        let sensor_pdf = src_dir.join("蓝点力矩传感器.pdf");
        let renamed_copy = src_dir.join("蓝点传感器副本.pdf");
        let diff_same_name = src_dir.join("diff").join("蓝点力矩传感器.pdf");
        fs::create_dir_all(diff_same_name.parent().unwrap()).unwrap();
        fs::write(&sensor_pdf, b"%PDF-1.7 shared-torque-sensor-bytes").unwrap();
        fs::write(&renamed_copy, b"%PDF-1.7 shared-torque-sensor-bytes").unwrap();
        fs::write(&diff_same_name, b"%PDF-1.7 different-revision-bytes").unwrap();

        let first = import_model_doc(&db_path, "NEO_75H_LD", &sensor_pdf).unwrap();
        assert!(!first.shared_reused);
        let second = import_model_doc(&db_path, "NEO_65H_LD", &sensor_pdf).unwrap();
        assert!(second.shared_reused);
        assert_eq!(first.sha256, second.sha256);

        let third = import_model_doc(&db_path, "NEO_55H_LD", &renamed_copy).unwrap();
        assert!(third.shared_reused);
        assert_eq!(third.sha256, first.sha256);
        assert_eq!(third.file_name, "蓝点传感器副本.pdf");

        let external_ref = import_model_doc(&db_path, "FSANeo", &sensor_pdf).unwrap();
        assert!(external_ref.shared_reused);
        assert_eq!(external_ref.sha256, first.sha256);

        let rev2 = import_model_doc(&db_path, "NEO_65H_LD", &diff_same_name).unwrap();
        assert!(!rev2.shared_reused);
        assert_ne!(rev2.sha256, first.sha256);
        assert_eq!(rev2.file_name, "蓝点力矩传感器_1.pdf");

        let blob_count: i64 = open_ro_db(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM doc_blobs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(blob_count, 2);

        let models = scan_models(&seeds, Some(&devices_root));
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
            4
        );
        assert_eq!(
            find_doc("NEO_65H_LD", "蓝点力矩传感器.pdf").shared_ref_count,
            4
        );
        assert_eq!(
            find_doc("NEO_55H_LD", "蓝点传感器副本.pdf").shared_ref_count,
            4
        );
        assert_eq!(find_doc("FSANeo", "蓝点力矩传感器.pdf").shared_ref_count, 4);
        assert_eq!(
            find_doc("NEO_65H_LD", "蓝点力矩传感器_1.pdf").shared_ref_count,
            1
        );

        assert_eq!(
            delete_model_doc(&db_path, "NEO_75H_LD", "蓝点力矩传感器.pdf").unwrap(),
            DeleteDocOutcome::RemovedReference
        );
        assert!(read_model_doc_bytes(&db_path, &first.sha256).is_ok());
        assert_eq!(
            delete_model_doc(&db_path, "NEO_65H_LD", "蓝点力矩传感器.pdf").unwrap(),
            DeleteDocOutcome::RemovedReference
        );
        assert_eq!(
            delete_model_doc(&db_path, "FSANeo", "蓝点力矩传感器.pdf").unwrap(),
            DeleteDocOutcome::RemovedReference
        );
        assert!(read_model_doc_bytes(&db_path, &first.sha256).is_ok());
        assert_eq!(
            delete_model_doc(&db_path, "NEO_55H_LD", "蓝点传感器副本.pdf").unwrap(),
            DeleteDocOutcome::DeletedFile
        );
        assert!(read_model_doc_bytes(&db_path, &first.sha256).is_err());

        let blob_count_after: i64 = open_ro_db(&db_path)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM doc_blobs", [], |r| r.get(0))
            .unwrap();
        assert_eq!(blob_count_after, 1);
    }

    #[test]
    fn resolves_sdo_enum_values_and_strips_parenthetical_param_hints() {
        let raw = json!([
            {"id": "sdo.110B", "index": "0x110B", "name": "NTC 型号", "value": 1.0, "unit": ""},
            {"id": "sdo.2301", "index": "0x2301", "name": "NTC 型号", "value": 2.0, "unit": ""},
            {"id": "sdo.1401", "index": "0x1401", "name": "力矩传感器型号", "value": 1.0, "unit": ""},
            {"id": "sdo.1404", "index": "0x1404", "name": "上报补偿 (0关 1记忆 2滞回)", "value": 0.0, "unit": ""},
            {"id": "sdo.1404", "index": "0x1404", "name": "上报补偿 (0关 1记忆 2滞回)", "value": 2, "unit": ""},
            {"id": "sdo.2106", "index": "0x2106", "name": "每次使能前采集零偏", "value": 0, "unit": ""},
            {"id": "sdo.3103", "index": "0x3103", "name": "电压前馈", "value": 1, "unit": ""},
            {"id": "sdo.4202", "index": "0x4202", "name": "力矩闭环", "value": 1, "unit": ""},
            {"id": "sdo.6101", "index": "0x6101", "name": "观测器", "value": 2.0, "unit": ""},
            {"id": "sdo.6102", "index": "0x6102", "name": "零速启动", "value": 1.0, "unit": ""},
            {"id": "sdo.4207", "index": "0x4207", "name": "指令低通(0 关闭)", "value": 0.0, "unit": "Hz"},
            {"id": "sdo.4208", "index": "0x4208", "name": "测量低通(0 默认200)", "value": 200.0, "unit": "Hz"},
            {"id": "sdo.420E", "index": "0x420E", "name": "DOB 变化率限幅(0 自动)", "value": 128.0, "unit": "N*m/s"},
            {"id": "sdo.7301", "index": "0x7301", "name": "力矩比例增益(0 关闭)", "value": 0.0, "unit": ""},
            {"id": "sdo.9202", "index": "0x9202", "name": "校准速度", "value": 0.5, "unit": "rad/s"}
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
                ("DOB 变化率限幅", "128"),
                ("力矩比例增益", "0"),
                ("校准速度", "0.5"),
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
        let residual = rows.iter().find(|r| r["index"] == "0x1404").unwrap();
        assert_eq!(residual["label"], "上报补偿");
        assert_eq!(residual["group"], "力矩传感器");
    }

    #[test]
    fn scans_external_non_project_devices_and_tracks_fingerprint() {
        let tmp = tempfile::tempdir().unwrap();
        let projects_root = tmp.path().join("projects");
        let devices_root = tmp.path().join("devices");
        let data_root = tmp.path().join(device_sn::DATA_DIR);
        let proj_path = make_project(&projects_root, "NEO_45E", "STM32H745", None);
        let db_path = data_root.join(device_sn::DB_FILE);
        populate_unit_dbs(&db_path, "FSANeo", "4", 3001);
        populate_unit_dbs(&db_path, "New FOC", "_unassigned", 3002);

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
        let fp_before = database_fingerprint(&seeds, Some(&devices_root));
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

        assert_eq!(fsaneo.records_db_path, data_root.join(device_sn::DB_FILE));
        assert!(!devices_root.join("FSANeo").exists());
        let added = register_unit(&fsaneo.records_db_path, "FSANeo", "5").unwrap();
        assert_eq!(added, "5");
        assert!(!devices_root.join("FSANeo/5").exists());

        let fp_after = database_fingerprint(&seeds, Some(&devices_root));
        assert_ne!(fp_before, fp_after);
    }

    #[test]
    fn loads_uid_and_optional_label_from_device_uids_and_tracks_fingerprint() {
        let tmp = tempfile::tempdir().unwrap();
        let projects_root = tmp.path().join("projects");
        let devices_root = tmp.path().join("devices");
        let data_root = tmp.path().join(device_sn::DATA_DIR);
        let proj_path = make_project(&projects_root, "NEO_75H_LD", "STM32H745", Some("LD"));
        let db_path = data_root.join(device_sn::DB_FILE);
        let uid = "0102030405060708090A0B0C";
        populate_unit_dbs(&db_path, "NEO_75H_LD", uid, 4001);

        let conn = open_records_db_rw(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS device_uids (
                mcu_uid TEXT NOT NULL,
                model TEXT NOT NULL COLLATE NOCASE,
                unit_sn TEXT NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                transport TEXT NOT NULL DEFAULT '',
                updated_at TEXT NOT NULL,
                PRIMARY KEY (mcu_uid, model)
            ) WITHOUT ROWID;",
        )
        .unwrap();
        conn.execute(
            "INSERT INTO device_uids VALUES (?1, 'NEO_75H_LD', ?1, '', 'jlink', '2026-12-23T23:00:00+08:00')",
            params![uid],
        )
        .unwrap();

        let seeds = vec![ModelSeed {
            name: "NEO_75H_LD".into(),
            project_path: Some(proj_path.clone()),
            root_dir: proj_path.parent().unwrap().to_path_buf(),
            units_root: proj_path.parent().unwrap().join("devices"),
            mcu_hint: "STM32H745".into(),
            is_external: false,
        }];
        let fp1 = database_fingerprint(&seeds, Some(&devices_root));
        let models = scan_models(&seeds, Some(&devices_root));
        let unit = models[0].units.iter().find(|u| u.sn == uid).unwrap();
        assert_eq!(unit.mcu_uid.as_deref(), Some(uid));
        assert_eq!(unit.label, None);

        conn.execute(
            "UPDATE device_uids SET label = '4', updated_at = '2026-12-23T23:05:00+08:00'
             WHERE mcu_uid = ?1 AND model = 'NEO_75H_LD'",
            params![uid],
        )
        .unwrap();
        let fp2 = database_fingerprint(&seeds, Some(&devices_root));
        assert_ne!(fp1, fp2);

        let models2 = scan_models(&seeds, Some(&devices_root));
        let unit2 = models2[0].units.iter().find(|u| u.sn == uid).unwrap();
        assert_eq!(unit2.mcu_uid.as_deref(), Some(uid));
        assert_eq!(unit2.label.as_deref(), Some("4"));

        let detail = load_unit_detail(&db_path, "NEO_75H_LD", &unit2.dir, uid);
        assert_eq!(detail.mcu_uid.as_deref(), Some(uid));
        assert_eq!(detail.label.as_deref(), Some("4"));
    }

    #[test]
    fn deletes_reports_sessions_units_and_models_with_sync_tombstones() {
        let tmp = tempfile::tempdir().unwrap();
        let projects_root = tmp.path().join("projects");
        let devices_root = tmp.path().join("devices");
        let data_root = tmp.path().join(device_sn::DATA_DIR);
        let proj_path = make_project(&projects_root, "NEO_75H_LD", "STM32H745", Some("LD"));
        let proj_units_root = proj_path.parent().unwrap().join("devices");
        let db_path = data_root.join(device_sn::DB_FILE);

        populate_unit_dbs(&db_path, "NEO_75H_LD", "1", 5001);
        populate_unit_dbs(&db_path, "NEO_75H_LD", "2", 5002);
        populate_unit_dbs(&db_path, "NEO_80E_FLYROUN_5010", "1", 6001);

        let report_doc = json!({
            "timestampEpochSec": 1_797_767_200u64,
            "summary": { "total": 1, "passed": 1, "failed": 0, "skipped": 0, "pending": 0, "requiredPending": 0, "optionalPending": 0 },
            "items": [{ "id": "comm_sdo_test", "title": "SDO", "status": "pass" }]
        });
        let unit1_dir = proj_units_root.join("1");
        let (rep_json, rep_md) =
            save_test_report_to_unit(&unit1_dir, &report_doc, "# Report 1").unwrap();
        assert!(rep_json.is_file() && rep_md.is_file());
        delete_test_report(&unit1_dir, &rep_json).unwrap();
        assert!(!rep_json.exists() && !rep_md.exists());

        let ext_unit_dir = devices_root.join("NEO_80E_FLYROUN_5010/1");
        save_test_report_to_unit(&ext_unit_dir, &report_doc, "# Ext").unwrap();
        import_model_doc_bytes(&db_path, "NEO_80E_FLYROUN_5010", "spec.pdf", b"pdf-bytes").unwrap();
        import_model_doc_bytes(&db_path, "NEO_75H_LD", "manual.pdf", b"manual-bytes").unwrap();

        {
            let conn = open_records_db_rw(&db_path).unwrap();
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS device_uids (
                    mcu_uid TEXT NOT NULL,
                    model TEXT NOT NULL COLLATE NOCASE,
                    unit_sn TEXT NOT NULL,
                    label TEXT NOT NULL DEFAULT '',
                    transport TEXT NOT NULL DEFAULT '',
                    updated_at TEXT NOT NULL,
                    PRIMARY KEY (mcu_uid, model)
                ) WITHOUT ROWID;",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO device_uids VALUES ('AABBCCDD0011', 'NEO_80E_FLYROUN_5010', '1', '1', 'jlink', '2026-12-28T10:00:00+08:00')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO units(model, unit_sn, created_at, updated_at, deleted_at, synced_at)
                 VALUES ('NEO_75H_LD', '2', '2026-12-28T10:00:00+08:00', 100, NULL, 100)",
                [],
            )
            .unwrap();
            conn.execute(
                "UPDATE sessions
                 SET synced_at = 100, blocks_total = 1, blocks_local_cached = 1, blocks_remote_ready = 0
                 WHERE id = 5002",
                [],
            )
            .unwrap();
        }

        delete_session(&db_path, 5001).unwrap();
        let detail_u1 = load_unit_detail(&db_path, "NEO_75H_LD", &unit1_dir, "1");
        assert_eq!(detail_u1.total_sessions, 0);

        delete_unit(
            &db_path,
            "NEO_75H_LD",
            "2",
            &proj_units_root,
            &proj_units_root.join("2"),
        )
        .unwrap();
        {
            let conn = open_ro_db(&db_path).unwrap();
            let (u_del, u_sync): (Option<i64>, Option<i64>) = conn
                .query_row(
                    "SELECT deleted_at, synced_at FROM units WHERE model = 'NEO_75H_LD' AND unit_sn = '2'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert!(u_del.is_some());
            assert!(u_sync.is_none());

            let (s_del, s_sync, s_cached): (Option<i64>, Option<i64>, i64) = conn
                .query_row(
                    "SELECT deleted_at, synced_at, blocks_local_cached FROM sessions WHERE id = 5002",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert!(s_del.is_some());
            assert!(s_sync.is_none());
            assert_eq!(s_cached, 0);
        }
        let st = rt_shared::cloud_sync::sync_status(&db_path).unwrap();
        assert_eq!(st.pending_block_bundles, 1);
        assert!(st.pending_units >= 1);
        assert!(st.pending_sessions >= 1);

        let seeds = vec![ModelSeed {
            name: "NEO_75H_LD".into(),
            project_path: Some(proj_path.clone()),
            root_dir: proj_path.parent().unwrap().to_path_buf(),
            units_root: proj_units_root.clone(),
            mcu_hint: "STM32H745".into(),
            is_external: false,
        }];
        let before_ext_del = scan_models(&seeds, Some(&devices_root));
        assert!(
            before_ext_del
                .iter()
                .any(|m| m.name == "NEO_80E_FLYROUN_5010")
        );

        delete_model_records(
            &db_path,
            "NEO_80E_FLYROUN_5010",
            &devices_root.join("NEO_80E_FLYROUN_5010"),
            true,
        )
        .unwrap();
        assert!(!devices_root.join("NEO_80E_FLYROUN_5010").exists());
        let after_ext_del = scan_models(&seeds, Some(&devices_root));
        assert!(
            !after_ext_del
                .iter()
                .any(|m| m.name == "NEO_80E_FLYROUN_5010")
        );

        delete_model_records(&db_path, "NEO_75H_LD", &proj_units_root, false).unwrap();
        assert!(proj_path.is_file());
        let after_proj_clear = scan_models(&seeds, Some(&devices_root));
        let proj_model = after_proj_clear
            .iter()
            .find(|m| m.name == "NEO_75H_LD")
            .unwrap();
        assert!(proj_model.units.is_empty());
        assert!(proj_model.docs.is_empty());
        let st_after = rt_shared::cloud_sync::sync_status(&db_path).unwrap();
        assert_eq!(st_after.pending_block_bundles, 0);
    }
}
