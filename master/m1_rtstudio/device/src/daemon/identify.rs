use super::*;
use crate::transport::canfd::CanBusIo;
use rt_shared::device_sn;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

pub(super) const ETHERCAT_UID_INDEX: u16 = 0x2003;
const TCHL_SERIAL_INDEX: u16 = 0x3040;

const DEVICE_UIDS_DDL: &str = "CREATE TABLE IF NOT EXISTS device_uids (
    mcu_uid TEXT NOT NULL,
    model TEXT NOT NULL COLLATE NOCASE,
    unit_sn TEXT NOT NULL,
    label TEXT NOT NULL DEFAULT '',
    transport TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL,
    PRIMARY KEY (mcu_uid, model)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS device_uids_by_uid
    ON device_uids(mcu_uid, updated_at DESC);
CREATE INDEX IF NOT EXISTS device_uids_by_unit
    ON device_uids(model, unit_sn, updated_at DESC);";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct UidLookup {
    pub unit_sn: Option<String>,
    pub label: Option<String>,
    pub known: bool,
    pub other_model: Option<String>,
    pub other_label: Option<String>,
    pub other_unit_sn: Option<String>,
}

pub(super) fn format_uid_bytes(bytes: &[u8]) -> Option<String> {
    if !(1..=32).contains(&bytes.len())
        || bytes.iter().all(|&b| b == 0)
        || bytes.iter().all(|&b| b == 0xff)
    {
        return None;
    }
    Some(bytes.iter().map(|b| format!("{b:02X}")).collect())
}

pub(super) fn parse_uid_hex(raw: &str) -> Option<Vec<u8>> {
    let clean: String = raw
        .trim()
        .trim_start_matches("0x")
        .trim_start_matches("0X")
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_' | ':'))
        .collect();
    if clean.is_empty() || !clean.len().is_multiple_of(2) || clean.len() > 64 {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for idx in (0..clean.len()).step_by(2) {
        let byte = u8::from_str_radix(&clean[idx..idx + 2], 16).ok()?;
        out.push(byte);
    }
    format_uid_bytes(&out).map(|_| out)
}

pub(super) fn decode_ethercat_uid(data: &[u8]) -> Option<String> {
    if data.len() < 5 {
        return None;
    }
    let len = usize::from(data[0]);
    if !(1..=16).contains(&len) || 4 + len > data.len() {
        return None;
    }
    format_uid_bytes(&data[4..4 + len])
}

pub(super) fn normalize_tchl_serial(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .take_while(|&c| c != '\0')
        .filter(|&c| c != '\u{FFFD}')
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    let mut sanitized: String = trimmed
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    while sanitized.ends_with('.') {
        sanitized.pop();
    }
    while let Some(rest) = sanitized
        .strip_prefix("TCHL-")
        .or_else(|| sanitized.strip_prefix("tchl-"))
        .or_else(|| sanitized.strip_prefix("TCHL_"))
        .or_else(|| sanitized.strip_prefix("tchl_"))
        .or_else(|| sanitized.strip_prefix("TCHL"))
        .or_else(|| sanitized.strip_prefix("tchl"))
    {
        let rest = rest.trim_start_matches(['-', '_', ' ']);
        if rest.is_empty() {
            break;
        }
        sanitized = rest.to_owned();
    }
    if sanitized.is_empty() {
        return None;
    }
    let candidate = format!("TCHL-{sanitized}");
    let truncated: String = candidate.chars().take(64).collect();
    device_sn::normalize(&truncated)
        .ok()
        .flatten()
        .map(str::to_owned)
}

pub(super) fn parse_explicit_label(params: &Value) -> Result<Option<Option<String>>, String> {
    let Some(raw) = params.get("deviceLabel") else {
        return Ok(None);
    };
    let text = match raw {
        Value::Null => "",
        Value::String(s) => s,
        _ => return Err("设备编号标记应为文本".into()),
    };
    let normalized = device_sn::normalize(text)?;
    Ok(Some(normalized.map(str::to_owned)))
}

pub(super) fn parse_explicit_model(params: &Value) -> Result<Option<String>, String> {
    let Some(raw) = params.get("deviceModel") else {
        return Ok(None);
    };
    let text = match raw {
        Value::Null => return Ok(None),
        Value::String(s) => s,
        _ => return Err("设备型号应为文本".into()),
    };
    let normalized = device_sn::normalize(text)?;
    Ok(normalized
        .filter(|s| !crate::ethernet::is_generic_device_model(s))
        .map(str::to_owned))
}

pub(super) fn lookup_latest_model_for_uid(db_path: &Path, mcu_uid: &str) -> Option<String> {
    let uid = mcu_uid.trim();
    if uid.is_empty() || !db_path.is_file() {
        return None;
    }
    let db = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let _ = db.busy_timeout(Duration::from_millis(600));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");

    if let Ok(mut stmt) = db.prepare(
        "SELECT model FROM device_uids
         WHERE mcu_uid = ?1 AND trim(model) != ''
         ORDER BY updated_at DESC LIMIT 8",
    ) && let Ok(rows) = stmt.query_map(params![uid], |r| r.get::<_, String>(0))
    {
        for raw in rows.flatten() {
            if let Some(clean) = device_sn::normalize(&raw)
                .ok()
                .flatten()
                .filter(|m| !crate::ethernet::is_generic_device_model(m))
            {
                return Some(clean.to_owned());
            }
        }
    }
    let session_stmt = db
        .prepare(
            "SELECT model FROM sessions
             WHERE unit_sn = ?1 AND trim(model) != '' AND deleted_at IS NULL
             ORDER BY id DESC LIMIT 8",
        )
        .or_else(|_| {
            db.prepare(
                "SELECT model FROM sessions
                 WHERE unit_sn = ?1 AND trim(model) != ''
                 ORDER BY id DESC LIMIT 8",
            )
        });
    if let Ok(mut stmt) = session_stmt
        && let Ok(rows) = stmt.query_map(params![uid], |r| r.get::<_, String>(0))
    {
        for raw in rows.flatten() {
            if let Some(clean) = device_sn::normalize(&raw)
                .ok()
                .flatten()
                .filter(|m| !crate::ethernet::is_generic_device_model(m))
            {
                return Some(clean.to_owned());
            }
        }
    }
    None
}

pub(super) fn extract_ascii_model_token(buf: &[u8]) -> Option<String> {
    let end = buf.iter().position(|&b| b == 0)?;
    if !(3..=31).contains(&end) {
        return None;
    }
    let slice = &buf[..end];
    if !slice[0].is_ascii_alphabetic() {
        return None;
    }
    if !slice
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(*b, b'_' | b'-' | b'.'))
    {
        return None;
    }
    if !slice
        .iter()
        .any(|b| b.is_ascii_digit() || matches!(*b, b'_' | b'-'))
    {
        return None;
    }
    let text = std::str::from_utf8(slice).ok()?.trim();
    device_sn::normalize(text).ok().flatten().map(str::to_owned)
}

