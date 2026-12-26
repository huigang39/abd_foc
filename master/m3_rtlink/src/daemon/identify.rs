use super::*;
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
    if uid.is_empty() || model.is_empty() {
        return;
    }
    let Ok(Some(clean_unit)) = device_sn::normalize(unit_sn) else {
        return;
    };
    let clean_label = label
        .and_then(|s| device_sn::normalize(s).ok().flatten())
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
        if ethercat_yt::is_yt_slave_info(slave_info)
            && !ethercat_yt::is_abdfoc_magic_present(master, slave)
        {
            return ethercat_yt::probe_yt_uid(master, slave, slave_info);
        }
        let raw = master.sdo_read(slave, ETHERCAT_UID_INDEX, 0).ok()?;
        decode_ethercat_uid(&raw)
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
            return;
        };
        if use_uid_identity {
            let need_rebind = self
                .device_session
                .as_ref()
                .is_none_or(|s| s.sn.as_deref() != Some(uid.as_str()));
            if need_rebind {
                let target = self
                    .device_session
                    .as_ref()
                    .map(|s| (s.model.clone(), s.dir.parent().map(Path::to_path_buf)));
                self.finish_records();
                let (default_root, default_model, target_name, _) = self.active_device_target();
                let (root, model) = match target {
                    Some((m, Some(parent))) => (parent, m),
                    Some((m, None)) => (default_root, m),
                    None => (default_root, default_model),
                };
                let _ = self.begin_records_for(&json!(uid), &root, &model, &target_name);
            }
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

    pub(super) fn identify_device(&mut self) -> Value {
        let mcu_uid = if self.connected {
            self.active_mcu_uid.clone()
        } else {
            match self.transport.as_str() {
                "virtual" => self.probe_virtual_uid(),
                "jlink" => self.probe_jlink_uid(),
                "canfd" => self.probe_canfd_uid(),
                "ethercat" => self.probe_ethercat_uid(),
                _ => None,
            }
        };
        let (_, model, target_name, project_bound) = self.active_device_target();
        let db_path = self.records_db_path();
        let lookup = mcu_uid
            .as_deref()
            .map(|uid| lookup_binding(&db_path, uid, &model))
            .unwrap_or_default();
        let unit_sn = mcu_uid
            .as_ref()
            .map(|uid| lookup.unit_sn.clone().unwrap_or_else(|| uid.clone()));
        json!({
            "ok": true,
            "transport": self.transport,
            "model": model,
            "targetName": target_name,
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

    fn probe_jlink_uid(&mut self) -> Option<String> {
        let (addr, bytes) = self.profile.uid_spec()?;
        let selected = self.jlink_probe.parse::<u32>().ok();
        if selected.is_none_or(|serial| !self.probe_serials.contains(&serial)) {
            self.probe_serials = list_probes();
        }
        let probe_opt = selected.or_else(|| self.probe_serials.first().copied());
        if let Some(shared) = crate::session_share::find_jlink_session(probe_opt)
            .ok()
            .flatten()
        {
            let link = mailbox::Link::Shared(&shared);
            let mut buf = vec![0u8; bytes];
            link.read(addr, &mut buf).ok()?;
            return format_uid_bytes(&buf);
        }
        let serial = probe_opt?;
        if self.jlink_device.trim().is_empty() {
            return None;
        }
        let iface = self.current_debug_interface();
        let attach = self.profile.connection.live_attach.clone();
        let (probe_jl, _) = tuning::open_device_with_attach_tuned(
            Some(serial),
            self.jlink_speed_khz,
            &self.jlink_device,
            iface,
            attach,
        )
        .ok()?;
        let mut buf = vec![0u8; bytes];
        let res = probe_jl.read(addr, &mut buf).ok();
        drop(probe_jl);
        res.and_then(|_| format_uid_bytes(&buf))
    }

    fn probe_canfd_uid(&mut self) -> Option<String> {
        if self.canfd_adapter.trim().is_empty() {
            self.refresh_canfd_adapters();
        }
        if self.canfd_adapter.trim().is_empty() {
            return None;
        }
        let spec = self.profile.connection.canfd.clone().unwrap_or_default();
        let mut ch = crate::canfd::ZlgCanFdChannel::open(
            &self.canfd_adapter,
            self.canfd_nominal_bps,
            self.canfd_data_bps,
            self.canfd_termination,
        )
        .ok()?;
        ch.probe_node_uid(
            self.canfd_node_id,
            spec.sdo_req_cob_base,
            spec.sdo_resp_cob_base,
        )
    }

    fn probe_ethercat_uid(&mut self) -> Option<String> {
        if self.ethercat_nic.trim().is_empty() {
            if self.network_adapters.is_empty() {
                self.network_adapters = HardwareOptions::network_list();
            }
            self.auto_select_ethercat_nic();
        }
        if self.ethercat_nic.trim().is_empty() {
            return None;
        }
        if crate::session_share::find_ethercat_session_any(Some(&self.ethercat_nic))
            .ok()
            .flatten()
            .is_some()
        {
            return None;
        }
        let mut master = ethercat::Master::open(&self.ethercat_nic).ok()?;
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
            return None;
        };
        let slave_info = master
            .slaves
            .iter()
            .find(|s| s.position == slave)
            .cloned()?;
        Self::read_ethercat_uid_from_master(&mut master, slave, &slave_info)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uid_decoders_handle_stm32_hpm5e_psc3_ethercat_and_canfd() {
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

        let mut ecat_psc3 = [0u8; 20];
        ecat_psc3[0] = 11;
        ecat_psc3[4..15].copy_from_slice(&[0xaa; 11]);
        assert_eq!(
            decode_ethercat_uid(&ecat_psc3),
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

        save_binding(&db, uid, "NEO_75H_LD", uid, None, true, "jlink");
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

        save_binding(&db, uid, "NEO_75H_LD", uid, Some("4"), true, "jlink");
        assert_eq!(
            lookup_binding(&db, uid, "NEO_75H_LD").label.as_deref(),
            Some("4")
        );

        save_binding(&db, uid, "NEO_75H_LD", uid, None, false, "ethercat");
        assert_eq!(
            lookup_binding(&db, uid, "NEO_75H_LD").label.as_deref(),
            Some("4")
        );

        save_binding(&db, uid, "NEO_75H_LD", uid, None, true, "ethercat");
        assert_eq!(lookup_binding(&db, uid, "NEO_75H_LD").label, None);

        save_binding(&db, uid, "NEO_75H_LD", uid, Some("样机4"), true, "jlink");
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
        profile.connection.mailbox_address = Some("0x38000100".into());
        profile.connection.sdo_mailbox_address = Some("0x38000800".into());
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
}