fn parse_build_identity_prefix_from_c(c_source: &str) -> Option<String> {
    let start = c_source.find('{')?;
    let body = &c_source[start + 1..];
    let close = body.find("};").or_else(|| body.find('}'))?;
    let inner = body[..close]
        .find('{')
        .map_or(&body[..close], |nested| &body[nested + 1..close]);
    let mut hex = String::with_capacity(32);
    for tok in inner.split(',').take(16) {
        let t = tok.trim();
        let raw = t
            .strip_prefix("0x")
            .or_else(|| t.strip_prefix("0X"))
            .unwrap_or(t);
        let byte = u8::from_str_radix(raw, 16).ok()?;
        hex.push_str(&format!("{byte:02X}"));
    }
    (hex.len() == 32).then_some(hex)
}

fn read_project_name_in_dir(dir: &Path) -> Option<String> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.ends_with(".rtcode.json"))
            && let Ok(raw) = std::fs::read_to_string(&path)
            && let Ok(doc) = serde_json::from_str::<Value>(&raw)
            && let Some(name) = doc["name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            return Some(name.to_owned());
        }
    }
    dir.file_name()
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn ensure_table(db: &Connection) -> bool {
    if db.execute_batch(DEVICE_UIDS_DDL).is_err() {
        return false;
    }
    let _ = db.execute(
        "ALTER TABLE device_uids ADD COLUMN label TEXT NOT NULL DEFAULT ''",
        [],
    );
    true
}

pub(super) fn lookup_binding(db_path: &Path, mcu_uid: &str, model: &str) -> UidLookup {
    let uid = mcu_uid.trim();
    if uid.is_empty() || !db_path.is_file() {
        return UidLookup::default();
    }
    let Ok(db) = Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return UidLookup::default();
    };
    let _ = db.busy_timeout(Duration::from_millis(600));
    let _ = db.execute_batch("PRAGMA query_only=ON; PRAGMA trusted_schema=OFF;");

    if !model.trim().is_empty() {
        let exact: Option<(String, String)> = db
            .query_row(
                "SELECT unit_sn, label FROM device_uids WHERE mcu_uid = ?1 AND model = ?2 LIMIT 1",
                params![uid, model],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .ok()
            .flatten()
            .or_else(|| {
                db.query_row(
                    "SELECT unit_sn FROM device_uids WHERE mcu_uid = ?1 AND model = ?2 LIMIT 1",
                    params![uid, model],
                    |r| Ok((r.get::<_, String>(0)?, String::new())),
                )
                .optional()
                .ok()
                .flatten()
            });
        if let Some((unit_sn, raw_label)) = exact
            && let Ok(Some(clean_unit)) = device_sn::normalize(&unit_sn)
        {
            let label = device_sn::normalize(&raw_label)
                .ok()
                .flatten()
                .and_then(|lbl| device_sn::distinct_label(Some(lbl), Some(uid)))
                .map(str::to_owned);
            return UidLookup {
                unit_sn: Some(clean_unit.to_owned()),
                label,
                known: true,
                other_model: None,
                other_label: None,
                other_unit_sn: None,
            };
        }
        let has_session = db
            .query_row(
                "SELECT 1 FROM sessions WHERE model = ?1 AND unit_sn = ?2 LIMIT 1",
                params![model, uid],
                |_| Ok(()),
            )
            .is_ok();
        if has_session {
            return UidLookup {
                unit_sn: Some(uid.to_owned()),
                label: None,
                known: true,
                other_model: None,
                other_label: None,
                other_unit_sn: None,
            };
        }
    }

    let other: Option<(String, String, String)> = if !model.trim().is_empty() {
        db.query_row(
            "SELECT model, unit_sn, label FROM device_uids
             WHERE mcu_uid = ?1 AND model != ?2
             ORDER BY updated_at DESC LIMIT 1",
            params![uid, model],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()
    } else {
        db.query_row(
            "SELECT model, unit_sn, label FROM device_uids
             WHERE mcu_uid = ?1
             ORDER BY updated_at DESC LIMIT 1",
            params![uid],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .ok()
        .flatten()
    };

    if let Some((other_model, other_unit, other_raw_label)) = other {
        let other_label = device_sn::normalize(&other_raw_label)
            .ok()
            .flatten()
            .and_then(|lbl| device_sn::distinct_label(Some(lbl), Some(uid)))
            .map(str::to_owned);
        let other_unit_sn = device_sn::normalize(&other_unit)
            .ok()
            .flatten()
            .map(str::to_owned);
        return UidLookup {
            unit_sn: None,
            label: None,
            known: false,
            other_model: Some(other_model),
            other_label,
            other_unit_sn,
        };
    }
    UidLookup::default()
}

pub(super) fn save_binding(
    db_path: &Path,
    mcu_uid: &str,
    model: &str,
    unit_sn: &str,
    label: Option<&str>,
    update_label: bool,
    transport: &str,
) {
    let uid = mcu_uid.trim();
    let model = model.trim();
    if uid.is_empty() || crate::ethernet::is_generic_device_model(model) {
        return;
    }
    let Ok(Some(clean_unit)) = device_sn::normalize(unit_sn) else {
        return;
    };
    let clean_label = label
        .and_then(|s| device_sn::normalize(s).ok().flatten())
        .and_then(|lbl| device_sn::distinct_label(Some(lbl), Some(uid)))
        .unwrap_or("");
    if let Some(parent) = db_path.parent()
        && !parent.is_dir()
    {
        return;
    }
    let Ok(db) = Connection::open(db_path) else {
        return;
    };
    let _ = db.busy_timeout(Duration::from_millis(5000));
    let _ = db.execute_batch("PRAGMA trusted_schema = OFF; PRAGMA temp_store = MEMORY;");
    if !ensure_table(&db) {
        return;
    }
    let _ = db.execute(
        "DELETE FROM device_uids
         WHERE mcu_uid = ?1
           AND lower(trim(model)) IN ('actuator', 'fsa', 'fsa actuator', 'fsa_v3', 'fsa_v2', 'canopen', 'unknown')",
        params![uid],
    );
    let updated_at = chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    if update_label {
        let _ = db.execute(
            "INSERT INTO device_uids(mcu_uid, model, unit_sn, label, transport, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(mcu_uid, model) DO UPDATE SET
                 unit_sn = excluded.unit_sn,
                 label = excluded.label,
                 transport = excluded.transport,
                 updated_at = excluded.updated_at",
            params![uid, model, clean_unit, clean_label, transport, updated_at],
        );
    } else {
        let _ = db.execute(
            "INSERT INTO device_uids(mcu_uid, model, unit_sn, label, transport, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(mcu_uid, model) DO UPDATE SET
                 unit_sn = excluded.unit_sn,
                 transport = excluded.transport,
                 updated_at = excluded.updated_at",
            params![uid, model, clean_unit, clean_label, transport, updated_at],
        );
    }
}

impl RtlinkDaemonState {
    pub(super) fn read_jlink_uid_with(
        &self,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
    ) -> Option<String> {
        let (addr, bytes) = self.profile.uid_spec()?;
        let mut buf = vec![0u8; bytes];
        read(addr, &mut buf).ok()?;
        format_uid_bytes(&buf)
    }

    pub(super) fn read_ethercat_uid_from_master(
        master: &mut ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
    ) -> Option<String> {
        if !slave_info.coe() {
            return None;
        }
        if slave_info.vendor == ethercat_tchl::TCHL_VENDOR_ID {
            let raw = master.sdo_read(slave, TCHL_SERIAL_INDEX, 0).ok()?;
            let text = ethercat_tchl::decode_coe_string(&raw)?;
            return normalize_tchl_serial(&text);
        }
        if ethercat_huayan::is_huayan_slave_info(slave_info) {
            return ethercat_huayan::probe_huayan_uid(master, slave, slave_info);
        }
        if ethercat_yita::is_yita_slave_info(slave_info)
            && !ethercat_yita::is_abdfoc_magic_present(master, slave)
        {
            return ethercat_yita::probe_yita_uid(master, slave, slave_info);
        }
        let raw = master.sdo_read(slave, ETHERCAT_UID_INDEX, 0).ok()?;
        decode_ethercat_uid(&raw)
    }

    pub(super) fn sync_records_target(&mut self, sn_fallback: &Value) {
        let (default_root, default_model, target_name, _) = self.active_device_target();
        let need_rebind = self
            .device_session
            .as_ref()
            .is_some_and(|s| s.model != default_model);
        if need_rebind {
            let cur_sn = self
                .device_session
                .as_ref()
                .and_then(|s| s.sn.clone())
                .map(Value::String)
                .unwrap_or_else(|| sn_fallback.clone());
            self.finish_records();
            let _ = self.begin_records_for(&cur_sn, &default_root, &default_model, &target_name);
        }
    }

    pub(super) fn remember_active_uid(
        &mut self,
        mcu_uid: Option<String>,
        explicit_label: Option<Option<String>>,
        use_uid_identity: bool,
    ) {
        self.active_mcu_uid = mcu_uid.clone();
        let Some(uid) = mcu_uid else {
            self.active_device_label = explicit_label.flatten();
            self.sync_records_target(&Value::Null);
            return;
        };
        let (default_root, default_model, target_name, _) = self.active_device_target();
        if use_uid_identity {
            let need_rebind = self
                .device_session
                .as_ref()
                .is_none_or(|s| s.sn.as_deref() != Some(uid.as_str()) || s.model != default_model);
            if need_rebind {
                self.finish_records();
                let _ = self.begin_records_for(
                    &json!(uid),
                    &default_root,
                    &default_model,
                    &target_name,
                );
            }
        } else {
            self.sync_records_target(&Value::Null);
        }
        let (resolved_label, update_label) = match explicit_label {
            Some(lbl) => (lbl, true),
            None => {
                let existing = self
                    .device_session
                    .as_ref()
                    .and_then(|s| lookup_binding(&s.db_path, &uid, &s.model).label);
                (existing, false)
            }
        };
        self.active_device_label = resolved_label.clone();
        if let Some(session) = &self.device_session
            && let Some(unit_sn) = session.sn.as_deref()
        {
            save_binding(
                &session.db_path,
                &uid,
                &session.model,
                unit_sn,
                resolved_label.as_deref(),
                update_label,
                &self.transport,
            );
        }
        if let Some(lbl) = &self.active_device_label {
            self.push_log(
                "info",
                LogSource::Connect,
                format!("已识别芯片 UID {uid} · 编号标记 {lbl}"),
            );
        } else {
            self.push_log("info", LogSource::Connect, format!("已识别芯片 UID {uid}"));
        }
        self.sync_active_acoustic_profile();
    }

    pub(super) fn match_project_by_build_prefix(&self, prefix_hex: &str) -> Option<String> {
        let clean = prefix_hex.trim();
        if clean.len() < 32 {
            return None;
        }
        let target = &clean[..32];
        let mut dirs = Vec::new();
        if let Some(base) = &self.profile.base_dir {
            dirs.push(base.clone());
            if let Some(parent) = base.parent()
                && parent.file_name().is_some_and(|n| n == "projects")
                && let Ok(entries) = std::fs::read_dir(parent)
            {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p != *base {
                        dirs.push(p);
                    }
                }
            }
        }
        for dir in &dirs {
            for rel in ["build/manifest.json", "manifest.json"] {
                let mf = dir.join(rel);
                if let Ok(raw) = std::fs::read_to_string(&mf)
                    && let Ok(doc) = serde_json::from_str::<Value>(&raw)
                    && let Some(build_id) = doc["identity"]["buildId"].as_str()
                    && build_id.len() >= 32
                    && build_id[..32].eq_ignore_ascii_case(target)
                {
                    if let Some(p) = doc["profile"]
                        .as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(p.to_owned());
                    }
                    if let Some(name) = read_project_name_in_dir(dir) {
                        return Some(name);
                    }
                }
            }
            let id_file = dir.join("build").join("build_identity.c");
            if let Ok(src) = std::fs::read_to_string(&id_file)
                && let Some(found) = parse_build_identity_prefix_from_c(&src)
                && found.eq_ignore_ascii_case(target)
                && let Some(name) = read_project_name_in_dir(dir)
            {
                return Some(name);
            }
        }
        None
    }

    fn candidate_identity_addresses(&self) -> Vec<u32> {
        let mut addrs = Vec::new();
        if let Some(raw) = self.profile.connection.identity_address.as_deref()
            && let Ok(addr) = parse_hex_or_u32(raw, "identityAddress")
            && addr != 0
        {
            addrs.push(addr);
        }
        let mut dirs = Vec::new();
        if let Some(base) = &self.profile.base_dir {
            dirs.push(base.clone());
            if let Some(parent) = base.parent()
                && parent.file_name().is_some_and(|n| n == "projects")
                && let Ok(entries) = std::fs::read_dir(parent)
            {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p != *base {
                        dirs.push(p);
                    }
                }
            }
        }
        for dir in dirs {
            for rel in ["build/manifest.json", "manifest.json"] {
                let mf = dir.join(rel);
                if let Ok(raw) = std::fs::read_to_string(&mf)
                    && let Ok(doc) = serde_json::from_str::<Value>(&raw)
                    && let Some(addr_u64) = doc["identity"]["mailboxAddress"].as_u64()
                    && let Ok(addr) = u32::try_from(addr_u64)
                    && addr != 0
                    && !addrs.contains(&addr)
                {
                    addrs.push(addr);
                }
            }
        }
        addrs
    }

    pub(super) fn fallback_uid_spec(&self) -> Option<(u32, usize)> {
        if let Some(spec) = self.profile.uid_spec() {
            return Some(spec);
        }
        let dev = self.jlink_device.trim().to_ascii_uppercase();
        if dev.starts_with("STM32H7") {
            Some((0x1FF1_E800, 12))
        } else if dev.starts_with("STM32G4") || dev.starts_with("STM32L4") {
            Some((0x1FFF_7590, 12))
        } else if dev.starts_with("STM32F4") {
            Some((0x1FFF_7A10, 12))
        } else {
            None
        }
    }

    pub(super) fn probe_jlink_model_with(
        &self,
        uid: Option<&str>,
        db_path: &Path,
        read: impl Fn(u32, &mut [u8]) -> Result<(), String>,
    ) -> Option<String> {
        for id_addr in self.candidate_identity_addresses() {
            let mut block = [0u8; 64];
            if read(id_addr, &mut block).is_ok() {
                let magic = sdo::word(&block, 0);
                let ver = sdo::word(&block, 1);
                let sz = sdo::word(&block, 2);
                let boot = sdo::word(&block, 12);
                let inv = sdo::word(&block, 13);
                if magic == 0x4241_5641 && ver == 1 && sz == 64 && boot != 0 && inv == !boot {
                    let prefix_hex: String =
                        block[16..32].iter().map(|b| format!("{b:02X}")).collect();
                    if let Some(matched) = self.match_project_by_build_prefix(&prefix_hex) {
                        return Some(matched);
                    }
                }
            }
        }
        if self
            .jlink_device
            .trim()
            .to_ascii_uppercase()
            .starts_with("STM32H7")
        {
            let mut rma_type = [0u8; 32];
            if read(0x3800_EFC0, &mut rma_type).is_ok()
                && let Some(model) = extract_ascii_model_token(&rma_type)
            {
                return Some(model);
            }
        }
        uid.and_then(|u| lookup_latest_model_for_uid(db_path, u))
    }

    pub(super) fn identify_device(&mut self) -> Value {
        let db_path = self.records_db_path();
        let (mcu_uid, auto_model, auto_target, model_identified, project_bound) = if self.connected
        {
            let (_, m, t, pb) = self.active_device_target();
            (self.active_mcu_uid.clone(), Some(m), Some(t), true, pb)
        } else {
            match self.transport.as_str() {
                "virtual" => {
                    let uid = self.probe_virtual_uid();
                    let (_, m, t, pb) = self.active_device_target();
                    (uid, Some(m), Some(t), true, pb)
                }
                "debugger" => {
                    let (uid, model) = self.probe_debugger_identity(&db_path);
                    let ok = model.is_some();
                    let pb = model
                        .as_deref()
                        .is_some_and(|m| m.eq_ignore_ascii_case(self.profile.name.trim()));
                    (uid, model.clone(), model, ok, pb)
                }
                "ethernet" if matches!(self.ethernet_protocol.as_str(), "fsa_v3" | "fsa_v2") => {
                    let (uid, model) = self.probe_fsa_ethernet_identity(&db_path);
                    let ok = model.is_some();
                    (uid, model.clone(), model, ok, false)
                }
                "ethernet" => {
                    let (uid, model_key, target_name) = self.probe_ethercat_identity(&db_path);
                    let ok = model_key.is_some() && target_name.is_some();
                    let pb = model_key
                        .as_deref()
                        .is_some_and(|m| m.eq_ignore_ascii_case(self.profile.name.trim()));
                    (uid, model_key, target_name, ok, pb)
                }
                "can" if self.can_protocol == "canopen" => {
                    let (uid, model) = self.probe_canopen_identity(&db_path);
                    let ok = model.is_some();
                    (uid, model.clone(), model, ok, false)
                }
                "can" => {
                    let (uid, model) = self.probe_canfd_identity(&db_path);
                    let ok = model.is_some();
                    let pb = model
                        .as_deref()
                        .is_some_and(|m| m.eq_ignore_ascii_case(self.profile.name.trim()));
                    (uid, model.clone(), model, ok, pb)
                }
                "serial" => {
                    let (model_key, target_name) = self.probe_serial_identity();
                    let ok = model_key.is_some() && target_name.is_some();
                    (None, model_key, target_name, ok, false)
                }
                _ => (None, None, None, false, false),
            }
        };

        let lookup_model = auto_model.as_deref().unwrap_or("");
        let lookup = mcu_uid
            .as_deref()
            .map(|uid| lookup_binding(&db_path, uid, lookup_model))
            .unwrap_or_default();
        let unit_sn = mcu_uid
            .as_ref()
            .map(|uid| lookup.unit_sn.clone().unwrap_or_else(|| uid.clone()));
        json!({
            "ok": true,
            "transport": self.transport,
            "model": auto_model,
            "targetName": auto_target,
            "modelIdentified": model_identified,
            "projectBound": project_bound,
            "mcuUid": mcu_uid,
            "unitSn": unit_sn,
            "label": lookup.label,
            "known": lookup.known,
            "otherModel": lookup.other_model,
            "otherLabel": lookup.other_label,
            "otherUnitSn": lookup.other_unit_sn
        })
    }

    fn probe_virtual_uid(&mut self) -> Option<String> {
        let dev = self.ensure_virtual_device().ok()?;
        self.read_jlink_uid_with(|addr, out| dev.read(addr, out))
            .or_else(|| format_uid_bytes(&dev.uid_bytes()))
    }

    fn probe_debugger_identity(&mut self, db_path: &Path) -> (Option<String>, Option<String>) {
        if self.jlink_probe.starts_with("stlink:") || self.jlink_probe.starts_with("cmsis_dap:") {
            return (None, None);
        }
        let selected = self.jlink_probe.parse::<u32>().ok();
        if selected.is_none_or(|serial| !self.probe_serials.contains(&serial)) {
            let refreshed = list_debugger_probes();
            self.apply_debugger_probes(refreshed);
        }
        let mut candidates = Vec::new();
        if let Some(sel) = self.jlink_probe.parse::<u32>().ok()
            && (self.probe_serials.is_empty() || self.probe_serials.contains(&sel))
        {
            candidates.push(sel);
        }
        if !self.jlink_probe_user_set || candidates.is_empty() {
            for &sn in &self.probe_serials {
                if !candidates.contains(&sn) {
                    candidates.push(sn);
                }
            }
        }
        let Some((addr, bytes)) = self.fallback_uid_spec() else {
            return (None, None);
        };
        let probe_opt = candidates.first().copied();
        if let Some(shared) = crate::session_share::find_jlink_session(probe_opt)
            .ok()
            .flatten()
        {
            let link = mailbox::Link::Shared(&shared);
            let mut buf = vec![0u8; bytes];
            let uid = link
                .read(addr, &mut buf)
                .ok()
                .and_then(|_| format_uid_bytes(&buf));
            let model =
                self.probe_jlink_model_with(uid.as_deref(), db_path, |a, o| link.read(a, o));
            return (uid, model);
        }
        if self.jlink_device.trim().is_empty()
            && let Some(dev) = self
                .profile
                .connection
                .device
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            self.jlink_device = dev.to_owned();
        }
        if self.jlink_device.trim().is_empty() || candidates.is_empty() {
            return (None, None);
        }
        let iface = self.current_debug_interface();
        let attach = self.profile.connection.live_attach.clone();
        for serial in candidates {
            let Ok((probe_jl, _)) = tuning::open_device_with_attach_tuned(
                Some(serial),
                self.jlink_speed_khz,
                &self.jlink_device,
                iface,
                attach.clone(),
            ) else {
                continue;
            };
            self.jlink_probe = serial.to_string();
            let mut buf = vec![0u8; bytes];
            let uid = probe_jl
                .read(addr, &mut buf)
                .ok()
                .and_then(|_| format_uid_bytes(&buf));
            let model =
                self.probe_jlink_model_with(uid.as_deref(), db_path, |a, o| probe_jl.read(a, o));
            drop(probe_jl);
            return (uid, model);
        }
        (None, None)
    }

    fn probe_fsa_ethernet_identity(&mut self, db_path: &Path) -> (Option<String>, Option<String>) {
        let proto = crate::ethernet::EthernetProtocol::parse(&self.ethernet_protocol);
        let mut host = self.ethernet_host.trim().to_owned();
        let mut discovered_dev = None;
        if host.is_empty() {
            let found = crate::ethernet::discover_fsa_devices(
                None,
                Some(proto),
                Duration::from_millis(320),
            );
            self.ethernet_devices = found
                .iter()
                .map(|d| {
                    json!({
                        "value": d.endpoint,
                        "label": d.display_label(),
                        "note": d.version_summary(),
                        "protocol": d.protocol,
                        "firmwareVersion": d.firmware_version,
                        "driverVersion": d.driver_version
                    })
                })
                .collect();
            if let [only] = found.as_slice() {
                host = only.endpoint.clone();
                self.ethernet_host = host.clone();
                self.fsa_current_version = only.version_summary();
                discovered_dev = Some(only.clone());
            }
        }
        let detailed = (!host.is_empty())
            .then(|| crate::ethernet::FsaEndpoint::parse(&host).ok())
            .flatten()
            .and_then(|ep| match proto {
                crate::ethernet::EthernetProtocol::FsaV3 => {
                    crate::ethernet::fsa_v3::probe_v3_device_identity(
                        ep,
                        Duration::from_millis(220),
                    )
                }
                crate::ethernet::EthernetProtocol::FsaV2 => {
                    crate::ethernet::fsa_v2::probe_v2_device_identity(
                        ep,
                        Duration::from_millis(220),
                    )
                }
                crate::ethernet::EthernetProtocol::Ethercat => None,
            })
            .or(discovered_dev);

        let Some(dev) = detailed else {
            return (None, None);
        };
        let uid = (!dev.uid.is_empty())
            .then(|| dev.uid.clone())
            .or_else(|| (!dev.serial_number.is_empty()).then(|| dev.serial_number.clone()));
        let model = dev.effective_model().map(str::to_owned).or_else(|| {
            uid.as_deref()
                .and_then(|u| lookup_latest_model_for_uid(db_path, u))
        });
        (uid, model)
    }

    pub(super) fn probe_canfd_identity(
        &mut self,
        db_path: &Path,
    ) -> (Option<String>, Option<String>) {
        if self.canfd_adapter.trim().is_empty() {
            self.refresh_canfd_adapters();
        }
        if self.canfd_adapter.trim().is_empty() {
            return (None, None);
        }
        let spec = self.profile.connection.canfd.clone().unwrap_or_default();
        let Ok(mut ch) = crate::canfd::ZlgCanFdChannel::open(
            &self.canfd_adapter,
            self.canfd_nominal_bps,
            self.canfd_data_bps,
            self.canfd_termination,
        ) else {
            return (None, None);
        };
        let nodes = ch.scan_online_nodes(spec.sdo_req_cob_base, spec.sdo_resp_cob_base);
        if !nodes.is_empty() {
            self.canfd_nodes = nodes
                .iter()
                .map(crate::canfd::CanFdScannedNode::to_option_json)
                .collect();
            if !nodes.iter().any(|n| n.node_id == self.canfd_node_id)
                && let Some(first) = nodes.first()
            {
                self.canfd_node_id = first.node_id;
            }
        }
        let matched = nodes.iter().find(|n| n.node_id == self.canfd_node_id);
        let build_prefix = matched
            .map(|n| n.build_prefix_hex.clone())
            .unwrap_or_default();
        let uid = matched.and_then(|n| n.mcu_uid.clone()).or_else(|| {
            ch.probe_node_uid(
                self.canfd_node_id,
                spec.sdo_req_cob_base,
                spec.sdo_resp_cob_base,
            )
        });
        let model = (!build_prefix.is_empty())
            .then(|| self.match_project_by_build_prefix(&build_prefix))
            .flatten()
            .or_else(|| {
                uid.as_deref()
                    .and_then(|u| lookup_latest_model_for_uid(db_path, u))
            });
        (uid, model)
    }

    fn probe_canopen_identity(&mut self, db_path: &Path) -> (Option<String>, Option<String>) {
        if self.canfd_adapter.trim().is_empty() {
            self.refresh_canfd_adapters();
        }
        if self.canfd_adapter.trim().is_empty() {
            return (None, None);
        }
        let Ok(ch) = crate::canfd::ZlgCanFdChannel::open_classic(
            &self.canfd_adapter,
            self.canfd_nominal_bps,
            self.canfd_termination,
        ) else {
            return (None, None);
        };
        let nid = self.canfd_node_id.clamp(1, 127);
        let mut master = crate::transport::canfd::canopen::CanopenMaster::new(ch, nid);
        master.bus.clear_rx();
        let mut dev_name = master
            .sdo_read_string(0x1008, 0, Duration::from_millis(60))
            .ok()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let mut serial = master
            .sdo_read_u32(0x1018, 4, Duration::from_millis(50))
            .ok()
            .filter(|&v| v != 0);

        if dev_name.is_none() && serial.is_none() {
            let scanned =
                crate::transport::canfd::canopen::scan_canopen_nodes(master.bus, Some(nid));
            if let [only] = scanned.as_slice() {
                self.canfd_node_id = only.node_id;
                if !only.device_name.trim().is_empty() {
                    dev_name = Some(only.device_name.trim().to_owned());
                }
                if only.serial_number != 0 {
                    serial = Some(only.serial_number);
                }
            }
        }
        let uid = serial.map(|s| format!("{s:08X}"));
        let model = dev_name
            .filter(|s| !crate::ethernet::is_generic_device_model(s))
            .or_else(|| {
                uid.as_deref()
                    .and_then(|u| lookup_latest_model_for_uid(db_path, u))
            });
        (uid, model)
    }

    pub(super) fn probe_ethercat_slave_model(
        master: &mut ethercat::Master,
        slave: u16,
        slave_info: &ethercat::Slave,
        uid: Option<&str>,
        db_path: &Path,
    ) -> (Option<String>, Option<String>) {
        let coe_raw_name = slave_info
            .coe()
            .then(|| master.sdo_read(slave, 0x1008, 0).ok())
            .flatten()
            .and_then(|raw| ethercat_tchl::decode_coe_string(&raw))
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        if slave_info.vendor == ethercat_tchl::TCHL_VENDOR_ID {
            let n = coe_raw_name
                .as_deref()
                .unwrap_or_else(|| slave_info.name.trim());
            let target = if n.is_empty() {
                "TCHL 关节模组".to_owned()
            } else {
                format!("TCHL ({n})")
            };
            return (Some("TCHL".to_owned()), Some(target));
        }
        if ethercat_huayan::is_huayan_slave_info(slave_info) {
            let n = coe_raw_name
                .as_deref()
                .unwrap_or_else(|| slave_info.name.trim());
            let target = if n.is_empty() {
                "华沿关节模组".to_owned()
            } else {
                format!("华沿 ({n})")
            };
            return (Some("Huayan".to_owned()), Some(target));
        }
        if ethercat_yita::is_yita_slave_info(slave_info)
            && !ethercat_yita::is_abdfoc_magic_present(master, slave)
        {
            let n = coe_raw_name
                .as_deref()
                .unwrap_or_else(|| slave_info.name.trim());
            let target = if n.is_empty() || ethercat_yita::is_default_yita_object_name(n) {
                "YITA 关节模组".to_owned()
            } else {
                format!("YITA ({n})")
            };
            return (Some("YITA".to_owned()), Some(target));
        }
        let coe_name = coe_raw_name.filter(|s| {
            !matches!(
                s.to_ascii_lowercase().as_str(),
                "ethercat" | "slave" | "unknown" | "cia402"
            )
        });
        let sii_name = {
            let s = slave_info.name.trim();
            (!s.is_empty()
                && !matches!(
                    s.to_ascii_lowercase().as_str(),
                    "ethercat" | "slave" | "unknown" | "cia402"
                ))
            .then(|| s.to_owned())
        };
        let resolved = coe_name
            .or(sii_name)
            .or_else(|| uid.and_then(|u| lookup_latest_model_for_uid(db_path, u)));
        (resolved.clone(), resolved)
    }

    fn probe_ethercat_identity(
        &mut self,
        db_path: &Path,
    ) -> (Option<String>, Option<String>, Option<String>) {
        if self.ethercat_nic.trim().is_empty() {
            if self.network_adapters.is_empty() {
                self.network_adapters = HardwareOptions::network_list();
            }
            self.auto_select_ethercat_nic();
        }
        if self.ethercat_nic.trim().is_empty() {
            return (None, None, None);
        }
        if crate::session_share::find_ethercat_session_any(Some(&self.ethercat_nic))
            .ok()
            .flatten()
            .is_some()
        {
            return (None, None, None);
        }
        let Ok(mut master) = ethercat::Master::open(&self.ethercat_nic) else {
            return (None, None, None);
        };
        self.scanned_slaves = Self::format_ethercat_slaves(&master.slaves);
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
            return (None, None, None);
        };
        let Some(slave_info) = master.slaves.iter().find(|s| s.position == slave).cloned() else {
            return (None, None, None);
        };
        let uid = Self::read_ethercat_uid_from_master(&mut master, slave, &slave_info);
        let (model_key, target_name) = Self::probe_ethercat_slave_model(
            &mut master,
            slave,
            &slave_info,
            uid.as_deref(),
            db_path,
        );
        (uid, model_key, target_name)
    }

    fn probe_serial_identity(&mut self) -> (Option<String>, Option<String>) {
        if self.serial_settings.port.trim().is_empty() {
            self.refresh_serial_ports();
            if self.serial_ports.len() == 1
                && let Some(only_port) = self.serial_ports[0]["value"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            {
                self.serial_settings.port = only_port.to_owned();
            }
        }
        let Some(desc) = external_device::probe_serial_device_auto(&self.serial_settings) else {
            return (None, None);
        };
        if self.serial_settings.device_id != desc.id {
            let port = self.serial_settings.port.clone();
            self.serial_settings.apply_device_defaults(desc.id);
            self.serial_settings.port = port;
        }
        (Some(desc.id.to_owned()), Some(desc.label.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_decoders_handle_stm32_hpm5e_ethercat_and_canfd() {
        assert_eq!(format_uid_bytes(&[]), None);
        assert_eq!(format_uid_bytes(&[0; 12]), None);
        assert_eq!(format_uid_bytes(&[0xff; 16]), None);
        assert_eq!(
            format_uid_bytes(&[0x01, 0x23, 0xab, 0xcd]),
            Some("0123ABCD".to_owned())
        );

        let mut ecat_stm32 = [0u8; 20];
        ecat_stm32[0] = 12;
        ecat_stm32[4..16].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(
            decode_ethercat_uid(&ecat_stm32),
            Some("0102030405060708090A0B0C".to_owned())
        );

        let mut ecat_11b = [0u8; 20];
        ecat_11b[0] = 11;
        ecat_11b[4..15].copy_from_slice(&[0xaa; 11]);
        assert_eq!(
            decode_ethercat_uid(&ecat_11b),
            Some("AAAAAAAAAAAAAAAAAAAAAA".to_owned())
        );

        let mut ecat_bad = [0u8; 20];
        ecat_bad[0] = 17;
        assert_eq!(decode_ethercat_uid(&ecat_bad), None);
        assert_eq!(decode_ethercat_uid(&[0; 20]), None);

        let mut canfd = [0u8; 48];
        canfd[0] = 0x81;
        canfd[15] = 16;
        for (idx, b) in canfd[32..48].iter_mut().enumerate() {
            *b = 0x10 + idx as u8;
        }
        assert_eq!(
            crate::canfd::decode_handshake_uid(&canfd),
            Some("101112131415161718191A1B1C1D1E1F".to_owned())
        );
        assert_eq!(crate::canfd::decode_handshake_uid(&canfd[..32]), None);

        assert_eq!(
            normalize_tchl_serial(" SN:42/A. \0\0"),
            Some("TCHL-SN_42_A".to_owned())
        );
        assert_eq!(
            normalize_tchl_serial("TCHL26F02277\u{FFFD}\0"),
            Some("TCHL-26F02277".to_owned())
        );
        assert_eq!(
            normalize_tchl_serial("TCHL-TCHL26F02277\u{FFFD}"),
            Some("TCHL-26F02277".to_owned())
        );
        assert_eq!(normalize_tchl_serial(" \0 "), None);
        assert_eq!(normalize_tchl_serial("\u{FFFD}\u{FFFD}"), None);
    }

    #[test]
    fn sqlite_uid_bindings_store_uid_identity_and_optional_label() {
        let root = tempfile::tempdir().unwrap();
        let db = root.path().join("test.sqlite3");
        let uid = "0102030405060708090A0B0C";
        assert_eq!(lookup_binding(&db, uid, "NEO_75H_LD"), UidLookup::default());

        save_binding(&db, uid, "NEO_75H_LD", uid, None, true, "debugger");
        assert_eq!(
            lookup_binding(&db, uid, "NEO_75H_LD"),
            UidLookup {
                unit_sn: Some(uid.into()),
                label: None,
                known: true,
                other_model: None,
                other_label: None,
                other_unit_sn: None,
            }
        );

        save_binding(&db, uid, "NEO_75H_LD", uid, Some("4"), true, "debugger");
        assert_eq!(
            lookup_binding(&db, uid, "NEO_75H_LD").label.as_deref(),
            Some("4")
        );

        save_binding(&db, uid, "NEO_75H_LD", uid, None, false, "ethernet");
        assert_eq!(
            lookup_binding(&db, uid, "NEO_75H_LD").label.as_deref(),
            Some("4")
        );

        save_binding(&db, uid, "NEO_75H_LD", uid, None, true, "ethernet");
        assert_eq!(lookup_binding(&db, uid, "NEO_75H_LD").label, None);

        save_binding(&db, uid, "NEO_75H_LD", uid, Some("样机4"), true, "debugger");
        assert_eq!(
            lookup_binding(&db, uid, "NEO_65H_KW"),
            UidLookup {
                unit_sn: None,
                label: None,
                known: false,
                other_model: Some("NEO_75H_LD".into()),
                other_label: Some("样机4".into()),
                other_unit_sn: Some(uid.into()),
            }
        );
    }

    #[test]
    fn virtual_uid_first_connect_keeps_samples_separate_and_label_optional() {
        let root = tempfile::tempdir().unwrap();
        let mut profile = DeviceProfile {
            name: "NEO_75H_LD".into(),
            base_dir: Some(root.path().to_path_buf()),
            devices_dir: Some(root.path().to_path_buf()),
            ..DeviceProfile::default()
        };
        profile.connection.transport = Some("virtual".into());
        profile.connection.mailbox_address = Some("0x2001FC00".into());
        profile.connection.sdo_mailbox_address = Some("0x2001FD00".into());
        profile.connection.uid_address = Some("0x1FF1E800".into());
        profile.connection.uid_bytes = Some(12);
        profile.connection.mailbox = Some(MailboxProtocolSpec {
            protocol: "seqlock-v1".into(),
            size: 256,
            ..MailboxProtocolSpec::default()
        });

        let mut state = RtlinkDaemonState::new(None, None);
        state.profile = profile;
        state.transport = "virtual".into();

        let id1 = execute_state_action(&mut state, "device.identify", &Value::Null).unwrap();
        let uid1 = id1["mcuUid"].as_str().unwrap().to_owned();
        assert_eq!(id1["unitSn"], uid1);
        assert!(id1["label"].is_null());
        assert_eq!(id1["known"], false);

        let conn1 = execute_state_action(
            &mut state,
            "device.connect",
            &json!({"deviceSn": uid1, "deviceLabel": null, "useUid": true}),
        )
        .unwrap();
        assert_eq!(conn1["connected"], true);
        assert_eq!(conn1["state"]["deviceSn"], uid1);
        assert_eq!(conn1["state"]["mcuUid"], uid1);
        assert!(conn1["state"]["deviceLabel"].is_null());
        let _ = execute_state_action(&mut state, "device.disconnect", &Value::Null);

        let id2 = execute_state_action(&mut state, "device.identify", &Value::Null).unwrap();
        assert_eq!(id2["known"], true);
        assert_eq!(id2["unitSn"], uid1);
        assert!(id2["label"].is_null());

        let conn2 = execute_state_action(
            &mut state,
            "device.connect",
            &json!({"deviceSn": uid1, "deviceLabel": "4", "useUid": true}),
        )
        .unwrap();
        assert_eq!(conn2["state"]["deviceSn"], uid1);
        assert_eq!(conn2["state"]["deviceLabel"], "4");
        let _ = execute_state_action(&mut state, "device.disconnect", &Value::Null);

        let id3 = execute_state_action(&mut state, "device.identify", &Value::Null).unwrap();
        assert_eq!(id3["label"], "4");
        assert_eq!(id3["unitSn"], uid1);

        let uid2 = "AABBCCDDEEFF001122334455";
        let _ = execute_state_action(&mut state, "test.virtual_config", &json!({"mcuUid": uid2}));
        let conn3 = execute_state_action(
            &mut state,
            "device.connect",
            &json!({"deviceSn": uid1, "deviceLabel": "5", "useUid": true}),
        )
        .unwrap();
        assert_eq!(conn3["state"]["deviceSn"], uid2);
        assert_eq!(conn3["state"]["mcuUid"], uid2);
        assert_eq!(conn3["state"]["deviceLabel"], "5");
        let _ = execute_state_action(&mut state, "device.disconnect", &Value::Null);

        let id4 = execute_state_action(&mut state, "device.identify", &Value::Null).unwrap();
        assert_eq!(id4["unitSn"], uid2);
        assert_eq!(id4["label"], "5");
    }

    #[test]
    fn hardware_model_auto_identification_prioritizes_device_and_falls_back_to_none() {
        let tmp = tempfile::tempdir().unwrap();
        let projects_dir = tmp.path().join("projects");
        let p_open = projects_dir.join("NEO_80E");
        let p_other = projects_dir.join("NEO_75H_LD");
        std::fs::create_dir_all(p_open.join("build")).unwrap();
        std::fs::create_dir_all(p_other.join("build")).unwrap();
        std::fs::write(p_open.join("NEO_80E.rtcode.json"), r#"{"name":"NEO_80E"}"#).unwrap();
        std::fs::write(
            p_other.join("NEO_75H_LD.rtcode.json"),
            r#"{"name":"NEO_75H_LD"}"#,
        )
        .unwrap();
        let build_id = "A1B2C3D4E5F60718293A4B5C6D7E8F90112233445566778899AABBCCDDEEFF00";
        std::fs::write(
            p_other.join("build/manifest.json"),
            json!({
                "profile": "NEO_75H_LD",
                "identity": {
                    "buildId": build_id,
                    "mailboxAddress": 0x2000_1000u32
                }
            })
            .to_string(),
        )
        .unwrap();

        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join(device_sn::DB_FILE);

        let mut state = RtlinkDaemonState::new(None, None);
        state.profile.name = "NEO_80E".into();
        state.profile.base_dir = Some(p_open);
        state.profile.data_dir = Some(data_dir);
        state.jlink_device = "STM32H745II_M7".into();

        assert_eq!(
            state.probe_jlink_model_with(Some("DEADBEEF0011223344556677"), &db_path, |_, _| {
                Err("unreadable".into())
            }),
            None
        );

        let mut avab = [0u8; 64];
        avab[0..4].copy_from_slice(&0x4241_5641u32.to_le_bytes());
        avab[4..8].copy_from_slice(&1u32.to_le_bytes());
        avab[8..12].copy_from_slice(&64u32.to_le_bytes());
        for i in 0..32 {
            avab[16 + i] = u8::from_str_radix(&build_id[i * 2..i * 2 + 2], 16).unwrap();
        }
        let boot = 7u32;
        avab[48..52].copy_from_slice(&boot.to_le_bytes());
        avab[52..56].copy_from_slice(&(!boot).to_le_bytes());

        assert_eq!(
            state.probe_jlink_model_with(None, &db_path, |addr, out| {
                if addr == 0x2000_1000 && out.len() == 64 {
                    out.copy_from_slice(&avab);
                    Ok(())
                } else {
                    Err("no".into())
                }
            }),
            Some("NEO_75H_LD".to_owned())
        );

        assert_eq!(
            state.probe_jlink_model_with(None, &db_path, |addr, out| {
                if addr == 0x3800_EFC0 && out.len() == 32 {
                    out.fill(0);
                    out[..13].copy_from_slice(b"FSA_45_30E_BH");
                    Ok(())
                } else {
                    Err("no".into())
                }
            }),
            Some("FSA_45_30E_BH".to_owned())
        );

        save_binding(
            &db_path,
            "99887766554433221100AABB",
            "CUSTOM_SERVO_X1",
            "99887766554433221100AABB",
            Some("7"),
            true,
            "debugger",
        );
        assert_eq!(
            state.probe_jlink_model_with(Some("99887766554433221100AABB"), &db_path, |_, _| Err(
                "no".into()
            )),
            Some("CUSTOM_SERVO_X1".to_owned())
        );
    }
}
